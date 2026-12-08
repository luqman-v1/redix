use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use russh::client::{self, Config as SshConfig, Handle};
use russh::keys::{known_hosts, load_secret_key, PrivateKeyWithHashAlg, PublicKey};
use russh::{Channel, ChannelMsg, Disconnect};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};

use crate::config::connection::{ConnectionConfig, SshAuth};

struct ClientHandler {
    host: String,
    port: u16,
    key_error: Option<String>,
}

impl ClientHandler {
    fn new(host: String, port: u16) -> Self {
        Self {
            host,
            port,
            key_error: None,
        }
    }
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let public_key: PublicKey = server_public_key.public_key();
        match known_hosts::check_known_hosts(&self.host, self.port, &public_key) {
            Ok(true) => Ok(true),
            Ok(false) => {
                // First contact with this bastion: record the key like
                // OpenSSH does, then accept. A later key change returns
                // Err(KeyChanged) from check_known_hosts and is rejected.
                match known_hosts::learn_known_hosts(&self.host, self.port, &public_key) {
                    Ok(()) => Ok(true),
                    Err(e) => {
                        self.key_error = Some(format!("failed to record host key: {e}"));
                        Ok(false)
                    }
                }
            }
            Err(e) => {
                self.key_error = Some(e.to_string());
                Ok(false)
            }
        }
    }
}

enum TunnelCommand {
    OpenChannel {
        stream: TcpStream,
        originator: SocketAddr,
        reply: oneshot::Sender<Result<(), String>>,
    },
}

/// Owns one authenticated SSH session. `Handle` is not `Clone`, so a
/// single owner task serializes channel opens through an mpsc queue;
/// each opened channel is pumped by its own spawned task.
pub struct SshTunnel {
    local_addr: SocketAddr,
    target: (String, u16),
    command_tx: Option<mpsc::Sender<TunnelCommand>>,
    owner_task: Option<tokio::task::JoinHandle<()>>,
    accept_task: Option<tokio::task::JoinHandle<()>>,
    abort_tx: Option<oneshot::Sender<()>>,
    accept_abort_tx: Option<oneshot::Sender<()>>,
}

impl SshTunnel {
    async fn open(
        config: &ConnectionConfig,
        target_host: &str,
        target_port: u16,
    ) -> Result<Self, String> {
        let ssh = config
            .ssh
            .as_ref()
            .ok_or_else(|| "SSH tunnel requested but no SSH config".to_string())?;
        if ssh.host.trim().is_empty() {
            return Err("SSH tunnel: host must not be empty".to_string());
        }
        if ssh.port == 0 {
            return Err("SSH tunnel: port must not be 0".to_string());
        }
        if ssh.username.trim().is_empty() {
            return Err("SSH tunnel: username must not be empty".to_string());
        }

        let client_config = Arc::new(SshConfig {
            inactivity_timeout: Some(Duration::from_secs(300)),
            ..Default::default()
        });

        let handler = ClientHandler::new(ssh.host.clone(), ssh.port);
        let mut session: Handle<ClientHandler> =
            client::connect(client_config, (ssh.host.as_str(), ssh.port), handler)
                .await
                .map_err(|e| {
                    format!(
                        "SSH tunnel connect to {}:{} failed: {e}",
                        ssh.host, ssh.port
                    )
                })?;

        match &ssh.auth {
            SshAuth::Password(password) => {
                if password.is_empty() {
                    return Err(
                        "SSH tunnel: password auth selected but password is empty".to_string()
                    );
                }
                let auth = session
                    .authenticate_password(ssh.username.clone(), password.clone())
                    .await
                    .map_err(|e| format!("SSH tunnel password auth failed: {e}"))?;
                if !auth.success() {
                    return Err("SSH tunnel authentication failed".to_string());
                }
            }
            SshAuth::KeyFile { path, passphrase } => {
                let passphrase = passphrase.as_deref().filter(|p| !p.is_empty());
                let key_pair = load_secret_key(path, passphrase)
                    .map_err(|e| format!("SSH tunnel: failed to load key {path}: {e}"))?;
                let hash_alg = session
                    .best_supported_rsa_hash()
                    .await
                    .map_err(|e| format!("SSH tunnel RSA hash negotiation failed: {e}"))?
                    .flatten();
                let key_with_alg = PrivateKeyWithHashAlg::new(Arc::new(key_pair), hash_alg);
                let auth = session
                    .authenticate_publickey(ssh.username.clone(), key_with_alg)
                    .await
                    .map_err(|e| format!("SSH tunnel publickey auth failed: {e}"))?;
                if !auth.success() {
                    return Err("SSH tunnel authentication failed".to_string());
                }
            }
        }

        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| format!("SSH tunnel listener failed: {e}"))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| format!("SSH tunnel listener address failed: {e}"))?;

        let (command_tx, mut command_rx) = mpsc::channel::<TunnelCommand>(32);
        let (abort_tx, mut abort_rx) = oneshot::channel::<()>();
        let target_host_owned = target_host.to_string();

        let owner_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut abort_rx => break,
                    cmd = command_rx.recv() => {
                        match cmd {
                            Some(TunnelCommand::OpenChannel { stream, originator, reply }) => {
                                let channel_result = session
                                    .channel_open_direct_tcpip(
                                        target_host_owned.clone(),
                                        target_port as u32,
                                        originator.ip().to_string(),
                                        originator.port() as u32,
                                    )
                                    .await;
                                match channel_result {
                                    Ok(channel) => {
                                        tokio::spawn(pump(channel, stream));
                                        let _ = reply.send(Ok(()));
                                    }
                                    Err(e) => {
                                        let _ = reply.send(Err(format!(
                                            "SSH tunnel channel open failed: {e}"
                                        )));
                                    }
                                }
                            }
                            None => break,
                        }
                    }
                }
            }
            let _ = session
                .disconnect(Disconnect::ByApplication, "redix close", "en")
                .await;
        });

        let (accept_abort_tx, mut accept_abort_rx) = oneshot::channel::<()>();
        let accept_tx = command_tx.clone();
        let accept_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut accept_abort_rx => break,
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, originator)) => {
                                let tx = accept_tx.clone();
                                tokio::spawn(async move {
                                    let _ = forward_via(tx, stream, originator).await;
                                });
                            }
                            Err(_) => continue,
                        }
                    }
                }
            }
        });

        Ok(Self {
            local_addr,
            target: (target_host.to_string(), target_port),
            command_tx: Some(command_tx),
            owner_task: Some(owner_task),
            accept_task: Some(accept_task),
            abort_tx: Some(abort_tx),
            accept_abort_tx: Some(accept_abort_tx),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn target(&self) -> &(String, u16) {
        &self.target
    }

    /// Shut the tunnel down. Safe to call more than once.
    pub async fn close(&mut self) {
        if let Some(tx) = self.accept_abort_tx.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.abort_tx.take() {
            let _ = tx.send(());
        }
        self.command_tx.take();
        if let Some(task) = self.accept_task.take() {
            task.abort();
        }
        if let Some(task) = self.owner_task.take() {
            task.abort();
        }
    }
}

impl Drop for SshTunnel {
    fn drop(&mut self) {
        if let Some(tx) = self.accept_abort_tx.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.abort_tx.take() {
            let _ = tx.send(());
        }
        if let Some(task) = self.accept_task.take() {
            task.abort();
        }
        if let Some(task) = self.owner_task.take() {
            task.abort();
        }
    }
}

async fn forward_via(
    tx: mpsc::Sender<TunnelCommand>,
    stream: TcpStream,
    originator: SocketAddr,
) -> Result<(), String> {
    let (reply_tx, reply_rx) = oneshot::channel();
    tx.send(TunnelCommand::OpenChannel {
        stream,
        originator,
        reply: reply_tx,
    })
    .await
    .map_err(|_| "SSH tunnel owner task stopped".to_string())?;
    reply_rx
        .await
        .map_err(|_| "SSH tunnel channel closed unexpectedly".to_string())?
}

/// Pump bytes between one local TCP stream and one SSH channel until
/// either side closes.
async fn pump(channel: Channel<russh::client::Msg>, mut stream: TcpStream) {
    let mut channel = channel;
    let mut buf = vec![0u8; 64 * 1024];
    let mut client_closed = false;

    loop {
        tokio::select! {
            read_result = stream.read(&mut buf), if !client_closed => {
                match read_result {
                    Ok(0) => {
                        client_closed = true;
                        let _ = channel.eof().await;
                    }
                    Ok(n) => {
                        if channel.data_bytes(buf[..n].to_vec()).await.is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            msg = channel.wait() => {
                match msg {
                    Some(ChannelMsg::Data { data }) => {
                        if stream.write_all(&data).await.is_err() {
                            break;
                        }
                    }
                    Some(ChannelMsg::ExtendedData { data, .. }) => {
                        if stream.write_all(&data).await.is_err() {
                            break;
                        }
                    }
                    Some(ChannelMsg::Eof) => {
                        let _ = channel.eof().await;
                        break;
                    }
                    Some(ChannelMsg::Close) | None => break,
                    Some(_) => {}
                }
            }
        }
    }

    let _ = channel.close().await;
    let _ = stream.shutdown().await;
}

/// Open a tunnel for `config` when SSH is configured, returning the
/// tunnel plus a config rewritten to the local listener endpoint.
/// Without SSH config this returns `(None, config.clone())`.
pub async fn open_tunnel_for(
    config: &ConnectionConfig,
    target_host: &str,
    target_port: u16,
) -> Result<(Option<SshTunnel>, ConnectionConfig), String> {
    if config.ssh.is_none() {
        return Ok((None, config.clone()));
    }
    let tunnel = SshTunnel::open(config, target_host, target_port).await?;
    let mut local_config = config.clone();
    let addr = tunnel.local_addr();
    local_config.host = addr.ip().to_string();
    local_config.port = addr.port();
    local_config.ssh = None;
    Ok((Some(tunnel), local_config))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::connection::{SshAuth, SshConfig};

    fn ssh_config(host: &str, auth: SshAuth) -> SshConfig {
        SshConfig {
            host: host.to_string(),
            port: 22,
            username: "ubuntu".to_string(),
            auth,
        }
    }

    #[test]
    fn open_tunnel_without_ssh_config_is_noop() {
        let config = ConnectionConfig::new("plain", "redis.internal", 6379);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tunnel, local) = rt
            .block_on(super::open_tunnel_for(&config, "redis.internal", 6379))
            .unwrap();
        assert!(tunnel.is_none());
        assert_eq!(local.host, "redis.internal");
        assert_eq!(local.port, 6379);
    }

    #[test]
    fn open_tunnel_with_empty_ssh_host_fails_before_connect() {
        let mut config = ConnectionConfig::new("t", "redis.internal", 6379);
        config.ssh = Some(ssh_config("", SshAuth::Password("secret".to_string())));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = match rt.block_on(super::open_tunnel_for(&config, "redis.internal", 6379)) {
            Ok(_) => panic!("expected error"),
            Err(e) => e,
        };
        assert!(err.contains("host must not be empty"), "got: {err}");
    }

    #[test]
    fn open_tunnel_with_empty_username_fails_before_connect() {
        let mut config = ConnectionConfig::new("t", "redis.internal", 6379);
        let mut ssh = ssh_config(
            "bastion.example.com",
            SshAuth::Password("secret".to_string()),
        );
        ssh.username = String::new();
        config.ssh = Some(ssh);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = match rt.block_on(super::open_tunnel_for(&config, "redis.internal", 6379)) {
            Ok(_) => panic!("expected error"),
            Err(e) => e,
        };
        assert!(err.contains("username must not be empty"), "got: {err}");
    }
}

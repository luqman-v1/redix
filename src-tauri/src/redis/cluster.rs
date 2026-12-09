use std::time::Instant;

use async_trait::async_trait;
use redis::cluster_async::ClusterConnection;
use redis::{FromRedisValue, Value};

use crate::config::ConnectionConfig;
use crate::redis::tls::{build_tls_certificates, tls_mode, tls_server_name, use_tls};

use super::client::RedisClient;
use super::standalone::{convert_value, redis_value_to_string};
use super::types::RedisValue;

/// Redis Cluster client backed by a cluster connection.
pub struct ClusterClient {
    config: ConnectionConfig,
    conn: Option<ClusterConnection>,
    /// Cached standalone connection to entrypoint node for keyless commands (INFO, DBSIZE)
    fallback_conn: tokio::sync::Mutex<Option<redis::aio::MultiplexedConnection>>,
    tunnel: Option<crate::redis::ssh_tunnel::SshTunnel>,
    effective_config: Option<ConnectionConfig>,
}

impl ClusterClient {
    pub fn new(config: ConnectionConfig) -> Self {
        Self {
            config,
            conn: None,
            fallback_conn: tokio::sync::Mutex::new(None),
            tunnel: None,
            effective_config: None,
        }
    }

    fn build_urls(&self) -> Vec<String> {
        let effective = self.effective_config.as_ref().unwrap_or(&self.config);
        // The cluster builder has no SNI override: its initial node is
        // dialed and verified against the URL hostname. With a TLS server
        // name override (and no SSH tunnel rewriting the host to
        // 127.0.0.1), seed the cluster with the canonical name so the
        // certificate matches. Nodes from CLUSTER SLOTS keep their
        // reported names. Under SSH the effective host is already local,
        // and the tunnel forwards to the real entrypoint, so the
        // override cannot be expressed as a dial host; the probe above
        // already validated that path via the raw TLS connector.
        if self.config.ssh.is_none() {
            if let Some(server_name) = tls_server_name(effective) {
                let mut seed = effective.clone();
                seed.host = server_name;
                return vec![crate::redis::build_redis_url(&seed, false)];
            }
        }
        vec![crate::redis::build_redis_url(effective, false)]
    }

    async fn probe_seed(&self, effective: &ConnectionConfig) -> Result<(), String> {
        // The cluster crate maps every seed failure to a bare
        // `IoError: Failed to create initial connections` and only logs
        // the real cause at trace level. Probe the entrypoint as a
        // standalone client first so the caller sees the actual
        // handshake, DNS, or auth error, and reuse that connection as
        // the INFO/DBSIZE fallback.
        if let Some(server_name) = tls_server_name(effective) {
            let (conn, driver) =
                crate::redis::tls::connect_multiplexed_with_server_name(effective, &server_name)
                    .await
                    .map_err(|e| {
                        format!(
                            "seed connection to {}:{} failed: {}",
                            effective.host, effective.port, e
                        )
                    })?;
            tokio::spawn(driver);
            let mut guard = self.fallback_conn.lock().await;
            *guard = Some(conn);
            return Ok(());
        }
        let url = crate::redis::build_redis_url(effective, false);
        let client = if use_tls(effective) {
            let certs = build_tls_certificates(effective)?;
            redis::Client::build_with_tls(url, certs)
                .map_err(|e| format!("seed client failed: {}", e))?
        } else {
            redis::Client::open(url).map_err(|e| format!("seed client failed: {}", e))?
        };
        let conn = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| {
                format!(
                    "seed connection to {}:{} failed: {}",
                    effective.host, effective.port, e
                )
            })?;
        let mut guard = self.fallback_conn.lock().await;
        *guard = Some(conn);
        Ok(())
    }

    /// Seed-only reachability check used by the Test Connection button.
    /// A full cluster connect also fetches CLUSTER SLOTS and opens TLS
    /// to every reported node, which is seconds of work to answer
    /// "can I reach host:port with these credentials". The real Connect
    /// button still does the full topology connect.
    pub async fn probe_only(&self) -> Result<(), String> {
        let (_tunnel, effective) = crate::redis::ssh_tunnel::open_tunnel_for(
            &self.config,
            &self.config.host.clone(),
            self.config.port,
        )
        .await?;
        self.probe_seed(&effective).await
    }

    fn build_cluster_client(
        &self,
        effective: &ConnectionConfig,
    ) -> Result<redis::cluster::ClusterClient, String> {
        let mut builder = redis::cluster::ClusterClientBuilder::new(self.build_urls()).retries(5);
        if effective.readonly {
            builder = builder.read_from_replicas();
        }
        if let Some(mode) = tls_mode(effective) {
            // `.certs()` alone forces `TlsMode::Secure` in the crate, which
            // silently overrides `skip_verify` (the `#insecure` fragment is
            // only consulted when no explicit mode is set). Set the mode
            // from config first so insecure survives, then attach certs.
            // With `tls-rustls-insecure` enabled, insecure also disables
            // SNI, so SSH-tunnelled entrypoints keep working.
            builder = builder.tls(mode);
            let certs = build_tls_certificates(effective)?;
            builder = builder.certs(certs);
        }
        builder
            .connection_timeout(std::time::Duration::from_secs(effective.timeout.max(1)))
            .build()
            .map_err(|e| format!("cluster client creation failed: {}", e))
    }
}

#[async_trait]
impl RedisClient for ClusterClient {
    async fn connect(&mut self) -> Result<(), String> {
        // Cluster nodes are connected lazily by the patched redis crate, so
        // its per-phase timings arrive through this hook while connecting
        // and again on first use of a node.
        redis::cluster_async::set_timing_hook(super::report_connect_phase);
        // Only the entrypoint goes through SSH. Other cluster nodes are
        // addressed by the addresses the cluster reports back, which a
        // single local forward cannot cover.
        let started = Instant::now();
        let (tunnel, effective) = crate::redis::ssh_tunnel::open_tunnel_for(
            &self.config,
            &self.config.host.clone(),
            self.config.port,
        )
        .await?;
        if tunnel.is_some() {
            super::report_phase("ssh_tunnel", started);
        }
        self.tunnel = tunnel;
        self.effective_config = Some(effective.clone());
        {
            let mut fb = self.fallback_conn.lock().await;
            *fb = None;
        }
        let started = Instant::now();
        let client = self.build_cluster_client(&effective)?;
        super::report_phase("cluster.client_build", started);

        let started = Instant::now();
        let cluster_result = client.get_async_connection().await;
        super::report_phase("cluster.connect", started);
        match cluster_result {
            Ok(conn) => {
                self.conn = Some(conn);
                Ok(())
            }
            Err(cluster_err) => {
                // The cluster crate maps every seed failure to a bare
                // `IoError`, so probe the seed on this failure path only to
                // name the real cause (DNS, handshake, auth). The success
                // path skips it: the INFO/DBSIZE fallback connection is
                // opened on first use instead.
                self.probe_seed(&effective).await?;
                Err(format!("cluster connection failed: {}", cluster_err))
            }
        }
    }

    async fn disconnect(&mut self) -> Result<(), String> {
        self.conn = None;
        {
            let mut fb = self.fallback_conn.lock().await;
            *fb = None;
        }
        self.effective_config = None;
        if let Some(mut tunnel) = self.tunnel.take() {
            tunnel.close().await;
        }
        Ok(())
    }

    async fn ping(&self) -> Result<bool, String> {
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let result: String = redis::cmd("PING")
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("ping failed: {}", e))?;
        Ok(result == "PONG")
    }

    async fn execute(&self, cmd: &str, args: Vec<String>) -> Result<RedisValue, String> {
        crate::redis::ensure_writable(self.config.readonly, cmd)?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let mut redis_cmd = redis::cmd(cmd);
        let upper_cmd = cmd.to_uppercase();
        for arg in &args {
            redis_cmd.arg(arg);
        }

        // Intercept cluster-wide or keyless commands that cluster_async struggles with
        if upper_cmd == "INFO" || upper_cmd == "DBSIZE" {
            let mut fb_guard = self.fallback_conn.lock().await;
            if fb_guard.is_none() {
                let started = Instant::now();
                let urls = self.build_urls();
                // Must match the cluster connection above: `Client::open`
                // on a rediss URL still wraps TLS, but without certs a
                // custom CA or mTLS entrypoint rejects the handshake.
                let effective = self.effective_config.as_ref().unwrap_or(&self.config);
                if let Some(server_name) = tls_server_name(effective) {
                    let (conn, driver) = crate::redis::tls::connect_multiplexed_with_server_name(
                        effective,
                        &server_name,
                    )
                    .await
                    .map_err(|err| format!("fallback conn failed: {}", err))?;
                    tokio::spawn(driver);
                    *fb_guard = Some(conn);
                } else {
                    let fallback_client = if use_tls(effective) {
                        let certs = build_tls_certificates(effective)?;
                        redis::Client::build_with_tls(urls[0].clone(), certs)
                            .map_err(|err| format!("fallback client failed: {}", err))?
                    } else {
                        redis::Client::open(urls[0].clone())
                            .map_err(|err| format!("fallback client failed: {}", err))?
                    };
                    let fb_conn = fallback_client
                        .get_multiplexed_async_connection()
                        .await
                        .map_err(|err| format!("fallback conn failed: {}", err))?;
                    *fb_guard = Some(fb_conn);
                }
                super::report_phase("cluster.fallback_connect", started);
            }
            let mut fb = fb_guard.as_ref().unwrap().clone();
            drop(fb_guard);
            let value: Value = redis_cmd
                .query_async(&mut fb)
                .await
                .map_err(|err| format!("command failed on fallback: {}", err))?;
            return Ok(convert_value(value));
        }

        let value: Value = match redis_cmd.query_async(&mut conn).await {
            Ok(v) => v,
            Err(e) => return Err(format!("command failed: {}", e)),
        };
        Ok(convert_value(value))
    }

    async fn execute_pipeline(
        &self,
        cmds: Vec<(String, Vec<String>)>,
    ) -> Result<Vec<RedisValue>, String> {
        crate::redis::ensure_pipeline_writable(self.config.readonly, &cmds)?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let mut pipe = redis::pipe();
        for (cmd, args) in cmds {
            let mut redis_cmd = redis::cmd(&cmd);
            for arg in &args {
                redis_cmd.arg(arg);
            }
            pipe.add_command(redis_cmd);
        }
        let values: Vec<Value> = pipe
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("pipeline failed: {}", e))?;
        Ok(values.into_iter().map(convert_value).collect())
    }

    async fn scan_keys(
        &self,
        cursor: u64,
        count: u64,
        pattern: Option<&str>,
    ) -> Result<(u64, Vec<String>), String> {
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();

        let mut cmd = redis::cmd("SCAN");
        cmd.arg(cursor).arg("COUNT").arg(count);
        if let Some(p) = pattern {
            cmd.arg("MATCH").arg(p);
        }

        let value: Value = cmd
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("scan failed: {}", e))?;

        match value {
            Value::Array(items) if items.len() == 2 => {
                let new_cursor: u64 = FromRedisValue::from_redis_value(&items[0])
                    .map_err(|e| format!("cursor parse error: {}", e))?;
                let keys = match &items[1] {
                    Value::Array(key_items) => {
                        let mut result = Vec::with_capacity(key_items.len());
                        for k in key_items {
                            result.push(redis_value_to_string(k.clone())?);
                        }
                        result
                    }
                    _ => Vec::new(),
                };
                Ok((new_cursor, keys))
            }
            _ => Err("unexpected SCAN response".to_string()),
        }
    }

    async fn get_type(&self, key: &str) -> Result<String, String> {
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let result: Value = redis::cmd("TYPE")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("TYPE failed: {}", e))?;
        redis_value_to_string(result)
    }

    async fn get_ttl(&self, key: &str) -> Result<i64, String> {
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let result: i64 = redis::cmd("TTL")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("TTL failed: {}", e))?;
        Ok(result)
    }

    async fn del(&self, keys: Vec<&str>) -> Result<i64, String> {
        crate::redis::ensure_writable(self.config.readonly, "DEL")?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let mut cmd = redis::cmd("DEL");
        for k in &keys {
            cmd.arg(k);
        }
        let result: i64 = cmd
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("DEL failed: {}", e))?;
        Ok(result)
    }

    async fn rename(&self, old: &str, new: &str) -> Result<(), String> {
        crate::redis::ensure_writable(self.config.readonly, "RENAME")?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let _: Value = redis::cmd("RENAME")
            .arg(old)
            .arg(new)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("RENAME failed: {}", e))?;
        Ok(())
    }

    async fn set_ttl(&self, key: &str, seconds: u64) -> Result<bool, String> {
        crate::redis::ensure_writable(self.config.readonly, "EXPIRE")?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let result: i64 = redis::cmd("EXPIRE")
            .arg(key)
            .arg(seconds)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("EXPIRE failed: {}", e))?;
        Ok(result == 1)
    }

    async fn persist(&self, key: &str) -> Result<bool, String> {
        crate::redis::ensure_writable(self.config.readonly, "PERSIST")?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let result: i64 = redis::cmd("PERSIST")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("PERSIST failed: {}", e))?;
        Ok(result == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConnectionType;

    #[test]
    fn test_cluster_client_new() {
        let mut config = ConnectionConfig::new("cluster-test", "127.0.0.1", 7000);
        config.connection_type = ConnectionType::Cluster;
        let client = ClusterClient::new(config.clone());
        assert!(client.conn.is_none());
        assert_eq!(client.config.name, "cluster-test");
        assert_eq!(client.config.host, "127.0.0.1");
        assert_eq!(client.config.port, 7000);
    }

    #[test]
    fn test_cluster_client_build_urls() {
        let mut config = ConnectionConfig::new("cluster-test", "10.0.0.1", 7001);
        config.connection_type = ConnectionType::Cluster;
        let client = ClusterClient::new(config);
        let urls = client.build_urls();
        assert_eq!(urls, vec!["redis://10.0.0.1:7001"]);
    }

    #[test]
    fn test_cluster_client_build_urls_with_auth() {
        let mut config = ConnectionConfig::new("cluster-auth", "10.0.0.1", 7001);
        config.connection_type = ConnectionType::Cluster;
        config.username = Some("admin".to_string());
        config.password = Some("secret".to_string());
        let client = ClusterClient::new(config);
        let urls = client.build_urls();
        assert_eq!(urls, vec!["redis://admin:secret@10.0.0.1:7001"]);
    }

    #[test]
    fn tls_urls_use_rediss_scheme() {
        let mut config = ConnectionConfig::new("cluster-tls", "example.com", 6380);
        config.connection_type = ConnectionType::Cluster;
        config.use_ssl = true;
        let client = ClusterClient::new(config);
        assert_eq!(client.build_urls(), vec!["rediss://example.com:6380"]);
    }

    #[test]
    fn build_urls_seeds_with_server_name_override() {
        let mut config = ConnectionConfig::new(
            "cluster-tls",
            "my-cluster.example.com",
            6379,
        );
        config.connection_type = ConnectionType::Cluster;
        config.use_ssl = true;
        config.ssl = Some(crate::config::SslConfig {
            server_name: Some(
                "clustercfg.my-cluster-abc123xyz.apse1.cache.amazonaws.com"
                    .to_string(),
            ),
            ..Default::default()
        });
        let client = ClusterClient::new(config);
        assert_eq!(
            client.build_urls(),
            vec![
                "rediss://clustercfg.my-cluster-abc123xyz.apse1.cache.amazonaws.com:6379"
            ]
        );
    }

    #[test]
    fn seed_probe_surfaces_real_error_instead_of_cluster_ioerror() {
        // The cluster crate collapses every seed failure into
        // `IoError: Failed to create initial connections` (real cause at
        // trace only). The standalone probe must return the underlying
        // error synchronously so the UI can show it.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut config = ConnectionConfig::new("cluster-dead", "127.0.0.1", 6399);
        config.connection_type = ConnectionType::Cluster;
        let client = ClusterClient::new(config.clone());
        let err = runtime.block_on(client.probe_seed(&config)).unwrap_err();
        assert!(
            err.contains("seed connection to 127.0.0.1:6399 failed"),
            "unexpected probe error: {err}"
        );
        assert!(
            !err.contains("Failed to create initial connections"),
            "probe must not hide the cause behind the cluster IoError: {err}"
        );
    }
}

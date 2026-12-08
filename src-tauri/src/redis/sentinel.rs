use crate::config::connection::ConnectionConfig;
use async_trait::async_trait;
use redis::sentinel::Sentinel;
use redis::{aio::MultiplexedConnection, cmd, IntoConnectionInfo, Value};

use crate::redis::tls::{build_tls_certificates, tls_mode, use_tls};

use super::client::RedisClient;
use super::standalone::{convert_value, redis_value_to_string};
use super::types::RedisValue;

/// Redis Sentinel client that performs master discovery.
pub struct SentinelClient {
    config: ConnectionConfig,
    conn: Option<MultiplexedConnection>,
    tunnel: Option<crate::redis::ssh_tunnel::SshTunnel>,
}

impl SentinelClient {
    pub fn new(config: ConnectionConfig) -> Self {
        Self {
            config,
            conn: None,
            tunnel: None,
        }
    }
}

#[async_trait]
impl RedisClient for SentinelClient {
    async fn connect(&mut self) -> Result<(), String> {
        // Sentinel discovery goes through SSH when configured. The
        // discovered master is dialed directly by the redis crate, so
        // SSH only covers the sentinel hop, not the master hop.
        let (tunnel, sentinel_config) = crate::redis::ssh_tunnel::open_tunnel_for(
            &self.config,
            &self.config.host.clone(),
            self.config.port,
        )
        .await?;
        self.tunnel = tunnel;
        let url = crate::redis::build_redis_url(&sentinel_config, false);
        let info = url
            .into_connection_info()
            .map_err(|e| format!("invalid url: {}", e))?;

        let mut sentinel = Sentinel::build(vec![info])
            .map_err(|e| format!("sentinel client creation failed: {}", e))?;

        // Use "mymaster" as the default master name for Sentinel
        let master_name = self
            .config
            .sentinel_master_name
            .as_deref()
            .unwrap_or("mymaster");

        // The sentinel nodes come from the URL itself (`rediss://` when
        // TLS is on). The master address sentinel reports back is built
        // by the crate from `SentinelNodeConnectionInfo`, defaulting to
        // plain TCP, so pass tls_mode explicitly or SCAN and every other
        // command to the master goes out unencrypted.
        let node_info =
            tls_mode(&self.config).map(|mode| redis::sentinel::SentinelNodeConnectionInfo {
                tls_mode: Some(mode),
                redis_connection_info: None,
            });
        let master_client = sentinel
            .async_master_for(master_name, node_info.as_ref())
            .await
            .map_err(|e| format!("sentinel master discovery failed: {}", e))?;

        // `async_master_for` builds the client from an ip:port only: no
        // CA, client cert, or skip-verify beyond tls_mode. When the
        // config carries cert material, rebuild with `build_with_tls`
        // against a rediss URL for the discovered master.
        let client = if use_tls(&self.config) {
            let certs = build_tls_certificates(&self.config)?;
            let has_material = certs.client_tls.is_some()
                || certs.root_cert.is_some()
                || self.config.ssl.as_ref().is_some_and(|ssl| ssl.skip_verify);
            if has_material {
                let master_info = master_client.get_connection_info();
                let host_port = match &master_info.addr {
                    redis::ConnectionAddr::Tcp(host, port)
                    | redis::ConnectionAddr::TcpTls { host, port, .. } => (host.clone(), *port),
                    _ => return Err("sentinel master address is not a TCP address".to_string()),
                };
                let mut master_config = self.config.clone();
                master_config.host = host_port.0;
                master_config.port = host_port.1;
                master_config.db = u8::try_from(master_info.redis.db).unwrap_or(0);
                let master_url = crate::redis::build_redis_url(&master_config, true);
                redis::Client::build_with_tls(
                    master_url
                        .into_connection_info()
                        .map_err(|e| format!("invalid url: {}", e))?,
                    certs,
                )
                .map_err(|e| format!("sentinel master client failed: {}", e))?
            } else {
                master_client
            }
        } else {
            master_client
        };

        let conn = client
            .get_multiplexed_tokio_connection()
            .await
            .map_err(|e| format!("connection failed: {}", e))?;

        self.conn = Some(conn);
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<(), String> {
        self.conn = None;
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

    async fn execute(&self, command: &str, args: Vec<String>) -> Result<RedisValue, String> {
        crate::redis::ensure_writable(self.config.readonly, command)?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let mut cmd = cmd(command);
        for arg in args {
            cmd.arg(arg);
        }

        let result: Value = cmd
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("execute failed: {}", e))?;

        Ok(convert_value(result))
    }

    async fn execute_pipeline(
        &self,
        cmds: Vec<(String, Vec<String>)>,
    ) -> Result<Vec<RedisValue>, String> {
        crate::redis::ensure_pipeline_writable(self.config.readonly, &cmds)?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let mut pipe = redis::pipe();
        for (command, args) in cmds {
            let mut redis_cmd = cmd(&command);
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

        let mut cmd = cmd("SCAN");
        cmd.arg(cursor).arg("COUNT").arg(count);
        if let Some(p) = pattern {
            cmd.arg("MATCH").arg(p);
        }

        let result: Value = cmd
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("scan failed: {}", e))?;

        match result {
            Value::Array(items) if items.len() == 2 => {
                let next_cursor = match &items[0] {
                    Value::BulkString(bytes) => String::from_utf8(bytes.clone())
                        .unwrap_or_else(|_| "0".to_string())
                        .parse::<u64>()
                        .unwrap_or(0),
                    _ => 0,
                };

                let mut keys = Vec::new();
                if let Value::Array(key_items) = &items[1] {
                    for item in key_items {
                        if let Value::BulkString(bytes) = item {
                            if let Ok(key) = String::from_utf8(bytes.clone()) {
                                keys.push(key);
                            }
                        }
                    }
                }

                Ok((next_cursor, keys))
            }
            _ => Err("Invalid response format from SCAN".to_string()),
        }
    }

    async fn get_type(&self, key: &str) -> Result<String, String> {
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let result: Value = cmd("TYPE")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("TYPE failed: {}", e))?;
        redis_value_to_string(result)
    }

    async fn get_ttl(&self, key: &str) -> Result<i64, String> {
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let result: Value = cmd("TTL")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("TTL failed: {}", e))?;

        match result {
            Value::Int(ttl) => Ok(ttl),
            _ => Err("Invalid response from TTL".to_string()),
        }
    }

    async fn del(&self, keys: Vec<&str>) -> Result<i64, String> {
        crate::redis::ensure_writable(self.config.readonly, "DEL")?;

        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let mut command = cmd("DEL");
        for key in keys {
            command.arg(key);
        }

        let result: Value = command
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("DEL failed: {}", e))?;

        match result {
            Value::Int(count) => Ok(count),
            _ => Err("Invalid response from DEL".to_string()),
        }
    }

    async fn rename(&self, old: &str, new: &str) -> Result<(), String> {
        crate::redis::ensure_writable(self.config.readonly, "RENAME")?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let _result: Value = cmd("RENAME")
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
        let result: Value = cmd("EXPIRE")
            .arg(key)
            .arg(seconds)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("EXPIRE failed: {}", e))?;
        match result {
            Value::Int(1) => Ok(true),
            Value::Int(0) => Ok(false),
            _ => Err("Invalid response from EXPIRE".to_string()),
        }
    }

    async fn persist(&self, key: &str) -> Result<bool, String> {
        crate::redis::ensure_writable(self.config.readonly, "PERSIST")?;
        let conn = self.conn.as_ref().ok_or("not connected")?;
        let mut conn = conn.clone();
        let result: Value = cmd("PERSIST")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(|e| format!("PERSIST failed: {}", e))?;
        match result {
            Value::Int(1) => Ok(true),
            Value::Int(0) => Ok(false),
            _ => Err("Invalid response from PERSIST".to_string()),
        }
    }
}

//! Redis access behind MCP tool calls.
//!
//! `redix mcp` runs as its own process, so it keeps its own clients and shares
//! only the encrypted connection store with the GUI.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;
use tokio::sync::Mutex;

use crate::commands::keys::ttls_for_keys;
use crate::config::{ConnectionConfig, ConnectionStore};
use crate::redis::client::{create_client, RedisClient};
use crate::redis::types::RedisValue;

const DEFAULT_SCAN_COUNT: u64 = 200;
const MAX_SCAN_COUNT: u64 = 1_000;
const DEFAULT_VALUE_LIMIT: i64 = 100;
const MAX_VALUE_LIMIT: i64 = 1_000;

/// Connection as an agent may see it. Credentials stay in the store.
#[derive(Debug, Serialize)]
pub struct ConnectionSummary {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub db: u8,
    #[serde(rename = "type")]
    pub connection_type: String,
    pub readonly: bool,
    pub folder: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct KeyEntry {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttl: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct KeysPage {
    pub cursor: u64,
    pub count: usize,
    pub keys: Vec<KeyEntry>,
}

#[derive(Debug, Serialize)]
pub struct KeyDetail {
    pub key_type: String,
    pub ttl: i64,
    pub value: RedisValue,
    pub truncated: bool,
}

#[derive(Debug, Serialize)]
pub struct CommandOutcome {
    pub result: RedisValue,
    pub duration_ms: u64,
}

#[derive(Debug, Serialize)]
pub struct ServerInfoSummary {
    pub info: String,
    pub dbsize: i64,
}

pub struct Session {
    store: ConnectionStore,
    conns: Mutex<HashMap<String, Arc<dyn RedisClient>>>,
    gate: Mutex<()>,
}

impl Session {
    pub fn new(store: ConnectionStore) -> Self {
        Self {
            store,
            conns: Mutex::new(HashMap::new()),
            gate: Mutex::new(()),
        }
    }

    /// Connections the agent may pick from, without credentials.
    pub fn connections(&self) -> Result<Vec<ConnectionSummary>, String> {
        Ok(self
            .store
            .load()?
            .iter()
            .map(connection_summary)
            .collect())
    }

    /// Connect an id explicitly. Browsing tools connect lazily too, so this
    /// exists mainly to warm a slow cluster before a long session.
    pub async fn connect(&self, connection_id: &str) -> Result<(), String> {
        self.client(connection_id).await.map(|_| ())
    }

    /// Drop the pooled client. Returns whether one was open.
    pub async fn disconnect(&self, connection_id: &str) -> Result<bool, String> {
        let client = self.conns.lock().await.remove(connection_id);
        let Some(mut client) = client else {
            return Ok(false);
        };
        if let Some(inner) = Arc::get_mut(&mut client) {
            inner.disconnect().await?;
        }
        Ok(true)
    }

    pub async fn scan(
        &self,
        connection_id: &str,
        pattern: Option<&str>,
        cursor: u64,
        count: Option<u64>,
        include_ttl: bool,
    ) -> Result<KeysPage, String> {
        let client = self.client(connection_id).await?;
        let count = clamp(count, DEFAULT_SCAN_COUNT, 1, MAX_SCAN_COUNT);
        let (next_cursor, keys) = client.scan_keys(cursor, count, pattern).await?;
        // One TTL per key reaches the server, so agents ask for it explicitly.
        let entries = if include_ttl {
            let ttls = ttls_for_keys(&client, &keys).await;
            keys.into_iter()
                .zip(ttls)
                .map(|(key, ttl)| KeyEntry { key, ttl: Some(ttl) })
                .collect::<Vec<_>>()
        } else {
            keys.into_iter()
                .map(|key| KeyEntry { key, ttl: None })
                .collect::<Vec<_>>()
        };
        Ok(KeysPage {
            cursor: next_cursor,
            count: entries.len(),
            keys: entries,
        })
    }

    /// Type, TTL, and a bounded slice of the value. `limit` only applies to
    /// container types; a string is returned whole.
    pub async fn key_detail(
        &self,
        connection_id: &str,
        key: &str,
        limit: Option<i64>,
    ) -> Result<KeyDetail, String> {
        let client = self.client(connection_id).await?;
        let key_type = client.get_type(key).await?;
        let ttl = client.get_ttl(key).await?;
        if key_type == "none" {
            return Ok(KeyDetail {
                key_type,
                ttl,
                value: RedisValue::Nil,
                truncated: false,
            });
        }
        let limit = clamp(limit, DEFAULT_VALUE_LIMIT, 1, MAX_VALUE_LIMIT);
        let (value, truncated) = fetch_value(&*client, key, &key_type, limit).await?;
        Ok(KeyDetail {
            key_type,
            ttl,
            value,
            truncated,
        })
    }

    /// Run one raw command, subject to the connection's read-only flag.
    pub async fn command(
        &self,
        connection_id: &str,
        raw: &str,
    ) -> Result<CommandOutcome, String> {
        let client = self.client(connection_id).await?;
        let parts = crate::commands::console::parse_command(raw);
        let Some((cmd, args)) = parts.split_first() else {
            return Err("empty command".to_string());
        };
        let start = std::time::Instant::now();
        let result = client.execute(cmd, args.to_vec()).await?;
        Ok(CommandOutcome {
            result,
            duration_ms: start.elapsed().as_millis() as u64,
        })
    }

    pub async fn server_info(
        &self,
        connection_id: &str,
        section: Option<&str>,
    ) -> Result<ServerInfoSummary, String> {
        let client = self.client(connection_id).await?;
        let args = match section {
            Some(section) if !section.trim().is_empty() => vec![section.trim().to_string()],
            _ => Vec::new(),
        };
        let info = client.execute("INFO", args).await?;
        let dbsize = client.execute("DBSIZE", Vec::new()).await?;
        Ok(ServerInfoSummary {
            info: match info {
                RedisValue::String(s) | RedisValue::Status(s) => s,
                other => other.to_display_string(),
            },
            dbsize: dbsize.as_i64().unwrap_or(-1),
        })
    }

    /// Pooled client for `connection_id`, connecting on first use. Concurrent
    /// first calls serialize on `gate` so only one dial happens.
    async fn client(&self, connection_id: &str) -> Result<Arc<dyn RedisClient>, String> {
        if let Some(client) = self.conns.lock().await.get(connection_id) {
            return Ok(Arc::clone(client));
        }
        let _gate = self.gate.lock().await;
        if let Some(client) = self.conns.lock().await.get(connection_id) {
            return Ok(Arc::clone(client));
        }
        let config = self.find_config(connection_id)?;
        let mut client = create_client(config);
        client.connect().await?;
        let client: Arc<dyn RedisClient> = Arc::from(client);
        self.conns
            .lock()
            .await
            .insert(connection_id.to_string(), Arc::clone(&client));
        log::info!("[mcp] connected to {}", connection_id);
        Ok(client)
    }

    fn find_config(&self, connection_id: &str) -> Result<ConnectionConfig, String> {
        self.store
            .load()?
            .into_iter()
            .find(|config| config.id.to_string() == connection_id)
            .ok_or_else(|| {
                format!(
                    "connection '{}' not found; list_connections returns the available ids",
                    connection_id
                )
            })
    }
}

/// Read a bounded slice of the key's value, matching the GUI's per-type reads.
async fn fetch_value(
    client: &dyn RedisClient,
    key: &str,
    key_type: &str,
    limit: i64,
) -> Result<(RedisValue, bool), String> {
    // Container reads ask for one item more than the limit so "is there more"
    // is a fact, not a guess: the caller can trust `truncated`.
    let probe = limit.to_string();
    match key_type {
        "string" => Ok((client.execute("GET", vec![key.to_string()]).await?, false)),
        // HGETALL cannot be bounded server-side, so trim and compare here.
        "hash" => {
            let value = client.execute("HGETALL", vec![key.to_string()]).await?;
            Ok(trim_pairs(value, limit))
        }
        "list" => {
            let value = client
                .execute("LRANGE", vec![key.to_string(), "0".into(), probe])
                .await?;
            Ok(trim_items(value, limit))
        }
        "zset" => {
            let value = client
                .execute(
                    "ZRANGE",
                    vec![key.to_string(), "0".into(), probe, "WITHSCORES".into()],
                )
                .await?;
            Ok(trim_pairs(value, limit))
        }
        "stream" => {
            let value = client
                .execute(
                    "XRANGE",
                    vec![key.to_string(), "-".into(), "+".into(), "COUNT".into(), probe],
                )
                .await?;
            Ok(trim_items(value, limit))
        }
        // SMEMBERS cannot be bounded server-side either.
        "set" => {
            let value = client.execute("SMEMBERS", vec![key.to_string()]).await?;
            Ok(trim_items(value, limit))
        }
        other => Err(format!(
            "type '{}' has no value reader here; use execute_command for a raw command",
            other
        )),
    }
}

/// Trim a flat `[item, score, item, score]` reply (HGETALL, ZRANGE
/// WITHSCORES) to `limit` pairs, reporting whether anything was dropped.
fn trim_pairs(value: RedisValue, limit: i64) -> (RedisValue, bool) {
    match value {
        RedisValue::Array(mut items) => {
            let keep = limit as usize * 2;
            let truncated = items.len() > keep;
            items.truncate(keep);
            (RedisValue::Array(items), truncated)
        }
        other => (other, false),
    }
}

/// Trim a plain item list (LRANGE, SMEMBERS, XRANGE) to `limit` items,
/// reporting whether anything was dropped.
fn trim_items(value: RedisValue, limit: i64) -> (RedisValue, bool) {
    match value {
        RedisValue::Array(mut items) => {
            let keep = limit as usize;
            let truncated = items.len() > keep;
            items.truncate(keep);
            (RedisValue::Array(items), truncated)
        }
        other => (other, false),
    }
}

fn connection_summary(config: &ConnectionConfig) -> ConnectionSummary {
    ConnectionSummary {
        id: config.id.to_string(),
        name: config.name.clone(),
        host: config.host.clone(),
        port: config.port,
        db: config.db,
        connection_type: match config.connection_type {
            crate::config::ConnectionType::Standalone => "standalone",
            crate::config::ConnectionType::Cluster => "cluster",
            crate::config::ConnectionType::Sentinel => "sentinel",
        }
        .to_string(),
        readonly: config.readonly,
        folder: config.folder.clone(),
    }
}

fn clamp<T: Ord + Copy>(value: Option<T>, default: T, min: T, max: T) -> T {
    value.unwrap_or(default).clamp(min, max)
}

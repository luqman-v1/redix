use serde::Serialize;
use tauri::State;

use super::keys::ConnectionManager;
use crate::redis::client::RedisClient;
use crate::redis::types::RedisValue;
use std::sync::Arc;

#[derive(Serialize)]
pub struct StreamEntry {
    pub id: String,
    pub fields: Vec<(String, String)>,
}

fn parse_string(val: RedisValue) -> Result<String, String> {
    match val {
        RedisValue::String(s) | RedisValue::Status(s) => Ok(s),
        RedisValue::Nil => Err("key does not exist".into()),
        RedisValue::Error(e) => Err(e),
        other => Ok(other.to_display_string()),
    }
}

fn parse_optional_string(val: RedisValue) -> Option<String> {
    match val {
        RedisValue::Nil => None,
        RedisValue::String(s) | RedisValue::Status(s) => Some(s),
        other => Some(other.to_display_string()),
    }
}

pub(super) fn parse_i64(val: RedisValue) -> Result<i64, String> {
    match val {
        RedisValue::Integer(n) => Ok(n),
        RedisValue::Error(e) => Err(e),
        _ => Err("unexpected response type".into()),
    }
}

fn parse_ok(val: RedisValue) -> Result<(), String> {
    match val {
        RedisValue::Status(s) if s == "OK" => Ok(()),
        RedisValue::Status(_) => Ok(()),
        RedisValue::Integer(_) => Ok(()),
        RedisValue::Error(e) => Err(e),
        _ => Ok(()),
    }
}

pub(super) fn parse_string_array(val: RedisValue) -> Result<Vec<String>, String> {
    match val {
        RedisValue::Array(arr) => arr
            .into_iter()
            .map(|v| match v {
                RedisValue::String(s) | RedisValue::Status(s) => Ok(s),
                RedisValue::Integer(n) => Ok(n.to_string()),
                RedisValue::Float(f) => Ok(f.to_string()),
                RedisValue::Nil => Ok(String::new()),
                RedisValue::Error(e) => Err(e),
                other => Ok(other.to_display_string()),
            })
            .collect(),
        RedisValue::Nil => Ok(vec![]),
        RedisValue::Error(e) => Err(e),
        _ => Err("unexpected response type".into()),
    }
}

pub(super) async fn get_client(
    manager: &State<'_, ConnectionManager>,
    connection_id: &str,
) -> Result<Arc<dyn RedisClient>, String> {
    let map = manager.lock().await;
    Ok(Arc::clone(map.get(connection_id).ok_or_else(|| {
        format!("connection '{}' not found", connection_id)
    })?))
}

// --- String commands ---

/// A plain GET on a multi-megabyte value ties up the server and the wire, so
/// viewers read at most this many bytes of it.
const MAX_STRING_BYTES: u64 = 1024 * 1024;

#[derive(Serialize)]
pub struct StringValue {
    pub value: String,
    pub size: u64,
    pub truncated: bool,
}

#[tauri::command]
pub async fn get_string_value(
    connection_id: String,
    key: String,
    max_bytes: Option<u64>,
    manager: State<'_, ConnectionManager>,
) -> Result<StringValue, String> {
    let limit = max_bytes.unwrap_or(MAX_STRING_BYTES).clamp(1, MAX_STRING_BYTES);
    let client = get_client(&manager, &connection_id).await?;
    read_string(&*client, key, limit).await
}

/// Longest UTF-8 character is 4 bytes, so a cut inside one never needs more
/// than 3 bytes trimmed to land on a boundary.
const MAX_UTF8_TRIM: u64 = 3;

/// Reads at most `limit` bytes of a string key plus its real size.
pub async fn read_string(
    client: &dyn RedisClient,
    key: String,
    limit: u64,
) -> Result<StringValue, String> {
    // STRLEN is O(1) and GETRANGE copies only the slice, so one pipeline gives
    // the real size and a bounded value in a single round trip.
    let cmds = vec![
        ("STRLEN".to_string(), vec![key.clone()]),
        (
            "GETRANGE".to_string(),
            vec![key.clone(), "0".to_string(), (limit - 1).to_string()],
        ),
    ];
    let mut values = client.execute_pipeline(cmds).await?.into_iter();
    let size = parse_i64(values.next().unwrap_or(RedisValue::Nil))?;
    let size = u64::try_from(size).unwrap_or(0);
    let reply = values.next().unwrap_or(RedisValue::Nil);

    // STRLEN and GETRANGE answer 0 and "" for a missing key, so only an empty
    // result needs the extra EXISTS to tell it from an empty string.
    if size == 0 && !key_exists(client, &key).await? {
        return Err("key does not exist".into());
    }

    let truncated = size > limit;
    let value = if truncated {
        read_prefix(client, &key, limit, reply).await?
    } else {
        parse_string(reply)?
    };
    Ok(StringValue {
        value,
        size,
        truncated,
    })
}

async fn key_exists(client: &dyn RedisClient, key: &str) -> Result<bool, String> {
    let reply = client.execute("EXISTS", vec![key.to_string()]).await?;
    Ok(parse_i64(reply)? > 0)
}

/// The client decodes replies as strict UTF-8, so a byte cut inside a
/// multibyte character comes back as an error. Retry a few bytes shorter until
/// the cut lands on a character boundary.
async fn read_prefix(
    client: &dyn RedisClient,
    key: &str,
    limit: u64,
    first_reply: RedisValue,
) -> Result<String, String> {
    let mut reply = first_reply;
    for trim in 1..=MAX_UTF8_TRIM {
        if !matches!(reply, RedisValue::Error(_)) {
            break;
        }
        let Some(end) = limit.checked_sub(1 + trim) else {
            break;
        };
        reply = client
            .execute(
                "GETRANGE",
                vec![key.to_string(), "0".to_string(), end.to_string()],
            )
            .await?;
    }
    parse_string(reply)
}

#[tauri::command]
pub async fn set_string_value(
    connection_id: String,
    key: String,
    value: String,
    manager: State<'_, ConnectionManager>,
) -> Result<(), String> {
    let client = get_client(&manager, &connection_id).await?;
    let val = client.execute("SET", vec![key, value]).await?;
    parse_ok(val)
}

// --- Hash commands ---

#[tauri::command]
pub async fn set_hash_field(
    connection_id: String,
    key: String,
    field: String,
    value: String,
    manager: State<'_, ConnectionManager>,
) -> Result<(), String> {
    let client = get_client(&manager, &connection_id).await?;
    let val = client.execute("HSET", vec![key, field, value]).await?;
    parse_ok(val)
}

#[tauri::command]
pub async fn del_hash_field(
    connection_id: String,
    key: String,
    field: String,
    manager: State<'_, ConnectionManager>,
) -> Result<(), String> {
    let client = get_client(&manager, &connection_id).await?;
    let val = client.execute("HDEL", vec![key, field]).await?;
    parse_ok(val)
}

// --- List commands ---

#[tauri::command]
pub async fn set_list_value(
    connection_id: String,
    key: String,
    index: i64,
    value: String,
    manager: State<'_, ConnectionManager>,
) -> Result<(), String> {
    let client = get_client(&manager, &connection_id).await?;
    let val = client
        .execute("LSET", vec![key, index.to_string(), value])
        .await?;
    parse_ok(val)
}

#[tauri::command]
pub async fn list_push(
    connection_id: String,
    key: String,
    value: String,
    side: String,
    manager: State<'_, ConnectionManager>,
) -> Result<(), String> {
    let client = get_client(&manager, &connection_id).await?;
    let cmd = match side.as_str() {
        "left" => "LPUSH",
        "right" => "RPUSH",
        _ => return Err("side must be 'left' or 'right'".into()),
    };
    let val = client.execute(cmd, vec![key, value]).await?;
    parse_ok(val)
}

#[tauri::command]
pub async fn list_pop(
    connection_id: String,
    key: String,
    side: String,
    manager: State<'_, ConnectionManager>,
) -> Result<Option<String>, String> {
    let client = get_client(&manager, &connection_id).await?;
    let cmd = match side.as_str() {
        "left" => "LPOP",
        "right" => "RPOP",
        _ => return Err("side must be 'left' or 'right'".into()),
    };
    let val = client.execute(cmd, vec![key]).await?;
    Ok(parse_optional_string(val))
}

// --- Set commands ---

#[tauri::command]
pub async fn add_set_member(
    connection_id: String,
    key: String,
    member: String,
    manager: State<'_, ConnectionManager>,
) -> Result<(), String> {
    let client = get_client(&manager, &connection_id).await?;
    let val = client.execute("SADD", vec![key, member]).await?;
    parse_ok(val)
}

#[tauri::command]
pub async fn del_set_member(
    connection_id: String,
    key: String,
    member: String,
    manager: State<'_, ConnectionManager>,
) -> Result<(), String> {
    let client = get_client(&manager, &connection_id).await?;
    let val = client.execute("SREM", vec![key, member]).await?;
    parse_ok(val)
}

// --- Sorted set commands ---

#[tauri::command]
pub async fn add_sorted_set(
    connection_id: String,
    key: String,
    score: f64,
    member: String,
    manager: State<'_, ConnectionManager>,
) -> Result<(), String> {
    let client = get_client(&manager, &connection_id).await?;
    let val = client
        .execute("ZADD", vec![key, score.to_string(), member])
        .await?;
    parse_ok(val)
}

#[tauri::command]
pub async fn del_sorted_set_member(
    connection_id: String,
    key: String,
    member: String,
    manager: State<'_, ConnectionManager>,
) -> Result<(), String> {
    let client = get_client(&manager, &connection_id).await?;
    let val = client.execute("ZREM", vec![key, member]).await?;
    parse_ok(val)
}

// --- Stream commands ---

#[tauri::command]
pub async fn get_stream_range(
    connection_id: String,
    key: String,
    start: String,
    end: String,
    count: i64,
    manager: State<'_, ConnectionManager>,
) -> Result<Vec<StreamEntry>, String> {
    let client = get_client(&manager, &connection_id).await?;
    let args = if count > 0 {
        vec![key, start, end, "COUNT".into(), count.to_string()]
    } else {
        vec![key, start, end]
    };
    let val = client.execute("XRANGE", args).await?;
    parse_stream_entries(val)
}

fn parse_stream_entries(val: RedisValue) -> Result<Vec<StreamEntry>, String> {
    match val {
        RedisValue::Array(entries) => {
            let mut result = Vec::with_capacity(entries.len());
            for entry in entries {
                if let RedisValue::Array(pair) = entry {
                    if pair.len() >= 2 {
                        let id = match &pair[0] {
                            RedisValue::String(s) | RedisValue::Status(s) => s.clone(),
                            other => other.to_display_string(),
                        };
                        let fields = parse_field_pairs(&pair[1]);
                        result.push(StreamEntry { id, fields });
                    }
                }
            }
            Ok(result)
        }
        RedisValue::Nil => Ok(vec![]),
        RedisValue::Error(e) => Err(e),
        _ => Err("unexpected response type".into()),
    }
}

fn parse_field_pairs(val: &RedisValue) -> Vec<(String, String)> {
    match val {
        RedisValue::Array(fields) => {
            let mut result = Vec::with_capacity(fields.len() / 2);
            let mut iter = fields.iter();
            while let Some(field) = iter.next() {
                let value = iter.next();
                let f = match field {
                    RedisValue::String(s) | RedisValue::Status(s) => s.clone(),
                    other => other.to_display_string(),
                };
                let v = match value {
                    Some(RedisValue::String(s)) | Some(RedisValue::Status(s)) => s.clone(),
                    Some(other) => other.to_display_string(),
                    None => String::new(),
                };
                result.push((f, v));
            }
            result
        }
        _ => vec![],
    }
}

// --- HyperLogLog commands ---

#[tauri::command]
pub async fn get_hyperloglog_count(
    connection_id: String,
    key: String,
    manager: State<'_, ConnectionManager>,
) -> Result<i64, String> {
    let client = get_client(&manager, &connection_id).await?;
    let val = client.execute("PFCOUNT", vec![key]).await?;
    parse_i64(val)
}


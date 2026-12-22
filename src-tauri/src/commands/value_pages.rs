//! Paged readers for container values. Each page is one bounded command plus
//! the O(1) length command in a single pipeline; HGETALL, SMEMBERS and
//! `LRANGE 0 -1` would read the whole key while blocking the server.

use serde::Serialize;
use tauri::State;

use super::keys::ConnectionManager;
use super::paging::{pair_up, parse_scan_reply, score_pairs, RANGE_PAGE_SIZE, SCAN_PAGE_SIZE};
use super::values::{get_client, parse_i64, parse_string_array};
use crate::redis::client::RedisClient;
use crate::redis::types::RedisValue;

#[derive(Serialize)]
pub struct HashPage {
    /// 0 when the scan is complete, otherwise pass it back for the next page.
    pub cursor: u64,
    pub entries: Vec<(String, String)>,
    pub total: u64,
}

#[derive(Serialize)]
pub struct SetPage {
    pub cursor: u64,
    pub members: Vec<String>,
    pub total: u64,
}

#[derive(Serialize)]
pub struct ListPage {
    pub items: Vec<String>,
    pub total: u64,
}

#[derive(Serialize)]
pub struct SortedSetPage {
    pub entries: Vec<(String, f64)>,
    pub total: u64,
}

#[derive(Serialize)]
pub struct GeoMember {
    pub member: String,
    pub longitude: f64,
    pub latitude: f64,
    pub score: f64,
}

#[derive(Serialize)]
pub struct GeoPage {
    pub members: Vec<GeoMember>,
    pub total: u64,
}

#[tauri::command]
pub async fn get_hash_page(
    connection_id: String,
    key: String,
    cursor: u64,
    manager: State<'_, ConnectionManager>,
) -> Result<HashPage, String> {
    let client = get_client(&manager, &connection_id).await?;
    hash_page(&*client, key, cursor).await
}

pub async fn hash_page(
    client: &dyn RedisClient,
    key: String,
    cursor: u64,
) -> Result<HashPage, String> {
    let (next_cursor, items, total) = scan_page(client, "HSCAN", "HLEN", key, cursor).await?;
    Ok(HashPage {
        cursor: next_cursor,
        entries: pair_up(items),
        total,
    })
}

#[tauri::command]
pub async fn get_set_page(
    connection_id: String,
    key: String,
    cursor: u64,
    manager: State<'_, ConnectionManager>,
) -> Result<SetPage, String> {
    let client = get_client(&manager, &connection_id).await?;
    set_page(&*client, key, cursor).await
}

pub async fn set_page(
    client: &dyn RedisClient,
    key: String,
    cursor: u64,
) -> Result<SetPage, String> {
    let (next_cursor, items, total) = scan_page(client, "SSCAN", "SCARD", key, cursor).await?;
    Ok(SetPage {
        cursor: next_cursor,
        members: parse_string_array(RedisValue::Array(items))?,
        total,
    })
}

#[tauri::command]
pub async fn get_list_page(
    connection_id: String,
    key: String,
    start: u64,
    manager: State<'_, ConnectionManager>,
) -> Result<ListPage, String> {
    let client = get_client(&manager, &connection_id).await?;
    list_page(&*client, key, start).await
}

pub async fn list_page(
    client: &dyn RedisClient,
    key: String,
    start: u64,
) -> Result<ListPage, String> {
    let (page, total) = range_page(client, "LRANGE", "LLEN", key, start, &[]).await?;
    Ok(ListPage {
        items: parse_string_array(page)?,
        total,
    })
}

#[tauri::command]
pub async fn get_sorted_set_page(
    connection_id: String,
    key: String,
    start: u64,
    manager: State<'_, ConnectionManager>,
) -> Result<SortedSetPage, String> {
    let client = get_client(&manager, &connection_id).await?;
    sorted_set_page(&*client, key, start).await
}

pub async fn sorted_set_page(
    client: &dyn RedisClient,
    key: String,
    start: u64,
) -> Result<SortedSetPage, String> {
    let (page, total) = range_page(client, "ZRANGE", "ZCARD", key, start, &["WITHSCORES"]).await?;
    Ok(SortedSetPage {
        entries: score_pairs(page)?,
        total,
    })
}

#[tauri::command]
pub async fn get_geo_page(
    connection_id: String,
    key: String,
    start: u64,
    manager: State<'_, ConnectionManager>,
) -> Result<GeoPage, String> {
    let client = get_client(&manager, &connection_id).await?;
    geo_page(&*client, key, start).await
}

pub async fn geo_page(
    client: &dyn RedisClient,
    key: String,
    start: u64,
) -> Result<GeoPage, String> {
    let (page, total) =
        range_page(client, "ZRANGE", "ZCARD", key.clone(), start, &["WITHSCORES"]).await?;
    let scored = score_pairs(page)?;
    if scored.is_empty() {
        return Ok(GeoPage {
            members: Vec::new(),
            total,
        });
    }

    let mut geopos_args = Vec::with_capacity(scored.len() + 1);
    geopos_args.push(key);
    geopos_args.extend(scored.iter().map(|(member, _)| member.clone()));
    let positions = match client.execute("GEOPOS", geopos_args).await? {
        RedisValue::Array(positions) => positions,
        RedisValue::Error(e) => return Err(e),
        _ => Vec::new(),
    };

    let members = scored
        .into_iter()
        .zip(positions)
        .map(|((member, score), position)| {
            let (longitude, latitude) = coordinates(&position);
            GeoMember {
                member,
                longitude,
                latitude,
                score,
            }
        })
        .collect();
    Ok(GeoPage { members, total })
}

fn coordinates(position: &RedisValue) -> (f64, f64) {
    let RedisValue::Array(coords) = position else {
        return (0.0, 0.0);
    };
    match coords.as_slice() {
        [lon, lat, ..] => (coordinate(lon), coordinate(lat)),
        _ => (0.0, 0.0),
    }
}

fn coordinate(value: &RedisValue) -> f64 {
    match value {
        RedisValue::String(s) => s.parse().unwrap_or(0.0),
        RedisValue::Float(f) => *f,
        _ => 0.0,
    }
}

/// `<scan_cmd> key cursor COUNT n` and `<len_cmd> key` in one round trip.
async fn scan_page(
    client: &dyn RedisClient,
    scan_cmd: &str,
    len_cmd: &str,
    key: String,
    cursor: u64,
) -> Result<(u64, Vec<RedisValue>, u64), String> {
    let cmds = vec![
        (
            scan_cmd.to_string(),
            vec![
                key.clone(),
                cursor.to_string(),
                "COUNT".to_string(),
                SCAN_PAGE_SIZE.to_string(),
            ],
        ),
        (len_cmd.to_string(), vec![key]),
    ];
    let mut values = client.execute_pipeline(cmds).await?.into_iter();
    let (next_cursor, items) = parse_scan_reply(values.next().unwrap_or(RedisValue::Nil))?;
    let total = length(values.next())?;
    Ok((next_cursor, items, total))
}

/// `<range_cmd> key start start+page-1 [extra...]` and `<len_cmd> key` in one round trip.
async fn range_page(
    client: &dyn RedisClient,
    range_cmd: &str,
    len_cmd: &str,
    key: String,
    start: u64,
    extra: &[&str],
) -> Result<(RedisValue, u64), String> {
    let stop = start.saturating_add(RANGE_PAGE_SIZE - 1);
    let mut args = vec![key.clone(), start.to_string(), stop.to_string()];
    args.extend(extra.iter().map(|arg| arg.to_string()));
    let cmds = vec![
        (range_cmd.to_string(), args),
        (len_cmd.to_string(), vec![key]),
    ];
    let mut values = client.execute_pipeline(cmds).await?.into_iter();
    let page = values.next().unwrap_or(RedisValue::Nil);
    let total = length(values.next())?;
    Ok((page, total))
}

fn length(value: Option<RedisValue>) -> Result<u64, String> {
    let n = parse_i64(value.unwrap_or(RedisValue::Nil))?;
    Ok(u64::try_from(n).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bulk(s: &str) -> RedisValue {
        RedisValue::String(s.to_string())
    }

    #[test]
    fn coordinates_reads_lon_lat_and_defaults_missing_members_to_zero() {
        let position = RedisValue::Array(vec![bulk("13.361389"), bulk("38.115556")]);
        assert_eq!(coordinates(&position), (13.361389, 38.115556));
        assert_eq!(coordinates(&RedisValue::Nil), (0.0, 0.0));
        assert_eq!(coordinates(&RedisValue::Array(vec![bulk("1")])), (0.0, 0.0));
    }
}

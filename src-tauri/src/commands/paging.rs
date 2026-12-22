use crate::redis::types::RedisValue;

/// Elements asked for per HSCAN/SSCAN call. A bounded COUNT keeps every command
/// cheap on the server, unlike HGETALL or SMEMBERS, which walk the whole key.
pub const SCAN_PAGE_SIZE: u64 = 200;

/// Elements per LRANGE/ZRANGE page. Rank ranges are cheap, so pages are larger.
pub const RANGE_PAGE_SIZE: u64 = 500;

/// Splits the `[cursor, [items...]]` reply of SCAN/HSCAN/SSCAN/ZSCAN.
pub fn parse_scan_reply(val: RedisValue) -> Result<(u64, Vec<RedisValue>), String> {
    let parts = match val {
        RedisValue::Array(parts) => parts,
        RedisValue::Error(e) => return Err(e),
        _ => return Err("unexpected scan reply".into()),
    };
    let mut parts = parts.into_iter();
    let cursor = match parts.next() {
        Some(RedisValue::String(s)) => s
            .parse::<u64>()
            .map_err(|_| format!("invalid scan cursor '{s}'"))?,
        Some(RedisValue::Integer(n)) => {
            u64::try_from(n).map_err(|_| format!("invalid scan cursor '{n}'"))?
        }
        _ => return Err("scan reply has no cursor".into()),
    };
    let items = match parts.next() {
        Some(RedisValue::Array(items)) => items,
        _ => Vec::new(),
    };
    Ok((cursor, items))
}

pub fn text(value: RedisValue) -> String {
    match value {
        RedisValue::String(s) | RedisValue::Status(s) => s,
        other => other.to_display_string(),
    }
}

/// Turns a flat `[field, value, field, value, ...]` reply into pairs.
pub fn pair_up(items: Vec<RedisValue>) -> Vec<(String, String)> {
    let mut pairs = Vec::with_capacity(items.len() / 2);
    let mut iter = items.into_iter();
    while let Some(first) = iter.next() {
        let second = iter.next().unwrap_or(RedisValue::Nil);
        pairs.push((text(first), text(second)));
    }
    pairs
}

/// Turns a flat `[member, score, member, score, ...]` ZRANGE WITHSCORES reply into pairs.
pub fn score_pairs(val: RedisValue) -> Result<Vec<(String, f64)>, String> {
    let items = match val {
        RedisValue::Array(items) => items,
        RedisValue::Nil => return Ok(Vec::new()),
        RedisValue::Error(e) => return Err(e),
        _ => return Err("unexpected response type".into()),
    };
    let mut pairs = Vec::with_capacity(items.len() / 2);
    let mut iter = items.into_iter();
    while let Some(member) = iter.next() {
        let score = match iter.next().unwrap_or(RedisValue::Nil) {
            RedisValue::String(s) => s.parse::<f64>().unwrap_or(0.0),
            RedisValue::Float(f) => f,
            RedisValue::Integer(n) => n as f64,
            _ => 0.0,
        };
        pairs.push((text(member), score));
    }
    Ok(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bulk(s: &str) -> RedisValue {
        RedisValue::String(s.to_string())
    }

    #[test]
    fn scan_reply_reads_string_cursor_and_items() {
        let reply = RedisValue::Array(vec![
            bulk("18446744073709551615"),
            RedisValue::Array(vec![bulk("f1"), bulk("v1")]),
        ]);
        let (cursor, items) = parse_scan_reply(reply).unwrap();
        assert_eq!(cursor, u64::MAX);
        assert_eq!(items, vec![bulk("f1"), bulk("v1")]);
    }

    #[test]
    fn scan_reply_finished_scan_has_cursor_zero() {
        let reply = RedisValue::Array(vec![bulk("0"), RedisValue::Array(vec![])]);
        let (cursor, items) = parse_scan_reply(reply).unwrap();
        assert_eq!(cursor, 0);
        assert!(items.is_empty());
    }

    #[test]
    fn scan_reply_rejects_errors_and_bad_cursors() {
        assert_eq!(
            parse_scan_reply(RedisValue::Error("WRONGTYPE".into())).unwrap_err(),
            "WRONGTYPE"
        );
        let bad = RedisValue::Array(vec![bulk("abc"), RedisValue::Array(vec![])]);
        assert!(parse_scan_reply(bad).unwrap_err().contains("invalid scan cursor"));
        assert!(parse_scan_reply(RedisValue::Integer(-1)).is_err());
    }

    #[test]
    fn score_pairs_reads_string_float_and_integer_scores() {
        let reply = RedisValue::Array(vec![
            bulk("a"),
            bulk("1.5"),
            bulk("b"),
            RedisValue::Integer(2),
            bulk("c"),
            RedisValue::Float(3.25),
        ]);
        assert_eq!(
            score_pairs(reply).unwrap(),
            vec![
                ("a".to_string(), 1.5),
                ("b".to_string(), 2.0),
                ("c".to_string(), 3.25)
            ]
        );
        assert!(score_pairs(RedisValue::Nil).unwrap().is_empty());
        assert_eq!(score_pairs(RedisValue::Error("WRONGTYPE".into())).unwrap_err(), "WRONGTYPE");
    }

    #[test]
    fn pair_up_matches_fields_with_values_and_stringifies_integers() {
        let pairs = pair_up(vec![bulk("a"), bulk("1"), bulk("b"), RedisValue::Integer(2)]);
        assert_eq!(
            pairs,
            vec![
                ("a".to_string(), "1".to_string()),
                ("b".to_string(), "2".to_string())
            ]
        );
    }
}

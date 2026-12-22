// Pongolong: Tests use #[ignore] — run with `cargo test -- --ignored` when Redis is up
use redix_app_lib::config::ConnectionConfig;
use redix_app_lib::redis::{RedisClient, RedisValue, StandaloneClient};

fn test_config() -> ConnectionConfig {
    ConnectionConfig::new("test", "127.0.0.1", 6399)
}

#[tokio::test]
#[ignore]
async fn test_connect_and_ping() {
    let mut client = StandaloneClient::new(test_config());
    client.connect().await.unwrap();
    let result = client.ping().await.unwrap();
    assert!(result);
}

#[tokio::test]
#[ignore]
async fn test_set_get_del() {
    let mut client = StandaloneClient::new(test_config());
    client.connect().await.unwrap();

    // SET
    let result = client
        .execute("SET", vec!["test_key".into(), "hello".into()])
        .await
        .unwrap();
    assert_eq!(result, RedisValue::Status("OK".to_string()));

    // GET
    let result = client
        .execute("GET", vec!["test_key".into()])
        .await
        .unwrap();
    assert_eq!(result, RedisValue::String("hello".to_string()));

    // DEL
    let result = client
        .execute("DEL", vec!["test_key".into()])
        .await
        .unwrap();
    assert_eq!(result, RedisValue::Integer(1));

    // GET after DEL → nil
    let result = client
        .execute("GET", vec!["test_key".into()])
        .await
        .unwrap();
    assert!(result.is_nil());
}

#[tokio::test]
#[ignore]
async fn test_scan_keys() {
    let mut client = StandaloneClient::new(test_config());
    client.connect().await.unwrap();

    // Seed some keys
    for i in 0..3 {
        client
            .execute("SET", vec![format!("scan_test:{}", i), format!("val{}", i)])
            .await
            .unwrap();
    }

    // SCAN for them
    let (_, keys) = client.scan_keys(0, 100, Some("scan_test:*")).await.unwrap();
    assert!(keys.iter().any(|k| k.contains("scan_test:")));

    // Cleanup
    for i in 0..3 {
        client
            .execute("DEL", vec![format!("scan_test:{}", i)])
            .await
            .unwrap();
    }
}

#[tokio::test]
#[ignore]
async fn test_ttl_pipeline_matches_per_key_ttl() {
    let mut client = StandaloneClient::new(test_config());
    client.connect().await.unwrap();

    // Seed a mix of expiring and persistent keys.
    client
        .execute("SET", vec!["pipe:persistent".into(), "a".into()])
        .await
        .unwrap();
    client
        .execute("SET", vec!["pipe:expiring".into(), "b".into()])
        .await
        .unwrap();
    client
        .execute("EXPIRE", vec!["pipe:expiring".into(), "120".into()])
        .await
        .unwrap();

    let keys = vec![
        "pipe:persistent".to_string(),
        "pipe:expiring".to_string(),
        "pipe:missing".to_string(),
    ];

    // This is the shape scan_keys uses to replace one TTL call per key.
    let cmds: Vec<(String, Vec<String>)> = keys
        .iter()
        .map(|k| ("TTL".to_string(), vec![k.clone()]))
        .collect();
    let pipelined = client.execute_pipeline(cmds).await.unwrap();

    assert_eq!(pipelined.len(), keys.len());
    for (key, value) in keys.iter().zip(pipelined.iter()) {
        let from_pipeline = match value {
            RedisValue::Integer(n) => *n,
            other => panic!("unexpected pipeline value for {key}: {other:?}"),
        };
        let direct = client.get_ttl(key).await.unwrap();
        assert_eq!(
            from_pipeline, direct,
            "pipeline TTL diverged from per-key TTL for {key}"
        );
    }

    // -1 is "no expiry", -2 is "missing key"; the caller maps both.
    assert_eq!(pipelined[0], RedisValue::Integer(-1));
    assert_eq!(pipelined[2], RedisValue::Integer(-2));

    for key in ["pipe:persistent", "pipe:expiring"] {
        client.del(vec![key]).await.unwrap();
    }
}

#[tokio::test]
#[ignore]
async fn test_read_only_client_blocks_writes_but_allows_reads() {
    let mut config = test_config();
    config.readonly = true;
    let mut client = StandaloneClient::new(config);
    client.connect().await.unwrap();

    client
        .execute("SET", vec!["ro:key".into(), "v".into()])
        .await
        .unwrap_err();
    client.del(vec!["ro:key"]).await.unwrap_err();
    assert!(client.rename("a", "b").await.is_err());
    assert!(client.persist("ro:key").await.is_err());
    assert!(client.set_ttl("ro:key", 60).await.is_err());

    // Reads still have to work, otherwise a read-only connection is useless.
    assert!(client.get_type("ro:missing").await.is_ok());
    assert!(client.get_ttl("ro:missing").await.is_ok());
    assert!(client
        .execute("GET", vec!["ro:missing".into()])
        .await
        .is_ok());
    assert!(client
        .execute_pipeline(vec![("TTL".to_string(), vec!["ro:missing".to_string()])])
        .await
        .is_ok());
}

#[tokio::test]
#[ignore]
async fn test_read_only_client_rejects_unsafe_pipeline() {
    let mut config = test_config();
    config.readonly = true;
    let mut client = StandaloneClient::new(config);
    client.connect().await.unwrap();

    // A read scan builds a TTL-only pipeline; a mixed batch must be rejected
    // outright rather than partially applied.
    client
        .execute_pipeline(vec![
            ("TTL".to_string(), vec!["k".to_string()]),
            ("DEL".to_string(), vec!["k".to_string()]),
        ])
        .await
        .unwrap_err();
}

async fn connected_client() -> StandaloneClient {
    let mut client = StandaloneClient::new(test_config());
    client.connect().await.unwrap();
    client
}

async fn del(client: &StandaloneClient, keys: &[&str]) {
    let args = keys.iter().map(|key| key.to_string()).collect();
    client.execute("DEL", args).await.unwrap();
}

#[tokio::test]
#[ignore]
async fn test_read_string_bounds_the_read_and_reports_the_real_size() {
    use redix_app_lib::commands::values::read_string;

    let client = connected_client().await;
    del(&client, &["strread:big", "strread:empty"]).await;
    client
        .execute("SET", vec!["strread:big".into(), "abcdefghij".into()])
        .await
        .unwrap();
    client
        .execute("SET", vec!["strread:empty".into(), "".into()])
        .await
        .unwrap();

    let bounded = read_string(&client, "strread:big".into(), 4).await.unwrap();
    assert_eq!(bounded.value, "abcd");
    assert_eq!(bounded.size, 10);
    assert!(bounded.truncated);

    let whole = read_string(&client, "strread:big".into(), 10).await.unwrap();
    assert_eq!(whole.value, "abcdefghij");
    assert_eq!(whole.size, 10);
    assert!(!whole.truncated);

    let empty = read_string(&client, "strread:empty".into(), 4).await.unwrap();
    assert_eq!(empty.value, "");
    assert_eq!(empty.size, 0);
    assert!(!empty.truncated);

    del(&client, &["strread:big", "strread:empty"]).await;
}

#[tokio::test]
#[ignore]
async fn test_read_string_trims_a_cut_inside_a_multibyte_character() {
    use redix_app_lib::commands::values::read_string;

    let client = connected_client().await;
    del(&client, &["strread:two", "strread:four"]).await;
    // 2-byte characters: 10 bytes.
    client
        .execute("SET", vec!["strread:two".into(), "ééééé".into()])
        .await
        .unwrap();
    // 4-byte characters: 12 bytes.
    client
        .execute("SET", vec!["strread:four".into(), "😀😀😀".into()])
        .await
        .unwrap();

    let two = read_string(&client, "strread:two".into(), 5).await.unwrap();
    assert_eq!(two.value, "éé");
    assert_eq!(two.size, 10);
    assert!(two.truncated);

    // A limit of 7 cuts a 4-byte character after its 3rd byte: 3 bytes to trim.
    for (limit, expected) in [(5, "😀"), (6, "😀"), (7, "😀"), (8, "😀😀")] {
        let four = read_string(&client, "strread:four".into(), limit).await.unwrap();
        assert_eq!(four.value, expected, "limit {limit}");
        assert_eq!(four.size, 12);
        assert!(four.truncated);
    }

    del(&client, &["strread:two", "strread:four"]).await;
}

#[tokio::test]
#[ignore]
async fn test_read_string_rejects_missing_and_wrong_type_keys() {
    use redix_app_lib::commands::values::read_string;

    let client = connected_client().await;
    del(&client, &["strread:missing", "strread:list"]).await;
    client
        .execute("RPUSH", vec!["strread:list".into(), "a".into()])
        .await
        .unwrap();

    let missing = read_string(&client, "strread:missing".into(), 4).await;
    assert_eq!(missing.err().unwrap(), "key does not exist");

    let wrong_type = read_string(&client, "strread:list".into(), 4).await;
    assert!(wrong_type.err().unwrap().contains("WRONGTYPE"));

    del(&client, &["strread:list"]).await;
}

#[tokio::test]
#[ignore]
async fn test_hash_page_walks_a_large_hash_in_bounded_pages() {
    use redix_app_lib::commands::paging::SCAN_PAGE_SIZE;
    use redix_app_lib::commands::value_pages::hash_page;
    use std::collections::HashSet;

    let client = connected_client().await;
    del(&client, &["hashpage:big"]).await;
    let mut args = vec!["hashpage:big".to_string()];
    for i in 0..1000 {
        args.push(format!("field{i}"));
        args.push(format!("value{i}"));
    }
    client.execute("HSET", args).await.unwrap();

    let mut cursor = 0u64;
    let mut pages = 0;
    let mut seen = HashSet::new();
    loop {
        let page = hash_page(&client, "hashpage:big".into(), cursor).await.unwrap();
        assert_eq!(page.total, 1000);
        assert!(
            page.entries.len() <= (SCAN_PAGE_SIZE as usize) * 2,
            "page of {} entries is not bounded by COUNT {SCAN_PAGE_SIZE}",
            page.entries.len()
        );
        for (field, value) in page.entries {
            assert_eq!(value, field.replace("field", "value"));
            seen.insert(field);
        }
        pages += 1;
        cursor = page.cursor;
        if cursor == 0 {
            break;
        }
    }

    assert!(pages > 1, "1000 fields should not fit in one page");
    assert_eq!(seen.len(), 1000);

    del(&client, &["hashpage:big"]).await;
}

#[tokio::test]
#[ignore]
async fn test_set_page_covers_every_member() {
    use redix_app_lib::commands::paging::SCAN_PAGE_SIZE;
    use redix_app_lib::commands::value_pages::set_page;
    use std::collections::HashSet;

    let client = connected_client().await;
    del(&client, &["setpage:big"]).await;
    let mut args = vec!["setpage:big".to_string()];
    args.extend((0..1200).map(|i| format!("member{i}")));
    client.execute("SADD", args).await.unwrap();

    // SSCAN may repeat a member across pages, so compare as a set.
    let mut cursor = 0u64;
    let mut seen = HashSet::new();
    loop {
        let page = set_page(&client, "setpage:big".into(), cursor).await.unwrap();
        assert_eq!(page.total, 1200);
        assert!(page.members.len() as u64 <= SCAN_PAGE_SIZE * 2);
        seen.extend(page.members);
        cursor = page.cursor;
        if cursor == 0 {
            break;
        }
    }
    assert_eq!(seen.len(), 1200);

    del(&client, &["setpage:big"]).await;
}

#[tokio::test]
#[ignore]
async fn test_list_page_advances_by_loaded_count_without_gaps() {
    use redix_app_lib::commands::paging::RANGE_PAGE_SIZE;
    use redix_app_lib::commands::value_pages::list_page;

    let client = connected_client().await;
    del(&client, &["listpage:big", "listpage:missing"]).await;
    let total = 1200usize;
    let mut args = vec!["listpage:big".to_string()];
    args.extend((0..total).map(|i| format!("item{i}")));
    client.execute("RPUSH", args).await.unwrap();

    let mut items = Vec::new();
    while items.len() < total {
        let page = list_page(&client, "listpage:big".into(), items.len() as u64)
            .await
            .unwrap();
        assert_eq!(page.total, total as u64);
        assert!(page.items.len() as u64 <= RANGE_PAGE_SIZE);
        items.extend(page.items);
    }
    let expected: Vec<String> = (0..total).map(|i| format!("item{i}")).collect();
    assert_eq!(items, expected);

    let past_end = list_page(&client, "listpage:big".into(), total as u64).await.unwrap();
    assert!(past_end.items.is_empty());
    assert_eq!(past_end.total, total as u64);

    let missing = list_page(&client, "listpage:missing".into(), 0).await.unwrap();
    assert!(missing.items.is_empty());
    assert_eq!(missing.total, 0);

    del(&client, &["listpage:big"]).await;
}

#[tokio::test]
#[ignore]
async fn test_sorted_set_page_returns_score_order_with_scores() {
    use redix_app_lib::commands::paging::RANGE_PAGE_SIZE;
    use redix_app_lib::commands::value_pages::sorted_set_page;

    let client = connected_client().await;
    del(&client, &["zpage:big"]).await;
    let total = 1200usize;
    let mut args = vec!["zpage:big".to_string()];
    for i in 0..total {
        args.push(i.to_string());
        args.push(format!("member{i}"));
    }
    client.execute("ZADD", args).await.unwrap();

    let mut entries = Vec::new();
    while entries.len() < total {
        let page = sorted_set_page(&client, "zpage:big".into(), entries.len() as u64)
            .await
            .unwrap();
        assert_eq!(page.total, total as u64);
        assert!(page.entries.len() as u64 <= RANGE_PAGE_SIZE);
        entries.extend(page.entries);
    }
    for (i, (member, score)) in entries.iter().enumerate() {
        assert_eq!(member, &format!("member{i}"));
        assert_eq!(*score, i as f64);
    }

    del(&client, &["zpage:big"]).await;
}

#[tokio::test]
#[ignore]
async fn test_geo_page_pairs_members_with_coordinates_across_pages() {
    use redix_app_lib::commands::paging::RANGE_PAGE_SIZE;
    use redix_app_lib::commands::value_pages::geo_page;

    let client = connected_client().await;
    del(&client, &["geopage:big"]).await;
    let total = RANGE_PAGE_SIZE as usize + 100;
    let mut args = vec!["geopage:big".to_string()];
    for i in 0..total {
        // Spread along the equator, 0.01 degree apart, so each member is distinct.
        args.push(format!("{:.2}", i as f64 * 0.01));
        args.push("0".to_string());
        args.push(format!("member{i}"));
    }
    client.execute("GEOADD", args).await.unwrap();

    let first = geo_page(&client, "geopage:big".into(), 0).await.unwrap();
    assert_eq!(first.total, total as u64);
    assert_eq!(first.members.len() as u64, RANGE_PAGE_SIZE);

    let second = geo_page(&client, "geopage:big".into(), first.members.len() as u64)
        .await
        .unwrap();
    assert_eq!(second.members.len(), 100);

    // GEOADD stores a 52-bit geohash, so coordinates round-trip within ~1e-4 degrees.
    for member in first.members.iter().chain(second.members.iter()) {
        let index: f64 = member.member.trim_start_matches("member").parse().unwrap();
        assert!((member.longitude - index * 0.01).abs() < 1e-4, "{}", member.member);
        assert!(member.latitude.abs() < 1e-4, "{}", member.member);
    }

    let past_end = geo_page(&client, "geopage:big".into(), total as u64).await.unwrap();
    assert!(past_end.members.is_empty());

    del(&client, &["geopage:big"]).await;
}

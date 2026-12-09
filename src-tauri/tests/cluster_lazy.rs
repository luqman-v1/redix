// Run with `cargo test --test cluster_lazy -- --ignored` against a local
// 3-master cluster on 127.0.0.1:7101-7103.
use std::sync::Mutex;

use redix_app_lib::config::{ConnectionConfig, ConnectionType};
use redix_app_lib::redis::{ClusterClient, RedisClient, RedisValue};

static PHASES: Mutex<Vec<String>> = Mutex::new(Vec::new());
// The timing hook is process-wide, so tests that count phases must not overlap.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn record(label: &str, _ms: u64) {
    PHASES.lock().unwrap().push(label.to_string());
}

fn phases_starting_with(prefix: &str) -> usize {
    PHASES
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.starts_with(prefix))
        .count()
}

fn cluster_config() -> ConnectionConfig {
    let mut config = ConnectionConfig::new("cluster", "127.0.0.1", 7101);
    config.connection_type = ConnectionType::Cluster;
    config
}

#[tokio::test]
#[ignore]
async fn lazy_nodes_connect_on_use_and_fan_out_reaches_every_node() {
    let _serial = SERIAL.lock().await;
    redis::cluster_async::set_timing_hook(record);
    PHASES.lock().unwrap().clear();

    let mut writer = ClusterClient::new(cluster_config());
    writer.connect().await.unwrap();
    assert_eq!(phases_starting_with("cluster.seed_connect"), 1);
    assert_eq!(phases_starting_with("cluster.slots"), 1);
    assert_eq!(
        phases_starting_with("cluster.node_connect"),
        0,
        "connect must not open the other nodes"
    );

    for i in 0..60 {
        let key = format!("lazy:{i}");
        writer.execute("SET", vec![key, i.to_string()]).await.unwrap();
    }
    assert_eq!(
        phases_starting_with("cluster.node_connect"),
        2,
        "writing across slots opens the two non-seed nodes on first use"
    );

    PHASES.lock().unwrap().clear();
    let mut reader = ClusterClient::new(cluster_config());
    reader.connect().await.unwrap();
    assert_eq!(phases_starting_with("cluster.node_connect"), 0);

    let value = reader.execute("KEYS", vec!["lazy:*".into()]).await.unwrap();
    let RedisValue::Array(keys) = value else {
        panic!("KEYS returned {value:?}");
    };
    assert_eq!(keys.len(), 60, "fan-out must reach nodes that were not connected yet");
    assert_eq!(phases_starting_with("cluster.node_connect"), 2);

    for i in 0..60 {
        writer.execute("DEL", vec![format!("lazy:{i}")]).await.unwrap();
    }
}

#[tokio::test]
#[ignore]
async fn first_scan_and_ttl_fallback_burst_open_one_connection_per_node() {
    let _serial = SERIAL.lock().await;
    redis::cluster_async::set_timing_hook(record);
    PHASES.lock().unwrap().clear();
    let mut writer = ClusterClient::new(cluster_config());
    writer.connect().await.unwrap();
    for i in 0..300 {
        writer
            .execute("SET", vec![format!("pipe:{i}"), i.to_string()])
            .await
            .unwrap();
    }

    PHASES.lock().unwrap().clear();
    let mut reader = ClusterClient::new(cluster_config());
    reader.connect().await.unwrap();
    let work = async {
        let (_, scanned) = reader.scan_keys(0, 1000, Some("*")).await.unwrap();
        assert!(!scanned.is_empty());
        let keys: Vec<String> = (0..300).map(|i| format!("pipe:{i}")).collect();
        // Same shape as the per-key fallback after a cross-slot pipeline
        // error: one request per key, all racing for unconnected nodes.
        let ttls = futures_util::future::join_all(keys.iter().map(|key| reader.get_ttl(key))).await;
        (keys.len(), ttls)
    };
    let (found, ttls) = tokio::time::timeout(std::time::Duration::from_secs(10), work)
        .await
        .expect("first scan + per-key TTL burst must not hang");
    assert!(found > 0);
    assert!(ttls.iter().all(|ttl| ttl.is_ok()));
    assert!(
        phases_starting_with("cluster.node_connect") == 2,
        "one connect per unconnected node, got {}",
        phases_starting_with("cluster.node_connect")
    );

    for i in 0..300 {
        writer.execute("DEL", vec![format!("pipe:{i}")]).await.unwrap();
    }
}

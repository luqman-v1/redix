use futures_util::stream::StreamExt;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::config::connection::ConnectionConfig;
use crate::config::connection::ConnectionType;
use crate::redis::tls::{build_tls_certificates, tls_mode, tls_server_name, use_tls};

// A global store for active pubsub tasks so we can cancel them
pub type PubSubTasks = Arc<Mutex<HashMap<String, tokio::task::JoinHandle<()>>>>;

#[derive(Clone, serde::Serialize)]
struct PubSubMessage {
    channel: String,
    payload: String,
}

#[tauri::command]
pub async fn subscribe_channel(
    app: AppHandle,
    config: ConnectionConfig,
    channel: String,
    tasks: tauri::State<'_, PubSubTasks>,
) -> Result<String, String> {
    let sub_id = Uuid::new_v4().to_string();
    let app_clone = app.clone();
    let event_name = format!("pubsub-{}", sub_id);

    // SSH covers direct connections. For Sentinel, SSH covers only the
    // discovery hop; the discovered master is dialed directly.
    let (mut tunnel, effective_config) =
        crate::redis::ssh_tunnel::open_tunnel_for(&config, &config.host.clone(), config.port)
            .await?;
    let url = crate::redis::build_redis_url(&effective_config, false);
    let use_ssl = use_tls(&effective_config);
    if effective_config.connection_type != ConnectionType::Sentinel {
        if let Some(server_name) = tls_server_name(&effective_config) {
            let mut pubsub =
                crate::redis::tls::connect_pubsub_with_server_name(&effective_config, &server_name)
                    .await?;
            pubsub
                .subscribe(&channel)
                .await
                .map_err(|e| e.to_string())?;
            let event_name_clone = event_name.clone();
            let app_for_task = app_clone.clone();
            let handle = tokio::spawn(async move {
                let mut stream = pubsub.on_message();
                while let Some(msg) = stream.next().await {
                    if let Ok(payload) = msg.get_payload::<String>() {
                        let _ = app_for_task.emit(
                            &event_name_clone,
                            PubSubMessage {
                                channel: msg.get_channel_name().to_string(),
                                payload,
                            },
                        );
                    }
                }
            });
            tasks.lock().await.insert(sub_id.clone(), handle);
            drop(tunnel.take());
            return Ok(sub_id);
        }
    }
    use redis::sentinel::Sentinel;
    use redis::IntoConnectionInfo;
    let client = if effective_config.connection_type == ConnectionType::Sentinel {
        let info = url.into_connection_info().map_err(|e| e.to_string())?;
        let mut sentinel = Sentinel::build(vec![info]).map_err(|e| e.to_string())?;
        let master = effective_config
            .sentinel_master_name
            .as_deref()
            .unwrap_or("mymaster");
        // Same trap as the sentinel client: default node info is plain
        // TCP, so the discovered master must get tls_mode explicitly.
        let node_info =
            tls_mode(&effective_config).map(|mode| redis::sentinel::SentinelNodeConnectionInfo {
                tls_mode: Some(mode),
                redis_connection_info: None,
            });
        let master_client = sentinel
            .async_master_for(master, node_info.as_ref())
            .await
            .map_err(|e| e.to_string())?;
        let certs = build_tls_certificates(&effective_config)?;
        let has_material = certs.client_tls.is_some()
            || certs.root_cert.is_some()
            || effective_config
                .ssl
                .as_ref()
                .is_some_and(|ssl| ssl.skip_verify);
        if tls_mode(&effective_config).is_some() && has_material {
            let master_info = master_client.get_connection_info();
            let host_port = match &master_info.addr {
                redis::ConnectionAddr::Tcp(host, port)
                | redis::ConnectionAddr::TcpTls { host, port, .. } => (host.clone(), *port),
                _ => return Err("sentinel master address is not a TCP address".to_string()),
            };
            let mut master_config = effective_config.clone();
            master_config.host = host_port.0;
            master_config.port = host_port.1;
            master_config.db = u8::try_from(master_info.redis.db).unwrap_or(0);
            let master_url = crate::redis::build_redis_url(&master_config, true);
            redis::Client::build_with_tls(master_url, certs).map_err(|e| e.to_string())?
        } else {
            master_client
        }
    } else if use_ssl {
        let certs = build_tls_certificates(&effective_config)?;
        redis::Client::build_with_tls(url, certs).map_err(|e| e.to_string())?
    } else {
        redis::Client::open(url).map_err(|e| e.to_string())?
    };

    let (tx, rx) = tokio::sync::oneshot::channel();
    let handle = tokio::spawn(async move {
        // We try to get pubsub connection
        match client.get_async_pubsub().await {
            Ok(mut pubsub) => {
                if let Ok(_) = pubsub.subscribe(&channel).await {
                    let _ = tx.send(Ok(()));
                    let mut stream = pubsub.on_message();
                    while let Some(msg) = stream.next().await {
                        if let Ok(payload) = msg.get_payload::<String>() {
                            let _ = app_clone.emit(
                                &event_name,
                                PubSubMessage {
                                    channel: msg.get_channel_name().to_string(),
                                    payload,
                                },
                            );
                        }
                    }
                } else {
                    let _ = tx.send(Err("Failed to subscribe".to_string()));
                }
            }
            Err(e) => {
                let _ = tx.send(Err(e.to_string()));
            }
        }
        if let Some(mut tunnel) = tunnel.take() {
            tunnel.close().await;
        }
    });

    match rx.await {
        Ok(Ok(_)) => {
            tasks.lock().await.insert(sub_id.clone(), handle);
            Ok(sub_id)
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Err("PubSub task panicked before subscribing".to_string()),
    }
}

#[tauri::command]
pub async fn unsubscribe_channel(
    sub_id: String,
    tasks: tauri::State<'_, PubSubTasks>,
) -> Result<(), String> {
    if let Some(handle) = tasks.lock().await.remove(&sub_id) {
        handle.abort();
    }
    Ok(())
}

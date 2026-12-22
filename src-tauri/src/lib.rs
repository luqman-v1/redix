pub mod commands;
pub mod config;
pub mod mcp;
pub mod redis;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use tokio::sync::Mutex;

pub static APP_HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    tauri::Builder::default()
        .setup(|app| {
            APP_HANDLE.set(app.handle().clone()).unwrap();
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .manage(config::ConnectionStore::default())
        .manage(Arc::new(Mutex::new(HashMap::new())) as commands::keys::ConnectionManager)
        .manage(Arc::new(Mutex::new(HashMap::new())) as commands::history::HistoryStore)
        .manage(Arc::new(Mutex::new(HashMap::new())) as commands::pubsub::PubSubTasks)
        .invoke_handler(tauri::generate_handler![
            commands::connections::get_connections,
            commands::connections::add_connection,
            commands::connections::update_connection,
            commands::connections::delete_connection,
            commands::connections::test_connection,
            commands::connections::reconnect,
            commands::connections::connect_to_server,
            commands::connections::disconnect_server,
            commands::connections::get_server_info,
            commands::keys::scan_keys,
            commands::keys::get_keys_ttl,
            commands::keys::get_key_meta,
            commands::keys::get_key_type,
            commands::keys::get_key_ttl,
            commands::keys::set_key_ttl,
            commands::keys::delete_key,
            commands::keys::rename_key,
            commands::values::get_string_value,
            commands::values::set_string_value,
            commands::value_pages::get_hash_page,
            commands::value_pages::get_set_page,
            commands::value_pages::get_list_page,
            commands::value_pages::get_sorted_set_page,
            commands::value_pages::get_geo_page,
            commands::values::set_hash_field,
            commands::values::del_hash_field,
            commands::values::set_list_value,
            commands::values::list_push,
            commands::values::list_pop,
            commands::values::add_set_member,
            commands::values::del_set_member,
            commands::values::add_sorted_set,
            commands::values::del_sorted_set_member,
            commands::values::get_stream_range,
            commands::values::get_hyperloglog_count,
            commands::console::execute_command,
            commands::history::get_history,
            commands::history::add_to_history,
            commands::pubsub::subscribe_channel,
            commands::pubsub::unsubscribe_channel,
            commands::memory::analyze_memory,
            commands::slowlog::get_slow_logs,
            commands::slowlog::reset_slow_logs,
            commands::mcp::mcp_status,
            commands::mcp::set_mcp_enabled,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

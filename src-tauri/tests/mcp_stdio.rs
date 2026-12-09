//! Drives the real `redix mcp` binary over stdio, the way an AI agent would.
//!
//! The child resolves the connection store from `HOME`, so each test points it
//! at a throwaway directory and seeds it through the same `ConnectionStore`.
//! Redis-dependent cases carry `#[ignore]` and need Redis on 127.0.0.1:6399
//! (`make test-integration`).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use redix_app_lib::commands::mcp::mcp_status;
use redix_app_lib::config::{ConnectionConfig, ConnectionStore};
use redix_app_lib::mcp::state::{McpSession, McpState};
use serde_json::{json, Value};

const TEST_REDIS_PORT: u16 = 6399;

struct McpClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl McpClient {
    /// Spawns `redix mcp` with an isolated config directory and optional
    /// `--allow` list, then completes the initialize handshake.
    fn start(workspace: &Path, allow: Option<&str>) -> Self {
        let home = workspace.join("home");
        let config_home = workspace.join("config");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&config_home).unwrap();

        let mut command = Command::new(env!("CARGO_BIN_EXE_redix"));
        command
            .arg("mcp")
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", &config_home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(allow) = allow {
            command.args(["--allow", allow]);
        }

        let mut child = command.spawn().expect("spawn redix mcp");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut client = Self {
            child,
            stdin,
            stdout,
            next_id: 1,
        };
        let initialized = client.call(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "redix-test", "version": "0" }
            }),
        );
        assert_eq!(initialized["serverInfo"]["name"], "redix");
        client.notify("notifications/initialized", json!({}));
        client
    }

    fn notify(&mut self, method: &str, params: Value) {
        let request = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        writeln!(self.stdin, "{request}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        writeln!(self.stdin, "{request}").unwrap();
        self.stdin.flush().unwrap();
        loop {
            let mut line = String::new();
            let read = self.stdout.read_line(&mut line).unwrap();
            assert!(read > 0, "server closed stdout while waiting for {method}");
            let message: Value = serde_json::from_str(line.trim()).unwrap();
            if message["id"] == json!(id) {
                assert!(message.get("error").is_none(), "{method} failed: {message}");
                return message["result"].clone();
            }
        }
    }

    fn tool_names(&mut self) -> Vec<String> {
        let result = self.call("tools/list", json!({}));
        result["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect()
    }

    fn call_tool(&mut self, name: &str, arguments: Value) -> Value {
        self.call("tools/call", json!({ "name": name, "arguments": arguments }))
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Where the child will look for `connections.enc` (mirrors `dirs::config_dir`).
fn child_config_dir(home: &Path, config_home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/redix")
    } else {
        config_home.join("redix")
    }
}

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("redix-mcp-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Seeds the store the spawned child will read.
fn seed_store(workspace: &Path, connections: &[ConnectionConfig]) {
    let dir = child_config_dir(&workspace.join("home"), &workspace.join("config"));
    let store = ConnectionStore::new(&dir);
    for connection in connections {
        store.add(connection.clone()).unwrap();
    }
}

fn readonly_config(name: &str) -> ConnectionConfig {
    let mut config = ConnectionConfig::new(name, "127.0.0.1", TEST_REDIS_PORT);
    config.password = Some("secret-pass".to_string());
    config.readonly = true;
    config
}

#[test]
fn unrestricted_server_offers_every_operation() {
    let workspace = workspace("unrestricted");
    let mut client = McpClient::start(&workspace, None);

    let mut names = client.tool_names();
    names.sort();
    assert_eq!(
        names,
        vec![
            "connect",
            "disconnect",
            "execute_command",
            "get_key",
            "list_connections",
            "scan_keys",
            "server_info",
        ]
    );
}

#[test]
fn allowlist_hides_operations_and_rejects_them_by_name() {
    let workspace = workspace("allowlist");
    let mut client = McpClient::start(&workspace, Some("scan_keys,get_key"));

    let mut names = client.tool_names();
    names.sort();
    assert_eq!(names, vec!["get_key", "scan_keys"]);

    let result = client.call_tool("list_connections", json!({}));
    assert_eq!(result["isError"], json!(true), "{result}");
    let message = result["content"][0]["text"].as_str().unwrap();
    assert!(message.contains("not allowed"), "{message}");
    assert!(message.contains("scan_keys"), "denial should name what is allowed: {message}");
}

#[test]
fn allow_none_exposes_nothing() {
    let workspace = workspace("allow-none");
    let mut client = McpClient::start(&workspace, Some("none"));

    assert!(client.tool_names().is_empty());
}

#[test]
fn list_connections_reports_saved_connections_without_credentials() {
    let workspace = workspace("listing");
    seed_store(&workspace, &[readonly_config("lab")]);
    let mut client = McpClient::start(&workspace, None);

    let result = client.call_tool("list_connections", json!({}));
    let connections = &result["structuredContent"]["connections"];
    assert_eq!(connections.as_array().unwrap().len(), 1, "{result}");
    let connection = &connections[0];
    assert_eq!(connection["name"], json!("lab"));
    assert_eq!(connection["host"], json!("127.0.0.1"));
    assert_eq!(connection["port"], json!(TEST_REDIS_PORT));
    assert_eq!(connection["readonly"], json!(true));
    assert!(
        connection["id"].as_str().is_some_and(|id| !id.is_empty()),
        "the agent needs an id to pass to other tools: {connection}"
    );
    assert!(
        !result.to_string().contains("secret-pass"),
        "credentials must stay in the store: {result}"
    );
}

#[test]
fn unknown_connection_id_explains_itself() {
    let workspace = workspace("unknown-id");
    let mut client = McpClient::start(&workspace, None);

    let result = client.call_tool("scan_keys", json!({ "connection_id": "nope" }));
    assert_eq!(result["isError"], json!(true), "{result}");
    let message = result["content"][0]["text"].as_str().unwrap();
    assert!(message.contains("not found"), "{message}");
    assert!(message.contains("list_connections"), "{message}");
}

/// Needs Redis on 127.0.0.1:6399 (`make test-integration`).
#[test]
#[ignore]
fn redis_tools_round_trip() {
    let workspace = workspace("redis");
    let writable = ConnectionConfig::new("lab", "127.0.0.1", TEST_REDIS_PORT);
    let connection_id = writable.id.to_string();
    // No password here: the shared read-only fixture carries one to prove it
    // never leaves the store, which this fixture must not send to a bare server.
    let mut readonly = ConnectionConfig::new("lab-readonly", "127.0.0.1", TEST_REDIS_PORT);
    readonly.readonly = true;
    seed_store(&workspace, &[writable, readonly]);
    let mut client = McpClient::start(&workspace, None);
    let listed = client.call_tool("list_connections", json!({}));
    let connections = listed["structuredContent"]["connections"].as_array().unwrap();
    let readonly_id = connections
        .iter()
        .find(|connection| connection["readonly"] == json!(true))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let key = "mcp-test:greeting";
    let set = client.call_tool(
        "execute_command",
        json!({ "connection_id": connection_id, "command": format!("SET {key} hello") }),
    );
    assert_eq!(set["structuredContent"]["result"]["value"], json!("OK"), "{set}");

    let scanned = client.call_tool(
        "scan_keys",
        json!({ "connection_id": connection_id, "pattern": "mcp-test:*" }),
    );
    let keys = scanned["structuredContent"]["keys"].as_array().unwrap();
    assert!(
        keys.iter().any(|entry| entry["key"] == json!(key)),
        "{scanned}"
    );

    let detail = client.call_tool(
        "get_key",
        json!({ "connection_id": connection_id, "key": key }),
    );
    assert_eq!(detail["structuredContent"]["key_type"], json!("string"), "{detail}");
    assert_eq!(detail["structuredContent"]["value"]["value"], json!("hello"), "{detail}");

    let info = client.call_tool("server_info", json!({ "connection_id": connection_id }));
    assert!(
        info["structuredContent"]["dbsize"].as_i64().unwrap() >= 1,
        "{info}"
    );

    let denied = client.call_tool(
        "execute_command",
        json!({ "connection_id": readonly_id, "command": "SET mcp-test:blocked 1" }),
    );
    assert_eq!(denied["isError"], json!(true), "{denied}");
    assert!(
        denied["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Read-Only"),
        "{denied}"
    );

    let list_key = "mcp-test:queue";
    client.call_tool(
        "execute_command",
        json!({
            "connection_id": connection_id,
            "command": format!("RPUSH {list_key} first second third"),
        }),
    );
    // limit 2 of 3 items: the agent must be told the reply is partial.
    let clipped = client.call_tool(
        "get_key",
        json!({ "connection_id": connection_id, "key": list_key, "limit": 2 }),
    );
    let clipped_value = &clipped["structuredContent"];
    assert_eq!(clipped_value["truncated"], json!(true), "{clipped}");
    assert_eq!(clipped_value["value"]["value"].as_array().unwrap().len(), 2, "{clipped}");
    // limit above the element count: a full reply, not a partial one.
    let whole = client.call_tool(
        "get_key",
        json!({ "connection_id": connection_id, "key": list_key, "limit": 5 }),
    );
    let whole_value = &whole["structuredContent"];
    assert_eq!(whole_value["truncated"], json!(false), "{whole}");
    assert_eq!(whole_value["value"]["value"].as_array().unwrap().len(), 3, "{whole}");

    let cleaned = client.call_tool(
        "execute_command",
        json!({ "connection_id": connection_id, "command": format!("DEL {key} {list_key}") }),
    );
    assert_eq!(cleaned["structuredContent"]["result"]["value"], json!(2), "{cleaned}");
}

/// The GUI reads this file to show which agent is connected.
#[test]
fn a_running_server_publishes_its_client() {
    let workspace = workspace("session-file");
    let _client = McpClient::start(&workspace, None);

    let sessions = mcp_state(&workspace).sessions();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    assert_eq!(sessions[0].client, "redix-test");
    assert_eq!(sessions[0].version, "0");
    assert_eq!(sessions[0].tool_calls, 0);
}

#[test]
fn a_disabled_server_refuses_to_start() {
    let workspace = workspace("disabled");
    mcp_state(&workspace).set_enabled(false).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_redix"))
        .arg("mcp")
        .env("HOME", workspace.join("home"))
        .env("XDG_CONFIG_HOME", workspace.join("config"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();

    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("disabled"), "{stderr}");
}

/// Flipping the GUI toggle has to reach a server that is already running.
#[test]
fn disabling_the_server_stops_calls_while_it_runs() {
    let workspace = workspace("toggle");
    let mut client = McpClient::start(&workspace, None);
    assert!(client.tool_names().iter().any(|name| name == "list_connections"));

    let state = mcp_state(&workspace);
    state.set_enabled(false).unwrap();
    let denied = client.call_tool("list_connections", json!({}));
    assert_eq!(denied["isError"], json!(true), "{denied}");
    let message = denied["content"][0]["text"].as_str().unwrap();
    assert!(message.contains("disabled"), "{message}");

    state.set_enabled(true).unwrap();
    let allowed = client.call_tool("list_connections", json!({}));
    assert!(
        allowed["structuredContent"]["connections"].is_array(),
        "{allowed}"
    );

    let sessions = state.sessions();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    assert_eq!(sessions[0].tool_calls, 1, "{sessions:?}");
    assert_eq!(sessions[0].last_tool.as_deref(), Some("list_connections"), "{sessions:?}");
}

/// The sidebar indicator reads these field names, so the serde attributes are
/// a contract with the frontend.
#[test]
fn mcp_status_serializes_the_fields_the_frontend_reads() {
    let status = serde_json::to_value(mcp_status()).unwrap();
    assert!(status["enabled"].is_boolean(), "{status}");
    assert!(status["sessions"].is_array(), "{status}");
    assert!(status["command"].is_string(), "{status}");
}

#[test]
fn a_session_row_serializes_the_fields_the_frontend_reads() {
    let session = McpSession {
        pid: 4242,
        client: "omp".to_string(),
        version: String::new(),
        started_at: 1,
        last_seen: 2,
        tool_calls: 7,
        last_tool: Some("scan_keys".to_string()),
    };
    let value = serde_json::to_value(&session).unwrap();
    assert_eq!(value["toolCalls"], json!(7), "{value}");
    assert_eq!(value["lastTool"], json!("scan_keys"), "{value}");
    assert_eq!(value["startedAt"], json!(1), "{value}");
}

fn mcp_state(workspace: &Path) -> McpState {
    McpState::new(&child_config_dir(&workspace.join("home"), &workspace.join("config")))
}

//! MCP server exposing stored Redis connections as tools.

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::tool::ToolCallContext;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    InitializeRequestParams, InitializeResult, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig, Tool,
};
use rmcp::schemars::JsonSchema;
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{tool, tool_router, ErrorData, ServerHandler};
use serde::Deserialize;
use serde_json::json;

use std::sync::Arc;
use std::time::Duration;

use super::allowlist::Operation;
use super::options::Options;
use super::session::Session;
use super::state::{McpState, SessionTracker};

#[derive(Debug, Deserialize, JsonSchema)]
struct ConnectionParams {
    /// Id from `list_connections`.
    connection_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct ScanParams {
    /// Id from `list_connections`.
    connection_id: String,
    /// Glob pattern, e.g. `user:*`.
    pattern: Option<String>,
    /// Cursor from a previous page; 0 starts a full scan.
    cursor: Option<u64>,
    /// Keys to ask for per round; capped at 1000.
    count: Option<u64>,
    /// Also return each key's TTL. Costs one TTL command per key, so leave it
    /// off unless the TTL is needed; `get_key` returns the TTL of one key.
    include_ttl: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct GetKeyParams {
    /// Id from `list_connections`.
    connection_id: String,
    key: String,
    /// Cap on container items returned; default 100, max 1000.
    limit: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct CommandParams {
    /// Id from `list_connections`.
    connection_id: String,
    /// A single Redis command, e.g. `GET my:key`.
    command: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct InfoParams {
    /// Id from `list_connections`.
    connection_id: String,
    /// Optional INFO section, e.g. `memory` or `server`.
    section: Option<String>,
}

pub struct McpServer {
    options: Options,
    session: Session,
    state: Arc<McpState>,
    tracker: Arc<SessionTracker>,
    router: ToolRouter<McpServer>,
}

impl McpServer {
    pub fn new(
        options: Options,
        session: Session,
        state: Arc<McpState>,
        tracker: Arc<SessionTracker>,
    ) -> Self {
        Self {
            options,
            session,
            state,
            tracker,
            router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl McpServer {
    #[tool(description = "List the Redis connections saved in Redix, without credentials.")]
    async fn list_connections(&self) -> CallToolResult {
        if let Some(denied) = self.denied(Operation::ListConnections) {
            return denied;
        }
        match self.session.connections() {
            Ok(connections) => json_result(json!({ "connections": connections })),
            Err(err) => tool_error(err),
        }
    }

    #[tool(description = "Open a connection before browsing. Browsing tools connect on demand too.")]
    async fn connect(&self, Parameters(params): Parameters<ConnectionParams>) -> CallToolResult {
        if let Some(denied) = self.denied(Operation::Connect) {
            return denied;
        }
        match self.session.connect(&params.connection_id).await {
            Ok(()) => json_result(json!({ "connected": params.connection_id })),
            Err(err) => tool_error(err),
        }
    }

    #[tool(description = "Close a pooled connection previously opened by another tool call.")]
    async fn disconnect(&self, Parameters(params): Parameters<ConnectionParams>) -> CallToolResult {
        if let Some(denied) = self.denied(Operation::Disconnect) {
            return denied;
        }
        match self.session.disconnect(&params.connection_id).await {
            Ok(closed) => json_result(json!({ "disconnected": params.connection_id, "was_open": closed })),
            Err(err) => tool_error(err),
        }
    }

    #[tool(
        description = "Scan keys by glob pattern. Returns a cursor; pass it back to continue. TTLs are omitted unless include_ttl is true."
    )]
    async fn scan_keys(&self, Parameters(params): Parameters<ScanParams>) -> CallToolResult {
        if let Some(denied) = self.denied(Operation::ScanKeys) {
            return denied;
        }
        match self
            .session
            .scan(
                &params.connection_id,
                params.pattern.as_deref(),
                params.cursor.unwrap_or(0),
                params.count,
                params.include_ttl.unwrap_or(false),
            )
            .await
        {
            Ok(page) => json_result(page),
            Err(err) => tool_error(err),
        }
    }

    #[tool(description = "Read a key: type, TTL, and a bounded slice of its value.")]
    async fn get_key(&self, Parameters(params): Parameters<GetKeyParams>) -> CallToolResult {
        if let Some(denied) = self.denied(Operation::GetKey) {
            return denied;
        }
        match self
            .session
            .key_detail(&params.connection_id, &params.key, params.limit)
            .await
        {
            Ok(detail) => json_result(detail),
            Err(err) => tool_error(err),
        }
    }

    #[tool(description = "Run one raw Redis command. The connection's read-only flag is still enforced.")]
    async fn execute_command(&self, Parameters(params): Parameters<CommandParams>) -> CallToolResult {
        if let Some(denied) = self.denied(Operation::ExecuteCommand) {
            return denied;
        }
        match self.session.command(&params.connection_id, &params.command).await {
            Ok(outcome) => json_result(outcome),
            Err(err) => tool_error(err),
        }
    }

    #[tool(description = "Read INFO for the connection, optionally one section, plus DBSIZE.")]
    async fn server_info(&self, Parameters(params): Parameters<InfoParams>) -> CallToolResult {
        if let Some(denied) = self.denied(Operation::ServerInfo) {
            return denied;
        }
        match self
            .session
            .server_info(&params.connection_id, params.section.as_deref())
            .await
        {
            Ok(info) => json_result(info),
            Err(err) => tool_error(err),
        }
    }
}

impl McpServer {
    /// `Some(error result)` when the allowlist forbids the operation.
    fn denied(&self, operation: Operation) -> Option<CallToolResult> {
        self.options
            .allow
            .check(operation)
            .err()
            .map(|denied| tool_error(denied.to_string()))
    }

    fn instructions(&self) -> String {
        let operations: Vec<&str> = Operation::ALL
            .into_iter()
            .filter(|op| self.options.allow.allows(*op))
            .map(|op| op.name())
            .collect();
        format!(
            "Redis access for the connections saved in Redix. Use list_connections to get ids. \
             Browsing tools connect on demand. Every connection keeps its own read-only flag, so \
             writes are rejected on read-only connections. The Redix app can switch MCP off, and \
             calls fail until it is switched back on. Allowed operations: {}.",
            operations.join(", ")
        )
    }
}

impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("redix", env!("CARGO_PKG_VERSION")))
            .with_instructions(self.instructions())
    }

    /// The handshake is where the agent names itself, so the GUI row for this
    /// session can say `claude-code` instead of a pid.
    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        let client = &request.client_info;
        self.tracker.set_client(&client.name, &client.version);
        context.peer.set_peer_info(request.clone());
        self.negotiate_initialize(&request)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tools: Vec<Tool> = self
            .router
            .list_all()
            .into_iter()
            .filter(|tool| self.operation_allowed(tool))
            .collect();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // Checked per call, not once at startup, so flipping the toggle in the
        // GUI stops a server that is already running.
        if !self.state.enabled() {
            return Ok(tool_error(DISABLED).into());
        }
        let tool = request.name.to_string();
        let context = ToolCallContext::new(self, request, context);
        let response = self.router.call(context).await;
        self.tracker.record_call(&tool);
        response
    }
}

const DISABLED: &str = "MCP access is disabled in the Redix app; turn it on there to continue";

fn tool_error(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.into())])
}

fn json_result<T: serde::Serialize>(value: T) -> CallToolResult {
    match serde_json::to_value(value) {
        Ok(value) => CallToolResult::structured(value),
        Err(err) => tool_error(format!("serialize result: {err}")),
    }
}

impl McpServer {
    /// A tool is advertised only while its operation is allowed. Unknown tool
    /// names are hidden too: every tool this server registers is an operation.
    fn operation_allowed(&self, tool: &Tool) -> bool {
        Operation::from_name(tool.name.as_ref()).is_some_and(|op| self.options.allow.allows(op))
    }
}

/// Serve MCP over stdio until the client closes the pipe.
pub async fn serve(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    let state = Arc::new(McpState::default());
    let tracker = state.tracker(&parent_process_name());
    let session = Session::new(crate::config::ConnectionStore::default());
    let server = McpServer::new(options, session, Arc::clone(&state), Arc::clone(&tracker));
    tokio::spawn(watch_enabled(state, Arc::clone(&tracker)));
    let running = rmcp::serve_server(server, rmcp::transport::stdio()).await?;
    log::info!("[mcp] serving over stdio");
    running.waiting().await?;
    tracker.remove();
    Ok(())
}

/// Turns the server off when the GUI toggle flips, so disabling access does
/// not wait for the agent to restart the server.
async fn watch_enabled(state: Arc<McpState>, tracker: Arc<SessionTracker>) {
    let mut ticker = tokio::time::interval(Duration::from_secs(5));
    loop {
        ticker.tick().await;
        if state.enabled() {
            tracker.touch();
            continue;
        }
        tracker.remove();
        eprintln!("redix mcp: MCP access was disabled in the Redix app; stopping");
        std::process::exit(0);
    }
}

/// The GUI can only name what the client announces, and some clients send no
/// `clientInfo`, so start from the process that spawned this server.
fn parent_process_name() -> String {
    #[cfg(unix)]
    {
        let parent = std::os::unix::process::parent_id();
        if let Ok(output) = std::process::Command::new("ps")
            .args(["-o", "comm=", "-p", &parent.to_string()])
            .output()
        {
            let name = String::from_utf8_lossy(&output.stdout);
            let name = name.trim();
            if !name.is_empty() {
                return name.rsplit('/').next().unwrap_or(name).to_string();
            }
        }
    }
    "unknown agent".to_string()
}

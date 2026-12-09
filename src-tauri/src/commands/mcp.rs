//! GUI side of the MCP toggle: reads the shared state and flips the flag the
//! running `redix mcp` processes watch.

use serde::Serialize;

use crate::mcp::state::{McpSession, McpState};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    enabled: bool,
    sessions: Vec<McpSession>,
    /// This executable, the path an agent config has to point at.
    command: String,
}

impl McpStatus {
    fn collect() -> Self {
        let state = McpState::default();
        Self {
            enabled: state.enabled(),
            sessions: state.sessions(),
            command: std::env::current_exe()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
        }
    }
}

#[tauri::command]
pub fn mcp_status() -> McpStatus {
    McpStatus::collect()
}

#[tauri::command]
pub fn set_mcp_enabled(enabled: bool) -> Result<McpStatus, String> {
    McpState::default().set_enabled(enabled)?;
    Ok(McpStatus::collect())
}

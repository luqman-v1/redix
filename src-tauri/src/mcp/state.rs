//! State shared between the GUI process and any running `redix mcp` process:
//! whether MCP access is enabled, plus one file per live session so the GUI
//! can show which agents are connected.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// A session file that has not been refreshed for this long belongs to a
/// process that died without cleaning up.
const SESSION_STALE_AFTER_SECS: u64 = 30;

/// A file this old has no live writer left to reclaim it, so the reader
/// deletes it instead of showing it forever.
const SESSION_FORGET_AFTER_SECS: u64 = 3_600;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct McpSettings {
    enabled: bool,
}

/// One `redix mcp` process, as the GUI sees it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSession {
    pub pid: u32,
    /// Client name from the MCP initialize handshake, e.g. `claude-code`.
    pub client: String,
    pub version: String,
    pub started_at: u64,
    pub last_seen: u64,
    pub tool_calls: u64,
    pub last_tool: Option<String>,
}

/// Files under `<config>/redix/mcp`, the only channel between the two
/// processes: MCP servers are spawned by the agent, not by the GUI.
pub struct McpState {
    dir: PathBuf,
}

impl McpState {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            dir: config_dir.join("mcp"),
        }
    }

    /// Unset or unreadable settings mean enabled: the toggle is opt-out.
    pub fn enabled(&self) -> bool {
        let Ok(raw) = fs::read_to_string(self.settings_path()) else {
            return true;
        };
        serde_json::from_str::<McpSettings>(&raw)
            .map(|settings| settings.enabled)
            .unwrap_or(true)
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|err| format!("create {}: {err}", self.dir.display()))?;
        let json = serde_json::to_string(&McpSettings { enabled })
            .map_err(|err| format!("serialize settings: {err}"))?;
        fs::write(self.settings_path(), json)
            .map_err(|err| format!("write {}: {err}", self.settings_path().display()))
    }

    /// Sessions that are still refreshing their file, oldest first.
    pub fn sessions(&self) -> Vec<McpSession> {
        let Ok(entries) = fs::read_dir(self.sessions_dir()) else {
            return Vec::new();
        };
        let now = unix_secs();
        let mut sessions: Vec<McpSession> = entries
            .flatten()
            // A process killed mid-rename leaves either half of a session file
            // behind, so both extensions are candidates.
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "json" || ext == "tmp")
            })
            .filter_map(|entry| self.refreshing_session(&entry.path(), now))
            .collect();
        sessions.sort_by_key(|session| session.started_at);
        sessions
    }

    /// `label` names the agent until its handshake says otherwise; a client
    /// that sends no `clientInfo` keeps it.
    pub fn tracker(self: &Arc<Self>, label: &str) -> Arc<SessionTracker> {
        SessionTracker::start(Arc::clone(self), label)
    }

    fn settings_path(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    fn sessions_dir(&self) -> PathBuf {
        self.dir.join("sessions")
    }

    /// Sessions are kept only while a process keeps refreshing them. Serving
    /// the GUI is also the moment to reclaim files left behind by processes
    /// that were killed before they could remove their own.
    fn refreshing_session(&self, path: &Path, now: u64) -> Option<McpSession> {
        let session = read_session(path);
        if session.as_ref().is_some_and(|session| {
            now.saturating_sub(session.last_seen) < SESSION_STALE_AFTER_SECS
        }) {
            return session;
        }
        let forgotten =
            modified_secs(path).is_some_and(|mtime| now.saturating_sub(mtime) > SESSION_FORGET_AFTER_SECS);
        if forgotten {
            let _ = fs::remove_file(path);
        }
        None
    }

    fn write_session(&self, session: &McpSession) -> Result<(), String> {
        let sessions = self.sessions_dir();
        fs::create_dir_all(&sessions)
            .map_err(|err| format!("create {}: {err}", sessions.display()))?;
        let json =
            serde_json::to_string(session).map_err(|err| format!("serialize session: {err}"))?;
        // Published through a rename: the GUI polls this directory and must
        // never catch a half-written file.
        let path = self.session_path(session.pid);
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, json).map_err(|err| format!("write session: {err}"))?;
        fs::rename(&temp, &path).map_err(|err| format!("publish session: {err}"))
    }

    fn remove_session(&self, pid: u32) {
        let _ = fs::remove_file(self.session_path(pid));
    }

    fn session_path(&self, pid: u32) -> PathBuf {
        self.sessions_dir().join(format!("{pid}.json"))
    }
}

impl Default for McpState {
    fn default() -> Self {
        Self::new(&crate::config::config_dir())
    }
}

/// Keeps this process's session file current for the GUI.
pub struct SessionTracker {
    state: Arc<McpState>,
    session: Mutex<McpSession>,
}

impl SessionTracker {
    fn start(state: Arc<McpState>, label: &str) -> Arc<Self> {
        let now = unix_secs();
        let tracker = Arc::new(Self {
            state,
            session: Mutex::new(McpSession {
                pid: std::process::id(),
                client: label.to_string(),
                version: String::new(),
                started_at: now,
                last_seen: now,
                tool_calls: 0,
                last_tool: None,
            }),
        });
        tracker.persist();
        tracker
    }

    pub fn set_client(&self, client: &str, version: &str) {
        if client.trim().is_empty() {
            return;
        }
        self.edit(|session| {
            session.client = client.to_string();
            session.version = version.to_string();
        });
    }

    /// Heartbeat, so an idle server stays visible as connected.
    pub fn touch(&self) {
        self.edit(|_| {});
    }

    pub fn record_call(&self, tool: &str) {
        self.edit(|session| {
            session.tool_calls += 1;
            session.last_tool = Some(tool.to_string());
        });
    }

    pub fn remove(&self) {
        let pid = self.with_session(|session| session.pid);
        self.state.remove_session(pid);
    }

    fn edit(&self, update: impl FnOnce(&mut McpSession)) {
        let snapshot = self.with_session(|session| {
            update(session);
            session.last_seen = unix_secs();
            session.clone()
        });
        let _ = self.state.write_session(&snapshot);
    }

    fn with_session<T>(&self, read: impl FnOnce(&mut McpSession) -> T) -> T {
        let mut guard: MutexGuard<'_, McpSession> = match self.session.lock() {
            Ok(guard) => guard,
            // A poisoned lock still holds the last written row; keep reporting
            // rather than take the server down.
            Err(poisoned) => poisoned.into_inner(),
        };
        read(&mut guard)
    }

    fn persist(&self) {
        let snapshot = self.with_session(|session| session.clone());
        let _ = self.state.write_session(&snapshot);
    }
}

/// A file whose timestamp cannot be read is left alone: there is nothing
/// reliable to judge it by.
fn modified_secs(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_secs())
}

fn read_session(path: &Path) -> Option<McpSession> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> (Arc<McpState>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        (Arc::new(McpState::new(dir.path())), dir)
    }

    #[test]
    fn missing_settings_mean_enabled() {
        let (state, _dir) = state();
        assert!(state.enabled());
    }

    #[test]
    fn enabled_flag_round_trips() {
        let (state, _dir) = state();
        state.set_enabled(false).unwrap();
        assert!(!state.enabled());
        state.set_enabled(true).unwrap();
        assert!(state.enabled());
    }

    #[test]
    fn unreadable_settings_fall_back_to_enabled() {
        let (state, _dir) = state();
        state.set_enabled(false).unwrap();
        fs::write(state.settings_path(), "{ not json").unwrap();
        assert!(state.enabled());
    }

    #[test]
    fn a_tracker_publishes_the_session_and_removes_it_on_exit() {
        let (state, _dir) = state();
        let tracker = state.tracker("node");
        let sessions = state.sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].pid, std::process::id());
        assert_eq!(sessions[0].client, "node");

        // A client that says nothing keeps the label it started with.
        tracker.set_client("", "");
        assert_eq!(state.sessions()[0].client, "node");

        tracker.set_client("claude-code", "1.2.3");
        tracker.record_call("get_key");
        let sessions = state.sessions();
        assert_eq!(sessions[0].client, "claude-code");
        assert_eq!(sessions[0].version, "1.2.3");
        assert_eq!(sessions[0].tool_calls, 1);
        assert_eq!(sessions[0].last_tool.as_deref(), Some("get_key"));

        tracker.remove();
        assert!(state.sessions().is_empty());
    }

    #[test]
    fn a_session_that_stops_refreshing_disappears() {
        let (state, _dir) = state();
        let tracker = state.tracker("node");
        let mut stale = state.sessions().pop().unwrap();
        stale.last_seen = unix_secs() - SESSION_STALE_AFTER_SECS - 1;
        state.write_session(&stale).unwrap();
        assert!(state.sessions().is_empty());
        drop(tracker);
    }

    #[test]
    fn publishing_a_session_leaves_no_temp_file() {
        let (state, _dir) = state();
        let tracker = state.tracker("node");
        tracker.record_call("scan_keys");

        let files: Vec<String> = fs::read_dir(state.sessions_dir())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(files.len(), 1, "{files:?}");
        assert!(files[0].ends_with(".json"), "{files:?}");
    }

    #[test]
    fn files_left_by_dead_processes_are_removed() {
        use std::fs::FileTimes;
        use std::time::{Duration, SystemTime};

        let (state, _dir) = state();
        let dir = state.sessions_dir();
        fs::create_dir_all(&dir).unwrap();
        let dead = McpSession {
            pid: 111,
            client: "dead".to_string(),
            version: String::new(),
            started_at: 1,
            last_seen: 2,
            tool_calls: 0,
            last_tool: None,
        };
        let stale = dir.join("111.json");
        fs::write(&stale, serde_json::to_string(&dead).unwrap()).unwrap();
        // A process killed mid-rename leaves half a file behind.
        let half_written = dir.join("222.json.tmp");
        fs::write(&half_written, "{").unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(SESSION_FORGET_AFTER_SECS + 60);
        for path in [&stale, &half_written] {
            fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_times(FileTimes::new().set_modified(long_ago))
                .unwrap();
        }
        // Dead, but too recent to reclaim: hidden, not deleted.
        let hidden = dir.join("333.json");
        let hidden_content = serde_json::to_string(&McpSession { pid: 333, ..dead }).unwrap();
        fs::write(&hidden, hidden_content).unwrap();
        let live = state.tracker("node");

        let sessions = state.sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].client, "node");
        assert!(!stale.exists());
        assert!(!half_written.exists());
        assert!(hidden.exists());
        drop(live);
    }
}


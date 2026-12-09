//! Per-operation allowlist for MCP tool calls.
//!
//! Not configured means every operation is allowed. Once an allowlist is set,
//! only the listed operations run; everything else is rejected with the list
//! of allowed names so the agent can correct itself.

use std::collections::BTreeSet;
use std::fmt;

/// One MCP operation. Each variant is a tool an agent can call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Operation {
    ListConnections,
    Connect,
    Disconnect,
    ScanKeys,
    GetKey,
    ExecuteCommand,
    ServerInfo,
}

impl Operation {
    /// Every operation, in the order the tools are registered.
    pub const ALL: [Operation; 7] = [
        Operation::ListConnections,
        Operation::Connect,
        Operation::Disconnect,
        Operation::ScanKeys,
        Operation::GetKey,
        Operation::ExecuteCommand,
        Operation::ServerInfo,
    ];

    /// Wire name, same as the MCP tool name.
    pub fn name(self) -> &'static str {
        match self {
            Operation::ListConnections => "list_connections",
            Operation::Connect => "connect",
            Operation::Disconnect => "disconnect",
            Operation::ScanKeys => "scan_keys",
            Operation::GetKey => "get_key",
            Operation::ExecuteCommand => "execute_command",
            Operation::ServerInfo => "server_info",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.name() == name)
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Rejection for an operation outside the configured allowlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denied {
    pub operation: Operation,
    pub allowed: Vec<Operation>,
}

impl fmt::Display for Denied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let allowed: Vec<&str> = self.allowed.iter().map(|op| op.name()).collect();
        write!(
            f,
            "operation '{}' is not allowed by this server; allowed: {}",
            self.operation,
            allowed.join(", ")
        )
    }
}

/// Set of permitted operations. `None` (unset) allows everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Allowlist {
    allowed: Option<BTreeSet<Operation>>,
}

impl Allowlist {
    /// No restriction: every operation is allowed.
    pub fn unrestricted() -> Self {
        Self { allowed: None }
    }

    /// Only the given operations are allowed. An empty set allows nothing,
    /// which is the literal reading of an explicit empty configuration.
    pub fn only(operations: impl IntoIterator<Item = Operation>) -> Self {
        Self {
            allowed: Some(operations.into_iter().collect()),
        }
    }

    /// Parse a comma-separated list. Unset or blank means unrestricted and
    /// the keyword `none` denies everything. Unknown names are an error so a
    /// typo can never silently widen access.
    pub fn parse(raw: Option<&str>) -> Result<Self, String> {
        let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(Self::unrestricted());
        };
        if raw.eq_ignore_ascii_case("none") {
            return Ok(Self::only(std::iter::empty()));
        }
        let mut ops = BTreeSet::new();
        for part in raw.split(',') {
            let name = part.trim();
            if name.is_empty() {
                continue;
            }
            let op = Operation::from_name(name).ok_or_else(|| {
                let known: Vec<&str> = Operation::ALL.iter().map(|op| op.name()).collect();
                format!("unknown operation '{}'; known: {}", name, known.join(", "))
            })?;
            ops.insert(op);
        }
        Ok(Self { allowed: Some(ops) })
    }

    /// Whether `operation` may run, or the rejection to surface to the agent.
    pub fn check(&self, operation: Operation) -> Result<(), Denied> {
        match &self.allowed {
            None => Ok(()),
            Some(set) if set.contains(&operation) => Ok(()),
            Some(set) => Err(Denied {
                operation,
                allowed: set.iter().copied().collect(),
            }),
        }
    }

    pub fn allows(&self, operation: Operation) -> bool {
        self.check(operation).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_allowlist_allows_everything() {
        let allowlist = Allowlist::parse(None).unwrap();
        for op in Operation::ALL {
            assert!(allowlist.allows(op), "{} should be allowed", op);
        }
    }

    #[test]
    fn blank_allowlist_is_unrestricted() {
        let allowlist = Allowlist::parse(Some("  ")).unwrap();
        assert!(allowlist.allows(Operation::ExecuteCommand));
    }

    #[test]
    fn explicit_list_restricts_to_members() {
        let allowlist = Allowlist::parse(Some("scan_keys, get_key")).unwrap();
        assert!(allowlist.allows(Operation::ScanKeys));
        assert!(allowlist.allows(Operation::GetKey));
        assert!(!allowlist.allows(Operation::ExecuteCommand));
        assert!(!allowlist.allows(Operation::Connect));
    }

    #[test]
    fn none_keyword_allows_nothing() {
        let allowlist = Allowlist::parse(Some("none")).unwrap();
        for op in Operation::ALL {
            assert!(!allowlist.allows(op), "{} should be denied", op);
        }
    }

    #[test]
    fn denial_names_the_allowed_operations() {
        let allowlist = Allowlist::only([Operation::ScanKeys]);
        let denied = allowlist.check(Operation::ExecuteCommand).unwrap_err();
        assert_eq!(denied.operation, Operation::ExecuteCommand);
        assert_eq!(denied.allowed, vec![Operation::ScanKeys]);
        assert!(denied.to_string().contains("execute_command"));
        assert!(denied.to_string().contains("scan_keys"));
    }

    #[test]
    fn unknown_operation_is_an_error() {
        let err = Allowlist::parse(Some("scan_keys,scna_keys")).unwrap_err();
        assert!(err.contains("scna_keys"));
        assert!(err.contains("scan_keys"), "error should list known names: {err}");
    }

    #[test]
    fn empty_explicit_list_allows_nothing() {
        let allowlist = Allowlist::only(std::iter::empty());
        for op in Operation::ALL {
            assert!(!allowlist.allows(op), "{} should be denied", op);
        }
    }
}

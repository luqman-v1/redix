//! Command-line options for `redix mcp`.

use super::allowlist::Allowlist;

/// Environment fallback for `--allow`, so an agent's launcher can carry the
/// policy without repeating it in the args array.
pub const ALLOW_ENV: &str = "REDIX_MCP_ALLOW";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Operations the server exposes. Unset means every operation, which is
    /// the default the user asked for.
    pub allow: Allowlist,
}

impl Options {
    /// `args` excludes the `mcp` subcommand itself.
    pub fn parse(args: &[String], env_allow: Option<&str>) -> Result<Self, String> {
        let mut allow: Option<String> = None;
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            let value = match arg.as_str() {
                "--allow" => Some(
                    rest.next()
                        .ok_or_else(|| "--allow needs a value, e.g. --allow scan_keys,get_key".to_string())?
                        .clone(),
                ),
                other => other.strip_prefix("--allow=").map(str::to_string),
            };
            match value {
                Some(value) => allow = Some(value),
                None => return Err(format!("unknown argument '{}'; see `redix mcp --help`", arg)),
            }
        }
        let raw = allow.as_deref().or(env_allow);
        Ok(Self {
            allow: Allowlist::parse(raw)?,
        })
    }
}

pub const USAGE: &str = "\
redix mcp - expose stored Redis connections to an AI agent over MCP (stdio)

Usage:
  redix mcp [--allow <operations>]

Options:
  --allow <operations>  Comma-separated operations the agent may call.
                        Omitted (or empty) exposes every operation.
                        Use `none` to expose nothing.
  --help                Print this help.

Operations:
  list_connections, connect, disconnect, scan_keys, get_key,
  execute_command, server_info

Environment:
  REDIX_MCP_ALLOW       Fallback for --allow; the flag wins when both are set.

Writes still obey each connection's read-only flag, so a read-only connection
rejects SET, DEL, FLUSHALL and friends even when execute_command is allowed.
";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::allowlist::Operation;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn no_flag_and_no_env_allows_everything() {
        let options = Options::parse(&args(&[]), None).unwrap();
        assert!(options.allow.allows(Operation::ExecuteCommand));
    }

    #[test]
    fn flag_restricts_operations() {
        let options = Options::parse(&args(&["--allow", "scan_keys, get_key "]), None).unwrap();
        assert!(options.allow.allows(Operation::ScanKeys));
        assert!(!options.allow.allows(Operation::ExecuteCommand));
    }

    #[test]
    fn equals_form_is_accepted() {
        let options = Options::parse(&args(&["--allow=list_connections"]), None).unwrap();
        assert!(options.allow.allows(Operation::ListConnections));
        assert!(!options.allow.allows(Operation::ScanKeys));
    }

    #[test]
    fn flag_wins_over_env() {
        let options = Options::parse(&args(&["--allow", "get_key"]), Some("scan_keys")).unwrap();
        assert!(options.allow.allows(Operation::GetKey));
        assert!(!options.allow.allows(Operation::ScanKeys));
    }

    #[test]
    fn env_applies_when_the_flag_is_absent() {
        let options = Options::parse(&args(&[]), Some("scan_keys")).unwrap();
        assert!(options.allow.allows(Operation::ScanKeys));
        assert!(!options.allow.allows(Operation::GetKey));
    }

    #[test]
    fn none_exposes_nothing() {
        let options = Options::parse(&args(&["--allow", "none"]), None).unwrap();
        for op in Operation::ALL {
            assert!(!options.allow.allows(op), "{} should be denied", op);
        }
    }

    #[test]
    fn missing_flag_value_is_an_error() {
        let err = Options::parse(&args(&["--allow"]), None).unwrap_err();
        assert!(err.contains("--allow"), "{err}");
    }

    #[test]
    fn unknown_argument_is_an_error() {
        let err = Options::parse(&args(&["--allow-writes"]), None).unwrap_err();
        assert!(err.contains("--allow-writes"), "{err}");
    }
}

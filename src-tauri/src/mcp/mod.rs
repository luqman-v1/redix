//! MCP server mode: `redix mcp` exposes the stored connections to an AI agent
//! over stdio, so the agent can browse Redis without the GUI.

pub mod allowlist;
pub mod options;
pub mod server;
pub mod session;
pub mod state;

use options::{Options, ALLOW_ENV, USAGE};

/// Starts the MCP server when the process was launched as `redix mcp`.
/// Returns false for a normal GUI launch, which the caller then runs.
pub fn maybe_run_from_args() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("mcp") {
        return false;
    }
    let rest: Vec<String> = args.collect();
    if rest.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{USAGE}");
        std::process::exit(0);
    }
    if !state::McpState::default().enabled() {
        eprintln!(
            "redix mcp: MCP access is disabled in the Redix app; turn it on there to use this server"
        );
        std::process::exit(1);
    }
    let env_allow = std::env::var(ALLOW_ENV).ok();
    let options = match Options::parse(&rest, env_allow.as_deref()) {
        Ok(options) => options,
        Err(err) => {
            eprintln!("redix mcp: {err}");
            std::process::exit(2);
        }
    };
    if let Err(err) = run(options) {
        eprintln!("redix mcp: {err}");
        std::process::exit(1);
    }
    true
}

fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(server::serve(options))
}

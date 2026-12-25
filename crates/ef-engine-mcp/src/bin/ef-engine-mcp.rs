//! Pure-Rust stdio JSON-RPC 2.0 MCP server for Elysian Fields.

use std::process::ExitCode;

use ef_engine_mcp::run_stdio_server;

fn main() -> ExitCode {
    match run_stdio_server() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("ef-engine-mcp fatal io error: {err}");
            ExitCode::FAILURE
        }
    }
}

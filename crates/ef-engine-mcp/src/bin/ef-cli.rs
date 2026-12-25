//! Unified headless developer CLI for Elysian Fields.

use std::process::ExitCode;

use ef_engine_mcp::run_cli;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = run_cli(&args);
    if result.exit_code == 2 {
        eprintln!("{}", result.output);
    } else {
        println!("{}", result.output);
    }
    let code = u8::try_from(result.exit_code).unwrap_or(1);
    ExitCode::from(code)
}

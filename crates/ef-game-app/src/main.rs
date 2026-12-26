//! CLI runner for the Elysian Fields headless vertical slice.

use std::process::ExitCode;

use clap::Parser;
use clap::error::ErrorKind;
use ef_game_app::run_headless_vertical_slice;
use ef_gpu_offscreen::run_gpu_offscreen_showcase;

/// Elysian Fields Vertical Slice runner.
#[derive(Debug, Parser)]
#[command(
    name = "ef-game-app",
    about = "Elysian Fields Vertical Slice",
    long_about = None
)]
struct Cli {
    /// Run all 24 vertical-slice pillars headlessly and print JSON telemetry (default).
    #[arg(long, conflicts_with = "render_offscreen")]
    headless_vertical_slice: bool,

    /// Execute the 4-scene 512x512 offscreen GPU capture suite and print JSON telemetry.
    #[arg(long)]
    render_offscreen: bool,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            if !err.use_stderr() {
                let _ = err.print();
                return ExitCode::SUCCESS;
            }
            if err.kind() == ErrorKind::UnknownArgument {
                eprintln!("error: unrecognized arguments: {err}");
            } else {
                eprint!("{err}");
            }
            return ExitCode::from(2);
        }
    };

    if cli.render_offscreen {
        run_offscreen_cli()
    } else {
        run_cli()
    }
}

fn run_offscreen_cli() -> ExitCode {
    let report = run_gpu_offscreen_showcase();
    let json = match serde_json::to_string_pretty(&report) {
        Ok(json) => json,
        Err(err) => {
            eprintln!("error: failed to serialize offscreen GPU report: {err}");
            return ExitCode::FAILURE;
        }
    };

    println!("{json}");

    if report.all_passed {
        ExitCode::SUCCESS
    } else {
        eprintln!("error: one or more offscreen GPU capture scenes failed");
        ExitCode::FAILURE
    }
}

fn run_cli() -> ExitCode {
    let report = match run_headless_vertical_slice() {
        Ok(report) => report,
        Err(err) => {
            eprintln!("error: vertical slice failed: {err}");
            return ExitCode::FAILURE;
        }
    };

    let json = match serde_json::to_string_pretty(&report) {
        Ok(json) => json,
        Err(err) => {
            eprintln!("error: failed to serialize vertical slice report: {err}");
            return ExitCode::FAILURE;
        }
    };

    println!("{json}");

    if report.all_pillars_passed {
        ExitCode::SUCCESS
    } else {
        eprintln!("error: one or more vertical slice pillars reported failure");
        ExitCode::FAILURE
    }
}

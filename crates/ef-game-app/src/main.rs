//! CLI runner for the Elysian Fields headless vertical slice.

use std::env;
use std::process::ExitCode;

use ef_game_app::run_headless_vertical_slice;
use ef_gpu_offscreen::run_gpu_offscreen_showcase;

const USAGE: &str = "\
ef-game-app — Elysian Fields Vertical Slice

USAGE:
    ef-game-app [--headless-vertical-slice]
    ef-game-app --render-offscreen
    ef-game-app --help | -h

OPTIONS:
    --headless-vertical-slice    Run all 21 vertical-slice pillars headlessly and print JSON telemetry (default).
    --render-offscreen           Execute the 4-scene 512x512 offscreen GPU capture suite and print JSON telemetry.
    -h, --help                   Show this usage message.
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => run_cli(),
        [flag] if flag == "--headless-vertical-slice" => run_cli(),
        [flag] if flag == "--render-offscreen" => run_offscreen_cli(),
        [flag] if flag == "--help" || flag == "-h" => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("error: unrecognized arguments: {}\n", other.join(" "));
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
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

//! CLI runner for the Elysian Fields headless vertical slice, offscreen GPU suite, and interactive duel modes.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{Parser, ValueEnum};
use ef_game_app::run_headless_vertical_slice;
use ef_gpu_offscreen::run_gpu_offscreen_showcase;
use ef_interactive_duel::{
    PlayMode, ScriptedAction, default_script_for_mode, run_scripted_session,
};

/// Selectable interactive play mode exposed via `--play-mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum CliPlayMode {
    Tutorial,
    Story,
    Commander,
    Roguelike,
    Pvpve,
    Stage3d,
}

impl From<CliPlayMode> for PlayMode {
    fn from(mode: CliPlayMode) -> Self {
        match mode {
            CliPlayMode::Tutorial => Self::Tutorial,
            CliPlayMode::Story => Self::Story,
            CliPlayMode::Commander => Self::Commander,
            CliPlayMode::Roguelike => Self::Roguelike,
            CliPlayMode::Pvpve => Self::PvPvE,
            CliPlayMode::Stage3d => Self::Stage3d,
        }
    }
}

/// Elysian Fields Vertical Slice runner.
#[derive(Debug, Parser)]
#[command(
    name = "ef-game-app",
    about = "Elysian Fields Vertical Slice",
    long_about = None
)]
struct Cli {
    /// Run all 31 vertical-slice pillars headlessly and print JSON telemetry (default).
    #[arg(long, conflicts_with_all = ["render_offscreen", "play_mode"])]
    headless_vertical_slice: bool,

    /// Execute the offscreen GPU capture suite and print JSON telemetry.
    #[arg(long, conflicts_with_all = ["headless_vertical_slice", "play_mode"])]
    render_offscreen: bool,

    /// Run a deterministic interactive duel session for the selected play mode and print JSON.
    #[arg(
        long,
        value_enum,
        conflicts_with_all = ["headless_vertical_slice", "render_offscreen"]
    )]
    play_mode: Option<CliPlayMode>,

    /// Optional JSON file containing a Vec<ScriptedAction> to execute under --play-mode.
    #[arg(
        long,
        requires = "play_mode",
        conflicts_with_all = ["headless_vertical_slice", "render_offscreen"]
    )]
    script: Option<PathBuf>,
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

    if let Some(mode) = cli.play_mode {
        run_interactive_cli(mode.into(), cli.script.as_deref())
    } else if cli.render_offscreen {
        run_offscreen_cli()
    } else {
        run_cli()
    }
}

fn run_interactive_cli(mode: PlayMode, script_path: Option<&Path>) -> ExitCode {
    let actions = match script_path {
        Some(path) => match load_script_actions(path) {
            Ok(actions) => actions,
            Err(message) => {
                eprintln!("error: {message}");
                return ExitCode::FAILURE;
            }
        },
        None => default_script_for_mode(mode),
    };

    let report = match run_scripted_session(mode, &actions) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("error: interactive session failed: {err}");
            return ExitCode::FAILURE;
        }
    };

    let json = match serde_json::to_string_pretty(&report) {
        Ok(json) => json,
        Err(err) => {
            eprintln!("error: failed to serialize interactive session report: {err}");
            return ExitCode::FAILURE;
        }
    };

    println!("{json}");
    ExitCode::SUCCESS
}

fn load_script_actions(path: &Path) -> Result<Vec<ScriptedAction>, String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("failed to read script `{}`: {err}", path.display()))?;
    serde_json::from_str(&raw)
        .map_err(|err| format!("failed to parse script `{}`: {err}", path.display()))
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

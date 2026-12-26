//! CLI runner for the Elysian Fields headless vertical slice, offscreen GPU suite,
//! interactive duel modes, MTG Arena Commander GUI, and EFNT TCP pod server.

use std::fs;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use clap::error::ErrorKind;
use clap::{Parser, ValueEnum};
#[cfg(feature = "native-window")]
use ef_arena_bevy_gui::{ArenaGuiLaunchConfig, run_native_arena_gui};
use ef_arena_bevy_gui::{DEFAULT_POD_SEED, LiveSessionPodHandler};
use ef_arena_gui_e2e::{ArenaGuiE2eShowcaseReport, run_arena_gui_e2e_showcase_json};
use ef_arena_gui_state::ArenaScreen;
use ef_commander_tcp_net::{LiveTcpPodServer, ServerConfig};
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

/// Elysian Fields Vertical Slice & Multiplayer Commander runner.
#[derive(Debug, Parser)]
#[command(
    name = "ef-game-app",
    about = "Elysian Fields Vertical Slice and Multiplayer MTG Arena Commander",
    long_about = None
)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "clap CLI flags map directly to mutually exclusive mode switches"
)]
struct Cli {
    /// Run all 39 vertical-slice pillars headlessly and print JSON telemetry (default).
    #[arg(
        long,
        conflicts_with_all = [
            "render_offscreen",
            "play_mode",
            "gui",
            "host_pod",
            "connect",
            "serve_pod",
            "arena_e2e",
        ]
    )]
    headless_vertical_slice: bool,

    /// Execute the offscreen GPU capture suite and print JSON telemetry.
    #[arg(
        long,
        conflicts_with_all = [
            "headless_vertical_slice",
            "play_mode",
            "gui",
            "host_pod",
            "connect",
            "serve_pod",
            "arena_e2e",
        ]
    )]
    render_offscreen: bool,

    /// Run a deterministic interactive duel session for the selected play mode and print JSON.
    #[arg(
        long,
        value_enum,
        conflicts_with_all = [
            "headless_vertical_slice",
            "render_offscreen",
            "gui",
            "host_pod",
            "connect",
            "serve_pod",
            "arena_e2e",
        ]
    )]
    play_mode: Option<CliPlayMode>,

    /// Optional JSON file containing a Vec<ScriptedAction> to execute under --play-mode.
    #[arg(
        long,
        requires = "play_mode",
        conflicts_with_all = [
            "headless_vertical_slice",
            "render_offscreen",
            "gui",
            "host_pod",
            "connect",
            "serve_pod",
            "arena_e2e",
        ]
    )]
    script: Option<PathBuf>,

    /// Launch the native Bevy MTG Arena Commander GUI (solo vs bots by default).
    #[arg(
        long,
        conflicts_with_all = [
            "headless_vertical_slice",
            "render_offscreen",
            "play_mode",
            "host_pod",
            "connect",
            "serve_pod",
            "arena_e2e",
        ]
    )]
    gui: bool,

    /// Launch the GUI hosting a live EFNT TCP Commander pod at <ADDR> (e.g., 0.0.0.0:7788).
    #[arg(
        long,
        value_name = "ADDR",
        conflicts_with_all = [
            "headless_vertical_slice",
            "render_offscreen",
            "play_mode",
            "gui",
            "connect",
            "serve_pod",
            "arena_e2e",
        ]
    )]
    host_pod: Option<String>,

    /// Launch the GUI joining a live EFNT TCP Commander pod at <ADDR> (e.g., 127.0.0.1:7788).
    #[arg(
        long,
        value_name = "ADDR",
        conflicts_with_all = [
            "headless_vertical_slice",
            "render_offscreen",
            "play_mode",
            "gui",
            "host_pod",
            "serve_pod",
            "arena_e2e",
        ]
    )]
    connect: Option<String>,

    /// Run a headless dedicated EFNT TCP Commander pod server bound to <ADDR>.
    #[arg(
        long,
        value_name = "ADDR",
        conflicts_with_all = [
            "headless_vertical_slice",
            "render_offscreen",
            "play_mode",
            "gui",
            "host_pod",
            "connect",
            "arena_e2e",
        ]
    )]
    serve_pod: Option<String>,

    /// Total Commander pod seat capacity (2..=4).
    #[arg(
        long,
        default_value_t = 4,
        value_parser = clap::value_parser!(u8).range(2..=4)
    )]
    seats: u8,

    /// Number of AI bot seats to auto-fill (0..=3; defaults to seats - 1, must be < seats).
    #[arg(
        long,
        value_parser = clap::value_parser!(u8).range(0..=3)
    )]
    bots: Option<u8>,

    /// Local player display name for GUI modes.
    #[arg(long, value_name = "PLAYER", default_value = "Stelle")]
    name: String,

    /// Starter deck identifier for GUI modes.
    #[arg(long, value_name = "ID", default_value = "astral-express")]
    deck: String,

    /// Run the end-to-end 4-player loopback TCP Arena GUI showcase and print JSON telemetry.
    #[arg(
        long,
        conflicts_with_all = [
            "headless_vertical_slice",
            "render_offscreen",
            "play_mode",
            "gui",
            "host_pod",
            "connect",
            "serve_pod",
        ]
    )]
    arena_e2e: bool,
}

fn resolve_and_validate_bots(seats: u8, bots_arg: Option<u8>) -> Result<u8, String> {
    let bots = bots_arg.unwrap_or_else(|| seats.saturating_sub(1));
    if bots >= seats {
        return Err(format!(
            "invalid pod configuration: --bots ({bots}) must be strictly less than --seats ({seats})"
        ));
    }
    Ok(bots)
}

fn validate_socket_addr(flag: &str, raw: &str) -> Result<SocketAddr, String> {
    raw.parse::<SocketAddr>()
        .map_err(|err| format!("invalid socket address for {flag} `{raw}`: {err}"))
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

    let bots = match resolve_and_validate_bots(cli.seats, cli.bots) {
        Ok(bots) => bots,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };

    if cli.arena_e2e {
        run_arena_e2e_cli()
    } else if let Some(addr) = cli.serve_pod.as_deref() {
        run_serve_pod_cli(addr, cli.seats, bots)
    } else if cli.gui {
        run_gui_solo_cli(cli.name, cli.deck)
    } else if let Some(addr) = cli.host_pod {
        run_gui_host_cli(addr, cli.seats, bots, cli.name, cli.deck)
    } else if let Some(addr) = cli.connect {
        run_gui_connect_cli(addr, cli.name, cli.deck)
    } else if let Some(mode) = cli.play_mode {
        run_interactive_cli(mode.into(), cli.script.as_deref())
    } else if cli.render_offscreen {
        run_offscreen_cli()
    } else {
        run_cli()
    }
}

fn run_arena_e2e_cli() -> ExitCode {
    let json = run_arena_gui_e2e_showcase_json();
    println!("{json}");

    let report: ArenaGuiE2eShowcaseReport = match serde_json::from_str(&json) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("error: failed to parse Arena E2E showcase report: {err}");
            return ExitCode::FAILURE;
        }
    };

    let passed = report.redaction_verified
        && report.reconnect_verified
        && report.adversarial_frames_rejected
        && report.final_screen == ArenaScreen::MatchSummary;

    if passed {
        ExitCode::SUCCESS
    } else {
        eprintln!("error: Arena E2E showcase reported one or more failed checks");
        ExitCode::FAILURE
    }
}

fn run_serve_pod_cli(bind_addr: &str, seats: u8, bots: u8) -> ExitCode {
    let parsed_addr = match validate_socket_addr("--serve-pod", bind_addr) {
        Ok(addr) => addr,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };

    let handler = LiveSessionPodHandler::new("commander-pod-1", seats, bots, DEFAULT_POD_SEED);
    let server_cfg = ServerConfig {
        max_seats: seats.clamp(2, 4),
        ..ServerConfig::default()
    };
    let mut server = match LiveTcpPodServer::bind_with_config(parsed_addr, server_cfg, handler) {
        Ok(server) => server,
        Err(err) => {
            eprintln!("error: pod server failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    let bound_addr = server.local_addr();
    println!(
        "ef-game-app: serving EFNT Commander pod on {bound_addr} (seats={seats}, bots={bots})"
    );
    let _ = std::io::stdout().flush();

    while server.is_running() {
        std::thread::sleep(Duration::from_millis(50));
    }
    server.shutdown();
    ExitCode::SUCCESS
}

#[cfg(feature = "native-window")]
fn run_gui_solo_cli(player_name: String, deck_id: String) -> ExitCode {
    let config = ArenaGuiLaunchConfig::SoloVsBots {
        player_name,
        deck_id,
        seed: DEFAULT_POD_SEED,
    };
    match run_native_arena_gui(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: native GUI exited with error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "native-window"))]
fn run_gui_solo_cli(_player_name: String, _deck_id: String) -> ExitCode {
    eprintln!(
        "error: --gui requires building ef-game-app with `--features native-window` \
         (e.g., `cargo run -p ef-game-app --features native-window -- --gui`)"
    );
    ExitCode::FAILURE
}

#[cfg(feature = "native-window")]
fn run_gui_host_cli(
    bind_addr: String,
    seats: u8,
    bots: u8,
    player_name: String,
    deck_id: String,
) -> ExitCode {
    if let Err(message) = validate_socket_addr("--host-pod", &bind_addr) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }
    let config = ArenaGuiLaunchConfig::HostPod {
        bind_addr,
        seats,
        bots,
        player_name,
        deck_id,
    };
    match run_native_arena_gui(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: native GUI host exited with error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "native-window"))]
fn run_gui_host_cli(
    bind_addr: String,
    _seats: u8,
    _bots: u8,
    _player_name: String,
    _deck_id: String,
) -> ExitCode {
    if let Err(message) = validate_socket_addr("--host-pod", &bind_addr) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }
    eprintln!(
        "error: --host-pod requires building ef-game-app with `--features native-window` \
         (e.g., `cargo run -p ef-game-app --features native-window -- --host-pod {bind_addr}`)"
    );
    ExitCode::FAILURE
}

#[cfg(feature = "native-window")]
fn run_gui_connect_cli(server_addr: String, player_name: String, deck_id: String) -> ExitCode {
    if let Err(message) = validate_socket_addr("--connect", &server_addr) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }
    let config = ArenaGuiLaunchConfig::JoinPod {
        server_addr,
        player_name,
        deck_id,
    };
    match run_native_arena_gui(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: native GUI client exited with error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "native-window"))]
fn run_gui_connect_cli(server_addr: String, _player_name: String, _deck_id: String) -> ExitCode {
    if let Err(message) = validate_socket_addr("--connect", &server_addr) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }
    eprintln!(
        "error: --connect requires building ef-game-app with `--features native-window` \
         (e.g., `cargo run -p ef-game-app --features native-window -- --connect {server_addr}`)"
    );
    ExitCode::FAILURE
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

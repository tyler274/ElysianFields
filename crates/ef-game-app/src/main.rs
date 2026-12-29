//! CLI runner for the Elysian Fields headless vertical slice, offscreen GPU suite,
//! interactive duel modes, MTG Arena Commander GUI, and EFNT TCP pod server.

#![forbid(unsafe_code)]

use std::fs;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use clap::error::ErrorKind;
use clap::{Parser, ValueEnum};
#[cfg(feature = "native-window")]
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaNativeRenderOptions,
    run_native_arena_gui_visual_qa_with_options_and_setup,
    run_native_arena_gui_with_options_and_setup,
};
use ef_arena_bevy_gui::{
    DEFAULT_POD_SEED, LiveSessionPodHandler, run_headless_replicon_pod_server,
};
use ef_arena_gui_e2e::{ArenaGuiE2eShowcaseReport, run_arena_gui_e2e_showcase_json};
use ef_arena_gui_state::ArenaScreen;
use ef_commander_deck_compiler::{
    CompilerError, CompilerOptions, DiagnosticSeverity, compile_from_imported_decklist,
};
use ef_commander_dedicated_server::DedicatedCommanderServer;
use ef_commander_tcp_net::{LiveTcpPodServer, ServerConfig};
use ef_decklist_import::{DeckSection, DecklistFormat, detect_format, import_decklist};
use ef_game_app::run_headless_vertical_slice;
use ef_gpu_offscreen::run_gpu_offscreen_showcase;
use ef_interactive_duel::{
    PlayMode, ScriptedAction, default_script_for_mode, run_scripted_session,
};
use ef_ws_multiplayer_gateway::{WsGatewayConfig, WsMultiplayerGateway};
use serde::Serialize;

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

/// Selectable decklist format hint exposed via `--deck-format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
enum CliDeckFormat {
    #[default]
    Auto,
    Moxfield,
    Archidekt,
    Mtga,
    Mtgo,
    Edhrec,
    Tappedout,
    Cockatrice,
    Csv,
    Json,
}

fn resolve_deck_format_hint(cli_fmt: CliDeckFormat, raw: &str) -> Option<DecklistFormat> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim_start();
    match cli_fmt {
        CliDeckFormat::Auto => None,
        CliDeckFormat::Moxfield => Some(if trimmed.starts_with('{') {
            DecklistFormat::MoxfieldJson
        } else {
            DecklistFormat::MoxfieldText
        }),
        CliDeckFormat::Archidekt => Some(if trimmed.starts_with('{') {
            DecklistFormat::ArchidektJson
        } else {
            let first_line = trimmed.lines().next().unwrap_or_default();
            if first_line.contains(',') && first_line.to_ascii_lowercase().contains("name") {
                DecklistFormat::ArchidektCsv
            } else {
                DecklistFormat::ArchidektText
            }
        }),
        CliDeckFormat::Mtga => Some(DecklistFormat::MtgaText),
        CliDeckFormat::Mtgo => Some(if trimmed.starts_with('<') {
            DecklistFormat::MtgoDek
        } else {
            DecklistFormat::MtgoText
        }),
        CliDeckFormat::Edhrec => Some(DecklistFormat::EdhrecText),
        CliDeckFormat::Tappedout => Some(DecklistFormat::TappedOutText),
        CliDeckFormat::Cockatrice => Some(DecklistFormat::CockatriceCod),
        CliDeckFormat::Csv => Some(DecklistFormat::CsvGeneric),
        CliDeckFormat::Json => {
            let detected = detect_format(raw).format;
            if detected.is_json() {
                Some(detected)
            } else {
                Some(DecklistFormat::MoxfieldJson)
            }
        }
    }
}

#[derive(Debug, Serialize)]
struct ImportDeckSummary {
    detected_format: String,
    confidence: u8,
    deck_name: String,
    commanders: Vec<String>,
    commander_count: u32,
    mainboard_count: u32,
    sideboard_count: u32,
    maybeboard_count: u32,
    total_cards: u32,
    is_legal: bool,
    color_identity: String,
    mana_curve: [u32; 8],
    average_mana_value: f64,
    warnings: Vec<String>,
    errors: Vec<String>,
    unknown_cards: Vec<String>,
    digest: u64,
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
    /// Run all 49 vertical-slice pillars headlessly and print JSON telemetry (default).
    #[arg(
        long,
        conflicts_with_all = [
            "render_offscreen",
            "play_mode",
            "gui",
            "host_pod",
            "connect",
            "serve_pod",
            "serve_replicon",
            "dedicated_server",
            "import_deck",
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
            "serve_replicon",
            "dedicated_server",
            "import_deck",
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
            "serve_replicon",
            "dedicated_server",
            "import_deck",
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
            "serve_replicon",
            "dedicated_server",
            "import_deck",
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
            "serve_replicon",
            "dedicated_server",
            "arena_e2e",
        ]
    )]
    gui: bool,

    /// Run the automated GPU screenshot Visual QA tour at 1440x900 into <DIR> and exit.
    #[arg(long, value_name = "DIR", requires = "gui")]
    desktop_visual_qa_dir: Option<PathBuf>,

    /// Enable live Bevy Solari ray-traced lighting plugin (requires `--features solari-live`).
    #[arg(long)]
    solari: bool,

    /// Enable live Bevy virtual geometry meshlet plugin (requires `--features meshlet-live`).
    #[arg(long)]
    meshlet: bool,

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
            "serve_replicon",
            "dedicated_server",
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
            "connect_server",
            "serve_pod",
            "serve_replicon",
            "dedicated_server",
            "arena_e2e",
        ]
    )]
    connect: Option<String>,

    /// Launch the GUI Lobby Browser connected to a multi-room dedicated server at <ADDR>.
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
            "serve_pod",
            "serve_replicon",
            "dedicated_server",
            "arena_e2e",
        ]
    )]
    connect_server: Option<String>,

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
            "serve_replicon",
            "dedicated_server",
            "import_deck",
            "arena_e2e",
        ]
    )]
    serve_pod: Option<String>,

    /// Run a headless authoritative bevy_replicon 0.45.11 Commander pod server bound to <ADDR>.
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
            "connect_server",
            "serve_pod",
            "dedicated_server",
            "serve_web",
            "import_deck",
            "arena_e2e",
        ]
    )]
    serve_replicon: Option<String>,

    /// Run a headless multi-room dedicated Commander TCP server bound to <ADDR>.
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
            "serve_pod",
            "serve_replicon",
            "import_deck",
            "arena_e2e",
        ]
    )]
    dedicated_server: Option<String>,

    /// Serve the Browser WASM bundle with COOP/COEP/CSP headers and RFC 6455 `/ws` relay on <ADDR>.
    /// Pairs with `--dedicated-server <UPSTREAM>` (or launches an embedded loopback server when omitted).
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
            "connect_server",
            "serve_pod",
            "serve_replicon",
            "import_deck",
            "arena_e2e",
        ]
    )]
    serve_web: Option<String>,

    /// Optional directory containing built WASM web bundle assets served by `--serve-web`.
    #[arg(long, value_name = "DIR", requires = "serve_web")]
    web_root: Option<PathBuf>,

    /// Import and validate an external Commander decklist file (supports 13 internet formats).
    #[arg(
        long,
        value_name = "PATH",
        conflicts_with_all = [
            "headless_vertical_slice",
            "render_offscreen",
            "play_mode",
            "serve_pod",
            "serve_replicon",
            "dedicated_server",
            "arena_e2e",
        ]
    )]
    import_deck: Option<PathBuf>,

    /// Format hint for --import-deck (auto-detected by default).
    #[arg(
        long,
        value_enum,
        default_value_t = CliDeckFormat::Auto,
        requires = "import_deck"
    )]
    deck_format: CliDeckFormat,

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
            "serve_replicon",
            "dedicated_server",
            "import_deck",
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

const MAX_DECKLIST_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_SCRIPT_FILE_BYTES: u64 = 1024 * 1024;
const MAX_SCRIPT_ACTIONS: usize = 256;
const MAX_CLI_LABEL_BYTES: usize = 128;

fn read_capped_utf8_file(path: &Path, max_bytes: u64, label: &str) -> Result<String, String> {
    let meta = fs::metadata(path)
        .map_err(|err| format!("failed to inspect {label} `{}`: {err}", path.display()))?;
    if meta.len() > max_bytes {
        return Err(format!(
            "{label} `{}` size {} B exceeds max cap of {max_bytes} B",
            path.display(),
            meta.len()
        ));
    }
    fs::read_to_string(path)
        .map_err(|err| format!("failed to read {label} `{}`: {err}", path.display()))
}

fn is_forbidden_cli_label_char(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

fn validate_cli_label(flag: &str, raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_CLI_LABEL_BYTES {
        return Err(format!(
            "invalid value for {flag}: must be 1..={MAX_CLI_LABEL_BYTES} non-whitespace bytes"
        ));
    }
    if trimmed.chars().any(is_forbidden_cli_label_char) {
        return Err(format!(
            "invalid value for {flag}: contains forbidden control, zero-width, or BiDi characters"
        ));
    }
    Ok(())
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

    if let Err(message) = validate_cli_label("--name", &cli.name) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }
    if let Err(message) = validate_cli_label("--deck", &cli.deck) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }

    if cli.arena_e2e {
        run_arena_e2e_cli()
    } else if let Some(web_addr) = cli.serve_web.as_deref() {
        run_serve_web_cli(
            web_addr,
            cli.dedicated_server.as_deref(),
            cli.web_root.as_deref(),
        )
    } else if let Some(addr) = cli.dedicated_server.as_deref() {
        run_dedicated_server_cli(addr)
    } else if let Some(addr) = cli.serve_replicon.as_deref() {
        run_serve_replicon_cli(addr, cli.seats)
    } else if let Some(addr) = cli.serve_pod.as_deref() {
        run_serve_pod_cli(addr, cli.seats, bots)
    } else if cli.gui {
        let imported = match load_optional_import_deck(cli.import_deck.as_deref(), cli.deck_format)
        {
            Ok(data) => data,
            Err(message) => {
                eprintln!("error: {message}");
                return ExitCode::FAILURE;
            }
        };
        run_gui_solo_cli(
            cli.name,
            cli.deck,
            imported,
            cli.desktop_visual_qa_dir,
            cli.solari,
            cli.meshlet,
        )
    } else if let Some(addr) = cli.host_pod {
        let imported = match load_optional_import_deck(cli.import_deck.as_deref(), cli.deck_format)
        {
            Ok(data) => data,
            Err(message) => {
                eprintln!("error: {message}");
                return ExitCode::FAILURE;
            }
        };
        run_gui_host_cli(
            addr,
            cli.seats,
            bots,
            cli.name,
            cli.deck,
            imported,
            cli.solari,
            cli.meshlet,
        )
    } else if let Some(addr) = cli.connect {
        let imported = match load_optional_import_deck(cli.import_deck.as_deref(), cli.deck_format)
        {
            Ok(data) => data,
            Err(message) => {
                eprintln!("error: {message}");
                return ExitCode::FAILURE;
            }
        };
        run_gui_connect_cli(addr, cli.name, cli.deck, imported, cli.solari, cli.meshlet)
    } else if let Some(addr) = cli.connect_server {
        let imported = match load_optional_import_deck(cli.import_deck.as_deref(), cli.deck_format)
        {
            Ok(data) => data,
            Err(message) => {
                eprintln!("error: {message}");
                return ExitCode::FAILURE;
            }
        };
        run_gui_connect_server_cli(addr, cli.name, cli.deck, imported, cli.solari, cli.meshlet)
    } else if let Some(path) = cli.import_deck.as_deref() {
        run_import_deck_cli(path, cli.deck_format)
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

fn load_optional_import_deck(
    path: Option<&Path>,
    cli_fmt: CliDeckFormat,
) -> Result<Option<(String, Option<DecklistFormat>)>, String> {
    let Some(path) = path else {
        return Ok(None);
    };
    let raw = read_capped_utf8_file(path, MAX_DECKLIST_FILE_BYTES, "decklist")?;
    let hint = resolve_deck_format_hint(cli_fmt, &raw);
    let _ = import_decklist(&raw, hint)
        .map_err(|err| format!("failed to parse decklist `{}`: {err}", path.display()))?;
    Ok(Some((raw, hint)))
}

fn run_import_deck_cli(path: &Path, cli_fmt: CliDeckFormat) -> ExitCode {
    let raw = match read_capped_utf8_file(path, MAX_DECKLIST_FILE_BYTES, "decklist") {
        Ok(raw) => raw,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };
    let hint = resolve_deck_format_hint(cli_fmt, &raw);
    let imported = match import_decklist(&raw, hint) {
        Ok(deck) => deck,
        Err(err) => {
            eprintln!(
                "error: failed to parse decklist `{}`: {err}",
                path.display()
            );
            return ExitCode::FAILURE;
        }
    };

    let mut warnings: Vec<String> = imported
        .warnings
        .iter()
        .map(|w| match w.line_number {
            Some(line) => format!("Line {line}: {}", w.message),
            None => w.message.clone(),
        })
        .collect();
    let commanders: Vec<String> = imported
        .commanders
        .iter()
        .map(|c| c.export_name().to_owned())
        .collect();
    let commander_count = imported.section_count(DeckSection::Commander);
    let mainboard_count = imported.section_count(DeckSection::Mainboard);
    let sideboard_count = imported.section_count(DeckSection::Sideboard);
    let maybeboard_count = imported.section_count(DeckSection::Maybeboard);
    let total_cards = imported.commander_deck_size();

    let options = CompilerOptions {
        allow_illegal_output: true,
        ..CompilerOptions::default()
    };
    let (summary, exit_ok) = match compile_from_imported_decklist(&imported, &options) {
        Ok(compiled) => {
            let mut errors = Vec::new();
            for diag in &compiled.diagnostics {
                match diag.severity {
                    DiagnosticSeverity::Error => errors.push(diag.message.clone()),
                    DiagnosticSeverity::Warning => warnings.push(diag.message.clone()),
                    DiagnosticSeverity::Info => {}
                }
            }
            (
                ImportDeckSummary {
                    detected_format: imported.source_format.as_str().to_owned(),
                    confidence: imported.detected_confidence,
                    deck_name: compiled.deck_name,
                    commanders,
                    commander_count,
                    mainboard_count,
                    sideboard_count,
                    maybeboard_count,
                    total_cards,
                    is_legal: compiled.legality.is_legal && errors.is_empty(),
                    color_identity: compiled.color_identity.to_string(),
                    mana_curve: compiled.analytics.mana_curve,
                    average_mana_value: compiled.analytics.average_mana_value,
                    warnings,
                    errors,
                    unknown_cards: Vec::new(),
                    digest: compiled.digest,
                },
                true,
            )
        }
        Err(CompilerError::UnknownCards {
            unknown_cards,
            diagnostics,
        }) => {
            let errors = diagnostics.into_iter().map(|d| d.message).collect();
            (
                ImportDeckSummary {
                    detected_format: imported.source_format.as_str().to_owned(),
                    confidence: imported.detected_confidence,
                    deck_name: imported
                        .deck_name
                        .clone()
                        .unwrap_or_else(|| "Imported Commander Deck".to_owned()),
                    commanders,
                    commander_count,
                    mainboard_count,
                    sideboard_count,
                    maybeboard_count,
                    total_cards,
                    is_legal: false,
                    color_identity: String::new(),
                    mana_curve: [0; 8],
                    average_mana_value: 0.0,
                    warnings,
                    errors,
                    unknown_cards,
                    digest: imported.digest,
                },
                false,
            )
        }
        Err(err) => {
            eprintln!("error: deck compilation failed: {err}");
            return ExitCode::FAILURE;
        }
    };

    match serde_json::to_string_pretty(&summary) {
        Ok(json) => {
            println!("{json}");
            if exit_ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(err) => {
            eprintln!("error: failed to serialize deck import summary: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_serve_web_cli(
    bind_addr: &str,
    upstream_addr: Option<&str>,
    web_root: Option<&Path>,
) -> ExitCode {
    let parsed_bind = match validate_socket_addr("--serve-web", bind_addr) {
        Ok(addr) => addr,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };

    let mut embedded_server: Option<DedicatedCommanderServer> = None;
    let upstream = if let Some(raw_upstream) = upstream_addr {
        match validate_socket_addr("--dedicated-server", raw_upstream) {
            Ok(addr) => addr,
            Err(message) => {
                eprintln!("error: {message}");
                return ExitCode::from(2);
            }
        }
    } else {
        let local_tcp = SocketAddr::from(([127, 0, 0, 1], 0));
        match DedicatedCommanderServer::bind(local_tcp) {
            Ok(server) => {
                let addr = server.local_addr();
                embedded_server = Some(server);
                addr
            }
            Err(err) => {
                eprintln!("error: failed to start embedded dedicated server: {err}");
                return ExitCode::FAILURE;
            }
        }
    };

    let mut config = WsGatewayConfig::new(parsed_bind, upstream);
    let resolved_root = web_root.map(PathBuf::from).or_else(|| {
        let default_dir = PathBuf::from("crates/ef-wasm-web-client/web");
        default_dir.is_dir().then_some(default_dir)
    });
    if let Some(root) = resolved_root {
        config = config.with_web_root(root);
    }

    let mut gateway = match WsMultiplayerGateway::bind(config) {
        Ok(gw) => gw,
        Err(err) => {
            eprintln!("error: web gateway failed: {err}");
            if let Some(mut srv) = embedded_server {
                srv.shutdown();
            }
            return ExitCode::FAILURE;
        }
    };

    println!(
        "ef-game-app: serving WASM web bundle + RFC 6455 /ws gateway on {} -> tcp {}",
        gateway.local_addr(),
        gateway.upstream_tcp_addr()
    );
    let _ = std::io::stdout().flush();

    while gateway.is_running() {
        std::thread::sleep(Duration::from_millis(50));
    }
    gateway.shutdown();
    if let Some(mut srv) = embedded_server {
        srv.shutdown();
    }
    ExitCode::SUCCESS
}

fn run_dedicated_server_cli(bind_addr: &str) -> ExitCode {
    let parsed_addr = match validate_socket_addr("--dedicated-server", bind_addr) {
        Ok(addr) => addr,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };

    let mut server = match DedicatedCommanderServer::bind(parsed_addr) {
        Ok(server) => server,
        Err(err) => {
            eprintln!("error: dedicated server failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    let bound_addr = server.local_addr();
    println!("ef-game-app: serving dedicated multi-room Commander server on {bound_addr}");
    let _ = std::io::stdout().flush();

    while server.is_running() {
        std::thread::sleep(Duration::from_millis(50));
    }
    server.shutdown();
    ExitCode::SUCCESS
}

fn run_serve_replicon_cli(bind_addr: &str, seats: u8) -> ExitCode {
    if let Err(message) = validate_socket_addr("--serve-replicon", bind_addr) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }
    match run_headless_replicon_pod_server(bind_addr, seats) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: replicon server failed: {err}");
            ExitCode::FAILURE
        }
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
fn run_gui_solo_cli(
    player_name: String,
    deck_id: String,
    imported_deck: Option<(String, Option<DecklistFormat>)>,
    visual_qa_dir: Option<PathBuf>,
    solari: bool,
    meshlet: bool,
) -> ExitCode {
    let config = ArenaGuiLaunchConfig::SoloVsBots {
        player_name,
        deck_id,
        seed: DEFAULT_POD_SEED,
    };
    let options = ArenaNativeRenderOptions { solari, meshlet };
    let result = match visual_qa_dir {
        Some(dir) => run_native_arena_gui_visual_qa_with_options_and_setup(
            config,
            imported_deck,
            dir,
            options,
            ef_game_app::attach_live_tabletop_services,
        ),
        None => run_native_arena_gui_with_options_and_setup(
            config,
            imported_deck,
            options,
            ef_game_app::attach_live_tabletop_services,
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: native GUI exited with error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "native-window"))]
fn run_gui_solo_cli(
    _player_name: String,
    _deck_id: String,
    _imported_deck: Option<(String, Option<DecklistFormat>)>,
    _visual_qa_dir: Option<PathBuf>,
    _solari: bool,
    _meshlet: bool,
) -> ExitCode {
    eprintln!(
        "error: --gui requires building ef-game-app with `--features native-window` \
         (e.g., `cargo run -p ef-game-app --features native-window -- --gui`)"
    );
    ExitCode::FAILURE
}

#[cfg(feature = "native-window")]
#[allow(clippy::too_many_arguments)]
fn run_gui_host_cli(
    bind_addr: String,
    seats: u8,
    bots: u8,
    player_name: String,
    deck_id: String,
    imported_deck: Option<(String, Option<DecklistFormat>)>,
    solari: bool,
    meshlet: bool,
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
    let options = ArenaNativeRenderOptions { solari, meshlet };
    match run_native_arena_gui_with_options_and_setup(
        config,
        imported_deck,
        options,
        ef_game_app::attach_live_tabletop_services,
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: native GUI host exited with error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "native-window"))]
#[allow(clippy::too_many_arguments)]
fn run_gui_host_cli(
    bind_addr: String,
    _seats: u8,
    _bots: u8,
    _player_name: String,
    _deck_id: String,
    _imported_deck: Option<(String, Option<DecklistFormat>)>,
    _solari: bool,
    _meshlet: bool,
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
fn run_gui_connect_cli(
    server_addr: String,
    player_name: String,
    deck_id: String,
    imported_deck: Option<(String, Option<DecklistFormat>)>,
    solari: bool,
    meshlet: bool,
) -> ExitCode {
    if let Err(message) = validate_socket_addr("--connect", &server_addr) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }
    let config = ArenaGuiLaunchConfig::JoinPod {
        server_addr,
        player_name,
        deck_id,
    };
    let options = ArenaNativeRenderOptions { solari, meshlet };
    match run_native_arena_gui_with_options_and_setup(
        config,
        imported_deck,
        options,
        ef_game_app::attach_live_tabletop_services,
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: native GUI client exited with error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "native-window"))]
fn run_gui_connect_cli(
    server_addr: String,
    _player_name: String,
    _deck_id: String,
    _imported_deck: Option<(String, Option<DecklistFormat>)>,
    _solari: bool,
    _meshlet: bool,
) -> ExitCode {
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

#[cfg(feature = "native-window")]
fn run_gui_connect_server_cli(
    server_addr: String,
    player_name: String,
    deck_id: String,
    imported_deck: Option<(String, Option<DecklistFormat>)>,
    solari: bool,
    meshlet: bool,
) -> ExitCode {
    if let Err(message) = validate_socket_addr("--connect-server", &server_addr) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }
    let config = ArenaGuiLaunchConfig::ConnectDedicatedServer {
        server_addr,
        player_name,
        deck_id,
    };
    let options = ArenaNativeRenderOptions { solari, meshlet };
    match run_native_arena_gui_with_options_and_setup(
        config,
        imported_deck,
        options,
        ef_game_app::attach_live_tabletop_services,
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: native GUI dedicated client exited with error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "native-window"))]
fn run_gui_connect_server_cli(
    server_addr: String,
    _player_name: String,
    _deck_id: String,
    _imported_deck: Option<(String, Option<DecklistFormat>)>,
    _solari: bool,
    _meshlet: bool,
) -> ExitCode {
    if let Err(message) = validate_socket_addr("--connect-server", &server_addr) {
        eprintln!("error: {message}");
        return ExitCode::from(2);
    }
    eprintln!(
        "error: --connect-server requires building ef-game-app with `--features native-window` \
         (e.g., `cargo run -p ef-game-app --features native-window -- --connect-server {server_addr}`)"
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
    let raw = read_capped_utf8_file(path, MAX_SCRIPT_FILE_BYTES, "script")?;
    let actions: Vec<ScriptedAction> = serde_json::from_str(&raw)
        .map_err(|err| format!("failed to parse script `{}`: {err}", path.display()))?;
    if actions.len() > MAX_SCRIPT_ACTIONS {
        return Err(format!(
            "script `{}` contains {} actions, exceeding max cap of {MAX_SCRIPT_ACTIONS}",
            path.display(),
            actions.len()
        ));
    }
    Ok(actions)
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

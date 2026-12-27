#![forbid(unsafe_code)]
//! Standalone declarative `clap 4.6` CLI for offline PMX/MMD inspection,
//! Bevy rig blueprint export, mirror verification, and MCP stdio serving.

use std::path::PathBuf;
use std::process::ExitCode;

use bevy_any_hair::DEFAULT_MASTER_GUIDE_COUNT;
use clap::{Parser, Subcommand};
use ef_hoyo_import::{
    GameFilter, GroomHairRequest, GroomPreset, Handedness, ImportError, OutputFormat,
    default_mirror_root, export_bevy_blueprint, format_export_text, format_groom_hair_text,
    format_inspect_text, format_scan_text, format_verify_text, groom_hair, inspect_model, mcp,
    scan_catalog, to_ascii_display, verify_mirror,
};

#[derive(Debug, Parser)]
#[command(
    name = "ef-hoyo-import",
    version,
    about = "Offline PMX/MMD importer CLI, Bevy rig blueprint exporter, and stdio MCP server"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Scan the offline Phoshco model mirror and report catalog counts.
    Scan {
        /// Path to the offline Phoshco mirror root directory.
        #[arg(long, default_value_os_t = default_mirror_root())]
        mirror_root: PathBuf,
        /// Restrict scan output to a single game or all games.
        #[arg(long, value_enum, default_value_t = GameFilter::All)]
        game: GameFilter,
        /// Output format (pure-ASCII text or JSON).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Inspect a PMX model file or mirrored character slug.
    Inspect {
        /// Character viewer slug (resolved in mirror_root) or path to a .pmx file.
        target: String,
        /// Path to the offline Phoshco mirror root directory.
        #[arg(long, default_value_os_t = default_mirror_root())]
        mirror_root: PathBuf,
        /// Output format (pure-ASCII text or JSON).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Export deterministic Bevy rig blueprint JSON, physics extraction JSON, and manifest.sha256.
    ExportBevy {
        /// Character viewer slug (resolved in mirror_root) or path to a .pmx file.
        target: String,
        /// Output directory (never receives copied .pmx or texture binaries).
        #[arg(long)]
        out: PathBuf,
        /// Path to the offline Phoshco mirror root directory.
        #[arg(long, default_value_os_t = default_mirror_root())]
        mirror_root: PathBuf,
        /// Target coordinate system handedness.
        #[arg(long, value_enum, default_value_t = Handedness::BevyRh)]
        handedness: Handedness,
        /// Output format (pure-ASCII text or JSON).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Run an offline SHA-256 integrity audit and optional batch PMX parse audit.
    VerifyMirror {
        /// Path to the offline Phoshco mirror root directory.
        #[arg(long, default_value_os_t = default_mirror_root())]
        mirror_root: PathBuf,
        /// Maximum number of deterministically ordered catalog entries to audit.
        #[arg(long)]
        limit: Option<usize>,
        /// Also parse each mirrored .pmx binary to verify structural integrity.
        #[arg(long)]
        parse_pmx: bool,
        /// Output format (pure-ASCII text or JSON).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Run the deterministic offline bevy-any-hair groom pipeline and emit OBJ + JSON manifest.
    GroomHair {
        /// Output path for the deterministic ASCII Wavefront .obj hair-card mesh.
        #[arg(long)]
        out_obj: PathBuf,
        /// Output path for the deterministic JSON groom manifest.
        #[arg(long)]
        out_json: PathBuf,
        /// Target master guide strand count (580..=605, default 592).
        #[arg(long, default_value_t = DEFAULT_MASTER_GUIDE_COUNT)]
        guide_count: usize,
        /// Hair-card LOD tier to export (0, 1, or 2).
        #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=2))]
        lod: u8,
        /// Built-in hair flow preset.
        #[arg(long, value_enum, default_value_t = GroomPreset::CenterPart)]
        preset: GroomPreset,
        /// Output format (pure-ASCII text or JSON).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Serve newline-delimited JSON-RPC 2.0 MCP tools over stdin/stdout.
    McpStdio,
}

fn emit_json<T: serde::Serialize>(value: &T) -> Result<(), ImportError> {
    let text = serde_json::to_string_pretty(value)?;
    println!("{text}");
    Ok(())
}

fn run() -> Result<bool, ImportError> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Scan {
            mirror_root,
            game,
            format,
        } => {
            let report = scan_catalog(&mirror_root, game)?;
            match format {
                OutputFormat::Text => print!("{}", format_scan_text(&report)),
                OutputFormat::Json => emit_json(&report)?,
            }
            Ok(true)
        }
        Commands::Inspect {
            target,
            mirror_root,
            format,
        } => {
            let report = inspect_model(&target, &mirror_root)?;
            match format {
                OutputFormat::Text => print!("{}", format_inspect_text(&report)),
                OutputFormat::Json => emit_json(&report)?,
            }
            Ok(true)
        }
        Commands::ExportBevy {
            target,
            out,
            mirror_root,
            handedness,
            format,
        } => {
            let report = export_bevy_blueprint(&target, &out, &mirror_root, handedness)?;
            match format {
                OutputFormat::Text => print!("{}", format_export_text(&report)),
                OutputFormat::Json => emit_json(&report)?,
            }
            Ok(true)
        }
        Commands::VerifyMirror {
            mirror_root,
            limit,
            parse_pmx,
            format,
        } => {
            let report = verify_mirror(&mirror_root, limit, parse_pmx)?;
            let ok = report.ok;
            match format {
                OutputFormat::Text => print!("{}", format_verify_text(&report)),
                OutputFormat::Json => emit_json(&report)?,
            }
            Ok(ok)
        }
        Commands::GroomHair {
            out_obj,
            out_json,
            guide_count,
            lod,
            preset,
            format,
        } => {
            let report = groom_hair(&GroomHairRequest {
                out_obj,
                out_json,
                guide_count,
                lod,
                preset,
            })?;
            match format {
                OutputFormat::Text => print!("{}", format_groom_hair_text(&report)),
                OutputFormat::Json => emit_json(&report)?,
            }
            Ok(true)
        }
        Commands::McpStdio => {
            mcp::run_stdio_server().map_err(|source| ImportError::Io {
                path: "stdio".to_owned(),
                source,
            })?;
            Ok(true)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("error: {}", to_ascii_display(&err.to_string()));
            ExitCode::FAILURE
        }
    }
}

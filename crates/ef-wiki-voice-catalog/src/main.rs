#![forbid(unsafe_code)]
//! Standalone declarative `clap 4.6` CLI for multi-wiki voice-line catalog
//! discovery, polite harvest planning, 24 kHz mono WAV normalization command
//! generation, and dual-profile licensing audits.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use ef_wiki_voice_catalog::{
    DistributionProfile, HarvestPolicy, MIN_POLITE_DELAY_MS, NormalizationSpec, VoiceCatalogError,
    VoiceCatalogManifest, WikiFranchise, all_source_descriptors, audit_catalog,
    build_ffmpeg_command, format_audit_text, format_ffmpeg_command_text, format_harvest_plan_text,
    format_sources_text, plan_harvest, to_ascii_display,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum WikiArg {
    Hsr,
    Gi,
    Zzz,
    Wuwa,
    All,
}

impl WikiArg {
    fn to_franchises(self) -> Vec<WikiFranchise> {
        match self {
            Self::Hsr => vec![WikiFranchise::HonkaiStarRail],
            Self::Gi => vec![WikiFranchise::GenshinImpact],
            Self::Zzz => vec![WikiFranchise::ZenlessZoneZero],
            Self::Wuwa => vec![WikiFranchise::WutheringWaves],
            Self::All => WikiFranchise::ALL.to_vec(),
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ProfileArg {
    Commercial,
    NonCommercial,
}

impl From<ProfileArg> for DistributionProfile {
    fn from(value: ProfileArg) -> Self {
        match value {
            ProfileArg::Commercial => Self::Commercial,
            ProfileArg::NonCommercial => Self::NonCommercial,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "ef-wiki-voices",
    version,
    about = "Offline-first multi-wiki character voice-line catalog, harvest guard, and dual-profile auditor"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// List supported MediaWiki/Fandom character voice-over source descriptors.
    Sources {
        /// Output format (pure-ASCII text or JSON).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Build a deterministic polite MediaWiki harvest plan (fails closed without --online or < 400 ms).
    PlanHarvest {
        /// Target wiki franchise selector.
        #[arg(long, value_enum)]
        wiki: WikiArg,
        /// Character name to substitute into voice-over page templates.
        #[arg(long)]
        character: String,
        /// Explicit opt-in permitting planned online requests (offline-by-default).
        #[arg(long)]
        online: bool,
        /// Polite per-request delay floor in milliseconds (must be >= 400).
        #[arg(long, default_value_t = MIN_POLITE_DELAY_MS)]
        rate_ms: u64,
        /// Maximum clips planned per character (1..=500).
        #[arg(long, default_value_t = ef_wiki_voice_catalog::DEFAULT_MAX_PER_CHAR)]
        max_per_char: usize,
        /// Output format (pure-ASCII text or JSON).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Audit a JSON voice catalog manifest against SHA-256 dedup and dual-profile licensing rules.
    Audit {
        /// Path to the JSON voice catalog manifest.
        #[arg(long)]
        manifest: PathBuf,
        /// Distribution profile gate (`commercial` fails closed on cloned voices).
        #[arg(long, value_enum, default_value_t = ProfileArg::NonCommercial)]
        profile: ProfileArg,
        /// Output format (pure-ASCII text or JSON).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Generate a shell-injection-safe 24 kHz mono PCM WAV ffmpeg argv spec.
    NormalizeCmd {
        /// Input audio file path.
        #[arg(long)]
        input: String,
        /// Output normalized WAV file path.
        #[arg(long)]
        output: String,
        /// Output format (pure-ASCII text or JSON).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
}

fn emit_json<T: serde::Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|err| err.to_string())?;
    println!("{text}");
    Ok(())
}

fn format_err(err: &VoiceCatalogError) -> String {
    to_ascii_display(&err.to_string())
}

fn run() -> Result<bool, String> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Sources { format } => {
            let descriptors = all_source_descriptors();
            match format {
                OutputFormat::Text => print!("{}", format_sources_text(&descriptors)),
                OutputFormat::Json => emit_json(&descriptors)?,
            }
            Ok(true)
        }
        Commands::PlanHarvest {
            wiki,
            character,
            online,
            rate_ms,
            max_per_char,
            format,
        } => {
            let policy = HarvestPolicy {
                online,
                rate_limit_ms: rate_ms,
                max_per_char,
                ..HarvestPolicy::default()
            };
            let franchises = wiki.to_franchises();
            let plan =
                plan_harvest(&policy, &franchises, &character).map_err(|err| format_err(&err))?;
            match format {
                OutputFormat::Text => print!("{}", format_harvest_plan_text(&plan)),
                OutputFormat::Json => emit_json(&plan)?,
            }
            Ok(true)
        }
        Commands::Audit {
            manifest,
            profile,
            format,
        } => {
            let raw = fs::read_to_string(&manifest).map_err(|err| {
                format!(
                    "failed to read manifest '{}': {}",
                    to_ascii_display(&manifest.display().to_string()),
                    to_ascii_display(&err.to_string())
                )
            })?;
            let parsed: VoiceCatalogManifest =
                serde_json::from_str(&raw).map_err(|err| to_ascii_display(&err.to_string()))?;
            let report = audit_catalog(&parsed, profile.into());
            let ok = report.ok;
            match format {
                OutputFormat::Text => print!("{}", format_audit_text(&report)),
                OutputFormat::Json => emit_json(&report)?,
            }
            Ok(ok)
        }
        Commands::NormalizeCmd {
            input,
            output,
            format,
        } => {
            let spec = NormalizationSpec::default();
            let cmd =
                build_ffmpeg_command(&input, &output, &spec).map_err(|err| format_err(&err))?;
            match format {
                OutputFormat::Text => print!("{}", format_ffmpeg_command_text(&cmd)),
                OutputFormat::Json => emit_json(&cmd)?,
            }
            Ok(true)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("error: {}", to_ascii_display(&message));
            ExitCode::FAILURE
        }
    }
}

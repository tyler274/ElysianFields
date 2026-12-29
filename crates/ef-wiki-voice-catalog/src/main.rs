#![forbid(unsafe_code)]
//! Standalone declarative `clap 4.6` CLI for multi-wiki voice-line catalog
//! discovery, polite harvest planning, 24 kHz mono WAV normalization command
//! generation, and dual-profile licensing audits.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const MAX_MANIFEST_FILE_BYTES: u64 = 16 * 1024 * 1024;

fn read_bounded_file(path: &Path, label: &str) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|err| {
        format!(
            "failed to stat {label} '{}': {}",
            to_ascii_display(&path.display().to_string()),
            to_ascii_display(&err.to_string())
        )
    })?;
    if meta.len() > MAX_MANIFEST_FILE_BYTES {
        return Err(format!(
            "{label} '{}' exceeds maximum {} bytes",
            to_ascii_display(&path.display().to_string()),
            MAX_MANIFEST_FILE_BYTES
        ));
    }
    let file = fs::File::open(path).map_err(|err| {
        format!(
            "failed to read {label} '{}': {}",
            to_ascii_display(&path.display().to_string()),
            to_ascii_display(&err.to_string())
        )
    })?;
    let mut raw = String::new();
    let read_bytes = file
        .take(MAX_MANIFEST_FILE_BYTES.saturating_add(1))
        .read_to_string(&mut raw)
        .map_err(|err| {
            format!(
                "failed to read {label} '{}': {}",
                to_ascii_display(&path.display().to_string()),
                to_ascii_display(&err.to_string())
            )
        })?;
    if (read_bytes as u64) > MAX_MANIFEST_FILE_BYTES {
        return Err(format!(
            "{label} '{}' grew past maximum {} bytes",
            to_ascii_display(&path.display().to_string()),
            MAX_MANIFEST_FILE_BYTES
        ));
    }
    Ok(raw)
}

use clap::{Parser, Subcommand, ValueEnum};
use ef_wiki_voice_catalog::{
    DistributionProfile, HarvestPolicy, MIN_POLITE_DELAY_MS, NormalizationSpec, VoiceCatalogError,
    VoiceCatalogManifest, WikiFranchise, all_source_descriptors, audit_catalog,
    audit_hsr_cast_manifest, build_ffmpeg_command, find_missing_onboarding_speakers,
    format_audit_text, format_ffmpeg_command_text, format_harvest_plan_text,
    format_hsr_manifest_audit_text, format_sources_text, generate_hydrated_onboarding_stubs,
    parse_hsr_cast_manifest_yaml, plan_harvest, render_onboarding_stubs_yaml, to_ascii_display,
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

    /// Audit an hsr_by_brando audio/cast_manifest.yaml file read-only without external YAML crates.
    AuditHsrManifest {
        /// Path to `cast_manifest.yaml`.
        #[arg(long)]
        manifest: PathBuf,
        /// Include clean-room Commercial onboarding stubs for the 7 newly hydrated speakers.
        #[arg(long)]
        include_stubs: bool,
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
            let raw = read_bounded_file(&manifest, "manifest")?;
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
        Commands::AuditHsrManifest {
            manifest,
            include_stubs,
            format,
        } => {
            let raw = read_bounded_file(&manifest, "HSR cast manifest")?;
            let parsed = parse_hsr_cast_manifest_yaml(&raw)
                .map_err(|err| to_ascii_display(&err.to_string()))?;
            let report = audit_hsr_cast_manifest(&parsed);
            let stubs = generate_hydrated_onboarding_stubs();
            let missing = find_missing_onboarding_speakers(&parsed, &stubs);
            let ok = report.ok;
            match format {
                OutputFormat::Text => {
                    print!("{}", format_hsr_manifest_audit_text(&report));
                    println!(
                        "Missing hydrated onboarding speakers ({}): {}",
                        missing.len(),
                        missing.join(", ")
                    );
                    if include_stubs {
                        print!("{}", render_onboarding_stubs_yaml(&stubs));
                    }
                }
                OutputFormat::Json => {
                    let payload = if include_stubs {
                        serde_json::json!({
                            "report": report,
                            "missing_onboarding_speakers": missing,
                            "onboarding_stubs": stubs,
                        })
                    } else {
                        serde_json::json!({
                            "report": report,
                            "missing_onboarding_speakers": missing,
                        })
                    };
                    emit_json(&payload)?;
                }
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

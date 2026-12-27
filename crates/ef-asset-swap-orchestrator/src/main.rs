#![forbid(unsafe_code)]
//! Declarative `clap 4.6` CLI for the unified asset pipeline manifest linker.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
mod cli {
    use std::path::PathBuf;
    use std::process::ExitCode;

    use clap::{Parser, Subcommand, ValueEnum};
    use serde::Serialize;

    use ef_asset_swap_orchestrator::{
        BuildDistributionMode, CatalogIndexOptions, DEFAULT_MIRROR_ROOT, MirrorLinkStats,
        SwapPlanReport, format_mirror_link_text, format_swap_plan_text, starter_unified_registry,
        to_ascii_display,
    };

    #[derive(Debug, Clone, Copy, ValueEnum)]
    enum CliMode {
        Dev,
        Commercial,
    }

    impl From<CliMode> for BuildDistributionMode {
        fn from(value: CliMode) -> Self {
            match value {
                CliMode::Dev => Self::Dev,
                CliMode::Commercial => Self::Commercial,
            }
        }
    }

    #[derive(Debug, Clone, Copy, ValueEnum)]
    enum OutputFormat {
        Text,
        Json,
    }

    #[derive(Debug, Parser)]
    #[command(
        name = "ef-asset-swap",
        version,
        about = "Unified asset swap manifest linker and Dev/Commercial cross-domain gate CLI."
    )]
    struct Cli {
        #[command(subcommand)]
        command: Command,
    }

    #[derive(Debug, Subcommand)]
    enum Command {
        /// Audit the starter unified character swap registry in Dev or Commercial mode.
        Audit {
            /// Target distribution mode (`commercial` fails closed on non-final or cloned assets).
            #[arg(long, value_enum, default_value_t = CliMode::Dev)]
            mode: CliMode,
            /// Output format (pure-ASCII text or JSON).
            #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
            format: OutputFormat,
        },
        /// Link starter character archetypes strictly read-only against an offline PMX mirror.
        LinkMirror {
            /// Root directory of the offline HoYoverse model mirror.
            #[arg(long, default_value = DEFAULT_MIRROR_ROOT)]
            mirror_root: PathBuf,
            /// Compute SHA-256 digests for resolved offline `.pmx` files.
            #[arg(long, default_value_t = false)]
            hash: bool,
            /// Output format (pure-ASCII text or JSON).
            #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
            format: OutputFormat,
        },
    }

    #[derive(Debug, Serialize)]
    struct LinkMirrorOutput {
        stats: MirrorLinkStats,
        audit: SwapPlanReport,
    }

    pub fn run() -> ExitCode {
        let cli = Cli::parse();
        match dispatch(cli.command) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(message) => {
                eprintln!("error: {}", to_ascii_display(&message));
                ExitCode::FAILURE
            }
        }
    }

    fn emit_json<T: Serialize>(value: &T) -> Result<(), String> {
        let rendered = serde_json::to_string_pretty(value).map_err(|err| err.to_string())?;
        println!("{rendered}");
        Ok(())
    }

    fn dispatch(command: Command) -> Result<bool, String> {
        match command {
            Command::Audit { mode, format } => {
                let registry = starter_unified_registry()
                    .map_err(|err| format!("failed to seed unified registry: {err}"))?;
                let report = registry.evaluate(mode.into());
                let allowed = report.allowed;
                match format {
                    OutputFormat::Text => print!("{}", format_swap_plan_text(&report)),
                    OutputFormat::Json => emit_json(&report)?,
                }
                Ok(allowed)
            }
            Command::LinkMirror {
                mirror_root,
                hash,
                format,
            } => {
                let mut registry = starter_unified_registry()
                    .map_err(|err| format!("failed to seed unified registry: {err}"))?;
                let options = CatalogIndexOptions {
                    compute_hashes: hash,
                    include_skins: true,
                };
                let stats = registry
                    .link_against_mirror(&mirror_root, options)
                    .map_err(|err| format!("offline mirror link failed: {err}"))?;
                let audit = registry.evaluate(BuildDistributionMode::Dev);
                match format {
                    OutputFormat::Text => print!("{}", format_mirror_link_text(&stats, &audit)),
                    OutputFormat::Json => emit_json(&LinkMirrorOutput { stats, audit })?,
                }
                Ok(true)
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    cli::run()
}

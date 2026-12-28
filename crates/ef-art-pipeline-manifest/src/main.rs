// SPDX-License-Identifier: MIT
#![forbid(unsafe_code)]
//! Thin declarative `clap 4.6` derive CLI (`ef-asset-manifest-cli`) exposing
//! Git-LFS manifest validation, stats, distribution gate evaluation, pointer
//! formatting, `.gitattributes` generation, and the stdio JSON-RPC 2.0 MCP server.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
mod cli {
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;

    use clap::{Parser, Subcommand, ValueEnum};
    use serde::Serialize;

    use ef_art_pipeline_manifest::{
        DistributionGateReport, DistributionProfile, FormatPointerResponse, GitAttributesReport,
        LfsManifestV1, ManifestStats, ValidationReport, evaluate_distribution_gate,
        format_lfs_pointer, generate_gitattributes_for_kinds, serve_mcp, sha256_hex,
    };

    const EXIT_POLICY_FAILURE: u8 = 1;
    const EXIT_IO_OR_PARSE_ERROR: u8 = 2;
    const MAX_MANIFEST_FILE_BYTES: u64 = 16 * 1024 * 1024;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
    pub enum ProfileArg {
        Dev,
        Commercial,
    }

    impl From<ProfileArg> for DistributionProfile {
        fn from(value: ProfileArg) -> Self {
            match value {
                ProfileArg::Dev => Self::Dev,
                ProfileArg::Commercial => Self::Commercial,
            }
        }
    }

    #[derive(Debug, Parser)]
    #[command(
        name = "ef-asset-manifest-cli",
        version,
        about = "Offline Git-LFS SHA-256 art replacement manifest validator, gate, and MCP server."
    )]
    pub struct Cli {
        /// Emit machine-readable JSON to stdout.
        #[arg(long, global = true, default_value_t = false)]
        pub json: bool,

        #[command(subcommand)]
        pub command: Commands,
    }

    #[derive(Debug, Subcommand)]
    pub enum Commands {
        /// Validate schema version, SHA-256 digests, Git-LFS pointers, and voice fallback UUIDs.
        Validate {
            /// Path to the JSON LfsManifestV1 file.
            #[arg(long)]
            manifest: PathBuf,
        },
        /// Report logical, unique, and reclaimable storage statistics for a manifest.
        Stats {
            /// Path to the JSON LfsManifestV1 file.
            #[arg(long)]
            manifest: PathBuf,
        },
        /// Evaluate Dev (allow + replacement queue) or Commercial (fail-closed) gate.
        Gate {
            /// Path to the JSON LfsManifestV1 file.
            #[arg(long)]
            manifest: PathBuf,
            /// Distribution profile to enforce.
            #[arg(long, value_enum)]
            profile: ProfileArg,
        },
        /// Format a canonical Git-LFS v1 pointer from digest+size or a local file.
        FormatPointer {
            /// Canonical lowercase 64-character SHA-256 hex digest.
            #[arg(long, requires = "size_bytes", conflicts_with = "file")]
            sha256: Option<String>,
            /// Exact object byte size (required with --sha256).
            #[arg(long, requires = "sha256", conflicts_with = "file")]
            size_bytes: Option<u64>,
            /// Local offline file path to hash with FIPS 180-4 SHA-256.
            #[arg(long, conflicts_with_all = ["sha256", "size_bytes"])]
            file: Option<PathBuf>,
        },
        /// Generate deterministic .gitattributes Git-LFS tracking rules.
        GenerateGitattributes {
            /// Optional manifest path to emit rules only for present asset slot kinds.
            #[arg(long)]
            manifest: Option<PathBuf>,
            /// Preview planned .gitattributes rules without writing to disk.
            #[arg(long, default_value_t = false)]
            dry_run: bool,
        },
        /// Start the newline-delimited stdio JSON-RPC 2.0 MCP server.
        Mcp,
    }

    pub fn run() -> ExitCode {
        let cli = Cli::parse();
        match dispatch(cli) {
            Ok(code) => ExitCode::from(code),
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::from(EXIT_IO_OR_PARSE_ERROR)
            }
        }
    }

    fn load_manifest(path: &Path) -> Result<LfsManifestV1, String> {
        let meta = fs::metadata(path).map_err(|err| {
            format!(
                "missing or unreadable local manifest '{}': {err}",
                path.display()
            )
        })?;
        if meta.len() > MAX_MANIFEST_FILE_BYTES {
            return Err(format!(
                "manifest '{}' exceeds max file size cap of {MAX_MANIFEST_FILE_BYTES} bytes (got {})",
                path.display(),
                meta.len()
            ));
        }
        let raw = fs::read_to_string(path).map_err(|err| {
            format!(
                "missing or unreadable local manifest '{}': {err}",
                path.display()
            )
        })?;
        LfsManifestV1::from_json_str(&raw)
            .map_err(|err| format!("failed to parse manifest '{}': {err}", path.display()))
    }

    fn emit_json<T: Serialize>(value: &T) -> Result<(), String> {
        let rendered = serde_json::to_string_pretty(value)
            .map_err(|err| format!("failed to serialize JSON output: {err}"))?;
        println!("{rendered}");
        Ok(())
    }

    fn print_validation_text(report: &ValidationReport) {
        println!(
            "valid={} entries={} issues={}",
            report.valid,
            report.entry_count,
            report.issues.len()
        );
        for issue in &report.issues {
            println!("  [{}] {}: {}", issue.code, issue.slot_id, issue.message);
        }
    }

    fn print_stats_text(stats: &ManifestStats) {
        println!(
            "entries={} unique_objects={} duplicate_groups={} logical_bytes={} unique_bytes={} reclaimable_bytes={}",
            stats.total_entries,
            stats.unique_objects,
            stats.duplicate_groups,
            stats.total_logical_bytes,
            stats.unique_storage_bytes,
            stats.reclaimable_bytes
        );
    }

    fn print_gate_text(report: &DistributionGateReport) {
        println!(
            "profile={} allowed={} total={} clean_room={} dev_placeholder={} non_commercial_clone={} fallback_routed={} replacement_required={} blockers={} integrity_issues={}",
            report.profile,
            report.allowed,
            report.total_entries,
            report.clean_room_count,
            report.dev_placeholder_count,
            report.non_commercial_clone_count,
            report.fallback_routed_count,
            report.replacement_required_count,
            report.blocker_count,
            report.integrity_issues.len()
        );
        for blocker in &report.blockers {
            println!(
                "  BLOCK [{}] {} ({}): {} [prompt_ref_id={}]",
                blocker.code, blocker.slot_id, blocker.kind, blocker.reason, blocker.prompt_ref_id
            );
        }
        for issue in &report.integrity_issues {
            println!(
                "  INTEGRITY [{}] {}: {}",
                issue.code, issue.slot_id, issue.message
            );
        }
    }

    fn print_gitattributes_text(report: &GitAttributesReport) {
        print!("{}", report.content);
    }

    fn dispatch(cli: Cli) -> Result<u8, String> {
        let json_output = cli.json;
        match cli.command {
            Commands::Validate { manifest } => {
                let loaded = load_manifest(&manifest)?;
                let report = loaded.validate();
                let valid = report.valid;
                if json_output {
                    emit_json(&report)?;
                } else {
                    print_validation_text(&report);
                }
                Ok(if valid { 0 } else { EXIT_POLICY_FAILURE })
            }
            Commands::Stats { manifest } => {
                let loaded = load_manifest(&manifest)?;
                let stats = loaded.stats();
                if json_output {
                    emit_json(&stats)?;
                } else {
                    print_stats_text(&stats);
                }
                Ok(0)
            }
            Commands::Gate { manifest, profile } => {
                let loaded = load_manifest(&manifest)?;
                let report = evaluate_distribution_gate(&loaded, profile.into());
                let allowed = report.allowed;
                if json_output {
                    emit_json(&report)?;
                } else {
                    print_gate_text(&report);
                }
                Ok(if allowed { 0 } else { EXIT_POLICY_FAILURE })
            }
            Commands::FormatPointer {
                sha256,
                size_bytes,
                file,
            } => {
                let (digest, len) = match (sha256, size_bytes, file) {
                    (Some(digest), Some(len), None) => (digest, len),
                    (None, None, Some(path)) => {
                        let bytes = fs::read(&path).map_err(|err| {
                            format!("missing or unreadable file '{}': {err}", path.display())
                        })?;
                        (sha256_hex(&bytes), bytes.len() as u64)
                    }
                    _ => {
                        return Err(
                            "provide either (--sha256 <hex> --size-bytes <n>) or --file <path>"
                                .to_owned(),
                        );
                    }
                };
                let lfs_pointer_text = format_lfs_pointer(&digest, len)
                    .map_err(|err| format!("failed to format LFS pointer: {err}"))?;
                if json_output {
                    emit_json(&FormatPointerResponse {
                        sha256: digest,
                        size_bytes: len,
                        lfs_pointer_text,
                    })?;
                } else {
                    print!("{lfs_pointer_text}");
                }
                Ok(0)
            }
            Commands::GenerateGitattributes {
                manifest,
                dry_run: _,
            } => {
                let report = match manifest {
                    Some(path) => {
                        let loaded = load_manifest(&path)?;
                        loaded.generate_gitattributes_from_present_kinds()
                    }
                    None => generate_gitattributes_for_kinds(
                        &ef_art_pipeline_manifest::AssetSlotKind::ALL,
                    ),
                };
                if json_output {
                    emit_json(&report)?;
                } else {
                    print_gitattributes_text(&report);
                }
                Ok(0)
            }
            Commands::Mcp => {
                let stdin = io::stdin();
                let stdout = io::stdout();
                serve_mcp(stdin.lock(), stdout.lock())
                    .map_err(|err| format!("MCP stdio server error: {err}"))?;
                Ok(0)
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use clap::{CommandFactory, Parser};

        use super::{Cli, Commands, ProfileArg};

        #[test]
        fn cli_debug_assert_passes() {
            Cli::command().debug_assert();
        }

        #[test]
        fn cli_subcommands_round_trip() {
            let parsed = Cli::try_parse_from([
                "ef-asset-manifest-cli",
                "--json",
                "gate",
                "--manifest",
                "manifest.json",
                "--profile",
                "commercial",
            ])
            .expect("gate parse");
            assert!(parsed.json);
            assert!(matches!(
                parsed.command,
                Commands::Gate {
                    profile: ProfileArg::Commercial,
                    ..
                }
            ));

            let ptr = Cli::try_parse_from([
                "ef-asset-manifest-cli",
                "format-pointer",
                "--sha256",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
                "--size-bytes",
                "0",
                "--json",
            ])
            .expect("format-pointer parse");
            assert!(ptr.json);
            assert!(matches!(ptr.command, Commands::FormatPointer { .. }));

            let attrs = Cli::try_parse_from([
                "ef-asset-manifest-cli",
                "generate-gitattributes",
                "--dry-run",
            ])
            .expect("generate-gitattributes parse");
            assert!(matches!(
                attrs.command,
                Commands::GenerateGitattributes { dry_run: true, .. }
            ));

            let mcp = Cli::try_parse_from(["ef-asset-manifest-cli", "mcp"]).expect("mcp parse");
            assert!(matches!(mcp.command, Commands::Mcp));

            let err = Cli::try_parse_from([
                "ef-asset-manifest-cli",
                "format-pointer",
                "--sha256",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ]);
            assert!(err.is_err(), "--sha256 without --size-bytes must fail");
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    cli::run()
}

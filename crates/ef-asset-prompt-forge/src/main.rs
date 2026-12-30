#![forbid(unsafe_code)]
//! Declarative `clap 4.6` CLI for `ef-asset-prompt-forge`.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
mod cli {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;

    use clap::{Parser, Subcommand, ValueEnum};
    use serde::Serialize;

    use ef_asset_prompt_forge::{
        AssetDomain, AssetLifecycleRegistry, BuildDistributionMode, CardArtReferenceInput,
        EmittedPromptPack, HsrCardArtBatchPlan, ReplacementBrief, StyleFusionEngine,
        compute_wave1_pack_digest, generate_prompt_pack, lint_prompt_pack, plan_hsr_card_art_batch,
        render_prompt_pack_json, render_prompt_pack_markdown, render_wave1_pack_markdown,
        starter_lifecycle_registry, starter_replacement_briefs, wave1_lifecycle_registry,
        wave1_replacement_briefs,
    };

    #[derive(Debug, Parser)]
    #[command(
        name = "ef-prompt-forge",
        about = "Clean-room replacement asset prompt forge and commercial release gate CLI."
    )]
    struct Cli {
        #[command(subcommand)]
        command: Command,
    }

    #[derive(Debug, Subcommand)]
    enum Command {
        /// List clean-room replacement asset briefs.
        List {
            /// Filter output to a single asset domain.
            #[arg(long)]
            domain: Option<CliDomain>,
            /// Select prompt pack catalog (`starter` or `v1`).
            #[arg(long, value_enum, default_value_t = PackSelect::Starter)]
            pack: PackSelect,
        },
        /// Emit deterministic JSON or Markdown prompt packs to an output directory.
        Emit {
            /// Target directory for emitted prompt packs and manifest.json.
            #[arg(long)]
            out: PathBuf,
            /// Output document format.
            #[arg(long, value_enum, default_value_t = EmitFormat::Json)]
            format: EmitFormat,
            /// Select prompt pack catalog (`starter` or `v1`).
            #[arg(long, value_enum, default_value_t = PackSelect::Starter)]
            pack: PackSelect,
        },
        /// Audit a lifecycle registry against Dev or Commercial release rules.
        AuditCommercial {
            /// Build mode to evaluate (commercial fails closed on non-final assets).
            #[arg(long, value_enum, default_value_t = CliBuildMode::Commercial)]
            mode: CliBuildMode,
            /// Select prompt pack catalog (`starter` or `v1`).
            #[arg(long, value_enum, default_value_t = PackSelect::Starter)]
            pack: PackSelect,
        },
        /// Run the trademark-free clean-room linter against prompt packs or a JSON file.
        LintPrompts {
            /// Optional path to a serialized EmittedPromptPack JSON file.
            #[arg(long)]
            input: Option<PathBuf>,
            /// Select prompt pack catalog (`starter` or `v1`).
            #[arg(long, value_enum, default_value_t = PackSelect::Starter)]
            pack: PackSelect,
        },
        /// Emit clean-room astral/celestial card-art regeneration prompt packs from reference metadata.
        RegenHsrPrompts {
            /// Path to a JSON array of CardArtReferenceInput records.
            #[arg(long)]
            input: PathBuf,
            /// Optional output file path (writes to stdout when omitted).
            #[arg(long)]
            out: Option<PathBuf>,
            /// Output document format.
            #[arg(long, value_enum, default_value_t = EmitFormat::Json)]
            format: EmitFormat,
            /// Stable batch identifier stamped into the emitted plan.
            #[arg(long, default_value = "hsr-regen-batch-v1")]
            batch_id: String,
        },
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
    enum PackSelect {
        Starter,
        V1,
    }

    #[derive(Debug, Clone, Copy, ValueEnum)]
    enum EmitFormat {
        Json,
        Md,
    }

    #[derive(Debug, Clone, Copy, ValueEnum)]
    enum CliBuildMode {
        Dev,
        Commercial,
    }

    impl From<CliBuildMode> for BuildDistributionMode {
        fn from(value: CliBuildMode) -> Self {
            match value {
                CliBuildMode::Dev => Self::Dev,
                CliBuildMode::Commercial => Self::Commercial,
            }
        }
    }

    #[derive(Debug, Clone, Copy, ValueEnum)]
    enum CliDomain {
        CardArt2d,
        CharacterModel3d,
        GarmentMaterialPreset,
        EnvironmentArena3d,
        MusicStemTrack,
        VoiceDesignProfile,
    }

    impl From<CliDomain> for AssetDomain {
        fn from(value: CliDomain) -> Self {
            match value {
                CliDomain::CardArt2d => Self::CardArt2D,
                CliDomain::CharacterModel3d => Self::CharacterModel3D,
                CliDomain::GarmentMaterialPreset => Self::GarmentMaterialPreset,
                CliDomain::EnvironmentArena3d => Self::EnvironmentArena3D,
                CliDomain::MusicStemTrack => Self::MusicStemTrack,
                CliDomain::VoiceDesignProfile => Self::VoiceDesignProfile,
            }
        }
    }

    #[derive(Debug, Serialize)]
    struct ManifestEntry {
        asset_id: String,
        prompt_pack_id: String,
        domain: AssetDomain,
        file_name: String,
        determinism_digest: String,
    }

    pub fn run() -> ExitCode {
        let cli = Cli::parse();
        match dispatch(cli.command) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        }
    }

    fn dispatch(command: Command) -> Result<(), String> {
        match command {
            Command::List { domain, pack } => cmd_list(domain.map(Into::into), pack),
            Command::Emit { out, format, pack } => cmd_emit(&out, format, pack),
            Command::AuditCommercial { mode, pack } => cmd_audit(mode.into(), pack),
            Command::LintPrompts { input, pack } => cmd_lint(input.as_deref(), pack),
            Command::RegenHsrPrompts {
                input,
                out,
                format,
                batch_id,
            } => cmd_regen_hsr_prompts(&input, out.as_deref(), format, &batch_id),
        }
    }

    fn select_briefs(pack: PackSelect) -> Vec<ReplacementBrief> {
        match pack {
            PackSelect::Starter => starter_replacement_briefs(),
            PackSelect::V1 => wave1_replacement_briefs(),
        }
    }

    fn select_registry(pack: PackSelect) -> Result<AssetLifecycleRegistry, String> {
        match pack {
            PackSelect::Starter => starter_lifecycle_registry(),
            PackSelect::V1 => wave1_lifecycle_registry(),
        }
        .map_err(|err| format!("failed to seed registry: {err}"))
    }

    fn cmd_list(filter: Option<AssetDomain>, pack: PackSelect) -> Result<(), String> {
        let briefs = select_briefs(pack);
        for brief in briefs {
            if let Some(domain) = filter
                && brief.domain != domain
            {
                continue;
            }
            println!(
                "{}\t{}\t{}\t{}",
                brief.asset_id, brief.domain, brief.initial_state, brief.title
            );
        }
        Ok(())
    }

    fn cmd_emit(out_dir: &Path, format: EmitFormat, pack_select: PackSelect) -> Result<(), String> {
        fs::create_dir_all(out_dir)
            .map_err(|err| format!("failed to create '{}': {err}", out_dir.display()))?;

        let engine = StyleFusionEngine::default();
        let briefs = select_briefs(pack_select);
        let mut manifest = Vec::with_capacity(briefs.len());
        let mut emitted_packs = Vec::with_capacity(briefs.len());

        for brief in &briefs {
            let pack = generate_prompt_pack(brief, &engine)
                .map_err(|err| format!("failed to generate '{}': {err}", brief.asset_id))?;
            let (ext, body) = match format {
                EmitFormat::Json => {
                    let rendered = render_prompt_pack_json(&pack).map_err(|err| {
                        format!("JSON render error for '{}': {err}", brief.asset_id)
                    })?;
                    ("json", rendered)
                }
                EmitFormat::Md => ("md", render_prompt_pack_markdown(&pack)),
            };
            if pack.asset_id.contains(['/', '\\', '\0']) || pack.asset_id.contains("..") {
                return Err(format!(
                    "unsafe asset_id '{}' rejected for output emission",
                    pack.asset_id
                ));
            }
            let file_name = format!("{}.{ext}", pack.asset_id);
            let target = out_dir.join(&file_name);
            fs::write(&target, body)
                .map_err(|err| format!("failed to write '{}': {err}", target.display()))?;
            manifest.push(ManifestEntry {
                asset_id: pack.asset_id.clone(),
                prompt_pack_id: pack.prompt_pack_id.clone(),
                domain: pack.domain,
                file_name,
                determinism_digest: pack.determinism_digest.clone(),
            });
            emitted_packs.push(pack);
        }

        if pack_select == PackSelect::V1 && matches!(format, EmitFormat::Md) {
            let bundle_path = out_dir.join("REPLACEMENT_ASSET_PROMPT_PACK_V1.md");
            let bundle_md = render_wave1_pack_markdown(&emitted_packs)
                .map_err(|err| format!("bundle markdown render error: {err}"))?;
            fs::write(&bundle_path, bundle_md)
                .map_err(|err| format!("failed to write '{}': {err}", bundle_path.display()))?;
        }

        let manifest_path = out_dir.join("manifest.json");
        let manifest_json = serde_json::to_string_pretty(&manifest)
            .map_err(|err| format!("manifest JSON error: {err}"))?;
        fs::write(&manifest_path, manifest_json)
            .map_err(|err| format!("failed to write '{}': {err}", manifest_path.display()))?;
        if pack_select == PackSelect::V1 {
            let digest = compute_wave1_pack_digest(&emitted_packs)
                .map_err(|err| format!("pack digest error: {err}"))?;
            println!(
                "emitted {} prompt packs to {} (pack_sha256={digest})",
                manifest.len(),
                out_dir.display()
            );
        } else {
            println!(
                "emitted {} prompt packs to {}",
                manifest.len(),
                out_dir.display()
            );
        }
        Ok(())
    }

    fn cmd_audit(mode: BuildDistributionMode, pack: PackSelect) -> Result<(), String> {
        let registry = select_registry(pack)?;
        let evaluation = registry.evaluate_release_gate(mode);
        let rendered = serde_json::to_string_pretty(&evaluation)
            .map_err(|err| format!("failed to serialize evaluation: {err}"))?;
        println!("{rendered}");
        if evaluation.allowed {
            Ok(())
        } else {
            Err(format!(
                "commercial clean-room gate blocked by {} asset(s)",
                evaluation.report.blocking_assets.len()
            ))
        }
    }

    fn cmd_lint(input: Option<&Path>, pack: PackSelect) -> Result<(), String> {
        if let Some(path) = input {
            let raw = fs::read_to_string(path)
                .map_err(|err| format!("failed to read '{}': {err}", path.display()))?;
            let pack: EmittedPromptPack = serde_json::from_str(&raw)
                .map_err(|err| format!("failed to parse prompt pack JSON: {err}"))?;
            let report = lint_prompt_pack(&pack);
            if !report.passed {
                return Err(format!(
                    "lint failed for '{}' with {} violation(s)",
                    pack.asset_id,
                    report.violations.len()
                ));
            }
            println!("PASS: {}", pack.asset_id);
            return Ok(());
        }

        let engine = StyleFusionEngine::default();
        let briefs = select_briefs(pack);
        for brief in &briefs {
            let emitted = generate_prompt_pack(brief, &engine)
                .map_err(|err| format!("lint failed for '{}': {err}", brief.asset_id))?;
            let report = lint_prompt_pack(&emitted);
            if !report.passed {
                return Err(format!(
                    "lint failed for '{}' with {} violation(s)",
                    emitted.asset_id,
                    report.violations.len()
                ));
            }
        }
        println!("PASS: {} prompt packs verified clean", briefs.len());
        Ok(())
    }

    fn render_regen_batch_markdown(plan: &HsrCardArtBatchPlan) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(out, "# HSR Card Art Regeneration Batch: {}", plan.batch_id);
        let _ = writeln!(out);
        let _ = writeln!(out, "- Schema version: `{}`", plan.schema_version);
        let _ = writeln!(out, "- Total jobs: `{}`", plan.total_jobs);
        let _ = writeln!(
            out,
            "- Clean-room lint passes: `{}`",
            plan.clean_room_pass_count
        );
        for job in &plan.jobs {
            let _ = writeln!(out);
            let _ = writeln!(out, "## {}", job.job_id);
            let _ = writeln!(out, "- Source key: `{}`", job.source_cache_key);
            let _ = writeln!(out, "- Output key: `{}`", job.output_cache_key);
            let _ = writeln!(out, "- Reference SHA-256: `{}`", job.reference_sha256);
            let _ = writeln!(out, "- Seed (FNV-1a 64): `{}`", job.recommended_seed);
            let _ = writeln!(
                out,
                "- Composition strength: `{:.2}`",
                job.composition_preservation_strength
            );
            let _ = writeln!(out, "- Positive prompt: {}", job.positive_prompt);
            let _ = writeln!(out, "- Negative prompt: {}", job.negative_prompt);
        }
        out
    }

    fn cmd_regen_hsr_prompts(
        input: &Path,
        out: Option<&Path>,
        format: EmitFormat,
        batch_id: &str,
    ) -> Result<(), String> {
        let raw = fs::read_to_string(input)
            .map_err(|err| format!("failed to read '{}': {err}", input.display()))?;
        let refs: Vec<CardArtReferenceInput> = serde_json::from_str(&raw)
            .map_err(|err| format!("failed to parse reference manifest JSON: {err}"))?;
        let plan = plan_hsr_card_art_batch(&refs, batch_id)
            .map_err(|err| format!("failed to plan regeneration batch: {err}"))?;

        let rendered = match format {
            EmitFormat::Json => serde_json::to_string_pretty(&plan)
                .map_err(|err| format!("JSON render error: {err}"))?,
            EmitFormat::Md => render_regen_batch_markdown(&plan),
        };

        if let Some(path) = out {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .map_err(|err| format!("failed to create '{}': {err}", parent.display()))?;
            }
            fs::write(path, rendered)
                .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
            println!(
                "emitted {} regeneration jobs to {}",
                plan.total_jobs,
                path.display()
            );
        } else {
            println!("{rendered}");
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    cli::run()
}

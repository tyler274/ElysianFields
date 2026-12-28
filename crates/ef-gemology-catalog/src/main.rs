#![forbid(unsafe_code)]
//! Offline Gemology Project catalog CLI (`ef-gemology-cli`).

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use bevy_gemcut_core::intaglio::{CarvingFinish, IntaglioMode};
use clap::{Parser, Subcommand, ValueEnum};
use ef_gemology_catalog::{
    CatalogManifest, IntaglioProjectionAxis, IntaglioProjectionConfig, analyze_cut,
    build_reference_catalog, export_cut_obj, inspect_cut, mcp, optimize_cut,
    project_pmx_file_to_heightfield, sample_intaglio_preview_metrics, to_ascii_display,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum AxisArg {
    FrontNegZ,
    FrontPosZ,
    TopNegY,
    SideNegX,
}

impl From<AxisArg> for IntaglioProjectionAxis {
    fn from(value: AxisArg) -> Self {
        match value {
            AxisArg::FrontNegZ => Self::FrontNegZ,
            AxisArg::FrontPosZ => Self::FrontPosZ,
            AxisArg::TopNegY => Self::TopNegY,
            AxisArg::SideNegX => Self::SideNegX,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum IntaglioModeArg {
    Front,
    Reverse,
    EssexDome,
}

impl From<IntaglioModeArg> for IntaglioMode {
    fn from(value: IntaglioModeArg) -> Self {
        match value {
            IntaglioModeArg::Front => Self::FrontTableIntaglio,
            IntaglioModeArg::Reverse => Self::ReversePavilionIntaglio,
            IntaglioModeArg::EssexDome => Self::EssexDomeReverseIntaglio,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "ef-gemology-cli",
    version,
    about = "Offline Gemology Project catalog CLI, optical analyzer, OBJ exporter, PMX intaglio projector, and stdio MCP server"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// List designs in the built-in 12 reference cuts or a saved manifest JSON.
    List {
        /// Optional path to a catalog manifest JSON file.
        #[arg(long)]
        catalog: Option<PathBuf>,
        /// Filter records carrying this tag.
        #[arg(long)]
        tag: Option<String>,
        /// Filter records with at least this many facets.
        #[arg(long)]
        min_facets: Option<usize>,
        /// Output format.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Inspect geometry, symmetry, gear, RI, and watertightness of a cut.
    Inspect {
        /// Built-in preset ID, catalog ID/SHA prefix, or local .asc/.gem/.gcs path.
        target: String,
        /// Optional path to a catalog manifest JSON file.
        #[arg(long)]
        catalog: Option<PathBuf>,
        /// Output format.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Run deterministic spectral raytracing for a cut and mineral preset.
    Analyze {
        /// Built-in preset ID, catalog ID/SHA prefix, or local .asc/.gem/.gcs path.
        target: String,
        /// Mineral profile name or alias (e.g. diamond, corundum, emerald, quartz, cz).
        #[arg(long, default_value = "diamond")]
        mineral: String,
        /// Raytracing grid resolution per axis (4..=64).
        #[arg(long, default_value_t = 12)]
        grid_res: usize,
        /// Spectral wavelength samples (1..=11).
        #[arg(long, default_value_t = 3)]
        spectral_samples: usize,
        /// Optional path to a catalog manifest JSON file.
        #[arg(long)]
        catalog: Option<PathBuf>,
        /// Output format.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Export a sharp-normal Wavefront .obj mesh.
    ExportObj {
        /// Built-in preset ID, catalog ID/SHA prefix, or local .asc/.gem/.gcs path.
        target: String,
        /// Optional destination path; writes raw .obj to stdout if omitted in text mode.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Optional OBJ object name.
        #[arg(long)]
        name: Option<String>,
        /// Optional path to a catalog manifest JSON file.
        #[arg(long)]
        catalog: Option<PathBuf>,
        /// Output format.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Optimize crown and pavilion angles against the optical merit function.
    Optimize {
        /// Built-in preset ID, catalog ID/SHA prefix, or local .asc/.gem/.gcs path.
        target: String,
        /// Mineral profile name or alias.
        #[arg(long, default_value = "diamond")]
        mineral: String,
        /// Refinement iterations (1..=12).
        #[arg(long, default_value_t = 3)]
        iterations: usize,
        /// Initial angle step in degrees.
        #[arg(long, default_value_t = 2.0)]
        step_deg: f64,
        /// Optional output path for the optimized .asc diagram.
        #[arg(long)]
        out_asc: Option<PathBuf>,
        /// Optional path to a catalog manifest JSON file.
        #[arg(long)]
        catalog: Option<PathBuf>,
        /// Output format.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Project a local PMX bust mesh orthogonally into a ReliefHeightfield JSON.
    ProjectIntaglio {
        /// Path to a local .pmx binary model.
        pmx: PathBuf,
        /// Output heightfield width (1..=256).
        #[arg(long, default_value_t = 128)]
        width: usize,
        /// Output heightfield height (1..=256).
        #[arg(long, default_value_t = 128)]
        height: usize,
        /// Viewing axis for orthographic projection.
        #[arg(long, value_enum, default_value_t = AxisArg::FrontNegZ)]
        axis: AxisArg,
        /// Uniform background margin fraction (0.0..=0.40).
        #[arg(long, default_value_t = 0.10)]
        margin: f32,
        /// Maximum physical carving depth in millimeters.
        #[arg(long, default_value_t = 2.4)]
        max_depth_mm: f32,
        /// Soft edge bevel radius in pixels.
        #[arg(long, default_value_t = 2)]
        bevel_radius: usize,
        /// Soft edge bevel strength (0.0..=1.0).
        #[arg(long, default_value_t = 0.65)]
        bevel_strength: f32,
        /// Optional top vertical crop fraction to isolate head/shoulders bust.
        #[arg(long)]
        bust_top_fraction: Option<f32>,
        /// Invert normalized carving depth inside the silhouette.
        #[arg(long)]
        invert_depth: bool,
        /// Preview carving placement mode.
        #[arg(long, value_enum, default_value_t = IntaglioModeArg::Reverse)]
        mode: IntaglioModeArg,
        /// Optional output path for the ReliefHeightfield JSON payload.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Output format.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },

    /// Serve newline-delimited JSON-RPC 2.0 MCP tools over stdin/stdout.
    Mcp,
}

fn load_catalog(path: Option<&PathBuf>) -> Result<Option<CatalogManifest>, String> {
    match path {
        Some(p) => CatalogManifest::load_json(p)
            .map(Some)
            .map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

fn print_json<T: serde::Serialize>(val: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(val).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(())
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    match cli.command {
        Commands::List {
            catalog,
            tag,
            min_facets,
            format,
        } => {
            let manifest = match load_catalog(catalog.as_ref())? {
                Some(m) => m,
                None => build_reference_catalog().map_err(|e| e.to_string())?,
            };
            let rows = manifest.filter(tag.as_deref(), min_facets);
            match format {
                OutputFormat::Json => {
                    let payload = serde_json::json!({
                        "schema_version": manifest.schema_version,
                        "count": rows.len(),
                        "records": rows,
                    });
                    print_json(&payload)?;
                }
                OutputFormat::Text => {
                    println!(
                        "Catalog schema {} ({} designs)",
                        manifest.schema_version,
                        rows.len()
                    );
                    for r in rows {
                        println!(
                            "  {:<18} facets={:<4} sym={}{} gear={:<3} ri={:.3} iso={:.3} fire={:.3} sha256={}",
                            r.id,
                            r.facet_count,
                            r.symmetry_fold,
                            if r.symmetry_mirror { "m" } else { "r" },
                            r.gear,
                            r.refractive_index,
                            r.optics.iso,
                            r.optics.fire,
                            r.sha256.get(..12).unwrap_or(&r.sha256),
                        );
                    }
                }
            }
            Ok(())
        }
        Commands::Inspect {
            target,
            catalog,
            format,
        } => {
            let cat = load_catalog(catalog.as_ref())?;
            let report = inspect_cut(&target, cat.as_ref()).map_err(|e| e.to_string())?;
            match format {
                OutputFormat::Json => print_json(&report)?,
                OutputFormat::Text => {
                    println!(
                        "{} ({}) format={} sha256={}",
                        report.title,
                        report.id,
                        report.format.extension(),
                        report.sha256
                    );
                    println!(
                        "  facets={} verts={} tris={} watertight={} bounded={}",
                        report.facet_count,
                        report.vertex_count,
                        report.triangle_count,
                        report.is_watertight,
                        report.is_bounded
                    );
                    println!(
                        "  gear={} offset={:.3} sym={}{} ri={:.3} lw={:.3} hw={:.3} tw={:.3} vol={:.4}",
                        report.gear,
                        report.offset,
                        report.symmetry_fold,
                        if report.symmetry_mirror { "m" } else { "r" },
                        report.refractive_index,
                        report.lw_ratio,
                        report.hw_ratio,
                        report.tw_ratio,
                        report.volume_mm3
                    );
                }
            }
            Ok(())
        }
        Commands::Analyze {
            target,
            mineral,
            grid_res,
            spectral_samples,
            catalog,
            format,
        } => {
            let cat = load_catalog(catalog.as_ref())?;
            let report = analyze_cut(&target, &mineral, grid_res, spectral_samples, cat.as_ref())
                .map_err(|e| e.to_string())?;
            match format {
                OutputFormat::Json => print_json(&report)?,
                OutputFormat::Text => {
                    println!(
                        "Analyze {} as {} (RI={:.3}, disp={:.3}, crit={:.2} deg)",
                        report.id,
                        report.mineral,
                        report.mineral_ri,
                        report.dispersion,
                        report.critical_angle_deg
                    );
                    println!(
                        "  iso={:.4} cos={:.4} fire={:.4} scint={:.4} window={:.4} merit={:.4} rays={}",
                        report.optics.iso,
                        report.optics.cos,
                        report.optics.fire,
                        report.optics.scint,
                        report.optics.window,
                        report.merit_score,
                        report.optics.rays_traced
                    );
                }
            }
            Ok(())
        }
        Commands::ExportObj {
            target,
            out,
            name,
            catalog,
            format,
        } => {
            let cat = load_catalog(catalog.as_ref())?;
            let report = export_cut_obj(&target, name.as_deref(), cat.as_ref())
                .map_err(|e| e.to_string())?;
            if let Some(ref path) = out {
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(path, &report.obj_text).map_err(|e| e.to_string())?;
            }
            match format {
                OutputFormat::Json => print_json(&report)?,
                OutputFormat::Text => {
                    if let Some(ref path) = out {
                        println!(
                            "Exported {} -> {} ({} verts, {} tris, sha256={})",
                            report.id,
                            to_ascii_display(&path.display().to_string()),
                            report.vertex_count,
                            report.triangle_count,
                            &report.obj_sha256[..12]
                        );
                    } else {
                        print!("{}", report.obj_text);
                    }
                }
            }
            Ok(())
        }
        Commands::Optimize {
            target,
            mineral,
            iterations,
            step_deg,
            out_asc,
            catalog,
            format,
        } => {
            let cat = load_catalog(catalog.as_ref())?;
            let report = optimize_cut(&target, &mineral, iterations, step_deg, cat.as_ref())
                .map_err(|e| e.to_string())?;
            if let Some(ref path) = out_asc {
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(path, &report.optimized_asc).map_err(|e| e.to_string())?;
            }
            match format {
                OutputFormat::Json => print_json(&report)?,
                OutputFormat::Text => {
                    println!(
                        "Optimize {} as {}: score {:.4} -> {:.4} (dc={:+.2} deg, dp={:+.2} deg, evals={})",
                        report.id,
                        report.mineral,
                        report.initial_score,
                        report.final_score,
                        report.crown_delta_deg,
                        report.pavilion_delta_deg,
                        report.evaluations
                    );
                }
            }
            Ok(())
        }
        Commands::ProjectIntaglio {
            pmx,
            width,
            height,
            axis,
            margin,
            max_depth_mm,
            bevel_radius,
            bevel_strength,
            bust_top_fraction,
            invert_depth,
            mode,
            out,
            format,
        } => {
            let cfg = IntaglioProjectionConfig {
                width,
                height,
                axis: axis.into(),
                background_margin_frac: margin,
                max_depth_mm,
                bevel_radius_px: bevel_radius,
                bevel_strength,
                depth_gamma: 1.0,
                bust_top_fraction,
                invert_depth,
            };
            let report = project_pmx_file_to_heightfield(&pmx, &cfg).map_err(|e| e.to_string())?;
            let preview = sample_intaglio_preview_metrics(
                &report,
                mode.into(),
                CarvingFinish::FrostedMatte,
                1.544,
            );
            if let Some(ref path) = out {
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let text =
                    serde_json::to_string_pretty(&report.heightfield).map_err(|e| e.to_string())?;
                fs::write(path, text).map_err(|e| e.to_string())?;
            }
            match format {
                OutputFormat::Json => {
                    let payload = serde_json::json!({
                        "width": report.heightfield.width(),
                        "height": report.heightfield.height(),
                        "max_depth_mm": report.heightfield.max_depth_mm(),
                        "source_vertices": report.source_vertices,
                        "source_triangles": report.source_triangles,
                        "rasterized_triangles": report.rasterized_triangles,
                        "covered_pixels": report.covered_pixels,
                        "coverage_ratio": report.coverage_ratio,
                        "min_depth": report.min_depth,
                        "max_depth": report.max_depth,
                        "heightfield_sha256": report.heightfield_sha256,
                        "preview": preview,
                    });
                    print_json(&payload)?;
                }
                OutputFormat::Text => {
                    println!(
                        "Projected {}x{} relief heightfield (coverage={:.1}%, depth={:.3}..{:.3}, sha256={})",
                        report.heightfield.width(),
                        report.heightfield.height(),
                        report.coverage_ratio * 100.0,
                        report.min_depth,
                        report.max_depth,
                        &report.heightfield_sha256[..12]
                    );
                    println!(
                        "  preview hit_ratio={:.2} mean_parallax={:.4} tir_rays={}",
                        preview.hit_ratio, preview.mean_parallax, preview.tir_framed_rays
                    );
                }
            }
            Ok(())
        }
        Commands::Mcp => mcp::run_stdio_server().map_err(|e| e.to_string()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {}", to_ascii_display(&err));
            ExitCode::FAILURE
        }
    }
}

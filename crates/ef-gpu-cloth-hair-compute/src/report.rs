//! Showcase runner and structured JSON report for RTX 4090 Scenes 7 & 8.

use ef_gpu_offscreen::ExecutionBackendKind;
use ef_shader_lab::{ShaderTargetBackend, cross_compile_wgsl, validate_and_reflect_wgsl};
use serde::{Deserialize, Serialize};

use crate::error::GpuClothHairError;
use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};

use crate::gpu_ctx::try_init_live_gpu;
use crate::scene7_cloth::{
    CLOTH_SHADER_NAME, SCENE7_FRAME_COUNT, Scene7ClothResult, XPBD_CLOTH_SOLVE_WGSL,
    run_scene7_cpu_fallback, run_scene7_on_gpu,
};
use crate::scene8_hair::{
    HAIR_SHADER_NAME, LSS_HAIR_STRAND_STEP_WGSL, SCENE8_FRAME_COUNT, Scene8HairResult,
    run_scene8_cpu_fallback, run_scene8_on_gpu,
};

/// Compilation summary for one embedded WGSL compute shader verified via `naga 30.0.2`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShaderCompileSummary {
    /// Shader filename identifier.
    pub shader_name: String,
    /// Declared entry point names.
    pub entry_points: Vec<String>,
    /// Reflected bind-group binding count.
    pub binding_count: usize,
    /// Emitted SPIR-V word count.
    pub spirv_words: usize,
    /// Emitted MSL byte count.
    pub msl_bytes: usize,
    /// Emitted WGSL byte count.
    pub wgsl_bytes: usize,
    /// Deterministic shader digest.
    pub digest: u64,
    /// `true` when strict `naga` validation and all 3 backends passed.
    pub validation_ok: bool,
}

/// Consolidated report covering RTX 4090 Scene 7 (XPBD cloth) and Scene 8 (LSS hair).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuClothHairReport {
    /// Execution backend kind used (`live_hardware_gpu` on RTX 4090).
    pub backend_kind: ExecutionBackendKind,
    /// Reported adapter name (or fallback label when no adapter is available).
    pub adapter_name: String,
    /// Driver description reported by `wgpu`.
    pub driver_info: String,
    /// `true` when execution fell back to CPU because no GPU adapter was detected.
    pub skipped_no_adapter: bool,
    /// Strict `naga 30.0.2` summaries for both new compute shaders.
    pub shaders: Vec<ShaderCompileSummary>,
    /// Scene 7 XPBD cloth compute verification result.
    pub scene7_cloth: Scene7ClothResult,
    /// Scene 8 LSS hair strand compute verification result.
    pub scene8_hair: Scene8HairResult,
    /// Combined non-finite count across both scenes (must be `0`).
    pub total_non_finite_count: u32,
    /// Combined leaked arena bytes across both scenes (must be `0`).
    pub total_leaked_bytes: u64,
    /// Combined deterministic 64-bit FNV-1a digest.
    pub report_digest: u64,
    /// `true` when both shaders validated and both scenes passed with 0 NaN and 0 leaks.
    pub all_passed: bool,
}

fn summarize_shader(name: &str, source: &str) -> Result<ShaderCompileSummary, GpuClothHairError> {
    let report = validate_and_reflect_wgsl(name, source)?;
    let _spv = cross_compile_wgsl(name, source, ShaderTargetBackend::Spirv)?;
    let _msl = cross_compile_wgsl(name, source, ShaderTargetBackend::Msl)?;
    let _wgsl = cross_compile_wgsl(name, source, ShaderTargetBackend::Wgsl)?;
    Ok(ShaderCompileSummary {
        shader_name: report.shader_name,
        entry_points: report.entry_points,
        binding_count: report.bindings.len(),
        spirv_words: report.spirv_words,
        msl_bytes: report.msl_out_bytes,
        wgsl_bytes: report.wgsl_out_bytes,
        digest: report.digest,
        validation_ok: report.validation_ok,
    })
}

/// Run the full Scene 7 + Scene 8 showcase on a live GPU (or CPU fallback if no adapter exists).
pub fn try_run_gpu_cloth_hair_showcase() -> Result<GpuClothHairReport, GpuClothHairError> {
    let cloth_summary = summarize_shader(CLOTH_SHADER_NAME, XPBD_CLOTH_SOLVE_WGSL)?;
    let hair_summary = summarize_shader(HAIR_SHADER_NAME, LSS_HAIR_STRAND_STEP_WGSL)?;

    let (backend_kind, adapter_name, driver_info, skipped_no_adapter, scene7, scene8) =
        if let Some(ctx) = try_init_live_gpu() {
            let s7 = run_scene7_on_gpu(&ctx, SCENE7_FRAME_COUNT)?;
            let s8 = run_scene8_on_gpu(&ctx, SCENE8_FRAME_COUNT)?;
            (
                ctx.backend_kind,
                ctx.adapter_name,
                ctx.driver_info,
                false,
                s7,
                s8,
            )
        } else {
            let s7 = run_scene7_cpu_fallback(SCENE7_FRAME_COUNT)?;
            let s8 = run_scene8_cpu_fallback(SCENE8_FRAME_COUNT)?;
            (
                ExecutionBackendKind::HeadlessCiFallback,
                "cpu_fallback_no_adapter".to_owned(),
                "none".to_owned(),
                true,
                s7,
                s8,
            )
        };

    let total_non_finite_count = scene7
        .non_finite_count
        .saturating_add(scene8.non_finite_count);
    let total_leaked_bytes = scene7.leaked_bytes.saturating_add(scene8.leaked_bytes);
    let all_passed = cloth_summary.validation_ok
        && hair_summary.validation_ok
        && scene7.passed
        && scene8.passed
        && total_non_finite_count == 0
        && total_leaked_bytes == 0;

    let mut hash = FNV1A_OFFSET_BASIS_64;
    hash = fnv1a_64_update(hash, &cloth_summary.digest.to_le_bytes());
    hash = fnv1a_64_update(hash, &hair_summary.digest.to_le_bytes());
    hash = fnv1a_64_update(hash, &scene7.digest.to_le_bytes());
    hash = fnv1a_64_update(hash, &scene8.digest.to_le_bytes());
    hash = fnv1a_64_update(hash, &[u8::from(all_passed)]);

    Ok(GpuClothHairReport {
        backend_kind,
        adapter_name,
        driver_info,
        skipped_no_adapter,
        shaders: vec![cloth_summary, hair_summary],
        scene7_cloth: scene7,
        scene8_hair: scene8,
        total_non_finite_count,
        total_leaked_bytes,
        report_digest: hash,
        all_passed,
    })
}

/// Run the Scene 7 + Scene 8 showcase returning a [`GpuClothHairReport`].
#[must_use]
pub fn run_gpu_cloth_hair_showcase() -> GpuClothHairReport {
    match try_run_gpu_cloth_hair_showcase() {
        Ok(report) => report,
        Err(err) => {
            let s7 = Scene7ClothResult {
                scene_name: "scene7_xpbd_cloth_compute".to_owned(),
                backend_kind: ExecutionBackendKind::HeadlessCiFallback,
                adapter_name: format!("error: {err}"),
                grid_width: 0,
                grid_height: 0,
                vertex_count: 0,
                frame_count: 0,
                substeps_per_frame: 0,
                solve_iterations_per_substep: 0,
                max_cpu_parity_err: f32::INFINITY,
                max_constraint_error: f32::INFINITY,
                mean_constraint_error: f32::INFINITY,
                pinned_vertex_drift: f32::INFINITY,
                min_capsule_clearance: 0.0,
                non_finite_count: 1,
                diff_frame_psnr_db: 0.0,
                diff_frame_ssim: 0.0,
                leaked_bytes: 0,
                digest: 0,
                passed: false,
            };
            let s8 = Scene8HairResult {
                scene_name: "scene8_lss_hair_compute".to_owned(),
                backend_kind: ExecutionBackendKind::HeadlessCiFallback,
                adapter_name: format!("error: {err}"),
                strand_count: 0,
                nodes_per_strand: 0,
                total_nodes: 0,
                frame_count: 0,
                substeps_per_frame: 0,
                max_cpu_parity_err: f32::INFINITY,
                max_segment_length_error: f32::INFINITY,
                mean_segment_length_error: f32::INFINITY,
                min_scalp_clearance: 0.0,
                max_tangent_norm_err: f32::INFINITY,
                pinned_root_drift: f32::INFINITY,
                non_finite_count: 1,
                diff_frame_psnr_db: 0.0,
                diff_frame_ssim: 0.0,
                leaked_bytes: 0,
                digest: 0,
                passed: false,
            };
            GpuClothHairReport {
                backend_kind: ExecutionBackendKind::HeadlessCiFallback,
                adapter_name: format!("error: {err}"),
                driver_info: "error".to_owned(),
                skipped_no_adapter: true,
                shaders: Vec::new(),
                scene7_cloth: s7,
                scene8_hair: s8,
                total_non_finite_count: 2,
                total_leaked_bytes: 0,
                report_digest: 0,
                all_passed: false,
            }
        }
    }
}

/// Run the Scene 7 + Scene 8 showcase and serialize the report as pretty JSON.
pub fn run_gpu_cloth_hair_showcase_json() -> Result<String, GpuClothHairError> {
    let report = try_run_gpu_cloth_hair_showcase()?;
    Ok(serde_json::to_string_pretty(&report)?)
}

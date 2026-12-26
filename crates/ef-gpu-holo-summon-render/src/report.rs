//! Consolidated showcase report runner for RTX 4090 Scene 11.

use serde::{Deserialize, Serialize};

use crate::error::HoloSummonRenderError;
use crate::gpu_ctx::{GpuAdapterSummary, GpuInitMode, init_gpu_context};
use crate::scene11_holo_summon::{
    HoloSummonUniforms, SCENE11_DEFAULT_SIZE, Scene11HoloSummonResult, run_scene11_holo_summon,
};

/// Verification report emitted by the Scene 11 holographic summon + hosiery/foil showcase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuHoloSummonRenderReport {
    /// Adapter metadata (live GPU or `skipped_no_adapter` CPU fallback).
    pub adapter: GpuAdapterSummary,
    /// Scene 11 result (`None` only if execution returned an error).
    pub scene11_holo_summon: Option<Scene11HoloSummonResult>,
    /// Total count of non-finite pixels observed (must be `0`).
    pub total_nan_pixels: u64,
    /// Total leaked staging arena bytes observed (must be `0`).
    pub total_leaked_bytes: u64,
    /// `true` when Scene 11 passed parity, finiteness, coverage, non-triviality, and zero-leak checks.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest over adapter label and Scene 11 digest.
    pub report_digest: u64,
    /// Error detail if Scene 11 failed during execution.
    pub error_message: Option<String>,
}

fn compute_report_digest(
    adapter: &GpuAdapterSummary,
    s11: Option<&Scene11HoloSummonResult>,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };
    mix(&mut hash, adapter.backend_kind.label().as_bytes());
    if let Some(r) = s11 {
        mix(&mut hash, &r.shader_digest.to_le_bytes());
        mix(&mut hash, &r.digest.to_le_bytes());
    }
    hash
}

/// Run Scene 11 under the requested [`GpuInitMode`] and resolution.
#[must_use]
pub fn run_gpu_holo_summon_showcase_with_mode(
    mode: GpuInitMode,
    width: u32,
    height: u32,
) -> GpuHoloSummonRenderReport {
    let ctx = init_gpu_context(mode);
    let adapter = ctx.summary().clone();
    let uniforms = HoloSummonUniforms::canonical(width, height);

    let (scene11_holo_summon, error_message) = match run_scene11_holo_summon(&ctx, &uniforms) {
        Ok((res, _frame)) => (Some(res), None),
        Err(err) => (None, Some(format!("scene11: {err}"))),
    };

    let total_nan_pixels = scene11_holo_summon
        .as_ref()
        .map_or(0, |r| r.nan_pixel_count);
    let total_leaked_bytes = scene11_holo_summon.as_ref().map_or(0, |r| r.leaked_bytes);
    let all_passed = scene11_holo_summon.as_ref().is_some_and(|r| r.passed)
        && total_nan_pixels == 0
        && total_leaked_bytes == 0;
    let report_digest = compute_report_digest(&adapter, scene11_holo_summon.as_ref());

    GpuHoloSummonRenderReport {
        adapter,
        scene11_holo_summon,
        total_nan_pixels,
        total_leaked_bytes,
        all_passed,
        report_digest,
        error_message,
    }
}

/// Run the canonical 256×256 RTX 4090 Scene 11 showcase with automatic GPU/fallback selection.
#[must_use]
pub fn run_gpu_holo_summon_showcase() -> GpuHoloSummonRenderReport {
    run_gpu_holo_summon_showcase_with_mode(
        GpuInitMode::Auto,
        SCENE11_DEFAULT_SIZE,
        SCENE11_DEFAULT_SIZE,
    )
}

/// Run the canonical 256×256 Scene 11 showcase and serialize the report as pretty JSON.
pub fn run_gpu_holo_summon_showcase_json() -> Result<String, HoloSummonRenderError> {
    let report = run_gpu_holo_summon_showcase();
    Ok(serde_json::to_string_pretty(&report)?)
}

//! Consolidated showcase report runner for RTX 4090 Scenes 9 & 10.

use serde::{Deserialize, Serialize};

use crate::error::PathtraceTabletopError;
use crate::gpu_ctx::{GpuAdapterSummary, GpuInitMode, init_gpu_context};
use crate::scene9_tabletop::{
    SCENE9_DEFAULT_SIZE, Scene9TabletopResult, TabletopPathtraceUniforms, run_scene9_tabletop,
};
use crate::scene10_hosiery_ii::{
    HosieryOpticsIIUniforms, SCENE10_DEFAULT_SIZE, Scene10HosieryIIResult, run_scene10_hosiery_ii,
};

/// Combined verification report covering Scene 9 (path-traced tabletop card foil)
/// and Scene 10 (sheer/fishnet hosiery optics II over denier sweep).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuPathtraceTabletopReport {
    /// Adapter metadata (live GPU or `skipped_no_adapter` CPU fallback).
    pub adapter: GpuAdapterSummary,
    /// Optional Scene 9 result (`None` only if initialization failed unexpectedly).
    pub scene9_tabletop: Option<Scene9TabletopResult>,
    /// Optional Scene 10 result (`None` only if initialization failed unexpectedly).
    pub scene10_hosiery_ii: Option<Scene10HosieryIIResult>,
    /// Total count of non-finite pixels across both scenes (must be `0`).
    pub total_nan_pixels: u64,
    /// Total leaked staging arena bytes across both scenes (must be `0`).
    pub total_leaked_bytes: u64,
    /// `true` when both scenes passed parity, finiteness, non-triviality, and zero-leak checks.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest over adapter label and both scene digests.
    pub report_digest: u64,
    /// Error detail if either scene failed during execution.
    pub error_message: Option<String>,
}

fn compute_report_digest(
    adapter: &GpuAdapterSummary,
    s9: Option<&Scene9TabletopResult>,
    s10: Option<&Scene10HosieryIIResult>,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };
    mix(&mut hash, adapter.backend_kind.label().as_bytes());
    if let Some(r) = s9 {
        mix(&mut hash, &r.digest.to_le_bytes());
    }
    if let Some(r) = s10 {
        mix(&mut hash, &r.digest.to_le_bytes());
    }
    hash
}

/// Run both Scene 9 and Scene 10 under the requested [`GpuInitMode`] and resolution.
#[must_use]
pub fn run_gpu_pathtrace_tabletop_showcase_with_mode(
    mode: GpuInitMode,
    width: u32,
    height: u32,
) -> GpuPathtraceTabletopReport {
    let ctx = init_gpu_context(mode);
    let adapter = ctx.summary().clone();
    let u9 = TabletopPathtraceUniforms::canonical(width, height);
    let u10 = HosieryOpticsIIUniforms::canonical(width, height);

    let (s9, err9) = match run_scene9_tabletop(&ctx, &u9) {
        Ok((res, _)) => (Some(res), None),
        Err(err) => (None, Some(format!("scene9: {err}"))),
    };
    let (s10, err10) = match run_scene10_hosiery_ii(&ctx, &u10) {
        Ok((res, _)) => (Some(res), None),
        Err(err) => (None, Some(format!("scene10: {err}"))),
    };

    let total_nan_pixels = s9.as_ref().map_or(0, |r| r.nan_pixel_count)
        + s10.as_ref().map_or(0, |r| r.nan_pixel_count);
    let total_leaked_bytes =
        s9.as_ref().map_or(0, |r| r.leaked_bytes) + s10.as_ref().map_or(0, |r| r.leaked_bytes);
    let all_passed = s9.as_ref().is_some_and(|r| r.passed)
        && s10.as_ref().is_some_and(|r| r.passed)
        && total_nan_pixels == 0
        && total_leaked_bytes == 0;
    let error_message = match (err9, err10) {
        (None, None) => None,
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (Some(a), Some(b)) => Some(format!("{a}; {b}")),
    };
    let report_digest = compute_report_digest(&adapter, s9.as_ref(), s10.as_ref());

    GpuPathtraceTabletopReport {
        adapter,
        scene9_tabletop: s9,
        scene10_hosiery_ii: s10,
        total_nan_pixels,
        total_leaked_bytes,
        all_passed,
        report_digest,
        error_message,
    }
}

/// Run the canonical 256×256 RTX 4090 Scene 9 & 10 showcase with automatic GPU/fallback selection.
#[must_use]
pub fn run_gpu_pathtrace_tabletop_showcase() -> GpuPathtraceTabletopReport {
    run_gpu_pathtrace_tabletop_showcase_with_mode(
        GpuInitMode::Auto,
        SCENE9_DEFAULT_SIZE,
        SCENE10_DEFAULT_SIZE,
    )
}

/// Run the canonical 256×256 showcase and serialize the report as pretty JSON.
pub fn run_gpu_pathtrace_tabletop_showcase_json() -> Result<String, PathtraceTabletopError> {
    let report = run_gpu_pathtrace_tabletop_showcase();
    Ok(serde_json::to_string_pretty(&report)?)
}

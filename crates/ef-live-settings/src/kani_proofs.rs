//! Bounded zero-escape Kani formal-verification harnesses for `ef-live-settings`.
//!
//! All five proofs construct bounded symbolic inputs directly via integer
//! scaling and clamping with zero escape primitives.
//!
//! Proved invariants:
//! 1. VRAM total equals the exact sum of all 10 breakdown components (no overflow/underflow).
//! 2. Higher `render_scale` or `texture_quality` yields monotonically `>=` VRAM usage.
//! 3. `VramStatus` threshold classification (`Green`/`Yellow`/`Red`) is exhaustive and monotonic.
//! 4. `DisplayRevertGuard` reverts strictly at `remaining_s <= 0.0` and never drops `previous`.
//! 5. Estimated FPS is always finite, positive, and bounded in `[1.0, 500.0]`.

use crate::revert_timer::{DisplayRevertGuard, RevertEvent, RevertState};
use crate::settings::{GameSettingsV1, QualityTier};
use crate::vram_estimator::{
    HardwarePreset, HardwareProfile, MAX_ESTIMATED_FPS, MIN_ESTIMATED_FPS, VramStatus,
    classify_vram_status, compute_bounded_fps, compute_vram_segments_mb, estimate_vram,
};

/// Total number of `#[kani::proof]` harnesses declared in this module.
pub const LIVE_SETTINGS_KANI_HARNESS_COUNT: usize = 5;

/// Invariant 1 helper: `total_estimated_mb` equals the exact sum of all 10 segments.
#[must_use]
pub fn check_vram_sum_invariant(
    settings: &GameSettingsV1,
    available_mb: u64,
    is_discrete: bool,
) -> bool {
    let profile = HardwareProfile {
        gpu_name: "symbolic".to_string(),
        total_vram_mb: available_mb,
        os_reserved_mb: 0,
        has_hw_rt: true,
        is_discrete,
        cpu_threads: 8,
        measured_baseline_fps: 60.0,
        measured_cpu_ms: 8.0,
        measured_gpu_ms: 12.0,
    };
    let breakdown = estimate_vram(&profile, settings);
    let exact_sum = breakdown
        .textures_mb
        .checked_add(breakdown.render_targets_mb)
        .and_then(|v| v.checked_add(breakdown.shadows_mb))
        .and_then(|v| v.checked_add(breakdown.volumetric_fog_mb))
        .and_then(|v| v.checked_add(breakdown.raytracing_bvh_mb))
        .and_then(|v| v.checked_add(breakdown.hair_cloth_arenas_mb))
        .and_then(|v| v.checked_add(breakdown.weather_particles_mb))
        .and_then(|v| v.checked_add(breakdown.audio_buffers_mb))
        .and_then(|v| v.checked_add(breakdown.ui_atlas_mb))
        .and_then(|v| v.checked_add(breakdown.card_art_atlas_mb));
    exact_sum == Some(breakdown.total_estimated_mb)
        && breakdown.sum_segments() == breakdown.total_estimated_mb
        && breakdown.available_budget_mb == available_mb
}

/// Invariant 2 helper: increasing `render_scale` or `texture_quality` never decreases VRAM.
#[must_use]
pub fn check_vram_monotonic_scale_and_textures(
    scale_lo: f32,
    scale_hi: f32,
    tex_lo: QualityTier,
    tex_hi: QualityTier,
) -> bool {
    let mut a = GameSettingsV1::default();
    a.display.render_scale = scale_lo;
    a.graphics.texture_quality = tex_lo;

    let mut b = GameSettingsV1::default();
    b.display.render_scale = scale_hi;
    b.graphics.texture_quality = tex_hi;

    let sum_a: u64 = compute_vram_segments_mb(&a).into_iter().sum();
    let sum_b: u64 = compute_vram_segments_mb(&b).into_iter().sum();
    sum_b >= sum_a
}

/// Invariant 3 helper: `VramStatus` is exhaustive and monotonically non-decreasing in severity.
#[must_use]
pub fn check_vram_status_exhaustive_and_monotonic(
    est_lo: u64,
    est_hi: u64,
    available_mb: u64,
    is_discrete: bool,
) -> bool {
    let s_lo = classify_vram_status(est_lo, available_mb, is_discrete);
    let s_hi = classify_vram_status(est_hi, available_mb, is_discrete);
    let exhaustive_lo = matches!(
        s_lo,
        VramStatus::Green | VramStatus::Yellow | VramStatus::Red
    );
    let exhaustive_hi = matches!(
        s_hi,
        VramStatus::Green | VramStatus::Yellow | VramStatus::Red
    );
    let overflow_red = if est_hi > available_mb {
        s_hi == VramStatus::Red
    } else {
        true
    };
    exhaustive_lo && exhaustive_hi && overflow_red && (s_hi as u8) >= (s_lo as u8)
}

/// Invariant 4 helper: revert guard reverts strictly at `remaining_s <= 0.0` and preserves `previous`.
#[must_use]
pub fn check_revert_guard_strict_timeout(timeout_s: f32, dt1_s: f32, dt2_s: f32) -> bool {
    let prev = GameSettingsV1::from_preset(crate::settings::GraphicsPreset::High);
    let mut cand = prev.clone();
    cand.display.width = 1280;
    cand.display.height = 720;

    let mut guard = DisplayRevertGuard::with_timeout(timeout_s);
    guard.begin_change(prev.clone(), cand);

    let ev1 = guard.tick(dt1_s);
    if (!dt1_s.is_finite() || dt1_s < 0.0)
        && (ev1 != RevertEvent::InvalidDeltaTime || !guard.is_pending())
    {
        return false;
    }
    if let RevertState::Reverted { restored } = guard.state() {
        return *restored == prev && ev1 == RevertEvent::Reverted { restored: prev };
    }

    let before_rem = guard.remaining_seconds().unwrap_or(0.0);
    let ev2 = guard.tick(dt2_s);
    if !dt2_s.is_finite() || dt2_s < 0.0 {
        return ev2 == RevertEvent::InvalidDeltaTime && guard.is_pending();
    }
    if before_rem - dt2_s <= 0.0 {
        matches!(guard.state(), RevertState::Reverted { restored } if *restored == prev)
            && matches!(ev2, RevertEvent::Reverted { restored } if restored == prev)
    } else {
        guard.is_pending()
            && matches!(guard.state(), RevertState::PendingConfirmation { previous, remaining_s, .. } if *previous == prev && *remaining_s > 0.0)
    }
}

/// Invariant 5 helper: estimated FPS is always finite, positive, and bounded in `[1.0, 500.0]`.
#[must_use]
pub fn check_estimated_fps_bounds(cpu_ms: f32, gpu_ms: f32, thrash_mul: f32) -> bool {
    let fps = compute_bounded_fps(cpu_ms, gpu_ms, thrash_mul);
    fps.is_finite() && (MIN_ESTIMATED_FPS..=MAX_ESTIMATED_FPS).contains(&fps)
}

/// Convenience helper for mapping `0..=4` to [`QualityTier`].
#[must_use]
pub const fn quality_tier_from_u8(raw: u8) -> QualityTier {
    match raw % 5 {
        0 => QualityTier::Low,
        1 => QualityTier::Medium,
        2 => QualityTier::High,
        3 => QualityTier::Ultra,
        _ => QualityTier::Cinematic,
    }
}

/// Reference hardware profile helper for symbolic checks.
#[must_use]
pub fn symbolic_hardware_profile() -> HardwareProfile {
    HardwareProfile::from_preset(HardwarePreset::MidRange_8Gb)
}

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    fn verify_vram_sum_exact_no_overflow() {
        let mut settings = GameSettingsV1::default();
        settings.graphics.texture_quality = quality_tier_from_u8(kani::any::<u8>());
        settings.graphics.shadow_quality = quality_tier_from_u8(kani::any::<u8>());
        settings.display.render_scale = 0.5 + f32::from(kani::any::<u8>()) * (1.5 / 255.0);
        let available_mb = u64::from(kani::any::<u16>());
        let is_discrete = kani::any::<bool>();
        assert!(check_vram_sum_invariant(
            &settings,
            available_mb,
            is_discrete
        ));
    }

    #[kani::proof]
    fn verify_vram_monotonic_scale_and_textures() {
        let r_a = 0.5 + f32::from(kani::any::<u8>()) * (1.5 / 255.0);
        let r_b = 0.5 + f32::from(kani::any::<u8>()) * (1.5 / 255.0);
        let scale_lo = r_a.min(r_b);
        let scale_hi = r_a.max(r_b);

        let t_a = kani::any::<u8>() % 5;
        let t_b = kani::any::<u8>() % 5;
        let tex_lo = quality_tier_from_u8(t_a.min(t_b));
        let tex_hi = quality_tier_from_u8(t_a.max(t_b));

        assert!(check_vram_monotonic_scale_and_textures(
            scale_lo, scale_hi, tex_lo, tex_hi
        ));
    }

    #[kani::proof]
    fn verify_vram_status_exhaustive_and_monotonic() {
        let a = u64::from(kani::any::<u16>());
        let b = u64::from(kani::any::<u16>());
        let est_lo = a.min(b);
        let est_hi = a.max(b);
        let available_mb = u64::from(kani::any::<u16>());
        let is_discrete = kani::any::<bool>();
        assert!(check_vram_status_exhaustive_and_monotonic(
            est_lo,
            est_hi,
            available_mb,
            is_discrete
        ));
    }

    #[kani::proof]
    fn verify_revert_guard_strict_timeout_preserves_previous() {
        let timeout_s = 1.0 + f32::from(kani::any::<u8>()) * (29.0 / 255.0);
        let dt1 = f32::from(kani::any::<u8>()) * (20.0 / 255.0);
        let dt2 = f32::from(kani::any::<u8>()) * (20.0 / 255.0);
        assert!(check_revert_guard_strict_timeout(timeout_s, dt1, dt2));
    }

    #[kani::proof]
    fn verify_estimated_fps_finite_positive_bounded() {
        let cpu_ms = f32::from(kani::any::<u8>()) * (200.0 / 255.0);
        let gpu_ms = f32::from(kani::any::<u8>()) * (200.0 / 255.0);
        let thrash = 1.0 + f32::from(kani::any::<u8>()) * (10.0 / 255.0);
        assert!(check_estimated_fps_bounds(cpu_ms, gpu_ms, thrash));
    }
}

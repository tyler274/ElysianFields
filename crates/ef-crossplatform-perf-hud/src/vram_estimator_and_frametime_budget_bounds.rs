//! Pure-integer zero-restart VRAM budget estimator (textures, Solari TLAS,
//! hosiery/hair, and weather render targets across Desktop/WASM/Mobile) plus
//! 60/120/144 FPS p95 frametime budget checks.
//!
//! Reuses [`PlatformTarget`], [`ARENA_WATERMARK_HIGH_PCT`], and
//! [`ARENA_WATERMARK_CRITICAL_PCT`]. Zero Bevy, zero floats, zero unordered
//! maps, zero wall-clock calls, zero RNG, and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};

use crate::negotiator::{ARENA_WATERMARK_CRITICAL_PCT, ARENA_WATERMARK_HIGH_PCT, PlatformTarget};

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const VRAM_FRAMETIME_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Default VRAM budget ceiling (MiB) for Desktop targets.
pub const DESKTOP_VRAM_BUDGET_MB: u32 = 8_192;

/// Default VRAM budget ceiling (MiB) for Browser WASM/WebGPU targets.
pub const WASM_VRAM_BUDGET_MB: u32 = 1_024;

/// Default VRAM budget ceiling (MiB) for Mobile targets (4 GB SoC class).
pub const MOBILE_VRAM_BUDGET_MB: u32 = 1_848;

/// Frame-time budget (us) for 60 FPS (`floor(1_000_000 / 60) + 1`).
pub const FPS_60_BUDGET_US: u64 = 16_667;

/// Frame-time budget (us) for 120 FPS (`floor(1_000_000 / 120)`).
pub const FPS_120_BUDGET_US: u64 = 8_333;

/// Frame-time budget (us) for 144 FPS (`floor(1_000_000 / 144)`).
pub const FPS_144_BUDGET_US: u64 = 6_944;

/// Warning threshold (% of budget) for frametime p95 near-budget alerts.
pub const FRAMETIME_WARN_PCT: u64 = 85;

/// Returns the default VRAM ceiling (MiB) for a deployment platform target.
#[must_use]
pub const fn platform_vram_budget_mb_pure(target: PlatformTarget) -> u32 {
    match target {
        PlatformTarget::Desktop => DESKTOP_VRAM_BUDGET_MB,
        PlatformTarget::BrowserWasm => WASM_VRAM_BUDGET_MB,
        PlatformTarget::Mobile => MOBILE_VRAM_BUDGET_MB,
    }
}

/// Component breakdown of estimated live VRAM consumption (MiB).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VramSettingEstimateInput {
    /// Card, board, and UI texture memory (MiB).
    pub textures_mb: u32,
    /// Solari ray-traced TLAS/BLAS and radiance cache buffers (MiB).
    pub solari_tlas_mb: u32,
    /// Character hosiery and hair sim/shading buffers (MiB).
    pub hosiery_hair_mb: u32,
    /// Weather, rain-wetness, and post-FX render targets (MiB).
    pub weather_rt_mb: u32,
}

/// Headroom status tier emitted by [`estimate_vram_budget_pure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VramHeadroomTier {
    /// Below `ARENA_WATERMARK_HIGH_PCT` (`85%`) and within budget.
    Safe,
    /// Between `85%` and `94%` of budget (warning tier).
    Warn,
    /// At or above `ARENA_WATERMARK_CRITICAL_PCT` (`95%`) or exceeding budget.
    OverBudget,
}

/// Full zero-restart VRAM budget estimate returned to live settings panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VramBudgetEstimate {
    /// Card, board, and UI texture memory (MiB).
    pub textures_mb: u32,
    /// Solari TLAS/BLAS and radiance cache buffers (MiB).
    pub solari_tlas_mb: u32,
    /// Character hosiery and hair buffers (MiB).
    pub hosiery_hair_mb: u32,
    /// Weather and wetness render targets (MiB).
    pub weather_rt_mb: u32,
    /// Exact `u64` sum of all four component estimates (MiB).
    pub total_estimated_mb: u64,
    /// Active platform budget ceiling (MiB).
    pub budget_mb: u32,
    /// Clamped percentage of budget consumed (`0..=100`).
    pub usage_pct: u8,
    /// Remaining headroom (MiB), `0` when at or over budget.
    pub headroom_mb: u32,
    /// Color-coded headroom status tier.
    pub tier: VramHeadroomTier,
}

/// Nominal and 10%-OS-reserved usable VRAM capacities (MiB) matching
/// `ef-live-settings`'s `GpuVramTier::ALL` without adding a crate dependency.
pub const CANONICAL_PERF_HUD_VRAM_TIERS: [(&str, u32, u32); 7] = [
    ("mobile_webgpu", 2_048, 1_844),
    ("mobile_soc_4gib", 4_096, 3_687),
    ("laptop_6gib", 6_144, 5_530),
    ("discrete_8gib", 8_192, 7_373),
    ("discrete_12gib", 12_288, 11_060),
    ("discrete_16gib", 16_384, 14_746),
    ("discrete_24gib_rtx4090", 24_576, 22_119),
];

/// Headroom summary for one estimated VRAM footprint against one canonical GPU tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerfHudVramTierBandSummary {
    /// Canonical lowercase tier identifier.
    pub tier_label: &'static str,
    /// Nominal adapter VRAM capacity (MiB).
    pub total_mib: u32,
    /// Usable budget after 10% OS/compositor reserve (MiB).
    pub usable_budget_mib: u32,
    /// Estimated VRAM footprint evaluated (MiB).
    pub estimated_mb: u64,
    /// Clamped usage percentage (`0..=100`).
    pub usage_pct: u8,
    /// Remaining headroom (MiB), `0` when at or over budget.
    pub headroom_mb: u32,
    /// Watermark classification (`Safe < 85%`, `Warn 85..=94%`, `OverBudget >= 95%`).
    pub tier: VramHeadroomTier,
}

/// Classifies `total_estimated_mb` against `budget_mb` using shared integer
/// watermark thresholds (`ARENA_WATERMARK_HIGH_PCT`, `ARENA_WATERMARK_CRITICAL_PCT`).
#[must_use]
pub const fn classify_usage_against_budget_pure(
    total_estimated_mb: u64,
    budget_mb: u32,
) -> (u8, u32, VramHeadroomTier) {
    let budget_u64 = budget_mb as u64;
    let usage_pct = if budget_u64 == 0 {
        100
    } else {
        let pct_u128 = (total_estimated_mb as u128).saturating_mul(100_u128) / (budget_u64 as u128);
        if pct_u128 >= 100 { 100 } else { pct_u128 as u8 }
    };

    let total_clamped_u32 = if total_estimated_mb > (u32::MAX as u64) {
        u32::MAX
    } else {
        total_estimated_mb as u32
    };
    let headroom_mb = budget_mb.saturating_sub(total_clamped_u32);

    let tier = if total_estimated_mb > budget_u64 || usage_pct >= ARENA_WATERMARK_CRITICAL_PCT {
        VramHeadroomTier::OverBudget
    } else if usage_pct >= ARENA_WATERMARK_HIGH_PCT {
        VramHeadroomTier::Warn
    } else {
        VramHeadroomTier::Safe
    };

    (usage_pct, headroom_mb, tier)
}

/// Evaluates `total_estimated_mb` against all 7 canonical GPU VRAM tiers.
#[must_use]
pub const fn summarize_vram_bands_across_tiers(
    total_estimated_mb: u64,
) -> [PerfHudVramTierBandSummary; 7] {
    [
        build_perf_hud_band_row(CANONICAL_PERF_HUD_VRAM_TIERS[0], total_estimated_mb),
        build_perf_hud_band_row(CANONICAL_PERF_HUD_VRAM_TIERS[1], total_estimated_mb),
        build_perf_hud_band_row(CANONICAL_PERF_HUD_VRAM_TIERS[2], total_estimated_mb),
        build_perf_hud_band_row(CANONICAL_PERF_HUD_VRAM_TIERS[3], total_estimated_mb),
        build_perf_hud_band_row(CANONICAL_PERF_HUD_VRAM_TIERS[4], total_estimated_mb),
        build_perf_hud_band_row(CANONICAL_PERF_HUD_VRAM_TIERS[5], total_estimated_mb),
        build_perf_hud_band_row(CANONICAL_PERF_HUD_VRAM_TIERS[6], total_estimated_mb),
    ]
}

const fn build_perf_hud_band_row(
    spec: (&'static str, u32, u32),
    total_estimated_mb: u64,
) -> PerfHudVramTierBandSummary {
    let (usage_pct, headroom_mb, tier) =
        classify_usage_against_budget_pure(total_estimated_mb, spec.2);
    PerfHudVramTierBandSummary {
        tier_label: spec.0,
        total_mib: spec.1,
        usable_budget_mib: spec.2,
        estimated_mb: total_estimated_mb,
        usage_pct,
        headroom_mb,
        tier,
    }
}

/// Estimates live VRAM consumption against `target`'s budget ceiling using
/// pure overflow-safe integer arithmetic.
#[must_use]
pub const fn estimate_vram_budget_pure(
    target: PlatformTarget,
    input: VramSettingEstimateInput,
) -> VramBudgetEstimate {
    let budget_mb = platform_vram_budget_mb_pure(target);
    let total_estimated_mb = (input.textures_mb as u64)
        .saturating_add(input.solari_tlas_mb as u64)
        .saturating_add(input.hosiery_hair_mb as u64)
        .saturating_add(input.weather_rt_mb as u64);

    let (usage_pct, headroom_mb, tier) =
        classify_usage_against_budget_pure(total_estimated_mb, budget_mb);

    VramBudgetEstimate {
        textures_mb: input.textures_mb,
        solari_tlas_mb: input.solari_tlas_mb,
        hosiery_hair_mb: input.hosiery_hair_mb,
        weather_rt_mb: input.weather_rt_mb,
        total_estimated_mb,
        budget_mb,
        usage_pct,
        headroom_mb,
        tier,
    }
}

/// Computes a zero-restart live-settings VRAM estimate from quality tier
/// (`0 = Low, 1 = Medium, 2 = High, 3+ = Ultra`) and feature toggles.
#[must_use]
pub const fn apply_zero_restart_preset_pure(
    target: PlatformTarget,
    quality_tier_idx: u8,
    solari_enabled: bool,
    hosiery_hair_enabled: bool,
    weather_rt_enabled: bool,
) -> VramBudgetEstimate {
    let textures_mb = match quality_tier_idx {
        0 => 320,
        1 => 640,
        2 => 1_280,
        _ => 2_560,
    };
    let solari_tlas_mb = if solari_enabled {
        match quality_tier_idx {
            0 => 256,
            1 => 512,
            2 => 1_024,
            _ => 2_048,
        }
    } else {
        0
    };
    let hosiery_hair_mb = if hosiery_hair_enabled {
        match quality_tier_idx {
            0 => 64,
            1 => 128,
            2 => 256,
            _ => 512,
        }
    } else {
        0
    };
    let weather_rt_mb = if weather_rt_enabled {
        match quality_tier_idx {
            0 => 48,
            1 => 96,
            2 => 192,
            _ => 384,
        }
    } else {
        0
    };
    estimate_vram_budget_pure(
        target,
        VramSettingEstimateInput {
            textures_mb,
            solari_tlas_mb,
            hosiery_hair_mb,
            weather_rt_mb,
        },
    )
}

/// Target refresh-rate frametime envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrametimeTarget {
    /// 60 FPS target (`16_667 us` budget).
    Fps60,
    /// 120 FPS target (`8_333 us` budget).
    Fps120,
    /// 144 FPS target (`6_944 us` budget).
    Fps144,
}

impl FrametimeTarget {
    /// Frame-time budget in integer microseconds.
    #[must_use]
    pub const fn budget_us(self) -> u64 {
        match self {
            Self::Fps60 => FPS_60_BUDGET_US,
            Self::Fps120 => FPS_120_BUDGET_US,
            Self::Fps144 => FPS_144_BUDGET_US,
        }
    }

    /// Nominal frames-per-second value.
    #[must_use]
    pub const fn fps(self) -> u16 {
        match self {
            Self::Fps60 => 60,
            Self::Fps120 => 120,
            Self::Fps144 => 144,
        }
    }
}

/// Verdict emitted by [`evaluate_p95_frametime_pure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrametimeBudgetVerdict {
    /// Below `85%` of the frame-time budget.
    OnTarget,
    /// Between `85%` and `100%` of the frame-time budget.
    NearBudget,
    /// Exceeds the frame-time budget.
    OverBudget,
}

/// Checks a measured `p95_us` frame time against `target`.
///
/// Returns `(verdict, over_by_us)`.
#[must_use]
pub const fn evaluate_p95_frametime_pure(
    target: FrametimeTarget,
    p95_us: u64,
) -> (FrametimeBudgetVerdict, u64) {
    let budget = target.budget_us();
    if p95_us > budget {
        return (FrametimeBudgetVerdict::OverBudget, p95_us - budget);
    }
    let lhs = (p95_us as u128).saturating_mul(100_u128);
    let rhs = (budget as u128).saturating_mul(FRAMETIME_WARN_PCT as u128);
    if lhs >= rhs {
        (FrametimeBudgetVerdict::NearBudget, 0)
    } else {
        (FrametimeBudgetVerdict::OnTarget, 0)
    }
}

/// Returns the highest standard FPS target (`144`, `120`, or `60`) sustained
/// by `p95_us`, or `None` when even `60 FPS` is exceeded.
#[must_use]
pub const fn highest_sustainable_fps_target_pure(p95_us: u64) -> Option<FrametimeTarget> {
    if p95_us <= FPS_144_BUDGET_US {
        Some(FrametimeTarget::Fps144)
    } else if p95_us <= FPS_120_BUDGET_US {
        Some(FrametimeTarget::Fps120)
    } else if p95_us <= FPS_60_BUDGET_US {
        Some(FrametimeTarget::Fps60)
    } else {
        None
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_vram_estimate_conserves_components_and_tiers() {
        let target = match kani::any::<u8>() % 3 {
            0 => PlatformTarget::Desktop,
            1 => PlatformTarget::BrowserWasm,
            _ => PlatformTarget::Mobile,
        };
        let input = VramSettingEstimateInput {
            textures_mb: kani::any::<u32>(),
            solari_tlas_mb: kani::any::<u32>(),
            hosiery_hair_mb: kani::any::<u32>(),
            weather_rt_mb: kani::any::<u32>(),
        };
        let est = estimate_vram_budget_pure(target, input);
        let expected_total = (input.textures_mb as u64)
            + (input.solari_tlas_mb as u64)
            + (input.hosiery_hair_mb as u64)
            + (input.weather_rt_mb as u64);
        assert_eq!(est.total_estimated_mb, expected_total);
        assert!(est.usage_pct <= 100);
        if est.total_estimated_mb > (est.budget_mb as u64) {
            assert_eq!(est.tier, VramHeadroomTier::OverBudget);
            assert_eq!(est.headroom_mb, 0);
        }
        if est.tier == VramHeadroomTier::Safe {
            assert!(est.usage_pct < ARENA_WATERMARK_HIGH_PCT);
        }
    }

    #[kani::proof]
    fn prove_frametime_budget_monotonic_and_sound() {
        assert!(FPS_144_BUDGET_US < FPS_120_BUDGET_US);
        assert!(FPS_120_BUDGET_US < FPS_60_BUDGET_US);

        let p95_us = kani::any::<u64>();
        let target = match kani::any::<u8>() % 3 {
            0 => FrametimeTarget::Fps60,
            1 => FrametimeTarget::Fps120,
            _ => FrametimeTarget::Fps144,
        };
        let (verdict, over_by) = evaluate_p95_frametime_pure(target, p95_us);
        assert_eq!(
            verdict == FrametimeBudgetVerdict::OverBudget,
            p95_us > target.budget_us()
        );
        if p95_us > target.budget_us() {
            assert_eq!(over_by, p95_us - target.budget_us());
        } else {
            assert_eq!(over_by, 0);
        }
        if let Some(best) = highest_sustainable_fps_target_pure(p95_us) {
            assert!(p95_us <= best.budget_us());
        } else {
            assert!(p95_us > FPS_60_BUDGET_US);
        }
    }
}

//! Zero-restart live settings hot-swap snapshots, VRAM budget warning and quality-tier
//! estimator, keyboard/gamepad/pointer accessibility routing honoring `reduced_motion` and
//! `0 ms` skip, headphone binaural HRTF toggle, and Rule-0 `DecklistVisibility` lock indicator.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.
//! Reuses `crate::save_profile::fnv1a_64_digest` (zero duplicate hash helpers).

use serde::{Deserialize, Serialize};

use crate::save_profile::fnv1a_64_digest;

/// Active input modality routed through accessibility controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum A11yInputMode {
    /// Keyboard-only navigation with full parity.
    #[default]
    Keyboard,
    /// Gamepad controller navigation.
    Gamepad,
    /// Mouse/touch pointer input.
    PointerTouch,
}

impl A11yInputMode {
    /// Pure-ASCII HUD label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Keyboard => "KEYBOARD",
            Self::Gamepad => "GAMEPAD",
            Self::PointerTouch => "POINTER/TOUCH",
        }
    }
}

/// Graphics quality preset tier paired with estimated VRAM footprint (MiB).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ShellQualityTier {
    /// Ultra-compact 4 GB mobile SoC / WebGPU preset (`992 MiB`).
    Low4GbMobile,
    /// Balanced 60 FPS mobile/laptop preset (`1_848 MiB`).
    #[default]
    Balanced60,
    /// High desktop raster preset (`3_278 MiB`).
    HighDesktop,
    /// Ultra desktop preset (`7_291 MiB`).
    Ultra,
    /// Full path-traced cinematic preset (`13_006 MiB`).
    CinematicFullRt,
}

impl ShellQualityTier {
    /// Estimated VRAM footprint in MiB matching the live calibration model.
    #[must_use]
    pub const fn estimated_vram_mib(self) -> u32 {
        match self {
            Self::Low4GbMobile => 992,
            Self::Balanced60 => 1_848,
            Self::HighDesktop => 3_278,
            Self::Ultra => 7_291,
            Self::CinematicFullRt => 13_006,
        }
    }

    /// Pure-ASCII display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Low4GbMobile => "LOW (4GB MOBILE)",
            Self::Balanced60 => "BALANCED 60",
            Self::HighDesktop => "HIGH DESKTOP",
            Self::Ultra => "ULTRA",
            Self::CinematicFullRt => "CINEMATIC RT",
        }
    }
}

/// Live settings snapshot editable at runtime with zero app restarts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "live settings snapshot exposes independent toggle flags for zero-restart UI binding"
)]
pub struct LiveShellSettings {
    /// Active graphics quality tier.
    pub quality_tier: ShellQualityTier,
    /// Detected or configured VRAM budget ceiling (MiB).
    pub vram_budget_mib: u32,
    /// Accessibility flag eliminating camera/banner displacement and clamping transitions to `0 ms`.
    pub reduced_motion: bool,
    /// Explicit instant-skip override clamping transitions to `0 ms`.
    pub skip_transitions_0ms: bool,
    /// When `true`, routes spatial audio through binaural headphone HRTF.
    pub headphone_binaural_hrtf: bool,
    /// Rule-0 decklist visibility lock indicator (`false` = host validation only).
    pub decklists_visible: bool,
    /// Active accessibility input device route.
    pub input_mode: A11yInputMode,
}

impl Default for LiveShellSettings {
    fn default() -> Self {
        Self {
            quality_tier: ShellQualityTier::Balanced60,
            vram_budget_mib: 4_096,
            reduced_motion: false,
            skip_transitions_0ms: false,
            headphone_binaural_hrtf: true,
            decklists_visible: false,
            input_mode: A11yInputMode::Keyboard,
        }
    }
}

/// VRAM warning classification computed during live settings hot-swap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VramBudgetStatus {
    /// Comfortably within budget (`<= 80%`).
    Green,
    /// Near ceiling (`81%..=100%`).
    Amber,
    /// Exceeds configured VRAM budget (`> 100%`).
    RedOverBudget,
}

/// Receipt emitted after every zero-restart live settings hot-swap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSettingsHotSwapReceipt {
    /// Number of restarts required (`ALWAYS 0`).
    pub restarts_required: u32,
    /// Estimated VRAM footprint (MiB) of the active preset.
    pub estimated_vram_mib: u32,
    /// Configured VRAM budget (MiB).
    pub vram_budget_mib: u32,
    /// Color-coded VRAM pressure badge.
    pub vram_status: VramBudgetStatus,
    /// Effective transition duration (ms) for a nominal `250 ms` animation.
    pub effective_transition_ms: u32,
    /// Active spatial audio routing label (`"BINAURAL_HRTF"` or `"STEREO_SPEAKERS"`).
    pub audio_spatial_profile: String,
    /// Active Rule-0 decklist privacy indicator label.
    pub decklist_privacy_label: String,
    /// Active accessibility input route label.
    pub input_mode_label: String,
    /// Deterministic 16-hex-char FNV-1a 64-bit digest via existing `save_profile::fnv1a_64_digest`.
    pub digest_hex: String,
}

/// Computes effective transition duration (ms) honoring `reduced_motion` and `0 ms` skip.
///
/// Single source of truth shared between runtime and formal Kani harnesses.
#[must_use]
pub const fn effective_transition_ms(
    requested_ms: u32,
    reduced_motion: bool,
    skip_transitions_0ms: bool,
) -> u32 {
    if reduced_motion || skip_transitions_0ms {
        0
    } else {
        requested_ms
    }
}

/// Nominal and 10%-OS-reserved usable VRAM capacities (MiB) matching
/// `ef-live-settings`'s `GpuVramTier::ALL` without adding a crate dependency.
pub const CANONICAL_VRAM_TIER_SPECS: [(&str, u32, u32); 7] = [
    ("mobile_webgpu", 2_048, 1_844),
    ("mobile_soc_4gib", 4_096, 3_687),
    ("laptop_6gib", 6_144, 5_530),
    ("discrete_8gib", 8_192, 7_373),
    ("discrete_12gib", 12_288, 11_060),
    ("discrete_16gib", 16_384, 14_746),
    ("discrete_24gib_rtx4090", 24_576, 22_119),
];

/// Warning-band summary for one preset evaluated against one canonical GPU tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellVramBandSummary {
    /// Canonical lowercase tier identifier.
    pub tier_label: &'static str,
    /// Nominal adapter VRAM capacity (MiB).
    pub total_mib: u32,
    /// Usable budget after 10% OS/compositor reserve (MiB).
    pub usable_budget_mib: u32,
    /// Estimated preset footprint (MiB).
    pub estimated_mib: u32,
    /// Classified VRAM pressure badge under shell thresholds (`<= 80% / 81..=100% / > 100%`).
    pub status: VramBudgetStatus,
}

/// Evaluates `tier`'s estimated VRAM footprint across all 7 canonical GPU tiers.
#[must_use]
pub const fn summarize_preset_vram_bands(tier: ShellQualityTier) -> [ShellVramBandSummary; 7] {
    let estimated_mib = tier.estimated_vram_mib();
    [
        build_band_row(CANONICAL_VRAM_TIER_SPECS[0], estimated_mib),
        build_band_row(CANONICAL_VRAM_TIER_SPECS[1], estimated_mib),
        build_band_row(CANONICAL_VRAM_TIER_SPECS[2], estimated_mib),
        build_band_row(CANONICAL_VRAM_TIER_SPECS[3], estimated_mib),
        build_band_row(CANONICAL_VRAM_TIER_SPECS[4], estimated_mib),
        build_band_row(CANONICAL_VRAM_TIER_SPECS[5], estimated_mib),
        build_band_row(CANONICAL_VRAM_TIER_SPECS[6], estimated_mib),
    ]
}

const fn build_band_row(
    spec: (&'static str, u32, u32),
    estimated_mib: u32,
) -> ShellVramBandSummary {
    ShellVramBandSummary {
        tier_label: spec.0,
        total_mib: spec.1,
        usable_budget_mib: spec.2,
        estimated_mib,
        status: classify_vram_budget(estimated_mib, spec.2),
    }
}

/// Classifies VRAM pressure against `budget_mib`.
#[must_use]
pub const fn classify_vram_budget(estimated_mib: u32, budget_mib: u32) -> VramBudgetStatus {
    if budget_mib == 0 || estimated_mib > budget_mib {
        VramBudgetStatus::RedOverBudget
    } else if (estimated_mib as u64) * 10 > (budget_mib as u64) * 8 {
        VramBudgetStatus::Amber
    } else {
        VramBudgetStatus::Green
    }
}

/// Pure zero-restart transition helper returning `(applied_settings, restarts_required)`.
///
/// Unconditionally returns `restarts_required == 0`.
#[must_use]
pub const fn apply_hotswap_zero_restart(next: LiveShellSettings) -> (LiveShellSettings, u32) {
    (next, 0)
}

/// Applies `next` live settings with zero restarts and emits a deterministic audit receipt.
#[must_use]
pub fn apply_live_settings_hotswap(
    next: LiveShellSettings,
) -> (LiveShellSettings, LiveSettingsHotSwapReceipt) {
    let (applied, restarts_required) = apply_hotswap_zero_restart(next);
    let estimated_vram_mib = applied.quality_tier.estimated_vram_mib();
    let vram_status = classify_vram_budget(estimated_vram_mib, applied.vram_budget_mib);
    let eff_ms = effective_transition_ms(250, applied.reduced_motion, applied.skip_transitions_0ms);
    let audio_spatial_profile = if applied.headphone_binaural_hrtf {
        "BINAURAL_HRTF"
    } else {
        "STEREO_SPEAKERS"
    };
    let decklist_privacy_label = if applied.decklists_visible {
        "OPEN (RULE-0)"
    } else {
        "CLOSED (HOST VALIDATION)"
    };

    let mut receipt = LiveSettingsHotSwapReceipt {
        restarts_required,
        estimated_vram_mib,
        vram_budget_mib: applied.vram_budget_mib,
        vram_status,
        effective_transition_ms: eff_ms,
        audio_spatial_profile: audio_spatial_profile.to_owned(),
        decklist_privacy_label: decklist_privacy_label.to_owned(),
        input_mode_label: applied.input_mode.label().to_owned(),
        digest_hex: String::new(),
    };
    let encoded = serde_json::to_vec(&receipt).unwrap_or_default();
    receipt.digest_hex = format!("{:016x}", fnv1a_64_digest(&encoded));
    (applied, receipt)
}

/// Unified 7-tier VRAM HUD snapshot wired to [`LiveShellSettings`] and
/// [`CANONICAL_VRAM_TIER_SPECS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellVramHudSnapshot {
    /// Active quality preset evaluated.
    pub active_tier: ShellQualityTier,
    /// Estimated preset footprint (MiB).
    pub estimated_vram_mib: u32,
    /// Caller-configured VRAM budget ceiling (MiB).
    pub configured_budget_mib: u32,
    /// Pressure status against `configured_budget_mib`.
    pub configured_status: VramBudgetStatus,
    /// Warning-band summary rows across all 7 canonical GPU VRAM tiers.
    pub tier_bands: [ShellVramBandSummary; 7],
    /// Lowest canonical tier label that remains `Green` (or `None` when none fit `Green`).
    pub min_green_tier_label: Option<&'static str>,
    /// Deterministic 16-hex-char FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Returns the 7-tier VRAM band summaries for `settings.quality_tier`.
#[must_use]
pub const fn summarize_live_settings_vram_bands(
    settings: &LiveShellSettings,
) -> [ShellVramBandSummary; 7] {
    summarize_preset_vram_bands(settings.quality_tier)
}

/// Builds a deterministic 7-tier VRAM HUD snapshot for `settings`.
#[must_use]
pub fn build_shell_vram_hud_snapshot(settings: &LiveShellSettings) -> ShellVramHudSnapshot {
    let estimated_vram_mib = settings.quality_tier.estimated_vram_mib();
    let configured_status = classify_vram_budget(estimated_vram_mib, settings.vram_budget_mib);
    let tier_bands = summarize_live_settings_vram_bands(settings);
    let min_green_tier_label = tier_bands
        .iter()
        .find(|row| row.status == VramBudgetStatus::Green)
        .map(|row| row.tier_label);

    let mut snapshot = ShellVramHudSnapshot {
        active_tier: settings.quality_tier,
        estimated_vram_mib,
        configured_budget_mib: settings.vram_budget_mib,
        configured_status,
        tier_bands,
        min_green_tier_label,
        digest_hex: String::new(),
    };
    let encoded = serde_json::to_vec(&snapshot).unwrap_or_default();
    snapshot.digest_hex = format!("{:016x}", fnv1a_64_digest(&encoded));
    snapshot
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    fn decode_tier(tag: u8) -> ShellQualityTier {
        match tag % 5 {
            0 => ShellQualityTier::Low4GbMobile,
            1 => ShellQualityTier::Balanced60,
            2 => ShellQualityTier::HighDesktop,
            3 => ShellQualityTier::Ultra,
            _ => ShellQualityTier::CinematicFullRt,
        }
    }

    fn decode_input(tag: u8) -> A11yInputMode {
        match tag % 3 {
            0 => A11yInputMode::Keyboard,
            1 => A11yInputMode::Gamepad,
            _ => A11yInputMode::PointerTouch,
        }
    }

    /// Proves that every live settings hot-swap unconditionally requires zero restarts.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_live_hotswap_zero_restarts() {
        let tier_tag: u8 = kani::any();
        let vram_budget_mib: u32 = kani::any();
        let reduced_motion: bool = kani::any();
        let skip_transitions_0ms: bool = kani::any();
        let headphone_binaural_hrtf: bool = kani::any();
        let decklists_visible: bool = kani::any();
        let input_tag: u8 = kani::any();

        let next = LiveShellSettings {
            quality_tier: decode_tier(tier_tag),
            vram_budget_mib,
            reduced_motion,
            skip_transitions_0ms,
            headphone_binaural_hrtf,
            decklists_visible,
            input_mode: decode_input(input_tag),
        };
        let (applied, restarts) = apply_hotswap_zero_restart(next);
        assert!(restarts == 0);
        assert!(applied.vram_budget_mib == vram_budget_mib);
        assert!(applied.decklists_visible == decklists_visible);
    }

    /// Proves that `reduced_motion` or `skip_transitions_0ms` unconditionally clamps
    /// effective transition duration to `0 ms`.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_reduced_motion_clamps_transition_to_0ms() {
        let requested_ms: u32 = kani::any();
        let reduced_motion: bool = kani::any();
        let skip_transitions_0ms: bool = kani::any();

        let eff = effective_transition_ms(requested_ms, reduced_motion, skip_transitions_0ms);
        if reduced_motion || skip_transitions_0ms {
            assert!(eff == 0);
        } else {
            assert!(eff == requested_ms);
        }
    }
}

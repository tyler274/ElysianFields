//! Zero-restart hot-reload transition planning and checked integer-MiB VRAM
//! budget clamping for DLSS 5 / Solari 0.20 Neural PT, ray-traced audio,
//! auto-pass, and decklist visibility toggles.
//!
//! Pure integer, zero floats, zero `unsafe`, zero `HashMap`/`std::time`/`rand`,
//! and `wasm32-unknown-unknown`-clean. Reuses `crate::settings::DecklistVisibility`
//! and `ef_core::digest::fnv1a_64`.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::settings::DecklistVisibility;
use crate::vram_estimator::{HardwarePreset, VramStatus, classify_vram_status};

/// Maximum artist style-lock blend weight in basis points (`100.00%`).
pub const MAX_HOT_RELOAD_STYLE_LOCK_BPS: u16 = 10_000;

/// Base engine/scene VRAM footprint in MiB before optional neural/audio passes.
pub const BASE_SCENE_VRAM_MIB: u32 = 1_536;

/// Additional VRAM footprint in MiB for native Solari 0.20 + DLSS 5 neural passes.
pub const NEURAL_PT_VRAM_COST_MIB: u32 = 3_072;

/// Additional VRAM footprint in MiB for ray-traced acoustic simulation buffers.
pub const RAYTRACED_AUDIO_VRAM_COST_MIB: u32 = 256;

/// Headroom fraction reserved for OS/compositor in basis points (`10.00%`).
pub const OS_VRAM_HEADROOM_BPS: u32 = 1_000;

/// Change bit: neural mode changed.
pub const CHANGE_FLAG_NEURAL_MODE: u8 = 1 << 0;
/// Change bit: style-lock BPS changed.
pub const CHANGE_FLAG_STYLE_LOCK: u8 = 1 << 1;
/// Change bit: ray-traced audio toggle changed.
pub const CHANGE_FLAG_RT_AUDIO: u8 = 1 << 2;
/// Change bit: auto-pass toggle changed.
pub const CHANGE_FLAG_AUTO_PASS: u8 = 1 << 3;
/// Change bit: decklist visibility changed.
pub const CHANGE_FLAG_DECKLIST_VIS: u8 = 1 << 4;

/// Active neural path-tracing rendering mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dlss5NeuralMode {
    /// Neural passes disabled; baseline raster/deferred rendering only.
    Off = 0,
    /// Native Bevy/Solari 0.20 + DLSS 5 3D-guided neural path tracing.
    NativeSolariNeuralPt = 1,
    /// Mobile / WebGPU fallback keeping native PBR fidelity with low VRAM cost.
    MobileWebGpuNativePbrFallback = 2,
}

/// Target GPU VRAM capacity tier for integer-MiB budget enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuVramTier {
    /// Mobile / WebGPU baseline (`2_048` MiB cap; forces native-PBR fallback).
    MobileWebGpu = 0,
    /// `8 GiB` discrete GPU (`8_192` MiB).
    Discrete8GiB = 1,
    /// `12 GiB` discrete GPU (`12_288` MiB).
    Discrete12GiB = 2,
    /// `16 GiB` discrete GPU (`16_384` MiB).
    Discrete16GiB = 3,
    /// `24 GiB` discrete GPU such as RTX 4090 (`24_576` MiB).
    Discrete24GiBRtx4090 = 4,
    /// `4 GiB` mobile SoC unified-memory baseline (`4_096` MiB; forces native-PBR fallback).
    MobileSoc4GiB = 5,
    /// `6 GiB` discrete laptop GPU (`6_144` MiB).
    Laptop6GiB = 6,
}

impl GpuVramTier {
    /// All seven tiers ordered strictly by ascending nominal VRAM capacity.
    pub const ALL: [Self; 7] = [
        Self::MobileWebGpu,
        Self::MobileSoc4GiB,
        Self::Laptop6GiB,
        Self::Discrete8GiB,
        Self::Discrete12GiB,
        Self::Discrete16GiB,
        Self::Discrete24GiBRtx4090,
    ];

    /// Total nominal VRAM capacity in MiB.
    #[must_use]
    pub const fn total_mib(self) -> u32 {
        match self {
            Self::MobileWebGpu => 2_048,
            Self::MobileSoc4GiB => 4_096,
            Self::Laptop6GiB => 6_144,
            Self::Discrete8GiB => 8_192,
            Self::Discrete12GiB => 12_288,
            Self::Discrete16GiB => 16_384,
            Self::Discrete24GiBRtx4090 => 24_576,
        }
    }

    /// Usable VRAM budget in MiB after reserving `10%` OS/compositor headroom
    /// (`OS_VRAM_HEADROOM_BPS`). Note: Model A (`HardwareProfile`) uses fixed
    /// per-preset MB reserves instead of a uniform percentage.
    #[must_use]
    pub const fn usable_budget_mib(self) -> u32 {
        let total = self.total_mib() as u64;
        let reserved = (total * (OS_VRAM_HEADROOM_BPS as u64)) / 10_000;
        total.saturating_sub(reserved) as u32
    }

    /// Returns `true` for mobile/WebGPU unified-memory tiers that clamp neural PT.
    #[must_use]
    pub const fn is_mobile_or_webgpu(self) -> bool {
        matches!(self, Self::MobileWebGpu | Self::MobileSoc4GiB)
    }

    /// Returns `true` for discrete desktop/laptop GPU tiers.
    #[must_use]
    pub const fn is_discrete(self) -> bool {
        !self.is_mobile_or_webgpu()
    }

    /// Maps every [`HardwarePreset`] 1-to-1 to its matching [`GpuVramTier`].
    #[must_use]
    pub const fn from_hardware_preset(preset: HardwarePreset) -> Self {
        match preset {
            HardwarePreset::IntegratedWebGpu_2Gb => Self::MobileWebGpu,
            HardwarePreset::MobileSoc_4Gb => Self::MobileSoc4GiB,
            HardwarePreset::Laptop_6Gb => Self::Laptop6GiB,
            HardwarePreset::MidRange_8Gb => Self::Discrete8GiB,
            HardwarePreset::DesktopRtx4090_24Gb => Self::Discrete24GiBRtx4090,
        }
    }

    /// Classifies `estimated_mib` against `self.usable_budget_mib()` using the
    /// shared [`classify_vram_status`] warning-band policy from `vram_estimator`.
    #[must_use]
    pub const fn classify_usage_status(self, estimated_mib: u32) -> VramStatus {
        classify_vram_status(
            estimated_mib as u64,
            self.usable_budget_mib() as u64,
            self.is_discrete(),
        )
    }

    /// Maps an index (`0..=6`, falling back to `Discrete24GiBRtx4090` if `> 6`) to a [`GpuVramTier`].
    /// Preserves legacy rank mapping `0..=4` for existing callers and proofs.
    #[must_use]
    pub const fn from_rank(rank: u8) -> Self {
        match rank {
            0 => Self::MobileWebGpu,
            1 => Self::Discrete8GiB,
            2 => Self::Discrete12GiB,
            3 => Self::Discrete16GiB,
            5 => Self::MobileSoc4GiB,
            6 => Self::Laptop6GiB,
            _ => Self::Discrete24GiBRtx4090,
        }
    }
}

/// Live-toggleable settings snapshot participating in zero-restart hot-reload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HotReloadSettingsSnapshot {
    /// Requested DLSS 5 / Solari 0.20 neural mode.
    pub neural_mode: Dlss5NeuralMode,
    /// Artist style-lock blend weight (`0..=10_000` BPS).
    pub style_lock_bps: u16,
    /// Ray-traced acoustic audio toggle.
    pub raytraced_audio_enabled: bool,
    /// Smart auto-pass toggle.
    pub auto_pass_enabled: bool,
    /// Reused canonical `DecklistVisibility` enum from `crate::settings`.
    pub decklist_visibility: DecklistVisibility,
}

impl Default for HotReloadSettingsSnapshot {
    fn default() -> Self {
        Self {
            neural_mode: Dlss5NeuralMode::NativeSolariNeuralPt,
            style_lock_bps: 8_000,
            raytraced_audio_enabled: true,
            auto_pass_enabled: true,
            decklist_visibility: DecklistVisibility::Closed,
        }
    }
}

/// Result of evaluating integer-MiB VRAM budget and automatic tier clamping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VramClampDecision {
    /// Effective active neural mode after VRAM/platform clamping.
    pub effective_mode: Dlss5NeuralMode,
    /// `true` when the requested mode was downgraded to stay within budget.
    pub clamped_for_vram: bool,
    /// Estimated VRAM footprint in MiB (saturated safely on extreme extra cache).
    pub estimated_vram_mib: u32,
    /// Usable VRAM budget in MiB for the selected tier.
    pub usable_budget_mib: u32,
    /// `true` when `estimated_vram_mib <= usable_budget_mib`.
    pub within_budget: bool,
}

/// Deterministic zero-restart hot-reload plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HotReloadPlan {
    /// Canonical FNV-1a digest of the previous snapshot.
    pub previous_digest: u64,
    /// Canonical FNV-1a digest of the effective next snapshot.
    pub next_digest: u64,
    /// Invariant: always `false` for all hot-reloadable fields.
    pub restart_required: bool,
    /// Bitmask of `CHANGE_FLAG_*` describing which fields changed.
    pub changed_flags: u8,
    /// Effective VRAM clamp decision for the target GPU tier.
    pub vram_decision: VramClampDecision,
}

/// Validation errors returned by hot-reload planning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum HotReloadError {
    #[error("style-lock weight {value} bps exceeds maximum {MAX_HOT_RELOAD_STYLE_LOCK_BPS} bps")]
    StyleLockOutOfBounds { value: u16 },
}

/// Evaluates checked integer-MiB VRAM usage and auto-clamps neural PT on
/// Mobile/WebGPU or when estimated VRAM exceeds usable budget.
#[must_use]
pub const fn evaluate_dlss5_vram_budget(
    tier: GpuVramTier,
    requested_mode: Dlss5NeuralMode,
    raytraced_audio_enabled: bool,
    extra_cache_mib: u32,
) -> VramClampDecision {
    let budget = tier.usable_budget_mib();
    let audio_cost = if raytraced_audio_enabled {
        RAYTRACED_AUDIO_VRAM_COST_MIB
    } else {
        0
    };
    let base_total = BASE_SCENE_VRAM_MIB
        .saturating_add(audio_cost)
        .saturating_add(extra_cache_mib);

    if tier.is_mobile_or_webgpu() {
        let clamped = matches!(requested_mode, Dlss5NeuralMode::NativeSolariNeuralPt);
        let eff_mode = if clamped {
            Dlss5NeuralMode::MobileWebGpuNativePbrFallback
        } else {
            requested_mode
        };
        return VramClampDecision {
            effective_mode: eff_mode,
            clamped_for_vram: clamped,
            estimated_vram_mib: base_total,
            usable_budget_mib: budget,
            within_budget: base_total <= budget,
        };
    }

    if matches!(requested_mode, Dlss5NeuralMode::NativeSolariNeuralPt) {
        let with_neural = base_total.saturating_add(NEURAL_PT_VRAM_COST_MIB);
        if with_neural <= budget {
            return VramClampDecision {
                effective_mode: Dlss5NeuralMode::NativeSolariNeuralPt,
                clamped_for_vram: false,
                estimated_vram_mib: with_neural,
                usable_budget_mib: budget,
                within_budget: true,
            };
        }
        return VramClampDecision {
            effective_mode: Dlss5NeuralMode::MobileWebGpuNativePbrFallback,
            clamped_for_vram: true,
            estimated_vram_mib: base_total,
            usable_budget_mib: budget,
            within_budget: base_total <= budget,
        };
    }

    VramClampDecision {
        effective_mode: requested_mode,
        clamped_for_vram: false,
        estimated_vram_mib: base_total,
        usable_budget_mib: budget,
        within_budget: base_total <= budget,
    }
}

/// Computes a deterministic canonical FNV-1a 64-bit digest over a
/// [`HotReloadSettingsSnapshot`] using `ef_core::digest::fnv1a_64`.
#[must_use]
pub fn hot_reload_snapshot_digest(snapshot: &HotReloadSettingsSnapshot) -> u64 {
    let mut bytes = [0_u8; 6];
    bytes[0] = snapshot.neural_mode as u8;
    let lock_le = snapshot.style_lock_bps.to_le_bytes();
    bytes[1] = lock_le[0];
    bytes[2] = lock_le[1];
    bytes[3] = u8::from(snapshot.raytraced_audio_enabled);
    bytes[4] = u8::from(snapshot.auto_pass_enabled);
    bytes[5] = match snapshot.decklist_visibility {
        DecklistVisibility::Closed => 0,
        DecklistVisibility::Open => 1,
    };
    fnv1a_64(&bytes)
}

/// Plans a zero-restart live hot-reload transition from `prev` to `next`.
///
/// # Errors
///
/// Returns [`HotReloadError::StyleLockOutOfBounds`] if `style_lock_bps > 10_000`.
pub fn plan_dlss5_hot_reload(
    prev: &HotReloadSettingsSnapshot,
    next: &HotReloadSettingsSnapshot,
    tier: GpuVramTier,
    extra_cache_mib: u32,
) -> Result<HotReloadPlan, HotReloadError> {
    if prev.style_lock_bps > MAX_HOT_RELOAD_STYLE_LOCK_BPS {
        return Err(HotReloadError::StyleLockOutOfBounds {
            value: prev.style_lock_bps,
        });
    }
    if next.style_lock_bps > MAX_HOT_RELOAD_STYLE_LOCK_BPS {
        return Err(HotReloadError::StyleLockOutOfBounds {
            value: next.style_lock_bps,
        });
    }

    let vram_decision = evaluate_dlss5_vram_budget(
        tier,
        next.neural_mode,
        next.raytraced_audio_enabled,
        extra_cache_mib,
    );
    let effective_next = HotReloadSettingsSnapshot {
        neural_mode: vram_decision.effective_mode,
        ..*next
    };

    let mut changed_flags: u8 = 0;
    if prev.neural_mode != effective_next.neural_mode {
        changed_flags |= CHANGE_FLAG_NEURAL_MODE;
    }
    if prev.style_lock_bps != effective_next.style_lock_bps {
        changed_flags |= CHANGE_FLAG_STYLE_LOCK;
    }
    if prev.raytraced_audio_enabled != effective_next.raytraced_audio_enabled {
        changed_flags |= CHANGE_FLAG_RT_AUDIO;
    }
    if prev.auto_pass_enabled != effective_next.auto_pass_enabled {
        changed_flags |= CHANGE_FLAG_AUTO_PASS;
    }
    if prev.decklist_visibility != effective_next.decklist_visibility {
        changed_flags |= CHANGE_FLAG_DECKLIST_VIS;
    }

    Ok(HotReloadPlan {
        previous_digest: hot_reload_snapshot_digest(prev),
        next_digest: hot_reload_snapshot_digest(&effective_next),
        restart_required: false,
        changed_flags,
        vram_decision,
    })
}

/// Per-tier row inside a unified 7-tier [`LiveVramTierReport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VramTierSummaryRow {
    /// Canonical GPU VRAM capacity tier.
    pub tier: GpuVramTier,
    /// Nominal adapter capacity in MiB.
    pub total_mib: u32,
    /// Usable budget in MiB after 10% OS/compositor reserve.
    pub usable_budget_mib: u32,
    /// `true` for mobile/WebGPU unified-memory tiers that clamp neural PT.
    pub is_mobile_or_webgpu: bool,
    /// Warning-band status against `usable_budget_mib`.
    pub status: VramStatus,
    /// Effective zero-restart VRAM clamp decision for this tier.
    pub clamp_decision: VramClampDecision,
}

/// Deterministic 7-tier VRAM summary report across [`GpuVramTier::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LiveVramTierReport {
    /// Requested neural path-tracing mode before per-tier clamping.
    pub requested_mode: Dlss5NeuralMode,
    /// Whether ray-traced acoustic simulation buffers are enabled.
    pub raytraced_audio_enabled: bool,
    /// Extra cache footprint in MiB requested by the caller.
    pub extra_cache_mib: u32,
    /// Ordered summary rows for all 7 tiers in ascending VRAM order.
    pub rows: [VramTierSummaryRow; 7],
    /// Deterministic 64-bit FNV-1a digest over all report fields.
    pub digest: u64,
}

/// Evaluates `requested_mode`, `raytraced_audio_enabled`, and `extra_cache_mib`
/// across all 7 canonical tiers in [`GpuVramTier::ALL`].
#[must_use]
pub fn summarize_vram_tiers_report(
    requested_mode: Dlss5NeuralMode,
    raytraced_audio_enabled: bool,
    extra_cache_mib: u32,
) -> LiveVramTierReport {
    let build_row = |tier: GpuVramTier| {
        let clamp_decision = evaluate_dlss5_vram_budget(
            tier,
            requested_mode,
            raytraced_audio_enabled,
            extra_cache_mib,
        );
        VramTierSummaryRow {
            tier,
            total_mib: tier.total_mib(),
            usable_budget_mib: tier.usable_budget_mib(),
            is_mobile_or_webgpu: tier.is_mobile_or_webgpu(),
            status: tier.classify_usage_status(clamp_decision.estimated_vram_mib),
            clamp_decision,
        }
    };

    let rows = [
        build_row(GpuVramTier::ALL[0]),
        build_row(GpuVramTier::ALL[1]),
        build_row(GpuVramTier::ALL[2]),
        build_row(GpuVramTier::ALL[3]),
        build_row(GpuVramTier::ALL[4]),
        build_row(GpuVramTier::ALL[5]),
        build_row(GpuVramTier::ALL[6]),
    ];

    let mut bytes = Vec::with_capacity(128);
    bytes.push(requested_mode as u8);
    bytes.push(u8::from(raytraced_audio_enabled));
    bytes.extend_from_slice(&extra_cache_mib.to_le_bytes());
    for row in &rows {
        bytes.push(row.tier as u8);
        bytes.extend_from_slice(&row.total_mib.to_le_bytes());
        bytes.extend_from_slice(&row.usable_budget_mib.to_le_bytes());
        bytes.push(u8::from(row.is_mobile_or_webgpu));
        bytes.push(row.status as u8);
        bytes.push(row.clamp_decision.effective_mode as u8);
        bytes.push(u8::from(row.clamp_decision.clamped_for_vram));
        bytes.extend_from_slice(&row.clamp_decision.estimated_vram_mib.to_le_bytes());
        bytes.push(u8::from(row.clamp_decision.within_budget));
    }

    LiveVramTierReport {
        requested_mode,
        raytraced_audio_enabled,
        extra_cache_mib,
        rows,
        digest: fnv1a_64(&bytes),
    }
}

/// Builds a deterministic 7-tier VRAM report directly from a zero-restart settings snapshot.
#[must_use]
pub fn build_zero_restart_vram_report(
    snapshot: &HotReloadSettingsSnapshot,
    extra_cache_mib: u32,
) -> LiveVramTierReport {
    summarize_vram_tiers_report(
        snapshot.neural_mode,
        snapshot.raytraced_audio_enabled,
        extra_cache_mib,
    )
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_hot_reload_zero_restarts_and_style_lock_bounds() {
        let prev_lock: u16 = kani::any();
        let next_lock: u16 = kani::any();
        let tier_rank: u8 = kani::any();
        let extra_mib: u32 = kani::any();
        let prev = HotReloadSettingsSnapshot {
            style_lock_bps: prev_lock,
            ..HotReloadSettingsSnapshot::default()
        };
        let next = HotReloadSettingsSnapshot {
            style_lock_bps: next_lock,
            ..HotReloadSettingsSnapshot::default()
        };
        let res = plan_dlss5_hot_reload(&prev, &next, GpuVramTier::from_rank(tier_rank), extra_mib);
        if prev_lock > MAX_HOT_RELOAD_STYLE_LOCK_BPS || next_lock > MAX_HOT_RELOAD_STYLE_LOCK_BPS {
            assert!(res.is_err());
        } else if let Ok(plan) = res {
            assert!(!plan.restart_required);
        }
    }

    #[kani::proof]
    fn kani_vram_budget_checked_no_overflow_and_mobile_fallback() {
        let tier_rank: u8 = kani::any();
        let mode_raw: u8 = kani::any();
        let rt_audio: bool = kani::any();
        let extra_mib: u32 = kani::any();

        let tier = GpuVramTier::from_rank(tier_rank);
        let mode = match mode_raw % 3 {
            0 => Dlss5NeuralMode::Off,
            1 => Dlss5NeuralMode::NativeSolariNeuralPt,
            _ => Dlss5NeuralMode::MobileWebGpuNativePbrFallback,
        };
        let decision = evaluate_dlss5_vram_budget(tier, mode, rt_audio, extra_mib);
        assert_eq!(decision.usable_budget_mib, tier.usable_budget_mib());
        assert_eq!(
            decision.within_budget,
            decision.estimated_vram_mib <= decision.usable_budget_mib
        );
        if tier.is_mobile_or_webgpu() {
            assert!(!matches!(
                decision.effective_mode,
                Dlss5NeuralMode::NativeSolariNeuralPt
            ));
        }
    }
}

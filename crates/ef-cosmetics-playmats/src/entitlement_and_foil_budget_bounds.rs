//! Cosmetic playmat/sleeve/avatar entitlement gating (strictly zero
//! pay-to-win stats) and per-match VRAM/foil shader budget caps (`0..=10_000`
//! bps) with safe mobile/WebGPU fallbacks.
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`HashSet`, zero wall-clock/RNG access, `wasm32`-clean, and
//! strictly pure ASCII. Reuses `crate::fnv1a_64` and `DistributionProfile`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{DistributionProfile, fnv1a_64};

/// Full basis-point ceiling (`100.00%`).
pub const FOIL_BUDGET_FULL_BPS: u16 = 10_000;

/// Safe reduced-motion foil glint ceiling (`25.00%`).
pub const REDUCED_MOTION_FOIL_CAP_BPS: u16 = 2_500;

/// Desktop discrete-GPU per-match cosmetics VRAM cap in megabytes.
pub const DESKTOP_VRAM_CAP_MB: u32 = 512;

/// Mobile/WebGPU per-match cosmetics VRAM cap in megabytes.
pub const MOBILE_WEBGPU_VRAM_CAP_MB: u32 = 128;

/// Desktop foil shader effect cap in basis points (`100.00%`).
pub const DESKTOP_FOIL_CAP_BPS: u16 = FOIL_BUDGET_FULL_BPS;

/// Mobile/WebGPU foil shader effect cap in basis points (`45.00%`).
pub const MOBILE_WEBGPU_FOIL_CAP_BPS: u16 = 4_500;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const ENTITLEMENT_FOIL_KANI_HARNESS_COUNT: usize = 2;

/// Cosmetic equipment slot covered by entitlement gating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CosmeticSlotKind {
    Playmat,
    Sleeve,
    Avatar,
}

/// Hardware target governing per-match VRAM and foil shader ceilings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderBudgetTarget {
    DesktopDiscrete,
    MobileWebGpu,
}

impl RenderBudgetTarget {
    /// Maximum per-match cosmetics VRAM budget in megabytes.
    #[must_use]
    pub const fn vram_cap_mb(self) -> u32 {
        match self {
            Self::DesktopDiscrete => DESKTOP_VRAM_CAP_MB,
            Self::MobileWebGpu => MOBILE_WEBGPU_VRAM_CAP_MB,
        }
    }

    /// Maximum foil shader intensity budget in basis points (`0..=10_000`).
    #[must_use]
    pub const fn foil_cap_bps(self) -> u16 {
        match self {
            Self::DesktopDiscrete => DESKTOP_FOIL_CAP_BPS,
            Self::MobileWebGpu => MOBILE_WEBGPU_FOIL_CAP_BPS,
        }
    }

    /// Stable lowercase identifier for deterministic digests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DesktopDiscrete => "desktop_discrete",
            Self::MobileWebGpu => "mobile_webgpu",
        }
    }
}

/// Foil shader complexity tier selected after budget clamping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoilShaderTier {
    /// Minimal flat fallback safe for reduced motion and constrained WebGPU.
    FlatSafe,
    /// Bounded standard foil sheen suitable for mobile/WebGPU budgets.
    StandardFoil,
    /// Full prismatic foil treatment for desktop budgets.
    FullPrismatic,
}

/// Entitlement check record ensuring cosmetics never carry gameplay stats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosmeticEntitlementRecord {
    pub item_id: String,
    pub slot: CosmeticSlotKind,
    pub owned: bool,
    pub commercial_safe: bool,
    pub power_delta: i16,
    pub toughness_delta: i16,
    pub mana_discount: i16,
    pub fallback_id: String,
}

/// Deterministic entitlement resolution returned by [`evaluate_cosmetic_entitlement`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitlementGateDecision {
    pub slot: CosmeticSlotKind,
    pub equipped_id: String,
    pub fallback_used: bool,
    pub zero_gameplay_stats_verified: bool,
    pub reason: &'static str,
}

/// Errors emitted by entitlement and foil-budget validation.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum EntitlementBudgetError {
    #[error("cosmetic item id must not be empty")]
    EmptyItemId,
    #[error("cosmetic item '{item_id}' carries forbidden pay-to-win gameplay stat modifiers")]
    PayToWinStatRejected { item_id: String },
    #[error("requested foil budget {bps} bps outside [0, {FOIL_BUDGET_FULL_BPS}]")]
    FoilBudgetOutOfRange { bps: u16 },
}

/// Pure zero-pay-to-win predicate shared with Kani proofs.
#[must_use]
pub const fn has_zero_gameplay_stats_pure(
    power_delta: i16,
    toughness_delta: i16,
    mana_discount: i16,
) -> bool {
    power_delta == 0 && toughness_delta == 0 && mana_discount == 0
}

fn is_clean_cosmetic_id(id: &str) -> bool {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return false;
    }
    !id.chars()
        .any(ef_core::spoiler_norm::is_control_or_invisible_char)
}

/// Evaluates entitlement, Commercial licensing, and zero pay-to-win invariants.
///
/// # Errors
///
/// Returns [`EntitlementBudgetError`] on empty/unsafe IDs or any gameplay stat modifier.
pub fn evaluate_cosmetic_entitlement(
    record: &CosmeticEntitlementRecord,
    profile: DistributionProfile,
) -> Result<EntitlementGateDecision, EntitlementBudgetError> {
    if !is_clean_cosmetic_id(&record.item_id) || !is_clean_cosmetic_id(&record.fallback_id) {
        return Err(EntitlementBudgetError::EmptyItemId);
    }
    if !has_zero_gameplay_stats_pure(
        record.power_delta,
        record.toughness_delta,
        record.mana_discount,
    ) {
        return Err(EntitlementBudgetError::PayToWinStatRejected {
            item_id: record.item_id.clone(),
        });
    }
    if !record.owned {
        return Ok(EntitlementGateDecision {
            slot: record.slot,
            equipped_id: record.fallback_id.clone(),
            fallback_used: true,
            zero_gameplay_stats_verified: true,
            reason: "unowned_fallback",
        });
    }
    if matches!(profile, DistributionProfile::Commercial) && !record.commercial_safe {
        return Ok(EntitlementGateDecision {
            slot: record.slot,
            equipped_id: record.fallback_id.clone(),
            fallback_used: true,
            zero_gameplay_stats_verified: true,
            reason: "non_commercial_fallback",
        });
    }
    Ok(EntitlementGateDecision {
        slot: record.slot,
        equipped_id: record.item_id.clone(),
        fallback_used: false,
        zero_gameplay_stats_verified: true,
        reason: "equipped",
    })
}

/// Pure VRAM and foil budget clamp kernel shared with Kani proofs.
///
/// Returns `(effective_vram_mb, effective_foil_bps, fallback_applied)`.
#[must_use]
pub const fn resolve_foil_budget_pure(
    requested_vram_mb: u32,
    requested_foil_bps: u16,
    vram_cap_mb: u32,
    foil_cap_bps: u16,
    reduced_motion: bool,
) -> (u32, u16, bool) {
    let eff_vram = if requested_vram_mb > vram_cap_mb {
        vram_cap_mb
    } else {
        requested_vram_mb
    };
    let mut eff_foil = if requested_foil_bps > FOIL_BUDGET_FULL_BPS {
        FOIL_BUDGET_FULL_BPS
    } else {
        requested_foil_bps
    };
    if eff_foil > foil_cap_bps {
        eff_foil = foil_cap_bps;
    }
    if reduced_motion && eff_foil > REDUCED_MOTION_FOIL_CAP_BPS {
        eff_foil = REDUCED_MOTION_FOIL_CAP_BPS;
    }
    let fallback_applied = eff_vram < requested_vram_mb || eff_foil < requested_foil_bps;
    (eff_vram, eff_foil, fallback_applied)
}

/// Request specifying per-match VRAM and foil shader budget parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoilBudgetRequest {
    pub target: RenderBudgetTarget,
    pub requested_vram_mb: u32,
    pub requested_foil_bps: u16,
    pub reduced_motion: bool,
}

/// Resolved per-match VRAM and foil shader budget with deterministic digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoilBudgetResolution {
    pub target: RenderBudgetTarget,
    pub effective_vram_mb: u32,
    pub effective_foil_bps: u16,
    pub shader_tier: FoilShaderTier,
    pub fallback_applied: bool,
    pub digest_hex: String,
}

/// Resolves per-match VRAM and foil shader budgets with safe mobile/WebGPU fallbacks.
///
/// # Errors
///
/// Returns [`EntitlementBudgetError::FoilBudgetOutOfRange`] when `requested_foil_bps > 10_000`.
pub fn resolve_match_foil_budget(
    req: FoilBudgetRequest,
) -> Result<FoilBudgetResolution, EntitlementBudgetError> {
    if req.requested_foil_bps > FOIL_BUDGET_FULL_BPS {
        return Err(EntitlementBudgetError::FoilBudgetOutOfRange {
            bps: req.requested_foil_bps,
        });
    }
    let (effective_vram_mb, effective_foil_bps, fallback_applied) = resolve_foil_budget_pure(
        req.requested_vram_mb,
        req.requested_foil_bps,
        req.target.vram_cap_mb(),
        req.target.foil_cap_bps(),
        req.reduced_motion,
    );
    let shader_tier = if req.reduced_motion || effective_foil_bps <= REDUCED_MOTION_FOIL_CAP_BPS {
        FoilShaderTier::FlatSafe
    } else if effective_foil_bps <= MOBILE_WEBGPU_FOIL_CAP_BPS {
        FoilShaderTier::StandardFoil
    } else {
        FoilShaderTier::FullPrismatic
    };
    let payload = format!(
        "FOIL-BUDGET-V1|{}|{effective_vram_mb}|{effective_foil_bps}|{fallback_applied}",
        req.target.as_str()
    );
    let digest_hex = format!("{:016x}", fnv1a_64(payload.as_bytes()));
    Ok(FoilBudgetResolution {
        target: req.target,
        effective_vram_mb,
        effective_foil_bps,
        shader_tier,
        fallback_applied,
        digest_hex,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// cosmetic gameplay stat verifier passes strictly when all modifiers equal zero.
    #[kani::proof]
    fn proof_cosmetic_pay_to_win_stats_always_rejected() {
        let p: i16 = kani::any();
        let t: i16 = kani::any();
        let m: i16 = kani::any();
        let ok = has_zero_gameplay_stats_pure(p, t, m);
        assert!(ok == (p == 0 && t == 0 && m == 0));
    }

    /// Unconditional proof (zero assumption escapes):
    /// resolved VRAM and foil budgets always respect hardware and reduced-motion caps.
    #[kani::proof]
    fn proof_foil_and_vram_budget_always_within_target_caps() {
        let req_vram: u32 = kani::any();
        let req_foil: u16 = kani::any();
        let is_mobile: bool = kani::any();
        let reduced_motion: bool = kani::any();
        let target = if is_mobile {
            RenderBudgetTarget::MobileWebGpu
        } else {
            RenderBudgetTarget::DesktopDiscrete
        };
        let (eff_vram, eff_foil, fallback) = resolve_foil_budget_pure(
            req_vram,
            req_foil,
            target.vram_cap_mb(),
            target.foil_cap_bps(),
            reduced_motion,
        );
        assert!(eff_vram <= target.vram_cap_mb());
        assert!(eff_foil <= target.foil_cap_bps());
        assert!(eff_foil <= FOIL_BUDGET_FULL_BPS);
        if reduced_motion {
            assert!(eff_foil <= REDUCED_MOTION_FOIL_CAP_BPS);
        }
        assert!(fallback == (eff_vram < req_vram || eff_foil < req_foil));
    }
}

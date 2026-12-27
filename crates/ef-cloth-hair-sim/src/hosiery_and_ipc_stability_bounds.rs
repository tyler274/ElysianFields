//! Pure-integer IPC barrier thickness bounds, garter-strap seam strain clamps,
//! and monotonic `10..=120` denier hosiery opacity curves (`0..=10_000` bps).
//!
//! Default features `[]` zero-Bevy, `#![forbid(unsafe_code)]`, pure integer,
//! zero floats, zero `HashMap`/`std::time`/`rand`, `wasm32`-clean, pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum allowed IPC barrier activation distance (`50 um` = `0.05 mm`).
pub const IPC_MIN_DHAT_UM: u32 = 50;

/// Maximum allowed IPC barrier activation distance (`5_000 um` = `5.0 mm`).
pub const IPC_MAX_DHAT_UM: u32 = 5_000;

/// Maximum allowed IPC barrier surface thickness offset (`2_000 um` = `2.0 mm`).
pub const IPC_MAX_OFFSET_UM: u32 = 2_000;

/// Maximum barrier potential returned in integer basis points.
pub const IPC_MAX_BARRIER_ENERGY_BPS: u32 = 10_000;

/// Maximum clamped garter-strap seam tension/strain (`10_000` bps = `100%`).
pub const GARTER_MAX_STRAIN_BPS: u32 = 10_000;

/// Maximum clamped garter-strap stretch ratio (`20_000` bps = `200%`).
pub const GARTER_MAX_STRETCH_BPS: u32 = 20_000;

/// Maximum clamped thigh/skin indentation depth under a garter strap (`4.5 mm`).
pub const GARTER_MAX_SKINDENT_UM: u32 = 4_500;

/// Maximum clamped soft-tissue edge bulge height beside a garter strap (`2.5 mm`).
pub const GARTER_MAX_EDGE_BULGE_UM: u32 = 2_500;

/// Minimum modeled hosiery yarn density (`10` denier, ultra-sheer).
pub const DENIER_MIN: u16 = 10;

/// Maximum modeled hosiery yarn density (`120` denier, matte opaque).
pub const DENIER_MAX: u16 = 120;

/// Basis-point ceiling (`100.00%`).
pub const HOSIERY_BPS_MAX: u16 = 10_000;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const HOSIERY_IPC_KANI_HARNESS_COUNT: usize = 2;

/// Validation errors for IPC barrier parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum IpcBarrierError {
    /// Barrier distance `d_hat_um` fell outside `IPC_MIN_DHAT_UM..=IPC_MAX_DHAT_UM`.
    #[error("invalid IPC d_hat_um {value} (expected {IPC_MIN_DHAT_UM}..={IPC_MAX_DHAT_UM})")]
    InvalidDhat { value: u32 },
    /// Thickness offset exceeded `IPC_MAX_OFFSET_UM`.
    #[error("invalid IPC thickness offset_um {value} (max {IPC_MAX_OFFSET_UM})")]
    InvalidOffset { value: u32 },
}

/// IPC barrier configuration in integer micrometers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcBarrierParams {
    pub d_hat_um: u32,
    pub thickness_offset_um: u32,
}

impl Default for IpcBarrierParams {
    fn default() -> Self {
        Self {
            d_hat_um: 500,
            thickness_offset_um: 100,
        }
    }
}

/// Clearance classification for an IPC vertex-triangle or edge-edge pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IpcClearanceState {
    /// Pair is safely outside the barrier activation shell (`effective_dist >= d_hat`).
    SafeClear,
    /// Pair is inside the barrier shell (`0 < effective_dist < d_hat`); repulsive barrier active.
    WithinBarrierActive,
    /// Pair reached or violated non-interpenetration (`effective_dist <= 0`); step rejected.
    ContactBlocked,
}

/// Clamps any raw `d_hat_um` into `IPC_MIN_DHAT_UM..=IPC_MAX_DHAT_UM`.
#[must_use]
pub const fn clamp_ipc_dhat_um(raw: u32) -> u32 {
    if raw < IPC_MIN_DHAT_UM {
        IPC_MIN_DHAT_UM
    } else if raw > IPC_MAX_DHAT_UM {
        IPC_MAX_DHAT_UM
    } else {
        raw
    }
}

/// Validates IPC barrier parameters strictly before simulation stepping.
pub const fn validate_ipc_barrier_params(params: IpcBarrierParams) -> Result<(), IpcBarrierError> {
    if params.d_hat_um < IPC_MIN_DHAT_UM || params.d_hat_um > IPC_MAX_DHAT_UM {
        return Err(IpcBarrierError::InvalidDhat {
            value: params.d_hat_um,
        });
    }
    if params.thickness_offset_um > IPC_MAX_OFFSET_UM {
        return Err(IpcBarrierError::InvalidOffset {
            value: params.thickness_offset_um,
        });
    }
    Ok(())
}

/// Evaluates non-interpenetration clearance from a signed pair distance in micrometers.
#[must_use]
pub const fn evaluate_ipc_clearance(
    signed_dist_um: i64,
    params: IpcBarrierParams,
) -> IpcClearanceState {
    let effective_dist = signed_dist_um.saturating_sub(params.thickness_offset_um as i64);
    let d_hat = clamp_ipc_dhat_um(params.d_hat_um) as i64;
    if effective_dist <= 0 {
        IpcClearanceState::ContactBlocked
    } else if effective_dist < d_hat {
        IpcClearanceState::WithinBarrierActive
    } else {
        IpcClearanceState::SafeClear
    }
}

/// Pure-integer quadratic barrier energy proxy (`0..=10_000` bps).
///
/// Strictly `0` for `effective_dist >= d_hat`, monotonically non-increasing in distance,
/// and clamped at `10_000` bps when `effective_dist <= 0`.
#[must_use]
pub const fn compute_ipc_barrier_energy_bps(signed_dist_um: i64, params: IpcBarrierParams) -> u32 {
    let d_hat = clamp_ipc_dhat_um(params.d_hat_um) as u64;
    let effective_dist = signed_dist_um.saturating_sub(params.thickness_offset_um as i64);
    if effective_dist <= 0 {
        return IPC_MAX_BARRIER_ENERGY_BPS;
    }
    let dist_u = effective_dist as u64;
    if dist_u >= d_hat {
        return 0;
    }
    let gap = d_hat - dist_u;
    let num = gap * gap * (IPC_MAX_BARRIER_ENERGY_BPS as u64);
    let den = d_hat * d_hat;
    (num / den) as u32
}

/// Clamps garter-strap seam strain/tension into `0..=GARTER_MAX_STRAIN_BPS`.
#[must_use]
pub const fn clamp_garter_strain_bps(raw: u32) -> u32 {
    if raw > GARTER_MAX_STRAIN_BPS {
        GARTER_MAX_STRAIN_BPS
    } else {
        raw
    }
}

/// Clamps garter-strap seam stretch into `0..=GARTER_MAX_STRETCH_BPS`.
#[must_use]
pub const fn clamp_garter_stretch_bps(raw: u32) -> u32 {
    if raw > GARTER_MAX_STRETCH_BPS {
        GARTER_MAX_STRETCH_BPS
    } else {
        raw
    }
}

/// Bounded result of evaluating garter-strap seam mechanics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GarterSeamEval {
    pub clamped_strain_bps: u32,
    pub clamped_stretch_bps: u32,
    pub skindentation_um: u32,
    pub edge_bulge_um: u32,
}

/// Evaluates clamped garter-strap seam strain, stretch, indentation depth, and edge bulge
/// using overflow-safe integer math.
#[must_use]
pub const fn evaluate_garter_seam(
    raw_tension_bps: u32,
    raw_stretch_bps: u32,
    skin_compliance_bps: u32,
) -> GarterSeamEval {
    let clamped_strain_bps = clamp_garter_strain_bps(raw_tension_bps);
    let clamped_stretch_bps = clamp_garter_stretch_bps(raw_stretch_bps);
    let compliance = clamp_garter_strain_bps(skin_compliance_bps) as u64;
    let strain = clamped_strain_bps as u64;
    let scale = (GARTER_MAX_STRAIN_BPS as u64) * (GARTER_MAX_STRAIN_BPS as u64);

    let raw_indent = (strain * compliance * (GARTER_MAX_SKINDENT_UM as u64)) / scale;
    let skindentation_um = if raw_indent > GARTER_MAX_SKINDENT_UM as u64 {
        GARTER_MAX_SKINDENT_UM
    } else {
        raw_indent as u32
    };

    let raw_bulge = ((skindentation_um as u64) * (GARTER_MAX_EDGE_BULGE_UM as u64))
        / (GARTER_MAX_SKINDENT_UM as u64);
    let edge_bulge_um = if raw_bulge > GARTER_MAX_EDGE_BULGE_UM as u64 {
        GARTER_MAX_EDGE_BULGE_UM
    } else {
        raw_bulge as u32
    };

    GarterSeamEval {
        clamped_strain_bps,
        clamped_stretch_bps,
        skindentation_um,
        edge_bulge_um,
    }
}

/// Clamps yarn denier into `DENIER_MIN..=DENIER_MAX` (`10..=120`).
#[must_use]
pub const fn clamp_denier(raw: u16) -> u16 {
    if raw < DENIER_MIN {
        DENIER_MIN
    } else if raw > DENIER_MAX {
        DENIER_MAX
    } else {
        raw
    }
}

/// Monotonic pure-integer base opacity (`0..=10_000` bps) for `10..=120` denier hosiery.
///
/// Maps `10D -> 1_800` bps (sheer) smoothly up to `120D -> 9_800` bps (matte opaque).
#[must_use]
pub const fn evaluate_denier_base_opacity_bps(raw_denier: u16) -> u16 {
    let d = clamp_denier(raw_denier) as u32;
    let t = d - (DENIER_MIN as u32);
    let span = (DENIER_MAX - DENIER_MIN) as u32;
    // Linear base (1_800 -> 9_800) strictly non-decreasing in denier.
    let base = 1_800 + (t * 8_000) / span;
    if base > HOSIERY_BPS_MAX as u32 {
        HOSIERY_BPS_MAX
    } else {
        base as u16
    }
}

/// Monotonic denier opacity with bounded viewing-angle grazing boost (`ndotv_bps` in `0..=10_000`).
///
/// At head-on incidence (`ndotv_bps = 10_000`), equals base opacity.
/// At steeper grazing angles (`ndotv_bps -> 0`), smoothly increases apparent opacity
/// toward `10_000` bps without ever decreasing or overflowing.
#[must_use]
pub const fn evaluate_denier_opacity_with_grazing_bps(raw_denier: u16, ndotv_bps: u16) -> u16 {
    let base = evaluate_denier_base_opacity_bps(raw_denier) as u64;
    let clamped_ndv = if ndotv_bps > HOSIERY_BPS_MAX {
        HOSIERY_BPS_MAX as u64
    } else {
        ndotv_bps as u64
    };
    let inv = (HOSIERY_BPS_MAX as u64) - clamped_ndv;
    let fresnel_bps = (inv * inv) / (HOSIERY_BPS_MAX as u64);
    let remaining = (HOSIERY_BPS_MAX as u64) - base;
    let boost = (remaining * fresnel_bps * 65) / ((HOSIERY_BPS_MAX as u64) * 100);
    let total = base + boost;
    if total > HOSIERY_BPS_MAX as u64 {
        HOSIERY_BPS_MAX
    } else {
        total as u16
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: denier opacity is strictly bounded `0..=10_000` and monotonically
    /// non-decreasing in denier for any viewing angle.
    #[kani::proof]
    fn prove_denier_opacity_monotonic_and_bounded() {
        let d1: u16 = kani::any();
        let d2: u16 = kani::any();
        let ndv: u16 = kani::any();
        let o1 = evaluate_denier_opacity_with_grazing_bps(d1, ndv);
        let o2 = evaluate_denier_opacity_with_grazing_bps(d2, ndv);
        assert!(o1 <= HOSIERY_BPS_MAX);
        assert!(o2 <= HOSIERY_BPS_MAX);
        if d1 <= d2 {
            assert!(evaluate_denier_base_opacity_bps(d1) <= evaluate_denier_base_opacity_bps(d2));
            assert!(o1 <= o2);
        }
    }

    /// Zero-escape proof: IPC barrier energy and garter seam evaluation remain strictly bounded.
    #[kani::proof]
    fn prove_ipc_barrier_and_garter_seam_bounds() {
        let dist: i64 = kani::any();
        let d_hat: u32 = kani::any();
        let offset: u32 = kani::any();
        let params = IpcBarrierParams {
            d_hat_um: d_hat,
            thickness_offset_um: offset,
        };
        let energy = compute_ipc_barrier_energy_bps(dist, params);
        assert!(energy <= IPC_MAX_BARRIER_ENERGY_BPS);

        let tension: u32 = kani::any();
        let stretch: u32 = kani::any();
        let compliance: u32 = kani::any();
        let eval = evaluate_garter_seam(tension, stretch, compliance);
        assert!(eval.clamped_strain_bps <= GARTER_MAX_STRAIN_BPS);
        assert!(eval.clamped_stretch_bps <= GARTER_MAX_STRETCH_BPS);
        assert!(eval.skindentation_um <= GARTER_MAX_SKINDENT_UM);
        assert!(eval.edge_bulge_um <= GARTER_MAX_EDGE_BULGE_UM);
    }
}

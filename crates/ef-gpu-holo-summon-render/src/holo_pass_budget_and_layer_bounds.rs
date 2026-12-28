#![forbid(unsafe_code)]
//! Holographic render pass budget clamping (`allocated_us <= frame_budget_us`),
//! foil/bloom layer stack cap bounds, and opacity basis-point clamping (`0..=10_000`).
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

use crate::error::MAX_HOLO_DIMENSION;
use crate::scene11_holo_summon::SCENE11_DEFAULT_SIZE;

/// Minimum allowed holographic frame budget in microseconds.
pub const MIN_HOLO_FRAME_BUDGET_US: u32 = 100;

/// Default holographic frame budget in microseconds (`4.0 ms`).
pub const DEFAULT_HOLO_FRAME_BUDGET_US: u32 = 4_000;

/// Hard maximum holographic frame budget in microseconds (`33.333 ms`).
pub const MAX_HOLO_FRAME_BUDGET_US: u32 = 33_333;

/// Minimum allowed foil/bloom layer stack capacity.
pub const MIN_FOIL_BLOOM_LAYERS: u16 = 1;

/// Default foil/bloom layer stack capacity.
pub const DEFAULT_FOIL_BLOOM_LAYERS: u16 = 4;

/// Hard upper bound for foil/bloom layer stack capacity.
pub const MAX_FOIL_BLOOM_LAYERS: u16 = 16;

/// Full-opacity basis-point scale (`10_000` bps = 100%).
pub const OPACITY_BPS_SCALE: u16 = 10_000;

/// Re-exported max render dimension from [`crate::error::MAX_HOLO_DIMENSION`].
pub const MAX_HOLO_RENDER_DIM: u32 = MAX_HOLO_DIMENSION;

/// Re-exported default render size from [`crate::scene11_holo_summon::SCENE11_DEFAULT_SIZE`].
pub const DEFAULT_HOLO_RENDER_SIZE: u32 = SCENE11_DEFAULT_SIZE;

/// Clamped pass-budget allocation obeying `allocated_after_us <= frame_budget_us`
/// and `granted_us + deferred_us == requested_us`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassBudgetAllocation {
    pub allocated_after_us: u32,
    pub frame_budget_us: u32,
    pub granted_us: u32,
    pub deferred_us: u32,
}

/// Clamped foil/bloom layer stack reservation obeying `active_after <= cap`
/// and `granted + rejected == requested`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerStackAllocation {
    pub active_after: u16,
    pub cap: u16,
    pub granted: u16,
    pub rejected: u16,
}

/// Clamps a holographic frame budget into
/// `[MIN_HOLO_FRAME_BUDGET_US, MAX_HOLO_FRAME_BUDGET_US]`.
#[must_use]
pub const fn clamp_holo_frame_budget_us_pure(requested_us: u32) -> u32 {
    if requested_us < MIN_HOLO_FRAME_BUDGET_US {
        MIN_HOLO_FRAME_BUDGET_US
    } else if requested_us > MAX_HOLO_FRAME_BUDGET_US {
        MAX_HOLO_FRAME_BUDGET_US
    } else {
        requested_us
    }
}

/// Allocates render pass time inside a clamped frame budget, guaranteeing
/// `allocated_after_us <= frame_budget_us` and `granted_us + deferred_us == pass_cost_us`.
#[must_use]
pub const fn allocate_holo_pass_budget_pure(
    allocated_us: u32,
    frame_budget_us: u32,
    pass_cost_us: u32,
) -> PassBudgetAllocation {
    let eff_budget = clamp_holo_frame_budget_us_pure(frame_budget_us);
    let eff_allocated = if allocated_us > eff_budget {
        eff_budget
    } else {
        allocated_us
    };
    let headroom = eff_budget - eff_allocated;
    let granted_us = if pass_cost_us <= headroom {
        pass_cost_us
    } else {
        headroom
    };
    let deferred_us = pass_cost_us - granted_us;
    PassBudgetAllocation {
        allocated_after_us: eff_allocated + granted_us,
        frame_budget_us: eff_budget,
        granted_us,
        deferred_us,
    }
}

/// Clamps a foil/bloom layer cap into `[MIN_FOIL_BLOOM_LAYERS, MAX_FOIL_BLOOM_LAYERS]`.
#[must_use]
pub const fn clamp_foil_bloom_layers_pure(requested_layers: u16) -> u16 {
    if requested_layers < MIN_FOIL_BLOOM_LAYERS {
        MIN_FOIL_BLOOM_LAYERS
    } else if requested_layers > MAX_FOIL_BLOOM_LAYERS {
        MAX_FOIL_BLOOM_LAYERS
    } else {
        requested_layers
    }
}

/// Pushes foil/bloom layers against a clamped cap, conserving
/// `granted + rejected == add_layers` and `active_after <= cap`.
#[must_use]
pub const fn push_foil_bloom_layers_pure(
    active_layers: u16,
    requested_cap: u16,
    add_layers: u16,
) -> LayerStackAllocation {
    let eff_cap = clamp_foil_bloom_layers_pure(requested_cap);
    let eff_active = if active_layers > eff_cap {
        eff_cap
    } else {
        active_layers
    };
    let headroom = eff_cap - eff_active;
    let granted = if add_layers <= headroom {
        add_layers
    } else {
        headroom
    };
    let rejected = add_layers - granted;
    LayerStackAllocation {
        active_after: eff_active + granted,
        cap: eff_cap,
        granted,
        rejected,
    }
}

/// Clamps an opacity value in basis points strictly into `0..=OPACITY_BPS_SCALE`.
#[must_use]
pub const fn clamp_opacity_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > OPACITY_BPS_SCALE {
        OPACITY_BPS_SCALE
    } else {
        raw_bps
    }
}

/// Integer Porter-Duff source-over opacity composition in basis points (`0..=10_000`).
#[must_use]
pub const fn blend_opacity_bps_pure(src_bps: u16, dst_bps: u16) -> u16 {
    let src = clamp_opacity_bps_pure(src_bps) as u64;
    let dst = clamp_opacity_bps_pure(dst_bps) as u64;
    let scale = OPACITY_BPS_SCALE as u64;
    let inv_src = scale - src;
    let blended = src + (dst * inv_src) / scale;
    if blended > scale {
        OPACITY_BPS_SCALE
    } else {
        blended as u16
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_holo_pass_budget_and_layer_cap_bounds() {
        let allocated_us: u32 = kani::any();
        let frame_budget_us: u32 = kani::any();
        let pass_cost_us: u32 = kani::any();

        let alloc = allocate_holo_pass_budget_pure(allocated_us, frame_budget_us, pass_cost_us);
        assert!(alloc.frame_budget_us >= MIN_HOLO_FRAME_BUDGET_US);
        assert!(alloc.frame_budget_us <= MAX_HOLO_FRAME_BUDGET_US);
        assert!(alloc.allocated_after_us <= alloc.frame_budget_us);
        assert!(alloc.granted_us + alloc.deferred_us == pass_cost_us);

        let active_layers: u16 = kani::any();
        let requested_cap: u16 = kani::any();
        let add_layers: u16 = kani::any();

        let layers = push_foil_bloom_layers_pure(active_layers, requested_cap, add_layers);
        assert!(layers.cap >= MIN_FOIL_BLOOM_LAYERS);
        assert!(layers.cap <= MAX_FOIL_BLOOM_LAYERS);
        assert!(layers.active_after <= layers.cap);
        assert!(layers.granted + layers.rejected == add_layers);
    }

    #[kani::proof]
    fn kani_opacity_bps_clamp_and_source_over_bounded() {
        let src_raw: u16 = kani::any();
        let dst_raw: u16 = kani::any();
        let src = clamp_opacity_bps_pure(src_raw);
        let dst = clamp_opacity_bps_pure(dst_raw);
        assert!(src <= OPACITY_BPS_SCALE);
        assert!(dst <= OPACITY_BPS_SCALE);

        let blended = blend_opacity_bps_pure(src_raw, dst_raw);
        assert!(blended <= OPACITY_BPS_SCALE);
        assert!(blended >= src);
        if src == OPACITY_BPS_SCALE || dst == OPACITY_BPS_SCALE {
            assert!(blended == OPACITY_BPS_SCALE);
        }
        if src == 0 {
            assert!(blended == dst);
        }
    }
}

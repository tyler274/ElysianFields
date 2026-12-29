#![forbid(unsafe_code)]
//! Pure-integer strand-count, Marschner roughness, and cuticle shift-angle
//! bounds for `bevy-wesl-hair`.
//!
//! Zero floats, zero unordered maps, zero wall-clock APIs, zero PRNG, and
//! `wasm32`-clean so desktop and browser shaders share identical clamped bounds
//! and fail-closed validation.

use thiserror::Error;

use crate::uniforms::HAIR_UNIFORM_BYTES;
use crate::{HairPermutation, HairPreset};

/// Minimum allowed hair strand count.
pub const MIN_HAIR_STRANDS: u32 = 1;

/// Default hair strand budget for hero character rendering.
pub const DEFAULT_HAIR_STRANDS: u32 = 16_384;

/// Maximum allowed hair strand count.
pub const MAX_HAIR_STRANDS: u32 = 262_144;

/// Minimum allowed longitudinal or azimuthal roughness in basis points (`0.01`).
pub const MIN_ROUGHNESS_BPS: u32 = 100;

/// Default longitudinal roughness in basis points (`0.24`).
pub const DEFAULT_LONGITUDINAL_ROUGHNESS_BPS: u32 = 2_400;

/// Default azimuthal roughness in basis points (`0.32`).
pub const DEFAULT_AZIMUTHAL_ROUGHNESS_BPS: u32 = 3_200;

/// Maximum allowed longitudinal or azimuthal roughness in basis points (`1.00`).
pub const MAX_ROUGHNESS_BPS: u32 = 10_000;

/// Minimum allowed cuticle scale shift angle in decidegrees (`-10.0 deg`).
pub const MIN_CUTICLE_SHIFT_DECIDEG: i32 = -100;

/// Default cuticle scale shift angle in decidegrees (`-3.0 deg`).
pub const DEFAULT_CUTICLE_SHIFT_DECIDEG: i32 = -30;

/// Maximum allowed cuticle scale shift angle in decidegrees (`+10.0 deg`).
pub const MAX_CUTICLE_SHIFT_DECIDEG: i32 = 100;

/// Number of built-in hair presets reused from [`HairPreset`].
pub const HAIR_PRESET_COUNT: usize = HairPreset::ALL.len();

/// Number of compile-time hair shader permutations reused from [`HairPermutation`].
pub const HAIR_PERMUTATION_COUNT: usize = HairPermutation::ALL.len();

/// Uniform ABI byte size reused from [`HAIR_UNIFORM_BYTES`].
pub const HAIR_BOUNDS_UNIFORM_BYTES: usize = HAIR_UNIFORM_BYTES;

/// Number of unconditional Kani proof harnesses provided by this module.
pub const HAIR_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed validation errors emitted by fail-closed hair bounds checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum HairBoundsError {
    /// Requested strand count fell outside `[min, max]`.
    #[error("hair strand count {requested} outside [{min}, {max}]")]
    InvalidStrandCount {
        /// Requested strand count.
        requested: u32,
        /// Minimum allowed strand count.
        min: u32,
        /// Maximum allowed strand count.
        max: u32,
    },
    /// Requested roughness fell outside `[min, max]` basis points.
    #[error("hair {axis} roughness {requested} bps outside [{min}, {max}]")]
    InvalidRoughnessBps {
        /// Roughness axis (`"longitudinal"` or `"azimuthal"`).
        axis: &'static str,
        /// Requested roughness in basis points.
        requested: u32,
        /// Minimum allowed roughness in basis points.
        min: u32,
        /// Maximum allowed roughness in basis points.
        max: u32,
    },
    /// Requested cuticle shift angle fell outside `[min, max]` decidegrees.
    #[error("hair cuticle shift {requested} decideg outside [{min}, {max}]")]
    InvalidCuticleShiftDecideg {
        /// Requested shift angle in decidegrees.
        requested: i32,
        /// Minimum allowed shift angle in decidegrees.
        min: i32,
        /// Maximum allowed shift angle in decidegrees.
        max: i32,
    },
}

/// Validated pure-integer strand-count, roughness, and cuticle shift parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HairStrandAndRoughnessParams {
    /// Active strand cap in `[MIN_HAIR_STRANDS, MAX_HAIR_STRANDS]`.
    pub strand_count: u32,
    /// Longitudinal roughness in `[MIN_ROUGHNESS_BPS, MAX_ROUGHNESS_BPS]`.
    pub longitudinal_roughness_bps: u32,
    /// Azimuthal roughness in `[MIN_ROUGHNESS_BPS, MAX_ROUGHNESS_BPS]`.
    pub azimuthal_roughness_bps: u32,
    /// Cuticle scale shift angle in `[MIN_CUTICLE_SHIFT_DECIDEG, MAX_CUTICLE_SHIFT_DECIDEG]`.
    pub cuticle_shift_decideg: i32,
}

impl Default for HairStrandAndRoughnessParams {
    fn default() -> Self {
        Self {
            strand_count: DEFAULT_HAIR_STRANDS,
            longitudinal_roughness_bps: DEFAULT_LONGITUDINAL_ROUGHNESS_BPS,
            azimuthal_roughness_bps: DEFAULT_AZIMUTHAL_ROUGHNESS_BPS,
            cuticle_shift_decideg: DEFAULT_CUTICLE_SHIFT_DECIDEG,
        }
    }
}

impl HairStrandAndRoughnessParams {
    /// Returns `true` iff every parameter lies inside its canonical inclusive range.
    #[must_use]
    pub const fn invariants_hold(self) -> bool {
        self.strand_count >= MIN_HAIR_STRANDS
            && self.strand_count <= MAX_HAIR_STRANDS
            && self.longitudinal_roughness_bps >= MIN_ROUGHNESS_BPS
            && self.longitudinal_roughness_bps <= MAX_ROUGHNESS_BPS
            && self.azimuthal_roughness_bps >= MIN_ROUGHNESS_BPS
            && self.azimuthal_roughness_bps <= MAX_ROUGHNESS_BPS
            && self.cuticle_shift_decideg >= MIN_CUTICLE_SHIFT_DECIDEG
            && self.cuticle_shift_decideg <= MAX_CUTICLE_SHIFT_DECIDEG
    }

    /// Returns the uniform buffer byte size matching the shader ABI.
    #[must_use]
    pub const fn uniform_bytes(self) -> usize {
        HAIR_BOUNDS_UNIFORM_BYTES
    }

    /// Applies a lobe offset to the cuticle shift angle and clamps back to `[-100, 100]`.
    #[must_use]
    pub const fn shifted_lobe_angle_decideg(self, lobe_offset_decideg: i32) -> i32 {
        let sum = self
            .cuticle_shift_decideg
            .saturating_add(lobe_offset_decideg);
        clamp_cuticle_shift_decideg_pure(sum)
    }
}

/// Exact accounting result of admitting strands against a clamped strand cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HairStrandAllocation {
    /// Clamped maximum strand cap in `[MIN_HAIR_STRANDS, MAX_HAIR_STRANDS]`.
    pub max_strands: u32,
    /// Clamped prior active strand count in `[0, max_strands]`.
    pub prior_active: u32,
    /// Requested additional strands.
    pub requested: u32,
    /// Strands admitted without exceeding `max_strands`.
    pub admitted: u32,
    /// Strands culled because the strand cap was reached.
    pub culled: u32,
    /// Resulting active strand count (`prior_active + admitted`).
    pub new_active: u32,
}

impl HairStrandAllocation {
    /// Returns `true` iff cap bounds and exact admitted/culled conservation hold.
    #[must_use]
    pub const fn invariants_hold(self) -> bool {
        let cap_ok = self.max_strands >= MIN_HAIR_STRANDS && self.max_strands <= MAX_HAIR_STRANDS;
        let len_ok = self.prior_active <= self.max_strands && self.new_active <= self.max_strands;
        let req_ok = match self.admitted.checked_add(self.culled) {
            Some(total) => total == self.requested,
            None => false,
        };
        let next_ok = match self.prior_active.checked_add(self.admitted) {
            Some(total) => total == self.new_active,
            None => false,
        };
        cap_ok && len_ok && req_ok && next_ok
    }
}

/// Clamps a hair strand count into `[MIN_HAIR_STRANDS, MAX_HAIR_STRANDS]`.
#[must_use]
pub const fn clamp_hair_strand_count_pure(requested: u32) -> u32 {
    if requested < MIN_HAIR_STRANDS {
        MIN_HAIR_STRANDS
    } else if requested > MAX_HAIR_STRANDS {
        MAX_HAIR_STRANDS
    } else {
        requested
    }
}

/// Fail-closed check ensuring a hair strand count lies within canonical bounds.
pub const fn validate_hair_strand_count(requested: u32) -> Result<u32, HairBoundsError> {
    if requested < MIN_HAIR_STRANDS || requested > MAX_HAIR_STRANDS {
        return Err(HairBoundsError::InvalidStrandCount {
            requested,
            min: MIN_HAIR_STRANDS,
            max: MAX_HAIR_STRANDS,
        });
    }
    Ok(requested)
}

/// Admits up to `requested` strands against a clamped strand cap with exact conservation.
#[must_use]
pub const fn allocate_hair_strands_bounded_pure(
    prior_active: u32,
    requested: u32,
    max_strands: u32,
) -> HairStrandAllocation {
    let clamped_cap = clamp_hair_strand_count_pure(max_strands);
    let clamped_prior = if prior_active > clamped_cap {
        clamped_cap
    } else {
        prior_active
    };
    let available = clamped_cap - clamped_prior;
    let admitted = if requested <= available {
        requested
    } else {
        available
    };
    let culled = requested - admitted;
    let new_active = clamped_prior + admitted;
    HairStrandAllocation {
        max_strands: clamped_cap,
        prior_active: clamped_prior,
        requested,
        admitted,
        culled,
        new_active,
    }
}

/// Clamps a longitudinal or azimuthal roughness value into `[100, 10_000]` bps.
#[must_use]
pub const fn clamp_roughness_bps_pure(requested_bps: u32) -> u32 {
    if requested_bps < MIN_ROUGHNESS_BPS {
        MIN_ROUGHNESS_BPS
    } else if requested_bps > MAX_ROUGHNESS_BPS {
        MAX_ROUGHNESS_BPS
    } else {
        requested_bps
    }
}

/// Fail-closed validation for a roughness axis in basis points.
pub const fn validate_roughness_bps(
    axis: &'static str,
    requested_bps: u32,
) -> Result<u32, HairBoundsError> {
    if requested_bps < MIN_ROUGHNESS_BPS || requested_bps > MAX_ROUGHNESS_BPS {
        return Err(HairBoundsError::InvalidRoughnessBps {
            axis,
            requested: requested_bps,
            min: MIN_ROUGHNESS_BPS,
            max: MAX_ROUGHNESS_BPS,
        });
    }
    Ok(requested_bps)
}

/// Clamps a cuticle shift angle into `[-100, 100]` decidegrees.
#[must_use]
pub const fn clamp_cuticle_shift_decideg_pure(requested_decideg: i32) -> i32 {
    if requested_decideg < MIN_CUTICLE_SHIFT_DECIDEG {
        MIN_CUTICLE_SHIFT_DECIDEG
    } else if requested_decideg > MAX_CUTICLE_SHIFT_DECIDEG {
        MAX_CUTICLE_SHIFT_DECIDEG
    } else {
        requested_decideg
    }
}

/// Fail-closed validation for a cuticle shift angle in decidegrees.
pub const fn validate_cuticle_shift_decideg(
    requested_decideg: i32,
) -> Result<i32, HairBoundsError> {
    if requested_decideg < MIN_CUTICLE_SHIFT_DECIDEG
        || requested_decideg > MAX_CUTICLE_SHIFT_DECIDEG
    {
        return Err(HairBoundsError::InvalidCuticleShiftDecideg {
            requested: requested_decideg,
            min: MIN_CUTICLE_SHIFT_DECIDEG,
            max: MAX_CUTICLE_SHIFT_DECIDEG,
        });
    }
    Ok(requested_decideg)
}

/// Clamps all hair strand, roughness, and cuticle shift parameters into canonical bounds.
#[must_use]
pub const fn clamp_hair_params_pure(
    strand_count: u32,
    longitudinal_roughness_bps: u32,
    azimuthal_roughness_bps: u32,
    cuticle_shift_decideg: i32,
) -> HairStrandAndRoughnessParams {
    HairStrandAndRoughnessParams {
        strand_count: clamp_hair_strand_count_pure(strand_count),
        longitudinal_roughness_bps: clamp_roughness_bps_pure(longitudinal_roughness_bps),
        azimuthal_roughness_bps: clamp_roughness_bps_pure(azimuthal_roughness_bps),
        cuticle_shift_decideg: clamp_cuticle_shift_decideg_pure(cuticle_shift_decideg),
    }
}

/// Fail-closed validation across strand count, longitudinal/azimuthal roughness, and cuticle shift.
pub const fn validate_hair_params(
    strand_count: u32,
    longitudinal_roughness_bps: u32,
    azimuthal_roughness_bps: u32,
    cuticle_shift_decideg: i32,
) -> Result<HairStrandAndRoughnessParams, HairBoundsError> {
    let strand_count = match validate_hair_strand_count(strand_count) {
        Ok(v) => v,
        Err(e) => return Err(e),
    };
    let longitudinal_roughness_bps =
        match validate_roughness_bps("longitudinal", longitudinal_roughness_bps) {
            Ok(v) => v,
            Err(e) => return Err(e),
        };
    let azimuthal_roughness_bps = match validate_roughness_bps("azimuthal", azimuthal_roughness_bps)
    {
        Ok(v) => v,
        Err(e) => return Err(e),
    };
    let cuticle_shift_decideg = match validate_cuticle_shift_decideg(cuticle_shift_decideg) {
        Ok(v) => v,
        Err(e) => return Err(e),
    };
    Ok(HairStrandAndRoughnessParams {
        strand_count,
        longitudinal_roughness_bps,
        azimuthal_roughness_bps,
        cuticle_shift_decideg,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_hair_strand_count_cap_and_allocation_bounds() {
        let prior: u32 = kani::any();
        let requested: u32 = kani::any();
        let max_strands: u32 = kani::any();

        let clamped = clamp_hair_strand_count_pure(max_strands);
        assert!(clamped >= MIN_HAIR_STRANDS && clamped <= MAX_HAIR_STRANDS);

        let alloc = allocate_hair_strands_bounded_pure(prior, requested, max_strands);
        assert!(alloc.invariants_hold());
        assert!(alloc.max_strands == clamped);
        assert!(alloc.admitted + alloc.culled == requested);
        assert!(alloc.prior_active + alloc.admitted == alloc.new_active);
        assert!(alloc.new_active <= alloc.max_strands);

        let valid = validate_hair_strand_count(max_strands);
        let in_range = max_strands >= MIN_HAIR_STRANDS && max_strands <= MAX_HAIR_STRANDS;
        assert!(valid.is_ok() == in_range);
    }

    #[kani::proof]
    fn proof_hair_roughness_bps_and_cuticle_shift_bounds() {
        let strands: u32 = kani::any();
        let long_bps: u32 = kani::any();
        let azim_bps: u32 = kani::any();
        let shift_decideg: i32 = kani::any();
        let offset_decideg: i32 = kani::any();

        let params = clamp_hair_params_pure(strands, long_bps, azim_bps, shift_decideg);
        assert!(params.invariants_hold());
        assert!(params.uniform_bytes() == HAIR_UNIFORM_BYTES);

        let shifted = params.shifted_lobe_angle_decideg(offset_decideg);
        assert!(shifted >= MIN_CUTICLE_SHIFT_DECIDEG && shifted <= MAX_CUTICLE_SHIFT_DECIDEG);

        let valid = validate_hair_params(strands, long_bps, azim_bps, shift_decideg);
        let in_range = strands >= MIN_HAIR_STRANDS
            && strands <= MAX_HAIR_STRANDS
            && long_bps >= MIN_ROUGHNESS_BPS
            && long_bps <= MAX_ROUGHNESS_BPS
            && azim_bps >= MIN_ROUGHNESS_BPS
            && azim_bps <= MAX_ROUGHNESS_BPS
            && shift_decideg >= MIN_CUTICLE_SHIFT_DECIDEG
            && shift_decideg <= MAX_CUTICLE_SHIFT_DECIDEG;
        assert!(valid.is_ok() == in_range);
    }
}

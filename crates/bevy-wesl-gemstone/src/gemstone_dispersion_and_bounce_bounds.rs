//! Pure-integer milli-IOR clamping (`1_000..=3_000`), Abbe dispersion number
//! bounds (`10..=100`), and internal reflection bounce caps (`1..=MAX_GEM_BOUNCES`)
//! for `bevy-wesl-gemstone`.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

use crate::uniforms::{DEFAULT_DESKTOP_BOUNCES, DEFAULT_WEBGL2_BOUNCES, MAX_GEMSTONE_BOUNCES};

/// Minimum physical index of refraction in milli-IOR units (`1.000`, vacuum).
pub const MIN_GEMSTONE_IOR_MILLI: u32 = 1_000;

/// Canonical diamond index of refraction in milli-IOR units (`2.417`).
pub const DEFAULT_DIAMOND_IOR_MILLI: u32 = 2_417;

/// Maximum supported index of refraction in milli-IOR units (`3.000`).
pub const MAX_GEMSTONE_IOR_MILLI: u32 = 3_000;

/// Minimum supported Abbe dispersion number (`10`, very high dispersion).
pub const MIN_ABBE_NUMBER: u32 = 10;

/// Default representative Abbe dispersion number (`55`, diamond-class).
pub const DEFAULT_ABBE_NUMBER: u32 = 55;

/// Maximum supported Abbe dispersion number (`100`, very low dispersion).
pub const MAX_ABBE_NUMBER: u32 = 100;

/// Minimum internal reflection bounce count (`1`).
pub const MIN_GEM_BOUNCES: u32 = 1;

/// Maximum internal reflection bounce count reused from [`MAX_GEMSTONE_BOUNCES`].
pub const MAX_GEM_BOUNCES: u32 = MAX_GEMSTONE_BOUNCES;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const GEMSTONE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Pure-integer spectral gemstone optical parameter bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GemstoneOpticalBounds {
    /// Refractive index in milli-IOR units (`1_000..=3_000`).
    pub ior_milli: u32,
    /// Abbe dispersion number (`10..=100`).
    pub abbe_number: u32,
    /// Internal reflection bounce cap (`1..=MAX_GEM_BOUNCES`).
    pub max_bounces: u32,
}

impl Default for GemstoneOpticalBounds {
    fn default() -> Self {
        Self {
            ior_milli: DEFAULT_DIAMOND_IOR_MILLI,
            abbe_number: DEFAULT_ABBE_NUMBER,
            max_bounces: DEFAULT_DESKTOP_BOUNCES,
        }
    }
}

/// Validation failures returned by gemstone dispersion and bounce bound checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GemstoneBoundsError {
    /// Milli-IOR fell outside `MIN_GEMSTONE_IOR_MILLI..=MAX_GEMSTONE_IOR_MILLI`.
    IorOutOfBounds { ior_milli: u32 },
    /// Abbe number fell outside `MIN_ABBE_NUMBER..=MAX_ABBE_NUMBER`.
    AbbeNumberOutOfBounds { abbe_number: u32 },
    /// Bounce count fell outside `MIN_GEM_BOUNCES..=MAX_GEM_BOUNCES`.
    BounceCapOutOfBounds { bounces: u32 },
}

const fn clamp_u32(value: u32, min: u32, max: u32) -> u32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// Idempotently clamps refractive index into `MIN_GEMSTONE_IOR_MILLI..=MAX_GEMSTONE_IOR_MILLI`.
#[must_use]
pub const fn clamp_gemstone_ior_milli_pure(requested: u32) -> u32 {
    clamp_u32(requested, MIN_GEMSTONE_IOR_MILLI, MAX_GEMSTONE_IOR_MILLI)
}

/// Strictly validates milli-IOR bounds (`1_000..=3_000`).
pub const fn validate_gemstone_ior_milli_pure(ior_milli: u32) -> Result<u32, GemstoneBoundsError> {
    if ior_milli < MIN_GEMSTONE_IOR_MILLI || ior_milli > MAX_GEMSTONE_IOR_MILLI {
        return Err(GemstoneBoundsError::IorOutOfBounds { ior_milli });
    }
    Ok(ior_milli)
}

/// Idempotently clamps Abbe dispersion number into `MIN_ABBE_NUMBER..=MAX_ABBE_NUMBER`.
#[must_use]
pub const fn clamp_abbe_number_pure(requested: u32) -> u32 {
    clamp_u32(requested, MIN_ABBE_NUMBER, MAX_ABBE_NUMBER)
}

/// Strictly validates Abbe dispersion number bounds (`10..=100`).
pub const fn validate_abbe_number_pure(abbe_number: u32) -> Result<u32, GemstoneBoundsError> {
    if abbe_number < MIN_ABBE_NUMBER || abbe_number > MAX_ABBE_NUMBER {
        return Err(GemstoneBoundsError::AbbeNumberOutOfBounds { abbe_number });
    }
    Ok(abbe_number)
}

/// Idempotently clamps internal reflection bounces into `MIN_GEM_BOUNCES..=MAX_GEM_BOUNCES`.
#[must_use]
pub const fn clamp_gem_bounces_pure(requested: u32) -> u32 {
    clamp_u32(requested, MIN_GEM_BOUNCES, MAX_GEM_BOUNCES)
}

/// Strictly validates internal reflection bounce bounds (`1..=MAX_GEM_BOUNCES`).
pub const fn validate_gem_bounces_pure(bounces: u32) -> Result<u32, GemstoneBoundsError> {
    if bounces < MIN_GEM_BOUNCES || bounces > MAX_GEM_BOUNCES {
        return Err(GemstoneBoundsError::BounceCapOutOfBounds { bounces });
    }
    Ok(bounces)
}

/// Idempotently clamps all fields of [`GemstoneOpticalBounds`].
#[must_use]
pub const fn clamp_gemstone_optical_bounds_pure(
    bounds: GemstoneOpticalBounds,
) -> GemstoneOpticalBounds {
    GemstoneOpticalBounds {
        ior_milli: clamp_gemstone_ior_milli_pure(bounds.ior_milli),
        abbe_number: clamp_abbe_number_pure(bounds.abbe_number),
        max_bounces: clamp_gem_bounces_pure(bounds.max_bounces),
    }
}

/// Strictly validates all fields of [`GemstoneOpticalBounds`].
pub const fn validate_gemstone_optical_bounds_pure(
    bounds: GemstoneOpticalBounds,
) -> Result<GemstoneOpticalBounds, GemstoneBoundsError> {
    if let Err(err) = validate_gemstone_ior_milli_pure(bounds.ior_milli) {
        return Err(err);
    }
    if let Err(err) = validate_abbe_number_pure(bounds.abbe_number) {
        return Err(err);
    }
    if let Err(err) = validate_gem_bounces_pure(bounds.max_bounces) {
        return Err(err);
    }
    Ok(bounds)
}

/// Computes integer spectral dispersion spread `(n - 1) / V` in milli-IOR
/// units using clamped inputs (`0..=200`, zero division by zero).
#[must_use]
pub const fn dispersion_spread_milli_pure(ior_milli: u32, abbe_number: u32) -> u32 {
    let clamped_ior = clamp_gemstone_ior_milli_pure(ior_milli);
    let clamped_abbe = clamp_abbe_number_pure(abbe_number);
    (clamped_ior - MIN_GEMSTONE_IOR_MILLI) / clamped_abbe
}

/// Returns the default bounce budget for WebGL2 LDR or Desktop HDR profiles.
#[must_use]
pub const fn default_profile_bounces_pure(webgl2_ldr: bool) -> u32 {
    if webgl2_ldr {
        DEFAULT_WEBGL2_BOUNCES
    } else {
        DEFAULT_DESKTOP_BOUNCES
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        GemstoneOpticalBounds, MAX_ABBE_NUMBER, MAX_GEM_BOUNCES, MAX_GEMSTONE_IOR_MILLI,
        MIN_ABBE_NUMBER, MIN_GEM_BOUNCES, MIN_GEMSTONE_IOR_MILLI, clamp_abbe_number_pure,
        clamp_gem_bounces_pure, clamp_gemstone_ior_milli_pure, clamp_gemstone_optical_bounds_pure,
        default_profile_bounces_pure, dispersion_spread_milli_pure, validate_abbe_number_pure,
        validate_gem_bounces_pure, validate_gemstone_ior_milli_pure,
        validate_gemstone_optical_bounds_pure,
    };

    #[kani::proof]
    fn kani_gemstone_ior_and_abbe_dispersion_bounds() {
        let ior_milli: u32 = kani::any();
        let abbe_number: u32 = kani::any();

        let clamped_ior = clamp_gemstone_ior_milli_pure(ior_milli);
        assert!(clamped_ior >= MIN_GEMSTONE_IOR_MILLI && clamped_ior <= MAX_GEMSTONE_IOR_MILLI);
        assert_eq!(clamp_gemstone_ior_milli_pure(clamped_ior), clamped_ior);
        assert_eq!(
            validate_gemstone_ior_milli_pure(ior_milli).is_ok(),
            ior_milli >= MIN_GEMSTONE_IOR_MILLI && ior_milli <= MAX_GEMSTONE_IOR_MILLI
        );

        let clamped_abbe = clamp_abbe_number_pure(abbe_number);
        assert!(clamped_abbe >= MIN_ABBE_NUMBER && clamped_abbe <= MAX_ABBE_NUMBER);
        assert_eq!(clamp_abbe_number_pure(clamped_abbe), clamped_abbe);
        assert_eq!(
            validate_abbe_number_pure(abbe_number).is_ok(),
            abbe_number >= MIN_ABBE_NUMBER && abbe_number <= MAX_ABBE_NUMBER
        );

        let spread = dispersion_spread_milli_pure(ior_milli, abbe_number);
        assert!(spread <= 200);
        if clamped_ior == MIN_GEMSTONE_IOR_MILLI {
            assert_eq!(spread, 0);
        }
    }

    #[kani::proof]
    fn kani_gemstone_bounce_cap_and_profile_bounds() {
        let bounces: u32 = kani::any();
        let webgl2_ldr: bool = kani::any();
        let ior_milli: u32 = kani::any();
        let abbe_number: u32 = kani::any();

        let clamped_b = clamp_gem_bounces_pure(bounces);
        assert!(clamped_b >= MIN_GEM_BOUNCES && clamped_b <= MAX_GEM_BOUNCES);
        assert_eq!(clamp_gem_bounces_pure(clamped_b), clamped_b);
        assert_eq!(
            validate_gem_bounces_pure(bounces).is_ok(),
            bounces >= MIN_GEM_BOUNCES && bounces <= MAX_GEM_BOUNCES
        );

        let profile_b = default_profile_bounces_pure(webgl2_ldr);
        assert!(profile_b >= MIN_GEM_BOUNCES && profile_b <= MAX_GEM_BOUNCES);
        assert!(default_profile_bounces_pure(true) <= default_profile_bounces_pure(false));

        let raw = GemstoneOpticalBounds {
            ior_milli,
            abbe_number,
            max_bounces: bounces,
        };
        assert!(
            validate_gemstone_optical_bounds_pure(clamp_gemstone_optical_bounds_pure(raw)).is_ok()
        );
    }
}

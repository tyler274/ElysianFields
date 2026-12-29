#![forbid(unsafe_code)]
//! Pure-integer rain wetness film-thickness, droplet contact-angle, and
//! monotonic wetness-to-roughness basis-point bounds for `bevy-wesl-wetness`.
//!
//! Zero floats, zero unordered maps, zero wall-clock reads, zero PRNG state,
//! `wasm32`-clean, and strictly pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::WetnessShaderKind;

/// Minimum rain wetness film thickness in micrometers (`0 um`, completely dry).
pub const MIN_FILM_THICKNESS_UM: u16 = 0;

/// Maximum rain wetness film thickness in micrometers (`2_000 um` = `2 mm`).
pub const MAX_FILM_THICKNESS_UM: u16 = 2_000;

/// Default rain wetness film thickness in micrometers (`1_000 um` = `1 mm`).
pub const DEFAULT_FILM_THICKNESS_UM: u16 = 1_000;

/// Minimum droplet contact angle in decidegrees (`0.0 deg`, complete wetting).
pub const MIN_CONTACT_ANGLE_DDEG: u16 = 0;

/// Maximum droplet contact angle in decidegrees (`180.0 deg`, superhydrophobic).
pub const MAX_CONTACT_ANGLE_DDEG: u16 = 1_800;

/// Default neutral droplet contact angle in decidegrees (`90.0 deg`).
pub const DEFAULT_CONTACT_ANGLE_DDEG: u16 = 900;

/// Minimum normalized wetness in basis points (`0` = dry).
pub const MIN_WETNESS_BPS: u16 = 0;

/// Maximum normalized wetness in basis points (`10_000` = fully saturated).
pub const MAX_WETNESS_BPS: u16 = 10_000;

/// Minimum clamped surface roughness in basis points (`0.025`), matching
/// `WetnessOpticalConfig::film_roughness` lower bound.
pub const MIN_ROUGHNESS_BPS: u16 = 250;

/// Maximum clamped surface roughness in basis points (`1.0`).
pub const MAX_ROUGHNESS_BPS: u16 = 10_000;

/// Default dry reference roughness in basis points (`0.68`).
pub const DEFAULT_DRY_ROUGHNESS_BPS: u16 = 6_800;

/// Default wet clearcoat reference roughness in basis points (`0.068`).
pub const DEFAULT_WET_ROUGHNESS_BPS: u16 = 680;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const WETNESS_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

const _: () = {
    assert!(MIN_FILM_THICKNESS_UM == 0);
    assert!(MAX_FILM_THICKNESS_UM == 2_000);
    assert!(DEFAULT_FILM_THICKNESS_UM <= MAX_FILM_THICKNESS_UM);
    assert!(MIN_CONTACT_ANGLE_DDEG == 0);
    assert!(MAX_CONTACT_ANGLE_DDEG == 1_800);
    assert!(DEFAULT_CONTACT_ANGLE_DDEG <= MAX_CONTACT_ANGLE_DDEG);
    assert!(MIN_WETNESS_BPS == 0);
    assert!(MAX_WETNESS_BPS == 10_000);
    assert!(MIN_ROUGHNESS_BPS >= 1);
    assert!(MIN_ROUGHNESS_BPS <= DEFAULT_WET_ROUGHNESS_BPS);
    assert!(DEFAULT_WET_ROUGHNESS_BPS <= DEFAULT_DRY_ROUGHNESS_BPS);
    assert!(DEFAULT_DRY_ROUGHNESS_BPS <= MAX_ROUGHNESS_BPS);
};

/// Fail-closed validation error for integer wetness film and angle parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WetnessBoundsError {
    /// Film thickness exceeds `MIN_FILM_THICKNESS_UM..=MAX_FILM_THICKNESS_UM`.
    #[error("film thickness {thickness_um} um out of bounds ({min}..={max})")]
    FilmThicknessOutOfBounds {
        /// Requested thickness in micrometers.
        thickness_um: u16,
        /// Inclusive minimum allowed thickness.
        min: u16,
        /// Inclusive maximum allowed thickness.
        max: u16,
    },
    /// Droplet contact angle exceeds `MIN_CONTACT_ANGLE_DDEG..=MAX_CONTACT_ANGLE_DDEG`.
    #[error("contact angle {angle_ddeg} ddeg out of bounds ({min}..={max})")]
    ContactAngleOutOfBounds {
        /// Requested contact angle in decidegrees.
        angle_ddeg: u16,
        /// Inclusive minimum allowed contact angle.
        min: u16,
        /// Inclusive maximum allowed contact angle.
        max: u16,
    },
    /// Normalized wetness exceeds `MIN_WETNESS_BPS..=MAX_WETNESS_BPS`.
    #[error("wetness {wetness_bps} bps out of bounds ({min}..={max})")]
    WetnessBpsOutOfBounds {
        /// Requested wetness in basis points.
        wetness_bps: u16,
        /// Inclusive minimum allowed wetness.
        min: u16,
        /// Inclusive maximum allowed wetness.
        max: u16,
    },
    /// Surface roughness exceeds `MIN_ROUGHNESS_BPS..=MAX_ROUGHNESS_BPS`.
    #[error("roughness {roughness_bps} bps out of bounds ({min}..={max})")]
    RoughnessBpsOutOfBounds {
        /// Requested roughness in basis points.
        roughness_bps: u16,
        /// Inclusive minimum allowed roughness.
        min: u16,
        /// Inclusive maximum allowed roughness.
        max: u16,
    },
}

/// Clamps rain wetness film thickness into `0..=2_000` micrometers.
#[must_use]
pub const fn clamp_film_thickness_um_pure(raw: u16) -> u16 {
    if raw > MAX_FILM_THICKNESS_UM {
        MAX_FILM_THICKNESS_UM
    } else {
        raw
    }
}

/// Returns `true` when `raw` lies within `MIN_FILM_THICKNESS_UM..=MAX_FILM_THICKNESS_UM`.
#[must_use]
pub const fn validate_film_thickness_um_pure(raw: u16) -> bool {
    raw <= MAX_FILM_THICKNESS_UM
}

/// Fail-closed validator for film thickness in micrometers.
pub const fn validate_film_thickness_um(raw: u16) -> Result<u16, WetnessBoundsError> {
    if validate_film_thickness_um_pure(raw) {
        Ok(raw)
    } else {
        Err(WetnessBoundsError::FilmThicknessOutOfBounds {
            thickness_um: raw,
            min: MIN_FILM_THICKNESS_UM,
            max: MAX_FILM_THICKNESS_UM,
        })
    }
}

/// Clamps droplet contact angle into `0..=1_800` decidegrees (`0.0..=180.0 deg`).
#[must_use]
pub const fn clamp_contact_angle_ddeg_pure(raw: u16) -> u16 {
    if raw > MAX_CONTACT_ANGLE_DDEG {
        MAX_CONTACT_ANGLE_DDEG
    } else {
        raw
    }
}

/// Returns `true` when `raw` lies within `MIN_CONTACT_ANGLE_DDEG..=MAX_CONTACT_ANGLE_DDEG`.
#[must_use]
pub const fn validate_contact_angle_ddeg_pure(raw: u16) -> bool {
    raw <= MAX_CONTACT_ANGLE_DDEG
}

/// Fail-closed validator for droplet contact angle in decidegrees.
pub const fn validate_contact_angle_ddeg(raw: u16) -> Result<u16, WetnessBoundsError> {
    if validate_contact_angle_ddeg_pure(raw) {
        Ok(raw)
    } else {
        Err(WetnessBoundsError::ContactAngleOutOfBounds {
            angle_ddeg: raw,
            min: MIN_CONTACT_ANGLE_DDEG,
            max: MAX_CONTACT_ANGLE_DDEG,
        })
    }
}

/// Clamps normalized wetness into `0..=10_000` basis points.
#[must_use]
pub const fn clamp_wetness_bps_pure(raw: u16) -> u16 {
    if raw > MAX_WETNESS_BPS {
        MAX_WETNESS_BPS
    } else {
        raw
    }
}

/// Clamps surface roughness into `MIN_ROUGHNESS_BPS..=MAX_ROUGHNESS_BPS` (`250..=10_000`).
#[must_use]
pub const fn clamp_roughness_bps_pure(raw: u16) -> u16 {
    if raw < MIN_ROUGHNESS_BPS {
        MIN_ROUGHNESS_BPS
    } else if raw > MAX_ROUGHNESS_BPS {
        MAX_ROUGHNESS_BPS
    } else {
        raw
    }
}

/// Monotonically modulates surface roughness basis points as wetness increases.
///
/// Guarantees:
/// - Both endpoint roughness values are clamped to `MIN_ROUGHNESS_BPS..=MAX_ROUGHNESS_BPS`.
/// - Effective wet endpoint never exceeds effective dry endpoint (`eff_wet <= eff_dry`).
/// - Increasing `wetness_bps` produces a strictly non-increasing roughness output using
///   widening integer floor interpolation (zero floating-point drift).
#[must_use]
pub const fn modulate_roughness_bps_pure(
    dry_roughness_bps: u16,
    wet_roughness_bps: u16,
    wetness_bps: u16,
) -> u16 {
    let eff_dry = clamp_roughness_bps_pure(dry_roughness_bps);
    let clamped_wet = clamp_roughness_bps_pure(wet_roughness_bps);
    let eff_wet = if clamped_wet <= eff_dry {
        clamped_wet
    } else {
        eff_dry
    };
    let w = clamp_wetness_bps_pure(wetness_bps);
    let span = (eff_dry - eff_wet) as u64;
    let drop = (span * (w as u64)) / (MAX_WETNESS_BPS as u64);
    ((eff_dry as u64) - drop) as u16
}

/// Returns `true` when the higher clamped wetness yields roughness `<=` the lower wetness.
#[must_use]
pub const fn is_wetness_roughness_monotonic_pure(
    dry_roughness_bps: u16,
    wet_roughness_bps: u16,
    w_a_bps: u16,
    w_b_bps: u16,
) -> bool {
    let ca = clamp_wetness_bps_pure(w_a_bps);
    let cb = clamp_wetness_bps_pure(w_b_bps);
    let ra = modulate_roughness_bps_pure(dry_roughness_bps, wet_roughness_bps, ca);
    let rb = modulate_roughness_bps_pure(dry_roughness_bps, wet_roughness_bps, cb);
    if ca <= cb { rb <= ra } else { ra <= rb }
}

/// Bounded pure-integer film, contact-angle, and roughness modulation descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WetnessFilmBounds {
    film_thickness_um: u16,
    contact_angle_ddeg: u16,
    wetness_bps: u16,
    dry_roughness_bps: u16,
    wet_roughness_bps: u16,
}

impl Default for WetnessFilmBounds {
    fn default() -> Self {
        Self {
            film_thickness_um: DEFAULT_FILM_THICKNESS_UM,
            contact_angle_ddeg: DEFAULT_CONTACT_ANGLE_DDEG,
            wetness_bps: MIN_WETNESS_BPS,
            dry_roughness_bps: DEFAULT_DRY_ROUGHNESS_BPS,
            wet_roughness_bps: DEFAULT_WET_ROUGHNESS_BPS,
        }
    }
}

impl WetnessFilmBounds {
    /// Constructs a descriptor by clamping all fields and enforcing `wet_roughness <= dry_roughness`.
    #[must_use]
    pub const fn new_clamped(
        film_thickness_um: u16,
        contact_angle_ddeg: u16,
        wetness_bps: u16,
        dry_roughness_bps: u16,
        wet_roughness_bps: u16,
    ) -> Self {
        let eff_dry = clamp_roughness_bps_pure(dry_roughness_bps);
        let clamped_wet = clamp_roughness_bps_pure(wet_roughness_bps);
        let eff_wet = if clamped_wet <= eff_dry {
            clamped_wet
        } else {
            eff_dry
        };
        Self {
            film_thickness_um: clamp_film_thickness_um_pure(film_thickness_um),
            contact_angle_ddeg: clamp_contact_angle_ddeg_pure(contact_angle_ddeg),
            wetness_bps: clamp_wetness_bps_pure(wetness_bps),
            dry_roughness_bps: eff_dry,
            wet_roughness_bps: eff_wet,
        }
    }

    /// Strict fail-closed constructor rejecting any out-of-range input.
    pub const fn validate(
        film_thickness_um: u16,
        contact_angle_ddeg: u16,
        wetness_bps: u16,
        dry_roughness_bps: u16,
        wet_roughness_bps: u16,
    ) -> Result<Self, WetnessBoundsError> {
        let valid_um = match validate_film_thickness_um(film_thickness_um) {
            Ok(v) => v,
            Err(err) => return Err(err),
        };
        let valid_angle = match validate_contact_angle_ddeg(contact_angle_ddeg) {
            Ok(v) => v,
            Err(err) => return Err(err),
        };
        if wetness_bps > MAX_WETNESS_BPS {
            return Err(WetnessBoundsError::WetnessBpsOutOfBounds {
                wetness_bps,
                min: MIN_WETNESS_BPS,
                max: MAX_WETNESS_BPS,
            });
        }
        if dry_roughness_bps < MIN_ROUGHNESS_BPS || dry_roughness_bps > MAX_ROUGHNESS_BPS {
            return Err(WetnessBoundsError::RoughnessBpsOutOfBounds {
                roughness_bps: dry_roughness_bps,
                min: MIN_ROUGHNESS_BPS,
                max: MAX_ROUGHNESS_BPS,
            });
        }
        if wet_roughness_bps < MIN_ROUGHNESS_BPS || wet_roughness_bps > MAX_ROUGHNESS_BPS {
            return Err(WetnessBoundsError::RoughnessBpsOutOfBounds {
                roughness_bps: wet_roughness_bps,
                min: MIN_ROUGHNESS_BPS,
                max: MAX_ROUGHNESS_BPS,
            });
        }
        let eff_wet = if wet_roughness_bps <= dry_roughness_bps {
            wet_roughness_bps
        } else {
            dry_roughness_bps
        };
        Ok(Self {
            film_thickness_um: valid_um,
            contact_angle_ddeg: valid_angle,
            wetness_bps,
            dry_roughness_bps,
            wet_roughness_bps: eff_wet,
        })
    }

    /// Canonical default film bounds mapped to a crate [`WetnessShaderKind`].
    #[must_use]
    pub const fn for_shader_kind(kind: WetnessShaderKind) -> Self {
        match kind {
            WetnessShaderKind::CharacterWetness => Self {
                film_thickness_um: 1_250,
                contact_angle_ddeg: 900,
                wetness_bps: 8_800,
                dry_roughness_bps: DEFAULT_DRY_ROUGHNESS_BPS,
                wet_roughness_bps: DEFAULT_WET_ROUGHNESS_BPS,
            },
            WetnessShaderKind::WetGroundPuddles => Self {
                film_thickness_um: MAX_FILM_THICKNESS_UM,
                contact_angle_ddeg: 300,
                wetness_bps: 9_200,
                dry_roughness_bps: 5_500,
                wet_roughness_bps: 450,
            },
            WetnessShaderKind::RainStreaksLightning => Self {
                film_thickness_um: MIN_FILM_THICKNESS_UM,
                contact_angle_ddeg: MIN_CONTACT_ANGLE_DDEG,
                wetness_bps: MIN_WETNESS_BPS,
                dry_roughness_bps: MAX_ROUGHNESS_BPS,
                wet_roughness_bps: MAX_ROUGHNESS_BPS,
            },
        }
    }

    /// Bounded rain film thickness in micrometers (`0..=2_000`).
    #[must_use]
    pub const fn film_thickness_um(&self) -> u16 {
        self.film_thickness_um
    }

    /// Bounded droplet contact angle in decidegrees (`0..=1_800`).
    #[must_use]
    pub const fn contact_angle_ddeg(&self) -> u16 {
        self.contact_angle_ddeg
    }

    /// Bounded wetness level in basis points (`0..=10_000`).
    #[must_use]
    pub const fn wetness_bps(&self) -> u16 {
        self.wetness_bps
    }

    /// Dry reference roughness in basis points (`250..=10_000`).
    #[must_use]
    pub const fn dry_roughness_bps(&self) -> u16 {
        self.dry_roughness_bps
    }

    /// Wet reference roughness in basis points (`250..=dry_roughness_bps`).
    #[must_use]
    pub const fn wet_roughness_bps(&self) -> u16 {
        self.wet_roughness_bps
    }

    /// Effective modulated roughness in basis points for the current wetness level.
    #[must_use]
    pub const fn effective_roughness_bps(&self) -> u16 {
        modulate_roughness_bps_pure(
            self.dry_roughness_bps,
            self.wet_roughness_bps,
            self.wetness_bps,
        )
    }

    /// Returns `true` when every field satisfies its canonical invariant.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        validate_film_thickness_um_pure(self.film_thickness_um)
            && validate_contact_angle_ddeg_pure(self.contact_angle_ddeg)
            && self.wetness_bps <= MAX_WETNESS_BPS
            && self.dry_roughness_bps >= MIN_ROUGHNESS_BPS
            && self.dry_roughness_bps <= MAX_ROUGHNESS_BPS
            && self.wet_roughness_bps >= MIN_ROUGHNESS_BPS
            && self.wet_roughness_bps <= self.dry_roughness_bps
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_film_thickness_and_contact_angle_bounds() {
        let raw_um: u16 = kani::any();
        let raw_angle: u16 = kani::any();

        let clamped_um = clamp_film_thickness_um_pure(raw_um);
        assert!(clamped_um <= MAX_FILM_THICKNESS_UM);
        assert_eq!(clamp_film_thickness_um_pure(clamped_um), clamped_um);
        assert_eq!(
            validate_film_thickness_um_pure(raw_um),
            clamped_um == raw_um
        );
        assert_eq!(
            validate_film_thickness_um(raw_um).is_ok(),
            validate_film_thickness_um_pure(raw_um)
        );

        let clamped_angle = clamp_contact_angle_ddeg_pure(raw_angle);
        assert!(clamped_angle <= MAX_CONTACT_ANGLE_DDEG);
        assert_eq!(clamp_contact_angle_ddeg_pure(clamped_angle), clamped_angle);
        assert_eq!(
            validate_contact_angle_ddeg_pure(raw_angle),
            clamped_angle == raw_angle
        );
        assert_eq!(
            validate_contact_angle_ddeg(raw_angle).is_ok(),
            validate_contact_angle_ddeg_pure(raw_angle)
        );
    }

    #[kani::proof]
    fn kani_wetness_roughness_modulation_monotonic_and_bounded() {
        let dry_bps: u16 = kani::any();
        let wet_bps: u16 = kani::any();
        let w_a: u16 = kani::any();
        let w_b: u16 = kani::any();
        let raw_um: u16 = kani::any();
        let raw_angle: u16 = kani::any();

        let eff_dry = clamp_roughness_bps_pure(dry_bps);
        let cw = clamp_roughness_bps_pure(wet_bps);
        let eff_wet = if cw <= eff_dry { cw } else { eff_dry };

        let r_zero = modulate_roughness_bps_pure(dry_bps, wet_bps, MIN_WETNESS_BPS);
        let r_full = modulate_roughness_bps_pure(dry_bps, wet_bps, MAX_WETNESS_BPS);
        assert_eq!(r_zero, eff_dry);
        assert_eq!(r_full, eff_wet);

        let r_a = modulate_roughness_bps_pure(dry_bps, wet_bps, w_a);
        let r_b = modulate_roughness_bps_pure(dry_bps, wet_bps, w_b);
        assert!(r_a >= eff_wet && r_a <= eff_dry);
        assert!(r_b >= eff_wet && r_b <= eff_dry);
        assert!(r_a >= MIN_ROUGHNESS_BPS && r_a <= MAX_ROUGHNESS_BPS);
        assert!(r_b >= MIN_ROUGHNESS_BPS && r_b <= MAX_ROUGHNESS_BPS);
        assert!(is_wetness_roughness_monotonic_pure(
            dry_bps, wet_bps, w_a, w_b
        ));

        let bounds = WetnessFilmBounds::new_clamped(raw_um, raw_angle, w_a, dry_bps, wet_bps);
        assert!(bounds.is_valid());
        assert_eq!(bounds.effective_roughness_bps(), r_a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_and_validates_film_thickness_and_contact_angle() {
        assert_eq!(clamp_film_thickness_um_pure(0), 0);
        assert_eq!(clamp_film_thickness_um_pure(1_250), 1_250);
        assert_eq!(clamp_film_thickness_um_pure(2_000), MAX_FILM_THICKNESS_UM);
        assert_eq!(
            clamp_film_thickness_um_pure(u16::MAX),
            MAX_FILM_THICKNESS_UM
        );
        assert_eq!(validate_film_thickness_um(2_000), Ok(2_000));
        assert_eq!(
            validate_film_thickness_um(2_001),
            Err(WetnessBoundsError::FilmThicknessOutOfBounds {
                thickness_um: 2_001,
                min: MIN_FILM_THICKNESS_UM,
                max: MAX_FILM_THICKNESS_UM,
            })
        );

        assert_eq!(clamp_contact_angle_ddeg_pure(0), 0);
        assert_eq!(clamp_contact_angle_ddeg_pure(900), 900);
        assert_eq!(clamp_contact_angle_ddeg_pure(1_800), MAX_CONTACT_ANGLE_DDEG);
        assert_eq!(
            clamp_contact_angle_ddeg_pure(u16::MAX),
            MAX_CONTACT_ANGLE_DDEG
        );
        assert_eq!(validate_contact_angle_ddeg(1_800), Ok(1_800));
        assert_eq!(
            validate_contact_angle_ddeg(1_801),
            Err(WetnessBoundsError::ContactAngleOutOfBounds {
                angle_ddeg: 1_801,
                min: MIN_CONTACT_ANGLE_DDEG,
                max: MAX_CONTACT_ANGLE_DDEG,
            })
        );
    }

    #[test]
    fn roughness_modulation_is_non_increasing_and_clamped() {
        let mut prev =
            modulate_roughness_bps_pure(DEFAULT_DRY_ROUGHNESS_BPS, DEFAULT_WET_ROUGHNESS_BPS, 0);
        assert_eq!(prev, DEFAULT_DRY_ROUGHNESS_BPS);
        for w in (500..=MAX_WETNESS_BPS).step_by(500) {
            let cur = modulate_roughness_bps_pure(
                DEFAULT_DRY_ROUGHNESS_BPS,
                DEFAULT_WET_ROUGHNESS_BPS,
                w,
            );
            assert!(
                cur <= prev,
                "wetness {w} increased roughness {cur} > {prev}"
            );
            assert!(cur >= DEFAULT_WET_ROUGHNESS_BPS);
            prev = cur;
        }
        assert_eq!(prev, DEFAULT_WET_ROUGHNESS_BPS);

        // Inverted wet/dry inputs clamp wet down to dry so roughness never climbs.
        assert_eq!(modulate_roughness_bps_pure(3_000, 8_000, 5_000), 3_000);
        // Out-of-range inputs clamp cleanly to MIN_ROUGHNESS_BPS..=MAX_ROUGHNESS_BPS.
        assert_eq!(
            modulate_roughness_bps_pure(u16::MAX, 0, 10_000),
            MIN_ROUGHNESS_BPS
        );
        assert_eq!(
            modulate_roughness_bps_pure(u16::MAX, 0, 0),
            MAX_ROUGHNESS_BPS
        );
    }

    #[test]
    fn shader_kind_defaults_and_validate_fail_closed() {
        for kind in [
            WetnessShaderKind::CharacterWetness,
            WetnessShaderKind::WetGroundPuddles,
            WetnessShaderKind::RainStreaksLightning,
        ] {
            let bounds = WetnessFilmBounds::for_shader_kind(kind);
            assert!(bounds.is_valid());
            assert!(bounds.effective_roughness_bps() <= bounds.dry_roughness_bps());
            assert!(bounds.effective_roughness_bps() >= bounds.wet_roughness_bps());
        }

        assert!(WetnessFilmBounds::validate(2_001, 900, 5_000, 6_000, 1_000).is_err());
        assert!(WetnessFilmBounds::validate(500, 1_801, 5_000, 6_000, 1_000).is_err());
        assert!(WetnessFilmBounds::validate(500, 900, 10_001, 6_000, 1_000).is_err());
        assert!(WetnessFilmBounds::validate(500, 900, 5_000, 200, 200).is_err());
    }
}

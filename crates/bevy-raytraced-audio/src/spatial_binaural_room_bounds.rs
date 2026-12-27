//! Pure-integer headphone binaural (ITD/ILD), reflection bounce cap, room
//! absorption, and strict acoustic energy-conservation bounds.
//!
//! Pure integer, zero floats, zero `unsafe`, zero `HashMap`/`std::time`/`rand`,
//! zero new local hash helpers, and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum human headphone interaural time difference in microseconds.
pub const MAX_HEADPHONE_ITD_US: u16 = 700;

/// Basis-point ceiling representing `100.00%`.
pub const AUDIO_BPS_SCALE: u16 = 10_000;

/// Hard upper bound on simulated room reflection bounces.
pub const MAX_ROOM_REFLECTION_BOUNCES: u8 = 16;

/// Maximum right-angle azimuth in millidegrees (`90.000` deg).
pub const MAX_AZIMUTH_MDEG: u32 = 90_000;

/// Pure-integer energy partition for an acoustic surface interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AcousticEnergySplit {
    /// Total incident acoustic energy units.
    pub incident_units: u64,
    /// Specular/diffuse reflected energy units.
    pub reflected_units: u64,
    /// Absorbed energy units converted to heat.
    pub absorbed_units: u64,
    /// Remaining transmitted energy units (`incident - reflected - absorbed`).
    pub transmitted_units: u64,
}

/// Pure-integer spatial binaural and room-acoustics parameter bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpatialBinauralParams {
    /// Headphone interaural time difference in microseconds (`0..=700`).
    pub itd_us: u16,
    /// Headphone interaural level difference in basis points (`0..=10_000`).
    pub ild_bps: u16,
    /// Reflection bounce depth (`0..=16`).
    pub bounce_count: u8,
    /// Surface absorption ratio in basis points (`0..=10_000`).
    pub absorption_bps: u16,
    /// Surface reflection ratio in basis points (`0..=10_000`).
    pub reflection_bps: u16,
    /// Incident acoustic energy units.
    pub incident_energy_units: u64,
}

/// Validation errors for spatial binaural and room-acoustic bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum SpatialAudioBoundsError {
    #[error("headphone ITD {itd_us} us exceeds maximum {MAX_HEADPHONE_ITD_US} us")]
    ItdOutOfBounds { itd_us: u16 },
    #[error("headphone ILD {ild_bps} bps exceeds maximum {AUDIO_BPS_SCALE} bps")]
    IldOutOfBounds { ild_bps: u16 },
    #[error("reflection bounce count {bounces} exceeds maximum {MAX_ROOM_REFLECTION_BOUNCES}")]
    BounceCapExceeded { bounces: u8 },
    #[error("room absorption {absorption_bps} bps exceeds maximum {AUDIO_BPS_SCALE} bps")]
    AbsorptionOutOfBounds { absorption_bps: u16 },
    #[error("surface reflection {reflection_bps} bps exceeds maximum {AUDIO_BPS_SCALE} bps")]
    ReflectionOutOfBounds { reflection_bps: u16 },
    #[error(
        "acoustic energy violated: reflected ({reflected_bps}) + absorbed ({absorbed_bps}) > {AUDIO_BPS_SCALE}"
    )]
    EnergyConservationViolated {
        reflected_bps: u16,
        absorbed_bps: u16,
    },
}

/// Returns `true` iff `itd_us` is within `0..=700` microseconds.
#[must_use]
pub const fn is_valid_headphone_itd_us(itd_us: u16) -> bool {
    itd_us <= MAX_HEADPHONE_ITD_US
}

/// Returns `true` iff `ild_bps` is within `0..=10_000` BPS.
#[must_use]
pub const fn is_valid_headphone_ild_bps(ild_bps: u16) -> bool {
    ild_bps <= AUDIO_BPS_SCALE
}

/// Returns `true` iff `bounces` is within `0..=16`.
#[must_use]
pub const fn is_valid_reflection_bounces(bounces: u8) -> bool {
    bounces <= MAX_ROOM_REFLECTION_BOUNCES
}

/// Returns `true` iff `absorption_bps` is within `0..=10_000` BPS.
#[must_use]
pub const fn is_valid_room_absorption_bps(absorption_bps: u16) -> bool {
    absorption_bps <= AUDIO_BPS_SCALE
}

/// Returns `true` iff `reflected_bps + absorbed_bps <= 10_000`.
#[must_use]
pub const fn is_acoustic_energy_conserved_bps(reflected_bps: u16, absorbed_bps: u16) -> bool {
    (reflected_bps as u32) + (absorbed_bps as u32) <= (AUDIO_BPS_SCALE as u32)
}

/// Pure-integer linear-clamped headphone ITD mapping bounded strictly to `0..=700` us.
#[must_use]
pub const fn compute_clamped_itd_us_pure(azimuth_mdeg_abs: u32) -> u16 {
    let clamped_az = if azimuth_mdeg_abs > MAX_AZIMUTH_MDEG {
        MAX_AZIMUTH_MDEG
    } else {
        azimuth_mdeg_abs
    };
    let scaled = ((clamped_az as u64) * (MAX_HEADPHONE_ITD_US as u64)) / (MAX_AZIMUTH_MDEG as u64);
    scaled as u16
}

/// Splits `incident_units` into reflected, absorbed, and transmitted energy
/// with strict conservation (`reflected + absorbed <= incident` and
/// `reflected + absorbed + transmitted == incident`).
#[must_use]
pub const fn compute_acoustic_energy_split_pure(
    incident_units: u64,
    reflected_bps: u16,
    absorbed_bps: u16,
) -> Option<AcousticEnergySplit> {
    if !is_acoustic_energy_conserved_bps(reflected_bps, absorbed_bps) {
        return None;
    }
    let incident = incident_units as u128;
    let denom = AUDIO_BPS_SCALE as u128;
    let reflected_units = ((incident * (reflected_bps as u128)) / denom) as u64;
    let absorbed_units = ((incident * (absorbed_bps as u128)) / denom) as u64;
    let transmitted_units = incident_units
        .saturating_sub(reflected_units)
        .saturating_sub(absorbed_units);
    Some(AcousticEnergySplit {
        incident_units,
        reflected_units,
        absorbed_units,
        transmitted_units,
    })
}

/// Validates all binaural, bounce, absorption, and energy-conservation bounds.
///
/// # Errors
///
/// Returns [`SpatialAudioBoundsError`] on any out-of-range parameter or
/// energy-conservation violation.
pub const fn validate_spatial_binaural_room_params(
    params: &SpatialBinauralParams,
) -> Result<AcousticEnergySplit, SpatialAudioBoundsError> {
    if !is_valid_headphone_itd_us(params.itd_us) {
        return Err(SpatialAudioBoundsError::ItdOutOfBounds {
            itd_us: params.itd_us,
        });
    }
    if !is_valid_headphone_ild_bps(params.ild_bps) {
        return Err(SpatialAudioBoundsError::IldOutOfBounds {
            ild_bps: params.ild_bps,
        });
    }
    if !is_valid_reflection_bounces(params.bounce_count) {
        return Err(SpatialAudioBoundsError::BounceCapExceeded {
            bounces: params.bounce_count,
        });
    }
    if !is_valid_room_absorption_bps(params.absorption_bps) {
        return Err(SpatialAudioBoundsError::AbsorptionOutOfBounds {
            absorption_bps: params.absorption_bps,
        });
    }
    if !is_valid_room_absorption_bps(params.reflection_bps) {
        return Err(SpatialAudioBoundsError::ReflectionOutOfBounds {
            reflection_bps: params.reflection_bps,
        });
    }
    let Some(split) = compute_acoustic_energy_split_pure(
        params.incident_energy_units,
        params.reflection_bps,
        params.absorption_bps,
    ) else {
        return Err(SpatialAudioBoundsError::EnergyConservationViolated {
            reflected_bps: params.reflection_bps,
            absorbed_bps: params.absorption_bps,
        });
    };
    Ok(split)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_itd_ild_bounce_and_absorption_bounds_exact() {
        let itd_us: u16 = kani::any();
        let ild_bps: u16 = kani::any();
        let bounces: u8 = kani::any();
        let absorption_bps: u16 = kani::any();
        let azimuth_mdeg: u32 = kani::any();

        assert_eq!(
            is_valid_headphone_itd_us(itd_us),
            itd_us <= MAX_HEADPHONE_ITD_US
        );
        assert_eq!(
            is_valid_headphone_ild_bps(ild_bps),
            ild_bps <= AUDIO_BPS_SCALE
        );
        assert_eq!(
            is_valid_reflection_bounces(bounces),
            bounces <= MAX_ROOM_REFLECTION_BOUNCES
        );
        assert_eq!(
            is_valid_room_absorption_bps(absorption_bps),
            absorption_bps <= AUDIO_BPS_SCALE
        );
        assert!(compute_clamped_itd_us_pure(azimuth_mdeg) <= MAX_HEADPHONE_ITD_US);
    }

    #[kani::proof]
    fn kani_acoustic_energy_split_strictly_conserves_incident() {
        let incident: u64 = kani::any();
        let reflected_bps: u16 = kani::any();
        let absorbed_bps: u16 = kani::any();

        match compute_acoustic_energy_split_pure(incident, reflected_bps, absorbed_bps) {
            Some(split) => {
                assert!(is_acoustic_energy_conserved_bps(
                    reflected_bps,
                    absorbed_bps
                ));
                let ra = u128::from(split.reflected_units) + u128::from(split.absorbed_units);
                assert!(ra <= u128::from(incident));
                assert_eq!(
                    ra + u128::from(split.transmitted_units),
                    u128::from(incident)
                );
            }
            None => {
                assert!(!is_acoustic_energy_conserved_bps(
                    reflected_bps,
                    absorbed_bps
                ));
            }
        }
    }
}

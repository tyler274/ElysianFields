//! Deterministic pure-integer gamepad/mobile haptic envelope generator.

use crate::haptic_pulse_and_sfx_polyphony_bounds::MAX_HAPTIC_DURATION_MS;
use crate::types::{AccessibilityConfig, BPS_SCALE, HapticPulse, TabletopAudioEvent};

/// Maximum haptic intensity ceiling when `reduced_haptics` is enabled.
pub const REDUCED_HAPTICS_CEILING_BPS: u16 = 4_000;

/// Scales a basis-point value by another basis-point factor using `u32` intermediates.
#[must_use]
fn scale_bps(value: u16, factor_bps: u16) -> u16 {
    let scaled = (u32::from(value) * u32::from(factor_bps)) / u32::from(BPS_SCALE);
    u16::try_from(scaled.min(u32::from(BPS_SCALE))).unwrap_or(BPS_SCALE)
}

/// Computes a deterministic [`HapticPulse`] for a tabletop event, respecting `muted`,
/// `haptic_intensity_bps`, and `reduced_haptics` accessibility toggles.
#[must_use]
pub fn compute_haptic_pulse(
    event: &TabletopAudioEvent,
    accessibility: &AccessibilityConfig,
) -> Option<HapticPulse> {
    if accessibility.muted || accessibility.haptic_intensity_bps == 0 {
        return None;
    }

    let raw = match event {
        TabletopAudioEvent::CardHoverRustle | TabletopAudioEvent::HandFanFlick => return None,
        TabletopAudioEvent::PriorityWarningTick => HapticPulse {
            low_freq_bps: 300,
            high_freq_bps: 900,
            duration_ms: 25,
        },
        TabletopAudioEvent::ManaTapChime { .. } => HapticPulse {
            low_freq_bps: 600,
            high_freq_bps: 1_400,
            duration_ms: 28,
        },
        TabletopAudioEvent::LandDropThud { .. } => HapticPulse {
            low_freq_bps: 2_600,
            high_freq_bps: 1_200,
            duration_ms: 55,
        },
        TabletopAudioEvent::TurnStartChime => HapticPulse {
            low_freq_bps: 1_100,
            high_freq_bps: 1_800,
            duration_ms: 45,
        },
        TabletopAudioEvent::SpellCastWhoosh { mv, instant } => {
            let mv_bonus =
                u16::try_from(u32::from(*mv).saturating_mul(280).min(2_800)).unwrap_or(2_800);
            let instant_bump = if *instant { 450 } else { 0 };
            HapticPulse {
                low_freq_bps: 1_400u16.saturating_add(mv_bonus).min(6_500),
                high_freq_bps: 1_800u16
                    .saturating_add(mv_bonus / 2)
                    .saturating_add(instant_bump)
                    .min(6_500),
                duration_ms: 50 + u32::from((*mv).min(12)) * 10,
            }
        }
        TabletopAudioEvent::CounterspellShatter => HapticPulse {
            low_freq_bps: 4_800,
            high_freq_bps: 7_600,
            duration_ms: 145,
        },
        TabletopAudioEvent::CommanderSummonFanfare { .. } => HapticPulse {
            low_freq_bps: 6_200,
            high_freq_bps: 4_500,
            duration_ms: 260,
        },
        TabletopAudioEvent::CombatImpact {
            damage,
            trample,
            lethal,
        } => {
            let dmg_low = u16::try_from(damage.saturating_mul(320).min(7_400)).unwrap_or(7_400);
            let dmg_high = u16::try_from(damage.saturating_mul(260).min(7_600)).unwrap_or(7_600);
            let mut low = 1_800u16.saturating_add(dmg_low).min(9_200);
            let mut high = 1_200u16.saturating_add(dmg_high).min(8_800);
            let mut duration_ms = 70u32.saturating_add(damage.saturating_mul(8)).min(420);
            if *trample {
                low = low.saturating_add(600).min(9_600);
                high = high.saturating_add(800).min(9_200);
                duration_ms = duration_ms.saturating_add(40);
            }
            if *lethal {
                low = BPS_SCALE;
                high = 9_500;
                duration_ms = duration_ms.saturating_add(120);
            }
            HapticPulse {
                low_freq_bps: low,
                high_freq_bps: high,
                duration_ms,
            }
        }
        TabletopAudioEvent::BoardWipeShockwave => HapticPulse {
            low_freq_bps: 9_800,
            high_freq_bps: 7_200,
            duration_ms: 420,
        },
        TabletopAudioEvent::BossPhaseTransition { phase_index, .. } => {
            let phase_bump = u16::from((*phase_index).min(4)).saturating_mul(500);
            HapticPulse {
                low_freq_bps: 7_000u16.saturating_add(phase_bump).min(9_500),
                high_freq_bps: 5_200u16.saturating_add(phase_bump).min(8_500),
                duration_ms: 340 + u32::from((*phase_index).min(4)) * 45,
            }
        }
        TabletopAudioEvent::RaccoonBetrayalSiren => HapticPulse {
            low_freq_bps: 8_400,
            high_freq_bps: 9_200,
            duration_ms: 380,
        },
        TabletopAudioEvent::VictoryFanfare => HapticPulse {
            low_freq_bps: 5_500,
            high_freq_bps: 6_800,
            duration_ms: 320,
        },
        TabletopAudioEvent::DefeatStinger => HapticPulse {
            low_freq_bps: 6_800,
            high_freq_bps: 2_200,
            duration_ms: 360,
        },
    };

    let mut low = scale_bps(raw.low_freq_bps, accessibility.haptic_intensity_bps);
    let mut high = scale_bps(raw.high_freq_bps, accessibility.haptic_intensity_bps);
    let mut duration_ms = raw.duration_ms;

    if accessibility.reduced_haptics {
        low = scale_bps(low, 3_500).min(REDUCED_HAPTICS_CEILING_BPS);
        high = scale_bps(high, 3_500).min(REDUCED_HAPTICS_CEILING_BPS);
        duration_ms = (duration_ms.saturating_mul(6_000) / u32::from(BPS_SCALE)).max(15);
    }

    duration_ms = duration_ms.min(MAX_HAPTIC_DURATION_MS);

    Some(HapticPulse {
        low_freq_bps: low,
        high_freq_bps: high,
        duration_ms,
    })
}

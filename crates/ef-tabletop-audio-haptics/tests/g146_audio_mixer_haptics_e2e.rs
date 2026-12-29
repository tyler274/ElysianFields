#![forbid(unsafe_code)]

//! G146 end-to-end verification tests for `ef-tabletop-audio-haptics`:
//! haptic intensity clamping, reduced-motion attenuation, mute gating,
//! 343 m/s thunder propagation delay, and spatial profile bounds.

use ef_tabletop_audio_haptics::{
    AccessibilityConfig, BPS_SCALE, MAX_HAPTIC_DURATION_MS, MAX_THUNDER_DISTANCE_M,
    REDUCED_HAPTICS_CEILING_BPS, SpatialAudioProfile, TabletopAudioEvent, clamp_haptic_bps,
    compute_haptic_pulse, compute_thunder_delay_ms, pan_for_profile,
};

#[test]
fn extreme_haptics_clamp_and_respect_mute_and_reduced_motion() {
    let extreme = TabletopAudioEvent::CombatImpact {
        damage: u32::MAX,
        trample: true,
        lethal: true,
    };

    let full = AccessibilityConfig {
        muted: false,
        haptic_intensity_bps: BPS_SCALE,
        reduced_haptics: false,
        ..AccessibilityConfig::default()
    };
    let pulse = compute_haptic_pulse(&extreme, &full).expect("pulse emitted");
    assert!(pulse.low_freq_bps <= BPS_SCALE);
    assert!(pulse.high_freq_bps <= BPS_SCALE);
    assert!(pulse.duration_ms <= MAX_HAPTIC_DURATION_MS);

    let reduced = AccessibilityConfig {
        reduced_haptics: true,
        ..full
    };
    let red_pulse = compute_haptic_pulse(&extreme, &reduced).expect("reduced pulse emitted");
    assert!(red_pulse.low_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(red_pulse.high_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(red_pulse.duration_ms <= pulse.duration_ms);

    let muted = AccessibilityConfig {
        muted: true,
        ..full
    };
    assert!(compute_haptic_pulse(&extreme, &muted).is_none());

    assert_eq!(clamp_haptic_bps(u16::MAX, false), BPS_SCALE);
    assert_eq!(
        clamp_haptic_bps(u16::MAX, true),
        REDUCED_HAPTICS_CEILING_BPS
    );
}

#[test]
fn thunder_delay_and_spatial_profiles_stay_monotonic_and_bounded() {
    assert_eq!(compute_thunder_delay_ms(0), 0);
    assert_eq!(compute_thunder_delay_ms(343), 1_000);
    assert_eq!(compute_thunder_delay_ms(3_430), 10_000);
    let capped = compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M);
    assert_eq!(compute_thunder_delay_ms(u32::MAX), capped);
    assert!(compute_thunder_delay_ms(1_000) >= compute_thunder_delay_ms(500));

    for profile in [
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        SpatialAudioProfile::StereoSpeakers,
        SpatialAudioProfile::MonoAccessible,
    ] {
        for az in [i16::MIN, -10_000, 0, 10_000, i16::MAX] {
            let (l, r) = pan_for_profile(az, profile);
            assert!(l <= BPS_SCALE);
            assert!(r <= BPS_SCALE);
        }
        let (ml, mr) = pan_for_profile(0, profile);
        assert_eq!(ml, mr);
    }
}

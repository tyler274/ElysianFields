use ef_tabletop_audio_haptics::{
    AutoPassTickThrottle, BPS_SCALE, FastForwardCueDecision, LapidaryCueTier,
    MAX_THUNDER_DISTANCE_M, REDUCED_HAPTICS_CEILING_BPS, SpatialAudioProfile,
    WeatherLapidaryCueBundle, build_lapidary_reveal_cue, build_thunder_cue, clamp_haptic_bps,
    compute_thunder_delay_ms, pan_for_profile,
};

#[test]
fn thunder_delay_matches_speed_of_sound_and_attenuates_cleanly() {
    assert_eq!(compute_thunder_delay_ms(0), 0);
    // 343 m -> exactly 1000 ms (1.0 s).
    assert_eq!(compute_thunder_delay_ms(343), 1_000);
    // 1000 m -> 2915 ms.
    assert_eq!(compute_thunder_delay_ms(1_000), 2_915);
    // Over max clamps cleanly.
    assert_eq!(
        compute_thunder_delay_ms(999_999),
        compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M)
    );

    let near = build_thunder_cue(
        100,
        10_000,
        0,
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        false,
    );
    let far = build_thunder_cue(
        5_000,
        10_000,
        5_000,
        SpatialAudioProfile::StereoSpeakers,
        false,
    );
    assert!(near.arrival_delay_ms < far.arrival_delay_ms);
    assert!(near.audio_gain_bps > far.audio_gain_bps);
    assert!(near.lowpass_cutoff_hz > far.lowpass_cutoff_hz);
    assert!(near.haptic_amplitude_bps <= BPS_SCALE);

    let reduced = build_thunder_cue(
        0,
        10_000,
        0,
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        true,
    );
    assert!(reduced.haptic_amplitude_bps <= REDUCED_HAPTICS_CEILING_BPS);
}

#[test]
fn lapidary_chime_tiers_and_reverse_intaglio_haptics() {
    let std_cut = build_lapidary_reveal_cue(
        LapidaryCueTier::StandardCut,
        SpatialAudioProfile::StereoSpeakers,
        false,
    );
    let rev = build_lapidary_reveal_cue(
        LapidaryCueTier::FlawlessReverseIntaglio,
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        false,
    );
    let essex = build_lapidary_reveal_cue(
        LapidaryCueTier::EssexCrystalMasterwork,
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        true,
    );

    assert_eq!(std_cut.pulse_count, 1);
    assert_eq!(rev.pulse_count, 2);
    assert_eq!(essex.pulse_count, 2);
    assert!(essex.chime_pitch_millihz > rev.chime_pitch_millihz);
    assert!(rev.harmonic_shimmer_bps > std_cut.harmonic_shimmer_bps);
    assert!(essex.haptic_amplitude_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(clamp_haptic_bps(50_000, false) == BPS_SCALE);
    assert!(clamp_haptic_bps(50_000, true) == REDUCED_HAPTICS_CEILING_BPS);
}

#[test]
fn autopass_fast_forward_throttle_and_spatial_profiles() {
    let mut throttle = AutoPassTickThrottle::new(250);
    // Routine skipped phase stays completely silent.
    assert_eq!(
        throttle.evaluate_tick(100, true, false),
        FastForwardCueDecision::SuppressSkippedPhase
    );
    // Normal tick emits and starts cooldown.
    assert_eq!(
        throttle.evaluate_tick(200, false, false),
        FastForwardCueDecision::Emit {
            gain_scale_bps: 7_500
        }
    );
    // Rapid second non-critical tick is suppressed.
    assert_eq!(
        throttle.evaluate_tick(300, false, false),
        FastForwardCueDecision::SuppressCooldown
    );
    // Critical interrupt always cuts through immediately.
    assert_eq!(
        throttle.evaluate_tick(310, true, true),
        FastForwardCueDecision::Emit {
            gain_scale_bps: BPS_SCALE
        }
    );
    assert_eq!(throttle.suppressed_count, 2);

    let hrtf = SpatialAudioProfile::HeadphoneBinauralHrtf.spec();
    let spk = SpatialAudioProfile::StereoSpeakers.spec();
    let mono = SpatialAudioProfile::MonoAccessible.spec();
    assert!(hrtf.hrtf_enabled && hrtf.crossfeed_bps == 0);
    assert!(!spk.hrtf_enabled && spk.crossfeed_bps > 0);
    assert_eq!(mono.binaural_width_bps, 0);

    assert_eq!(
        pan_for_profile(10_000, SpatialAudioProfile::MonoAccessible),
        (5_000, 5_000)
    );
    let (l_hrtf, r_hrtf) = pan_for_profile(10_000, SpatialAudioProfile::HeadphoneBinauralHrtf);
    assert_eq!((l_hrtf, r_hrtf), (0, 10_000));
    let (l_spk, r_spk) = pan_for_profile(10_000, SpatialAudioProfile::StereoSpeakers);
    assert!(l_spk > 0 && r_spk > l_spk && l_spk + r_spk == 10_000);
}

#[test]
fn cue_bundle_digest_is_deterministic_and_serde_clean() {
    let b1 = WeatherLapidaryCueBundle::build(
        686,
        8_500,
        2_000,
        LapidaryCueTier::FlawlessReverseIntaglio,
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        false,
    );
    let b2 = WeatherLapidaryCueBundle::build(
        686,
        8_500,
        2_000,
        LapidaryCueTier::FlawlessReverseIntaglio,
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        false,
    );
    assert_eq!(b1, b2);
    assert_eq!(b1.thunder_cue.arrival_delay_ms, 2_000);
    let json = serde_json::to_string(&b1).expect("serialize bundle");
    let back: WeatherLapidaryCueBundle = serde_json::from_str(&json).expect("deserialize bundle");
    assert_eq!(back, b1);
}

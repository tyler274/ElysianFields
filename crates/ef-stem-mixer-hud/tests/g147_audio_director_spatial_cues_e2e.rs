//! G147.16 E2E tests for `ef-stem-mixer-hud`:
//! - Instant `0 ms` accessibility settle for speech ducking and phase crossfades
//! - Pure-integer centi-dB bounds (`-6000..=600`), mute/solo matrix precedence
//! - Fail-closed `Commercial` voice licensing gate & deterministic digest parity

#![forbid(unsafe_code)]

use ef_stem_mixer_hud::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, GAIN_MAX_CDB, GAIN_MIN_CDB,
    MAX_STEM_CHANNELS, MixerPreset, STEM_VOLUME_BPS_SCALE, ScenePhase, SilenceReason, StemChannel,
    StemMixerBoundsError, StemMixerHud, VoiceStemBinding, apply_stem_mute_solo_matrix_pure,
    clamp_stem_volume_bps_pure, effective_stem_gain_bps_pure, showcase_stem_mixer_hud,
    validate_stem_channel_index_pure,
};

#[test]
fn instant_skip_collapses_duck_and_crossfade_to_zero_ms_deterministically() {
    let mut mixer = StemMixerHud::new();
    mixer.set_gain_clamped(StemChannel::Music, i32::MAX);
    assert_eq!(
        mixer.channel(StemChannel::Music).gain.centi_db(),
        GAIN_MAX_CDB
    );
    mixer.set_gain_clamped(StemChannel::Ambient, i32::MIN);
    assert_eq!(
        mixer.channel(StemChannel::Ambient).gain.centi_db(),
        GAIN_MIN_CDB
    );

    // Non-instant duck & crossfade start smoothly, then snap cleanly to 0 ms on toggle.
    mixer.set_duck_fade_ms(300);
    mixer.transition_phase(ScenePhase::BossPhase2, 800);
    mixer.set_speech_activity(true, true);
    assert!(!mixer.crossfade_state().is_complete());

    mixer.set_instant_skip_a11y(true);
    assert!(mixer.instant_skip_a11y());
    assert!(mixer.crossfade_state().is_complete());
    assert_eq!(mixer.duck_state().depth_permille, 1_000);
    assert_eq!(mixer.crossfade_state().duration_ms, 0);

    // Subsequent phase/speech updates settle instantaneously with 0 ms remaining.
    mixer.transition_phase(ScenePhase::Victory, 1_200);
    assert!(mixer.crossfade_state().is_complete());
    assert_eq!(mixer.active_phase(), ScenePhase::Victory);
    mixer.set_speech_activity(false, false);
    assert_eq!(mixer.duck_state().depth_permille, 0);

    let json = mixer.to_json().expect("serialize");
    let restored = StemMixerHud::from_json(&json).expect("deserialize");
    assert_eq!(mixer.digest_hex(), restored.digest_hex());
}

#[test]
fn mute_solo_matrix_and_commercial_voice_gate_fail_closed() {
    assert_eq!(clamp_stem_volume_bps_pure(u16::MAX), STEM_VOLUME_BPS_SCALE);
    assert_eq!(
        validate_stem_channel_index_pure(0, 0),
        Err(StemMixerBoundsError::ZeroChannelCount)
    );
    assert_eq!(
        validate_stem_channel_index_pure(0, MAX_STEM_CHANNELS + 1),
        Err(StemMixerBoundsError::ChannelCountTooLarge {
            count: MAX_STEM_CHANNELS + 1,
            max: MAX_STEM_CHANNELS,
        })
    );
    assert_eq!(
        validate_stem_channel_index_pure(7, 7),
        Err(StemMixerBoundsError::ChannelIndexOutOfBounds { index: 7, count: 7 })
    );

    let volumes = [15_000u16; MAX_STEM_CHANNELS];
    let resolved = apply_stem_mute_solo_matrix_pure(&volumes, 7, 0b0000_0010, 0b0000_0110);
    // Slot 1 is muted AND soloed -> mute wins -> 0. Slot 2 is soloed & unmuted -> 10_000.
    assert_eq!(resolved[1], 0);
    assert_eq!(resolved[2], STEM_VOLUME_BPS_SCALE);
    assert_eq!(resolved[0], 0);
    assert_eq!(resolved[7], 0);
    assert_eq!(
        effective_stem_gain_bps_pure(9_000, MAX_STEM_CHANNELS, 0, 0),
        0
    );

    let mut hud = StemMixerHud::new();
    hud.apply_preset(MixerPreset::Balanced);
    hud.set_soloed(StemChannel::Narrator, true);
    let gains = hud.effective_gain_matrix();
    assert_eq!(
        gains.get(StemChannel::Music).expect("music").silence_reason,
        Some(SilenceReason::SoloExcluded)
    );
    assert!(
        gains
            .get(StemChannel::Narrator)
            .expect("narrator")
            .is_audible()
    );

    // Commercial preset + showcase snapshot enforce fallback narrator UUID.
    let snap_a = showcase_stem_mixer_hud();
    let snap_b = showcase_stem_mixer_hud();
    assert_eq!(snap_a.digest_hex, snap_b.digest_hex);
    assert_eq!(
        snap_a.mixer.distribution_profile(),
        DistributionProfile::Commercial
    );
    assert!(snap_a.licensing.compliant);
    assert!(snap_a.licensing.entries.iter().all(|entry| {
        if entry.flagged_non_commercial {
            entry.fallback_active && entry.resolved_voice_id == CANONICAL_NARRATOR_FALLBACK_ID
        } else {
            true
        }
    }));

    // Registering a clean native preset keeps commercial compliance intact.
    hud.set_distribution_profile(DistributionProfile::Commercial);
    hud.register_voice_binding(VoiceStemBinding::native(
        "narrator.test",
        StemChannel::Narrator,
        "Narrator",
        CANONICAL_NARRATOR_FALLBACK_ID,
    ))
    .expect("valid native binding");
    assert!(hud.assert_commercial_safe().is_ok());
}

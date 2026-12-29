#![forbid(unsafe_code)]

use ef_stem_mixer_hud::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, GAIN_MAX_CDB, GAIN_MIN_CDB,
    MAX_STEM_CHANNELS, STEM_VOLUME_BPS_SCALE, ScenePhase, StemChannel, StemMixerHud,
    VoiceStemBinding, apply_stem_mute_solo_matrix_pure, effective_stem_gain_bps_pure,
};

#[test]
fn stem_mixer_clamps_gain_crossfade_and_commercial_fallback_bounds() {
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
    assert!(
        mixer
            .set_gain_cdb(StemChannel::Sfx, GAIN_MAX_CDB + 1)
            .is_err()
    );
    assert!(mixer.set_duck_attenuation_cdb(1).is_err());

    mixer.transition_phase(ScenePhase::BossPhase2, 600);
    mixer.tick_ms(u32::MAX);
    assert_eq!(mixer.active_phase(), ScenePhase::BossPhase2);
    assert!(mixer.crossfade_state().is_complete());

    mixer.set_distribution_profile(DistributionProfile::Commercial);
    mixer
        .register_voice_binding(VoiceStemBinding::ogg_cloned(
            "voice.clone",
            StemChannel::Voice,
            "Clone",
            "ogg-clone-uuid",
            "ref.ogg",
            "warm calm voice",
        ))
        .expect("register clone");
    let report = mixer
        .assert_commercial_safe()
        .expect("fallback routes safely");
    assert_eq!(
        report.entries[0].resolved_voice_id,
        CANONICAL_NARRATOR_FALLBACK_ID
    );
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}

#[test]
fn mute_solo_matrix_and_oversized_channel_indices_fail_closed() {
    assert_eq!(
        effective_stem_gain_bps_pure(u16::MAX, MAX_STEM_CHANNELS, 0, 0),
        0
    );
    assert_eq!(effective_stem_gain_bps_pure(u16::MAX, 0, 0b0001, 0b0001), 0);
    let volumes = [u16::MAX; MAX_STEM_CHANNELS];
    let resolved = apply_stem_mute_solo_matrix_pure(&volumes, 7, 0b0010, 0b0011);
    assert_eq!(resolved[0], STEM_VOLUME_BPS_SCALE);
    assert_eq!(resolved[1], 0);
    assert_eq!(resolved[2], 0);
    assert_eq!(resolved[7], 0);
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn centi_db_to_linear_gain_is_always_finite_and_bounded() {
    let lo = ef_stem_mixer_hud::centi_db_to_linear_gain(i32::MIN);
    let hi = ef_stem_mixer_hud::centi_db_to_linear_gain(i32::MAX);
    assert!(lo.is_finite() && (0.0009..=0.0011).contains(&lo));
    assert!(hi.is_finite() && (1.99..=2.01).contains(&hi));
}

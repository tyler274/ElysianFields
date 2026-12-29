#![forbid(unsafe_code)]

//! Integration QA covering HOYO-MiX stem mixer HUD gain bounds, mute/solo
//! precedence, speech ducking, instant 0ms crossfade skip, Commercial narrator
//! fallback licensing, and pure-ASCII label safety.

use ef_stem_mixer_hud::{
    CANONICAL_NARRATOR_FALLBACK_ID, CANONICAL_NARRATOR_NAME, DEFAULT_STEM_CHANNEL_COUNT,
    DistributionProfile, DuckTrigger, GAIN_MAX_CDB, GAIN_MIN_CDB, GAIN_UNITY_CDB,
    MAX_STEM_CHANNELS, MixerPreset, STEM_VOLUME_BPS_SCALE, ScenePhase, SilenceReason, StemChannel,
    StemGain, StemLicenseDisposition, StemMixerBoundsError, StemMixerError, StemMixerHud,
    VoiceStemBinding, apply_stem_mute_solo_matrix_pure, clamp_stem_volume_bps_pure,
    effective_stem_gain_bps_pure, fnv1a_64, fnv1a_hex, format_centi_db, showcase_stem_mixer_hud,
    validate_stem_channel_index_pure,
};

#[test]
fn gain_bounds_clamping_and_integer_db_labels_are_pure_ascii() {
    assert_eq!(StemChannel::ALL.len(), DEFAULT_STEM_CHANNEL_COUNT);
    assert_eq!(StemGain::try_new(GAIN_MIN_CDB).unwrap().centi_db(), -6000);
    assert_eq!(StemGain::try_new(GAIN_UNITY_CDB).unwrap().centi_db(), 0);
    assert_eq!(StemGain::try_new(GAIN_MAX_CDB).unwrap().centi_db(), 600);
    assert!(matches!(
        StemGain::try_new(GAIN_MIN_CDB - 1),
        Err(StemMixerError::GainOutOfRange { centi_db: -6001 })
    ));
    assert!(matches!(
        StemGain::try_new(GAIN_MAX_CDB + 1),
        Err(StemMixerError::GainOutOfRange { centi_db: 601 })
    ));

    assert_eq!(StemGain::new_clamped(i32::MIN).centi_db(), GAIN_MIN_CDB);
    assert_eq!(StemGain::new_clamped(i32::MAX).centi_db(), GAIN_MAX_CDB);
    assert_eq!(clamp_stem_volume_bps_pure(u16::MAX), STEM_VOLUME_BPS_SCALE);
    assert_eq!(clamp_stem_volume_bps_pure(0), 0);

    for cdb in [GAIN_MIN_CDB, -1200, -105, -5, 0, 150, GAIN_MAX_CDB] {
        let label = format_centi_db(cdb);
        assert!(label.is_ascii(), "non-ASCII dB label: {label}");
        assert!(label.ends_with(" dB"), "missing unit suffix: {label}");
    }

    assert!(CANONICAL_NARRATOR_NAME.is_ascii());
    assert!(CANONICAL_NARRATOR_FALLBACK_ID.is_ascii());
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    // Every channel label and snapshot digest in the showcase must be pure ASCII.
    let snap = showcase_stem_mixer_hud();
    assert!(snap.digest_hex.is_ascii() && snap.digest_hex.len() == 16);
    for (ch, entry) in &snap.effective_gains.channels {
        let ch_label = ch.display_name();
        assert!(ch_label.is_ascii(), "non-ASCII channel label: {ch_label}");
        assert!(
            ch.as_str().is_ascii(),
            "non-ASCII channel key: {}",
            ch.as_str()
        );
        let gain_label = format_centi_db(entry.output_cdb.unwrap_or(GAIN_MIN_CDB));
        assert!(gain_label.is_ascii(), "non-ASCII gain label: {gain_label}");
    }
    assert_eq!(fnv1a_hex(fnv1a_64(b"stem-hud")).len(), 16);
}

#[test]
fn mute_solo_matrix_precedence_and_channel_index_guards_hold() {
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

    // Mute always beats solo; non-solo muted when any valid channel solos.
    assert_eq!(effective_stem_gain_bps_pure(9_500, 0, 1 << 0, 1 << 0), 0);
    assert_eq!(effective_stem_gain_bps_pure(9_500, 1, 0, 1 << 0), 0);
    assert_eq!(
        effective_stem_gain_bps_pure(15_000, 0, 0, 1 << 0),
        STEM_VOLUME_BPS_SCALE
    );
    assert_eq!(
        effective_stem_gain_bps_pure(8_000, MAX_STEM_CHANNELS, 0, 0),
        0
    );

    let mut volumes = [7_000_u16; MAX_STEM_CHANNELS];
    volumes[3] = 12_000;
    let out = apply_stem_mute_solo_matrix_pure(
        &volumes,
        DEFAULT_STEM_CHANNEL_COUNT,
        1 << 1,
        (1 << 3) | (1 << 14),
    );
    assert_eq!(out[3], STEM_VOLUME_BPS_SCALE);
    assert_eq!(out[1], 0);
    assert_eq!(out[0], 0);
    assert!(out[DEFAULT_STEM_CHANNEL_COUNT..].iter().all(|&v| v == 0));

    // Live StemMixerHud solo + master mute precedence.
    let mut hud = StemMixerHud::new();
    hud.set_soloed(StemChannel::Music, true);
    let m_solo = hud.effective_gain_matrix();
    assert!(m_solo.any_solo);
    assert!(!m_solo.is_silenced(StemChannel::Music));
    assert_eq!(
        m_solo.get(StemChannel::Sfx).unwrap().silence_reason,
        Some(SilenceReason::SoloExcluded)
    );

    hud.set_muted(StemChannel::Master, true);
    let m_master = hud.effective_gain_matrix();
    assert!(m_master.master_muted);
    assert!(m_master.is_silenced(StemChannel::Music));
    assert!(m_master.is_silenced(StemChannel::Sfx));
}

#[test]
fn ducking_instant_skip_and_commercial_licensing_fallback_work_deterministically() {
    let mut hud = StemMixerHud::new();
    hud.apply_preset(MixerPreset::Balanced);
    hud.set_instant_skip_a11y(true);
    hud.transition_phase(ScenePhase::BossPhase2, 1000);
    assert_eq!(hud.active_phase(), ScenePhase::BossPhase2);

    // Speech ducking attenuates duckable Music/Ambient without altering SFX.
    let before = hud.effective_gain_matrix();
    hud.set_speech_activity(true, false);
    assert_eq!(hud.duck_state().trigger, DuckTrigger::VoiceActive);
    let during = hud.effective_gain_matrix();
    assert!(
        during.output_cdb(StemChannel::Music).unwrap()
            <= before.output_cdb(StemChannel::Music).unwrap()
    );
    assert_eq!(
        during.output_cdb(StemChannel::Sfx),
        before.output_cdb(StemChannel::Sfx)
    );

    // Commercial gate substitutes cloned voice with canonical narrator fallback.
    hud.set_distribution_profile(DistributionProfile::Commercial);
    hud.register_voice_binding(VoiceStemBinding::ogg_cloned(
        "voice.narrator_cloned",
        StemChannel::Narrator,
        "Narrator Cloned",
        "cloned-local-narrator",
        "narrator_ref.ogg",
        "Warm cosmic storyteller baritone",
    ))
    .expect("register cloned binding");
    let report = hud.licensing_report();
    assert!(report.compliant);
    assert_eq!(report.commercial_leak_count, 0);
    assert_eq!(report.fallback_substituted_count, 1);
    assert!(report.entries.iter().any(|e| {
        e.channel == StemChannel::Narrator
            && e.fallback_active
            && e.resolved_voice_id == CANONICAL_NARRATOR_FALLBACK_ID
            && matches!(
                e.disposition,
                StemLicenseDisposition::FallbackSubstituted { .. }
            )
    }));

    // Deterministic JSON round-trip preserves exact snapshot digest.
    let json = hud.to_json().expect("serialize hud");
    let restored = StemMixerHud::from_json(&json).expect("deserialize hud");
    assert_eq!(hud.snapshot().digest_hex, restored.snapshot().digest_hex);
}

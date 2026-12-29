#![forbid(unsafe_code)]

use ef_stem_mixer_hud::{
    CANONICAL_NARRATOR_FALLBACK_ID, CANONICAL_NARRATOR_NAME, DEFAULT_DUCK_ATTENUATION_CDB,
    DistributionProfile, DuckTrigger, GAIN_MAX_CDB, GAIN_MIN_CDB, GAIN_UNITY_CDB, MixerPreset,
    ScenePhase, SilenceReason, StemChannel, StemGain, StemLicenseDisposition, StemMixerError,
    StemMixerHud, VoiceStemBinding, VoiceStemOrigin, fnv1a_64, fnv1a_hex, format_centi_db,
    showcase_stem_mixer_hud,
};

#[test]
fn seven_canonical_stem_channels_and_roles() {
    assert_eq!(StemChannel::ALL.len(), 7);
    assert_eq!(
        StemChannel::ALL,
        [
            StemChannel::Master,
            StemChannel::Music,
            StemChannel::Ambient,
            StemChannel::Sfx,
            StemChannel::Voice,
            StemChannel::Narrator,
            StemChannel::CardFoley,
        ]
    );
    assert!(StemChannel::Master.is_master());
    assert!(!StemChannel::Music.is_master());
    assert!(StemChannel::Music.is_duckable());
    assert!(StemChannel::Ambient.is_duckable());
    assert!(!StemChannel::Sfx.is_duckable());
    assert!(!StemChannel::CardFoley.is_duckable());
    assert!(StemChannel::Voice.is_speech());
    assert!(StemChannel::Narrator.is_speech());
    assert!(!StemChannel::Music.is_speech());
}

#[test]
fn gain_try_new_accepts_bounds_and_rejects_outside() {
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
}

#[test]
fn gain_clamping_and_saturating_addition() {
    assert_eq!(StemGain::new_clamped(-99999).centi_db(), GAIN_MIN_CDB);
    assert_eq!(StemGain::new_clamped(99999).centi_db(), GAIN_MAX_CDB);
    assert_eq!(StemGain::new_clamped(-600).centi_db(), -600);
    assert_eq!(
        StemGain::new_clamped(500)
            .saturating_add_cdb(500)
            .centi_db(),
        GAIN_MAX_CDB
    );
    assert_eq!(
        StemGain::new_clamped(-5800)
            .saturating_add_cdb(i32::MIN)
            .centi_db(),
        GAIN_MIN_CDB
    );
}

#[test]
fn format_centi_db_uses_pure_integer_formatting() {
    assert_eq!(format_centi_db(0), "0.00 dB");
    assert_eq!(format_centi_db(-600), "-6.00 dB");
    assert_eq!(format_centi_db(-5), "-0.05 dB");
    assert_eq!(format_centi_db(250), "+2.50 dB");
    assert_eq!(format_centi_db(600), "+6.00 dB");
    assert_eq!(format_centi_db(-6000), "-60.00 dB");
}

#[test]
fn default_mixer_starts_balanced_at_unity_exploration() {
    let mixer = StemMixerHud::new();
    assert_eq!(mixer.active_preset(), Some(MixerPreset::Balanced));
    assert_eq!(mixer.active_phase(), ScenePhase::Exploration);
    assert!(!mixer.instant_skip_a11y());
    assert_eq!(
        mixer.distribution_profile(),
        DistributionProfile::NonCommercial
    );
    assert_eq!(
        mixer.duck_state().attenuation_cdb,
        DEFAULT_DUCK_ATTENUATION_CDB
    );

    let matrix = mixer.effective_gain_matrix();
    assert!(!matrix.any_solo);
    assert!(!matrix.master_muted);
    assert_eq!(matrix.output_cdb(StemChannel::Master), Some(0));
    assert_eq!(matrix.output_cdb(StemChannel::Music), Some(-150));
    assert_eq!(matrix.output_cdb(StemChannel::Ambient), Some(150));
    assert_eq!(matrix.output_cdb(StemChannel::Sfx), Some(0));
    assert_eq!(matrix.output_cdb(StemChannel::Voice), Some(0));
    assert_eq!(matrix.output_cdb(StemChannel::Narrator), Some(0));
    assert_eq!(matrix.output_cdb(StemChannel::CardFoley), Some(0));
}

#[test]
fn master_gain_combines_and_clamps_across_non_master_channels() {
    let mut mixer = StemMixerHud::new();
    mixer.set_instant_skip_a11y(true);
    mixer.set_phase(ScenePhase::Exploration);
    mixer.set_gain_cdb(StemChannel::Master, 400).unwrap();
    mixer.set_gain_cdb(StemChannel::Ambient, 300).unwrap();
    mixer.set_gain_cdb(StemChannel::Sfx, -250).unwrap();

    let matrix = mixer.effective_gain_matrix();
    assert_eq!(matrix.output_cdb(StemChannel::Master), Some(400));
    // 400 + 300 + 150 (Exploration Ambient) = 850 -> clamped to +600.
    assert_eq!(matrix.output_cdb(StemChannel::Ambient), Some(GAIN_MAX_CDB));
    // 400 + (-250) + 0 = +150.
    assert_eq!(matrix.output_cdb(StemChannel::Sfx), Some(150));
}

#[test]
fn mute_single_channel_and_master_mute_silence_properly() {
    let mut mixer = StemMixerHud::new();
    mixer.set_muted(StemChannel::Music, true);
    let m1 = mixer.effective_gain_matrix();
    assert!(m1.is_silenced(StemChannel::Music));
    assert_eq!(
        m1.get(StemChannel::Music).unwrap().silence_reason,
        Some(SilenceReason::Muted)
    );
    assert!(!m1.is_silenced(StemChannel::Sfx));

    mixer.set_muted(StemChannel::Master, true);
    let m2 = mixer.effective_gain_matrix();
    assert!(m2.master_muted);
    assert_eq!(
        m2.get(StemChannel::Master).unwrap().silence_reason,
        Some(SilenceReason::Muted)
    );
    assert_eq!(
        m2.get(StemChannel::Sfx).unwrap().silence_reason,
        Some(SilenceReason::MasterMuted)
    );
    assert_eq!(
        m2.get(StemChannel::Music).unwrap().silence_reason,
        Some(SilenceReason::Muted)
    );
}

#[test]
fn solo_matrix_silences_non_soloed_non_master_channels() {
    let mut mixer = StemMixerHud::new();
    mixer.set_soloed(StemChannel::Voice, true);

    let matrix = mixer.effective_gain_matrix();
    assert!(matrix.any_solo);
    assert!(matrix.get(StemChannel::Master).unwrap().is_audible());
    assert!(matrix.get(StemChannel::Voice).unwrap().is_audible());
    for ch in [
        StemChannel::Music,
        StemChannel::Ambient,
        StemChannel::Sfx,
        StemChannel::Narrator,
        StemChannel::CardFoley,
    ] {
        assert_eq!(
            matrix.get(ch).unwrap().silence_reason,
            Some(SilenceReason::SoloExcluded)
        );
    }

    mixer.set_soloed(StemChannel::CardFoley, true);
    let m2 = mixer.effective_gain_matrix();
    assert!(m2.get(StemChannel::Voice).unwrap().is_audible());
    assert!(m2.get(StemChannel::CardFoley).unwrap().is_audible());
    assert!(m2.is_silenced(StemChannel::Music));

    mixer.clear_solos();
    let m3 = mixer.effective_gain_matrix();
    assert!(!m3.any_solo);
    assert!(m3.get(StemChannel::Music).unwrap().is_audible());
}

#[test]
fn solo_and_mute_same_channel_keeps_channel_muted() {
    let mut mixer = StemMixerHud::new();
    mixer.set_soloed(StemChannel::Voice, true);
    mixer.set_muted(StemChannel::Voice, true);
    let matrix = mixer.effective_gain_matrix();
    assert_eq!(
        matrix.get(StemChannel::Voice).unwrap().silence_reason,
        Some(SilenceReason::Muted)
    );
    assert_eq!(
        matrix.get(StemChannel::Music).unwrap().silence_reason,
        Some(SilenceReason::SoloExcluded)
    );
    assert!(matrix.get(StemChannel::Master).unwrap().is_audible());
}

#[test]
fn soloing_master_silences_non_soloed_non_master_channels() {
    let mut mixer = StemMixerHud::new();
    mixer.set_soloed(StemChannel::Master, true);
    let matrix = mixer.effective_gain_matrix();
    assert!(matrix.any_solo);
    assert!(matrix.get(StemChannel::Master).unwrap().is_audible());
    assert_eq!(
        matrix.get(StemChannel::Music).unwrap().silence_reason,
        Some(SilenceReason::SoloExcluded)
    );
}

#[test]
fn automatic_ducking_attenuates_only_music_and_ambient() {
    let mut mixer = StemMixerHud::new();
    mixer.set_instant_skip_a11y(true);
    mixer.set_speech_activity(true, false);

    assert_eq!(mixer.duck_state().trigger, DuckTrigger::VoiceActive);
    assert_eq!(mixer.duck_state().depth_permille, 1000);
    let matrix = mixer.effective_gain_matrix();
    assert_eq!(matrix.get(StemChannel::Music).unwrap().duck_cdb, -600);
    assert_eq!(matrix.get(StemChannel::Ambient).unwrap().duck_cdb, -600);
    assert_eq!(matrix.get(StemChannel::Sfx).unwrap().duck_cdb, 0);
    assert_eq!(matrix.get(StemChannel::Voice).unwrap().duck_cdb, 0);
    assert_eq!(matrix.get(StemChannel::Narrator).unwrap().duck_cdb, 0);
    assert_eq!(matrix.get(StemChannel::CardFoley).unwrap().duck_cdb, 0);
    assert_eq!(matrix.get(StemChannel::Master).unwrap().duck_cdb, 0);

    // Music: 0 (fader) + 0 (master) - 600 (duck) - 150 (Exploration) = -750.
    assert_eq!(matrix.output_cdb(StemChannel::Music), Some(-750));
    // Ambient: 0 + 0 - 600 + 150 = -450.
    assert_eq!(matrix.output_cdb(StemChannel::Ambient), Some(-450));
}

#[test]
fn ducking_narrator_and_both_triggers_plus_release() {
    let mut mixer = StemMixerHud::new();
    mixer.set_instant_skip_a11y(true);
    mixer.set_speech_activity(false, true);
    assert_eq!(mixer.duck_state().trigger, DuckTrigger::NarratorActive);
    assert_eq!(mixer.duck_state().offset_cdb_for(StemChannel::Music), -600);

    mixer.set_speech_activity(true, true);
    assert_eq!(mixer.duck_state().trigger, DuckTrigger::VoiceAndNarrator);
    assert_eq!(mixer.duck_state().offset_cdb_for(StemChannel::Music), -600);

    mixer.set_speech_activity(false, false);
    assert_eq!(mixer.duck_state().trigger, DuckTrigger::Idle);
    assert_eq!(mixer.duck_state().offset_cdb_for(StemChannel::Music), 0);
}

#[test]
fn ducking_envelope_interpolates_with_integer_math() {
    let mut mixer = StemMixerHud::new();
    mixer.set_duck_fade_ms(200);
    mixer.set_speech_activity(true, false);
    assert_eq!(mixer.duck_state().depth_permille, 0);

    mixer.tick_ms(100);
    assert_eq!(mixer.duck_state().depth_permille, 500);
    assert_eq!(mixer.duck_state().offset_cdb_for(StemChannel::Music), -300);

    mixer.tick_ms(100);
    assert_eq!(mixer.duck_state().depth_permille, 1000);
    assert_eq!(mixer.duck_state().offset_cdb_for(StemChannel::Music), -600);

    // Overshooting release clamps cleanly back to 0.
    mixer.set_speech_activity(false, false);
    mixer.tick_ms(500);
    assert_eq!(mixer.duck_state().depth_permille, 0);
    assert_eq!(mixer.duck_state().offset_cdb_for(StemChannel::Music), 0);
}

#[test]
fn ducking_depth_validation_and_disable_toggle() {
    let mut mixer = StemMixerHud::new();
    assert!(matches!(
        mixer.set_duck_attenuation_cdb(100),
        Err(StemMixerError::DuckDepthOutOfRange { centi_db: 100 })
    ));
    assert!(matches!(
        mixer.set_duck_attenuation_cdb(-6001),
        Err(StemMixerError::DuckDepthOutOfRange { centi_db: -6001 })
    ));
    mixer.set_duck_attenuation_cdb(-1200).unwrap();
    mixer.set_instant_skip_a11y(true);
    mixer.set_speech_activity(true, false);
    assert_eq!(mixer.duck_state().offset_cdb_for(StemChannel::Music), -1200);

    mixer.set_duck_enabled(false);
    assert_eq!(mixer.duck_state().offset_cdb_for(StemChannel::Music), 0);
}

#[test]
fn scene_phase_crossfade_interpolates_and_completes() {
    let mut mixer = StemMixerHud::new();
    mixer.transition_phase(ScenePhase::BossPhase2, 1000);
    assert!(!mixer.crossfade_state().is_complete());
    assert_eq!(mixer.crossfade_state().progress_permille(), 0);
    // At t=0, offset matches Exploration (-150 on Music).
    assert_eq!(
        mixer.crossfade_state().offset_cdb_for(StemChannel::Music),
        -150
    );

    mixer.tick_ms(500);
    assert_eq!(mixer.crossfade_state().progress_permille(), 500);
    // Midpoint between -150 and +350 = +100.
    assert_eq!(
        mixer.crossfade_state().offset_cdb_for(StemChannel::Music),
        100
    );
    // Midpoint between +150 and -600 = -225.
    assert_eq!(
        mixer.crossfade_state().offset_cdb_for(StemChannel::Ambient),
        -225
    );

    mixer.tick_ms(500);
    assert!(mixer.crossfade_state().is_complete());
    assert_eq!(mixer.crossfade_state().progress_permille(), 1000);
    assert_eq!(
        mixer.crossfade_state().offset_cdb_for(StemChannel::Music),
        350
    );
    assert_eq!(
        mixer.crossfade_state().offset_cdb_for(StemChannel::Ambient),
        -600
    );
}

#[test]
fn all_four_scene_phase_snapshots_are_distinct() {
    let music_offsets: Vec<i32> = ScenePhase::ALL
        .into_iter()
        .map(|p| p.snapshot_offset_cdb(StemChannel::Music))
        .collect();
    assert_eq!(music_offsets, vec![-150, 200, 350, 100]);
    assert_eq!(
        ScenePhase::Combat.snapshot_offset_cdb(StemChannel::Sfx),
        100
    );
    assert_eq!(
        ScenePhase::BossPhase2.snapshot_offset_cdb(StemChannel::CardFoley),
        150
    );
    assert_eq!(
        ScenePhase::Victory.snapshot_offset_cdb(StemChannel::Narrator),
        100
    );
}

#[test]
fn accessibility_instant_skip_collapses_fade_to_zero_ms() {
    let mut mixer = StemMixerHud::new();
    mixer.transition_phase(ScenePhase::Combat, 800);
    mixer.set_speech_activity(true, false);
    mixer.tick_ms(10);
    assert!(!mixer.crossfade_state().is_complete());
    assert!(mixer.duck_state().depth_permille < 1000);

    // Enabling instant skip snaps both in-flight envelopes immediately.
    mixer.set_instant_skip_a11y(true);
    assert!(mixer.crossfade_state().is_complete());
    assert_eq!(mixer.crossfade_state().duration_ms, 0);
    assert_eq!(mixer.duck_state().depth_permille, 1000);

    // Subsequent transitions happen in 0 ms.
    mixer.transition_phase(ScenePhase::Victory, 1200);
    assert!(mixer.crossfade_state().is_complete());
    assert_eq!(mixer.crossfade_state().duration_ms, 0);
    assert_eq!(
        mixer.crossfade_state().offset_cdb_for(StemChannel::Music),
        100
    );
}

#[test]
fn commercial_gate_substitutes_ogg_cloned_voice_with_canonical_narrator() {
    let mut mixer = StemMixerHud::new();
    mixer.set_distribution_profile(DistributionProfile::Commercial);
    mixer
        .register_voice_binding(VoiceStemBinding::ogg_cloned(
            "voice.stelle",
            StemChannel::Voice,
            "Stelle",
            "voice-ogg-stelle",
            "stelle_ref.ogg",
            "Deadpan grounded alto narrator",
        ))
        .unwrap();

    let report = mixer.assert_commercial_safe().unwrap();
    assert!(report.compliant);
    assert_eq!(report.commercial_leak_count, 0);
    assert_eq!(report.flagged_non_commercial_count, 1);
    assert_eq!(report.fallback_substituted_count, 1);
    assert_eq!(report.blocked_count, 0);

    let entry = &report.entries[0];
    assert!(entry.flagged_non_commercial);
    assert!(entry.fallback_active);
    assert_eq!(entry.resolved_voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
    assert_eq!(entry.resolved_voice_name, CANONICAL_NARRATOR_NAME);
    assert!(matches!(
        entry.disposition,
        StemLicenseDisposition::FallbackSubstituted { .. }
    ));
}

#[test]
fn non_commercial_profile_allows_ogg_cloned_with_attribution() {
    let mut mixer = StemMixerHud::new();
    mixer.set_distribution_profile(DistributionProfile::NonCommercial);
    mixer
        .register_voice_binding(VoiceStemBinding::ogg_cloned(
            "voice.dan_heng",
            StemChannel::Voice,
            "Dan Heng",
            "voice-ogg-dan-heng",
            "dan_heng_ref.ogg",
            "Measured calm baritone scholar",
        ))
        .unwrap();

    let report = mixer.licensing_report();
    assert!(report.compliant);
    assert_eq!(report.commercial_leak_count, 0);
    assert_eq!(report.flagged_non_commercial_count, 1);
    assert_eq!(report.attribution_required_count, 1);
    assert_eq!(report.fallback_substituted_count, 0);
    assert_eq!(report.entries[0].resolved_voice_id, "voice-ogg-dan-heng");
    assert!(!report.entries[0].fallback_active);
    assert!(matches!(
        report.entries[0].disposition,
        StemLicenseDisposition::AllowedWithAttribution { .. }
    ));
}

#[test]
fn ogg_cloned_origin_cannot_bypass_commercial_gate_via_false_flag() {
    let mut mixer = StemMixerHud::new();
    mixer.set_distribution_profile(DistributionProfile::Commercial);
    let mut binding = VoiceStemBinding::ogg_cloned(
        "voice.spoof",
        StemChannel::Voice,
        "Spoof",
        "voice-ogg-spoof",
        "spoof.ogg",
        "Fallback prompt",
    );
    binding.non_commercial_only = false;
    mixer.register_voice_binding(binding).unwrap();

    let report = mixer.licensing_report();
    assert!(report.compliant);
    assert_eq!(report.fallback_substituted_count, 1);
    assert_eq!(
        report.entries[0].resolved_voice_id,
        CANONICAL_NARRATOR_FALLBACK_ID
    );
}

#[test]
fn commercial_gate_fails_closed_when_fallback_uuid_is_invalid() {
    let mut mixer = StemMixerHud::new();
    mixer.set_distribution_profile(DistributionProfile::Commercial);
    let mut binding = VoiceStemBinding::ogg_cloned(
        "voice.bad_fallback",
        StemChannel::Voice,
        "BadFallback",
        "voice-ogg-bad",
        "bad.ogg",
        "Fallback prompt",
    );
    binding.fallback_voice_id = "unapproved-voice-uuid".to_owned();
    mixer.register_voice_binding(binding).unwrap();

    let report = mixer.licensing_report();
    assert!(!report.compliant);
    assert_eq!(report.blocked_count, 1);
    assert_eq!(report.commercial_leak_count, 1);
    assert!(matches!(
        report.entries[0].disposition,
        StemLicenseDisposition::BlockedMissingFallback { .. }
    ));
    assert!(matches!(
        mixer.assert_commercial_safe(),
        Err(StemMixerError::MissingCommercialFallback { .. })
    ));
}

#[test]
fn omnivoice_design_and_native_preset_clear_commercial_gate() {
    let mut mixer = StemMixerHud::new();
    mixer.set_distribution_profile(DistributionProfile::Commercial);
    mixer
        .register_voice_binding(VoiceStemBinding::native(
            "narrator.main",
            StemChannel::Narrator,
            CANONICAL_NARRATOR_NAME,
            CANONICAL_NARRATOR_FALLBACK_ID,
        ))
        .unwrap();
    mixer
        .register_voice_binding(VoiceStemBinding {
            stem_id: "voice.designed".to_owned(),
            channel: StemChannel::Voice,
            display_name: "Screwllum".to_owned(),
            voice_id: "omni-design-screwllum".to_owned(),
            origin: VoiceStemOrigin::OmniVoiceDesign {
                design_prompt: "Polite resonant aristocratic automaton baritone".to_owned(),
            },
            non_commercial_only: false,
            fallback_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
            fallback_voice_name: CANONICAL_NARRATOR_NAME.to_owned(),
            fallback_design_prompt: None,
        })
        .unwrap();

    let report = mixer.assert_commercial_safe().unwrap();
    assert!(report.compliant);
    assert_eq!(report.cleared_count, 2);
    assert_eq!(report.flagged_non_commercial_count, 0);
    assert_eq!(report.fallback_substituted_count, 0);
}

#[test]
fn voice_binding_validation_rejects_bad_inputs() {
    let mut mixer = StemMixerHud::new();
    assert!(matches!(
        mixer.register_voice_binding(VoiceStemBinding::native(
            "   ",
            StemChannel::Voice,
            "Empty",
            "id"
        )),
        Err(StemMixerError::EmptyStemId)
    ));
    assert!(matches!(
        mixer.register_voice_binding(VoiceStemBinding::native(
            "voice.empty",
            StemChannel::Voice,
            "EmptyVoice",
            ""
        )),
        Err(StemMixerError::EmptyVoiceId { .. })
    ));
    assert!(matches!(
        mixer.register_voice_binding(VoiceStemBinding::native(
            "voice.music_slot",
            StemChannel::Music,
            "WrongBus",
            "id"
        )),
        Err(StemMixerError::InvalidVoiceChannel {
            channel: StemChannel::Music,
            ..
        })
    ));
}

#[test]
fn all_five_presets_apply_expected_profiles() {
    assert_eq!(MixerPreset::ALL.len(), 5);
    let mut mixer = StemMixerHud::new();

    mixer.apply_preset(MixerPreset::StoryFocus);
    assert_eq!(mixer.active_preset(), Some(MixerPreset::StoryFocus));
    assert_eq!(mixer.channel(StemChannel::Narrator).gain.centi_db(), 300);
    assert_eq!(mixer.channel(StemChannel::Voice).gain.centi_db(), 200);
    assert_eq!(mixer.duck_state().attenuation_cdb, -1000);

    mixer.apply_preset(MixerPreset::StreamSafe);
    assert_eq!(mixer.active_preset(), Some(MixerPreset::StreamSafe));
    assert_eq!(
        mixer.distribution_profile(),
        DistributionProfile::Commercial
    );
    assert_eq!(mixer.channel(StemChannel::Music).gain.centi_db(), -1200);

    mixer.apply_preset(MixerPreset::LateNight);
    assert_eq!(mixer.active_preset(), Some(MixerPreset::LateNight));
    assert_eq!(mixer.channel(StemChannel::Master).gain.centi_db(), -600);
    assert_eq!(mixer.channel(StemChannel::CardFoley).gain.centi_db(), -800);

    mixer.apply_preset(MixerPreset::SfxOnly);
    assert_eq!(mixer.active_preset(), Some(MixerPreset::SfxOnly));
    assert!(mixer.channel(StemChannel::Music).muted);
    assert!(mixer.channel(StemChannel::Ambient).muted);
    assert!(mixer.channel(StemChannel::Voice).muted);
    assert!(mixer.channel(StemChannel::Narrator).muted);
    assert!(!mixer.channel(StemChannel::Sfx).muted);
    assert!(!mixer.channel(StemChannel::CardFoley).muted);
    assert!(!mixer.duck_state().enabled);

    mixer.apply_preset(MixerPreset::Balanced);
    assert_eq!(mixer.active_preset(), Some(MixerPreset::Balanced));
    assert!(!mixer.channel(StemChannel::Music).muted);
    assert_eq!(mixer.duck_state().attenuation_cdb, -600);

    // Manual edit marks preset as custom (`None`).
    mixer.set_gain_clamped(StemChannel::Music, -100);
    assert_eq!(mixer.active_preset(), None);
}

#[test]
fn json_round_trip_preserves_state_and_digest() {
    let original = showcase_stem_mixer_hud().mixer;
    let json = original.to_json().unwrap();
    let restored = StemMixerHud::from_json(&json).unwrap();
    assert_eq!(restored, original);
    assert_eq!(restored.digest_u64(), original.digest_u64());
    assert_eq!(restored.digest_hex(), original.digest_hex());
}

#[test]
fn json_restore_rejects_corrupted_gain_and_missing_channel() {
    let mixer = StemMixerHud::new();
    let json = mixer.to_json().unwrap();

    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["channels"]["Music"]["gain"] = serde_json::json!(9000);
    assert!(matches!(
        StemMixerHud::from_json(&value.to_string()),
        Err(StemMixerError::GainOutOfRange { centi_db: 9000 })
    ));

    let mut missing: serde_json::Value = serde_json::from_str(&json).unwrap();
    let _ = missing["channels"].as_object_mut().unwrap().remove("Sfx");
    assert!(matches!(
        StemMixerHud::from_json(&missing.to_string()),
        Err(StemMixerError::InvalidState { .. })
    ));

    let mut bad_duck: serde_json::Value = serde_json::from_str(&json).unwrap();
    bad_duck["duck"]["depth_permille"] = serde_json::json!(1500);
    assert!(matches!(
        StemMixerHud::from_json(&bad_duck.to_string()),
        Err(StemMixerError::InvalidState { .. })
    ));
}

#[test]
fn fnv1a_known_test_vectors_and_digest_sensitivity() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    assert_eq!(fnv1a_hex(fnv1a_64(b"foobar")), "85944171f73967e8");

    let base = StemMixerHud::new();
    let base_digest = base.digest_u64();

    let mut changed_gain = base.clone();
    changed_gain.set_gain_clamped(StemChannel::Sfx, 100);
    assert_ne!(changed_gain.digest_u64(), base_digest);

    let mut changed_profile = base.clone();
    changed_profile.set_distribution_profile(DistributionProfile::Commercial);
    assert_ne!(changed_profile.digest_u64(), base_digest);

    let mut changed_a11y = base.clone();
    changed_a11y.set_instant_skip_a11y(true);
    assert_ne!(changed_a11y.digest_u64(), base_digest);

    let mut changed_phase = base;
    changed_phase.set_phase(ScenePhase::BossPhase2);
    assert_ne!(changed_phase.digest_u64(), base_digest);
}

#[test]
fn showcase_fixture_is_deterministic_and_commercial_compliant() {
    let s1 = showcase_stem_mixer_hud();
    let s2 = showcase_stem_mixer_hud();
    assert_eq!(s1, s2);
    assert_eq!(s1.digest_hex.len(), 16);
    assert_eq!(s1.active_phase, ScenePhase::BossPhase2);
    assert!(s1.instant_skip_a11y);
    assert!(s1.licensing.compliant);
    assert_eq!(s1.licensing.commercial_leak_count, 0);
    assert_eq!(s1.licensing.fallback_substituted_count, 2);
    assert_eq!(s1.licensing.cleared_count, 1);

    // Music under StoryFocus (-600) + BossPhase2 (+350) + Duck (-1000) = -1250 cdb.
    assert_eq!(
        s1.effective_gains.output_cdb(StemChannel::Music),
        Some(-1250)
    );
    // Ambient under StoryFocus (-800) + BossPhase2 (-600) + Duck (-1000) = -2400 cdb.
    assert_eq!(
        s1.effective_gains.output_cdb(StemChannel::Ambient),
        Some(-2400)
    );
    // Narrator under StoryFocus (+300) + BossPhase2 (-150) = +150 cdb.
    assert_eq!(
        s1.effective_gains.output_cdb(StemChannel::Narrator),
        Some(150)
    );
}

#[test]
fn canonical_narrator_fallback_gate_and_ascii_safe_snapshot() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(CANONICAL_NARRATOR_NAME, "Aha | Calibre narrator");
    assert!(CANONICAL_NARRATOR_NAME.is_ascii());
    assert!(CANONICAL_NARRATOR_FALLBACK_ID.is_ascii());

    let s1 = showcase_stem_mixer_hud();
    let s2 = showcase_stem_mixer_hud();
    assert_eq!(s1, s2);
    assert_eq!(s1.digest_hex, s2.digest_hex);

    let json1 = serde_json::to_string(&s1).expect("serialize first snapshot");
    let json2 = serde_json::to_string(&s2).expect("serialize second snapshot");
    assert_eq!(json1, json2);
    assert!(
        json1.is_ascii(),
        "stem mixer snapshot JSON must be strictly ASCII"
    );

    for ch in StemChannel::ALL {
        assert!(ch.as_str().is_ascii());
    }
    for preset in MixerPreset::ALL {
        assert!(preset.as_str().is_ascii());
    }
    for phase in ScenePhase::ALL {
        assert!(phase.as_str().is_ascii());
    }
    for entry in &s1.licensing.entries {
        assert!(entry.display_name.is_ascii());
        assert!(entry.resolved_voice_name.is_ascii());
        assert!(entry.resolved_voice_id.is_ascii());
        if entry.fallback_active {
            assert_eq!(
                entry.resolved_voice_id,
                "00613a3b-6460-4b4c-81df-13b06418310e"
            );
            assert_eq!(entry.resolved_voice_name, "Aha | Calibre narrator");
        }
        match &entry.disposition {
            StemLicenseDisposition::Cleared => {}
            StemLicenseDisposition::AllowedWithAttribution { notice } => {
                assert!(notice.is_ascii());
            }
            StemLicenseDisposition::FallbackSubstituted {
                fallback_voice_id,
                fallback_voice_name,
                reason,
            } => {
                assert_eq!(fallback_voice_id, "00613a3b-6460-4b4c-81df-13b06418310e");
                assert!(fallback_voice_name.is_ascii());
                assert!(reason.is_ascii());
            }
            StemLicenseDisposition::BlockedMissingFallback { reason } => {
                assert!(reason.is_ascii());
            }
        }
    }
    assert!(format_centi_db(-600).is_ascii());
}

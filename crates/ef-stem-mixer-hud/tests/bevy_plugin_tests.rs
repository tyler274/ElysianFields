#![cfg(feature = "bevy-plugin")]
#![forbid(unsafe_code)]

use bevy::app::App;
use ef_stem_mixer_hud::{
    CANONICAL_NARRATOR_FALLBACK_ID, CANONICAL_NARRATOR_NAME, CommercialAudioGateResource,
    DistributionProfile, EfStemMixerBevyPlugin, ScenePhase, ScenePhaseChanged, SilenceReason,
    StemChannel, StemDuckEvent, StemMixerResource, StemMixerTickEvent, VoiceStemBinding,
    centi_db_to_linear_gain,
};

fn build_app() -> App {
    let mut app = App::new();
    app.add_plugins(EfStemMixerBevyPlugin::default());
    app.update();
    app
}

#[test]
fn bevy_plugin_registers_resources_and_stem_mute_solo() {
    let mut app = build_app();

    assert!(app.world().contains_resource::<StemMixerResource>());
    assert!(
        app.world()
            .contains_resource::<CommercialAudioGateResource>()
    );

    // Mute Music stem.
    app.world_mut()
        .resource_mut::<StemMixerResource>()
        .set_muted(StemChannel::Music, true);
    app.update();
    let music = app
        .world()
        .resource::<StemMixerResource>()
        .effective_gains()
        .get(StemChannel::Music)
        .expect("music channel present");
    assert_eq!(music.output_cdb, None);
    assert_eq!(music.silence_reason, Some(SilenceReason::Muted));

    // Unmute Music, mute Master -> dependent channels report MasterMuted.
    {
        let mut res = app.world_mut().resource_mut::<StemMixerResource>();
        res.set_muted(StemChannel::Music, false);
        res.set_muted(StemChannel::Master, true);
    }
    app.update();
    let sfx = app
        .world()
        .resource::<StemMixerResource>()
        .effective_gains()
        .get(StemChannel::Sfx)
        .expect("sfx channel present");
    assert_eq!(sfx.silence_reason, Some(SilenceReason::MasterMuted));
    assert_eq!(sfx.output_cdb, None);

    // Unmute Master, solo Voice -> non-soloed non-Master channels report SoloExcluded.
    {
        let mut res = app.world_mut().resource_mut::<StemMixerResource>();
        res.set_muted(StemChannel::Master, false);
        res.set_soloed(StemChannel::Voice, true);
    }
    app.update();
    let matrix = app
        .world()
        .resource::<StemMixerResource>()
        .effective_gains();
    assert!(matrix.any_solo);
    assert_eq!(matrix.output_cdb(StemChannel::Voice), Some(0));
    assert_eq!(
        matrix
            .get(StemChannel::Ambient)
            .expect("ambient channel present")
            .silence_reason,
        Some(SilenceReason::SoloExcluded)
    );

    // Clear solos restores all channels.
    app.world_mut()
        .resource_mut::<StemMixerResource>()
        .clear_solos();
    app.update();
    assert!(
        !app.world()
            .resource::<StemMixerResource>()
            .effective_gains()
            .any_solo
    );
    assert_eq!(
        app.world()
            .resource::<StemMixerResource>()
            .output_cdb(StemChannel::Ambient),
        Some(150)
    );
}

#[test]
fn bevy_plugin_minus_6db_ducking_and_release() {
    let mut app = build_app();

    // Trigger voice-driven -6.00 dB (-600 cdb) ducking.
    let _ = app
        .world_mut()
        .write_message(StemDuckEvent::with_attenuation_cdb(true, false, -600));
    app.update();

    // Halfway through 150 ms default duck fade -> -300 cdb on Music and Ambient only.
    let _ = app
        .world_mut()
        .write_message(StemMixerTickEvent { delta_ms: 75 });
    app.update();
    let mid_matrix = app
        .world()
        .resource::<StemMixerResource>()
        .effective_gains();
    assert_eq!(
        mid_matrix
            .get(StemChannel::Music)
            .expect("music present")
            .duck_cdb,
        -300
    );
    assert_eq!(
        mid_matrix
            .get(StemChannel::Ambient)
            .expect("ambient present")
            .duck_cdb,
        -300
    );
    assert_eq!(
        mid_matrix
            .get(StemChannel::Voice)
            .expect("voice present")
            .duck_cdb,
        0
    );

    // Complete 150 ms fade -> full -600 cdb (-6.0 dB).
    let _ = app
        .world_mut()
        .write_message(StemMixerTickEvent { delta_ms: 75 });
    app.update();
    let full_matrix = app
        .world()
        .resource::<StemMixerResource>()
        .effective_gains();
    assert_eq!(
        full_matrix
            .get(StemChannel::Music)
            .expect("music present")
            .duck_cdb,
        -600
    );
    assert_eq!(
        full_matrix
            .get(StemChannel::Narrator)
            .expect("narrator present")
            .duck_cdb,
        0
    );
    assert_eq!(
        full_matrix
            .get(StemChannel::CardFoley)
            .expect("card_foley present")
            .duck_cdb,
        0
    );

    // Release back to idle -> 0 cdb after 150 ms.
    let _ = app.world_mut().write_message(StemDuckEvent::idle());
    let _ = app
        .world_mut()
        .write_message(StemMixerTickEvent { delta_ms: 150 });
    app.update();
    assert_eq!(
        app.world()
            .resource::<StemMixerResource>()
            .effective_gains()
            .get(StemChannel::Music)
            .expect("music present")
            .duck_cdb,
        0
    );
}

#[test]
fn bevy_plugin_scene_phase_crossfade_and_0ms_skip() {
    let mut app = build_app();

    // Exploration -> BossPhase2 over 600 ms.
    // Music offset: -150 -> +350 (midpoint at 300 ms = +100 cdb).
    let _ = app
        .world_mut()
        .write_message(ScenePhaseChanged::with_duration(
            ScenePhase::BossPhase2,
            600,
        ));
    let _ = app
        .world_mut()
        .write_message(StemMixerTickEvent { delta_ms: 300 });
    app.update();
    let mid_music = app
        .world()
        .resource::<StemMixerResource>()
        .effective_gains()
        .get(StemChannel::Music)
        .expect("music present");
    assert_eq!(mid_music.phase_cdb, 100);
    assert_eq!(
        app.world()
            .resource::<StemMixerResource>()
            .mixer
            .crossfade_state()
            .progress_permille(),
        500
    );

    // Instant 0 ms accessibility skip snaps immediately to Victory (+100 cdb Music, -100 Ambient).
    let _ = app
        .world_mut()
        .write_message(ScenePhaseChanged::instant(ScenePhase::Victory));
    app.update();
    let res = app.world().resource::<StemMixerResource>();
    assert!(res.mixer.instant_skip_a11y());
    assert!(res.mixer.crossfade_state().is_complete());
    assert_eq!(res.mixer.active_phase(), ScenePhase::Victory);
    assert_eq!(
        res.effective_gains()
            .get(StemChannel::Music)
            .expect("music present")
            .phase_cdb,
        100
    );
    assert_eq!(
        res.effective_gains()
            .get(StemChannel::Ambient)
            .expect("ambient present")
            .phase_cdb,
        -100
    );

    // With instant_skip_a11y active, ducking also snaps at 0 ms with zero tick messages.
    let _ = app
        .world_mut()
        .write_message(StemDuckEvent::narrator_start());
    app.update();
    assert_eq!(
        app.world()
            .resource::<StemMixerResource>()
            .effective_gains()
            .get(StemChannel::Music)
            .expect("music present")
            .duck_cdb,
        -600
    );
}

#[test]
fn bevy_plugin_commercial_audio_gate_fail_closed_fallback() {
    let mut app = build_app();

    {
        let mut res = app.world_mut().resource_mut::<StemMixerResource>();
        res.set_distribution_profile(DistributionProfile::Commercial);
        res.register_voice_binding(VoiceStemBinding::ogg_cloned(
            "voice.stelle",
            StemChannel::Voice,
            "Stelle",
            "voice-ogg-stelle-noncom",
            "stelle_ref_24k.ogg",
            "Deadpan grounded alto narrator",
        ))
        .expect("valid cloned binding");
        res.register_voice_binding(VoiceStemBinding::native(
            "narrator.frame",
            StemChannel::Narrator,
            CANONICAL_NARRATOR_NAME,
            CANONICAL_NARRATOR_FALLBACK_ID,
        ))
        .expect("valid narrator binding");
    }
    app.update();

    let gate = app.world().resource::<CommercialAudioGateResource>();
    assert!(gate.is_commercial_safe());
    assert_eq!(
        gate.fallback_voice_id,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(gate.fallback_voice_id, CANONICAL_NARRATOR_FALLBACK_ID);
    assert_eq!(gate.fallback_voice_name, CANONICAL_NARRATOR_NAME);
    assert!(gate.fallback_voice_name.is_ascii());
    assert_eq!(gate.fallback_substituted_count, 1);
    assert_eq!(
        gate.resolve_voice_id("voice.stelle"),
        Some(CANONICAL_NARRATOR_FALLBACK_ID)
    );
    assert!(gate.blocked_stems.is_empty());

    // Tamper fallback ID -> Commercial gate MUST fail closed and NEVER expose cloned voice_id.
    let mut bad_binding = VoiceStemBinding::ogg_cloned(
        "voice.bad",
        StemChannel::Voice,
        "BadClone",
        "voice-ogg-bad-secret-id",
        "bad_ref_24k.ogg",
        "Prompt",
    );
    bad_binding.fallback_voice_id = "invalid-fallback-id".to_owned();
    app.world_mut()
        .resource_mut::<StemMixerResource>()
        .register_voice_binding(bad_binding)
        .expect("binding structurally valid");
    app.update();

    let gate = app.world().resource::<CommercialAudioGateResource>();
    assert!(!gate.is_commercial_safe());
    assert_eq!(gate.blocked_stems, vec!["voice.bad".to_owned()]);
    assert_eq!(gate.resolve_voice_id("voice.bad"), None);
    assert!(
        !gate
            .resolved_voice_ids
            .values()
            .any(|id| id == "voice-ogg-bad-secret-id")
    );
}

#[test]
fn centi_db_to_linear_gain_matches_reference_points() {
    assert!((centi_db_to_linear_gain(0) - 1.0).abs() < 1e-6);
    assert!((centi_db_to_linear_gain(-600) - 0.501_187_2).abs() < 1e-4);
    assert!((centi_db_to_linear_gain(-6000) - 0.001).abs() < 1e-5);
}

#[cfg(feature = "bevy-audio-live")]
#[test]
fn bevy_audio_live_syncs_global_volume_and_playback_settings() {
    use ef_stem_mixer_hud::{channel_bevy_volume, channel_playback_settings};

    let mut app = App::new();
    app.add_plugins(bevy::MinimalPlugins);
    app.add_plugins(EfStemMixerBevyPlugin::default());
    app.update();

    app.world_mut()
        .resource_mut::<StemMixerResource>()
        .set_gain_cdb(StemChannel::Master, -600)
        .expect("valid gain");
    let _ = app
        .world_mut()
        .write_message(StemDuckEvent::with_attenuation_cdb(false, true, -600));
    let _ = app
        .world_mut()
        .write_message(StemMixerTickEvent { delta_ms: 150 });
    app.update();

    let gvol = app.world().resource::<bevy::audio::GlobalVolume>();
    assert!((gvol.volume.to_linear() - 0.501_187_2).abs() < 1e-4);

    let mixer_res = app.world().resource::<StemMixerResource>();
    let music_vol = channel_bevy_volume(mixer_res, StemChannel::Music);
    let voice_vol = channel_bevy_volume(mixer_res, StemChannel::Voice);
    assert!(music_vol.to_linear() < voice_vol.to_linear());

    let settings = channel_playback_settings(mixer_res, StemChannel::Music, true, true);
    assert!(matches!(settings.mode, bevy::audio::PlaybackMode::Loop));
    assert!(settings.spatial);
    assert!((settings.volume.to_linear() - music_vol.to_linear()).abs() < 1e-6);
}

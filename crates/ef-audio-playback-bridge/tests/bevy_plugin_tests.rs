#![cfg(feature = "bevy-plugin")]
#![forbid(unsafe_code)]

use bevy::app::App;
use ef_audio_director::CANONICAL_NARRATOR_FALLBACK_ID;
use ef_audio_playback_bridge::{
    ActiveAudioEmitter, AudioCueEvent, AudioPlaybackBridgeResource, DEFAULT_BITS_PER_SAMPLE,
    DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, EfAudioPlaybackPlugin, centi_db_opt_to_linear,
};
use ef_stem_mixer_hud::{
    DistributionProfile, StemChannel, StemDuckEvent, StemMixerResource, StemMixerTickEvent,
};

fn build_app() -> App {
    let mut app = App::new();
    app.add_plugins(EfAudioPlaybackPlugin);
    app.update();
    app
}

#[test]
fn headless_plugin_syncs_global_volume_and_ducking_from_stem_mixer() {
    let mut app = build_app();

    // Set Master to -6.00 dB (-600 cdb) and verify global linear volume (~0.5012).
    app.world_mut()
        .resource_mut::<StemMixerResource>()
        .set_distribution_profile(DistributionProfile::Commercial);
    app.world_mut()
        .resource_mut::<StemMixerResource>()
        .set_gain_cdb(StemChannel::Master, -600)
        .expect("valid gain");
    app.update();

    let bridge = app.world().resource::<AudioPlaybackBridgeResource>();
    assert!((bridge.global_linear_volume - 0.501_187_2).abs() < 1e-4);
    assert!(!bridge.ducking_active);

    // Trigger narrator speech ducking (-6 dB) -> bridge flags ducking_active and attenuates Music.
    let _ = app
        .world_mut()
        .write_message(StemDuckEvent::with_attenuation_cdb(false, true, -600));
    let _ = app
        .world_mut()
        .write_message(StemMixerTickEvent { delta_ms: 150 });
    app.update();

    let bridge = app.world().resource::<AudioPlaybackBridgeResource>();
    assert!(bridge.ducking_active);
    let music_vol = *bridge
        .channel_linear_volumes
        .get(&StemChannel::Music)
        .expect("music linear gain present");
    let voice_vol = *bridge
        .channel_linear_volumes
        .get(&StemChannel::Voice)
        .expect("voice linear gain present");
    assert!(music_vol < voice_vol);

    // Mute Master -> global_linear_volume drops strictly to 0.0.
    app.world_mut()
        .resource_mut::<StemMixerResource>()
        .set_muted(StemChannel::Master, true);
    app.update();
    assert_eq!(
        app.world()
            .resource::<AudioPlaybackBridgeResource>()
            .global_linear_volume,
        0.0
    );
    assert_eq!(centi_db_opt_to_linear(None), 0.0);
}

#[test]
fn headless_plugin_spawns_validated_24khz_stereo_spatial_emitters_and_commercial_fallback() {
    let mut app = build_app();

    // Ensure Commercial profile is active.
    app.world_mut()
        .resource_mut::<StemMixerResource>()
        .set_distribution_profile(DistributionProfile::Commercial);
    let _ = app
        .world_mut()
        .write_message(AudioCueEvent::music_boss_phase(
            "boss.doomsday_beast",
            "doomsday_beast",
            true,
        ));
    let _ = app.world_mut().write_message(AudioCueEvent::dialogue(
        "line.stelle.01",
        "stelle",
        Some([2.0, 1.5, -3.0]),
    ));
    let _ = app
        .world_mut()
        .write_message(AudioCueEvent::narrator_callout(
            "aha.callout.01",
            Some([0.0, 2.0, 0.0]),
        ));
    app.update();

    let bridge = app.world().resource::<AudioPlaybackBridgeResource>();
    assert!(bridge.rejected_cues.is_empty());
    assert_eq!(bridge.active_emitters.len(), 3);

    let music = &bridge.active_emitters[0];
    assert_eq!(music.cue_id, "boss.doomsday_beast");
    assert!(music.looping);
    assert!(!music.spatial);
    assert_eq!(music.sample_rate_hz, DEFAULT_SAMPLE_RATE_HZ);
    assert_eq!(music.channels, DEFAULT_CHANNELS);
    assert_eq!(music.bits_per_sample, DEFAULT_BITS_PER_SAMPLE);
    assert!(music.frame_count > 0);
    assert_ne!(music.wav_fnv1a_checksum, 0);

    let dialogue = &bridge.active_emitters[1];
    assert_eq!(dialogue.cue_id, "line.stelle.01");
    assert!(dialogue.spatial);
    assert_eq!(dialogue.position, [2.0, 1.5, -3.0]);
    assert_eq!(
        dialogue.resolved_voice_id.as_deref(),
        Some(CANONICAL_NARRATOR_FALLBACK_ID)
    );
    assert!(dialogue.fallback_applied);

    let narrator = &bridge.active_emitters[2];
    assert_eq!(narrator.cue_id, "aha.callout.01");
    assert_eq!(
        narrator.resolved_voice_id.as_deref(),
        Some(CANONICAL_NARRATOR_FALLBACK_ID)
    );
    assert!(!narrator.fallback_applied);

    // Confirm ECS entities carry ActiveAudioEmitter with verified WAV bytes.
    let mut query = app.world_mut().query::<&ActiveAudioEmitter>();
    let entities: Vec<_> = query.iter(app.world()).collect();
    assert_eq!(entities.len(), 3);
    assert!(entities.iter().all(|e| e.wav_bytes.starts_with(b"RIFF")));
}

#[test]
fn headless_plugin_rejects_invalid_wav_and_unknown_boss_fail_closed() {
    let mut app = build_app();

    let _ = app.world_mut().write_message(AudioCueEvent::wav(
        "bad.wav",
        StemChannel::Sfx,
        b"NOT_A_RIFF_WAV".to_vec(),
        None,
        false,
    ));
    let _ = app
        .world_mut()
        .write_message(AudioCueEvent::music_boss_phase(
            "bad.boss",
            "nonexistent_boss_xyz",
            false,
        ));
    app.update();

    let bridge = app.world().resource::<AudioPlaybackBridgeResource>();
    assert!(bridge.active_emitters.is_empty());
    assert_eq!(bridge.rejected_cues.len(), 2);
    assert!(bridge.rejected_cues[0].starts_with("bad.wav:"));
    assert!(bridge.rejected_cues[1].starts_with("bad.boss:"));
}

#[cfg(feature = "bevy-audio-live")]
#[test]
fn bevy_audio_live_plugin_syncs_global_volume_and_player_bindings() {
    use ef_audio_playback_bridge::{
        EfAudioPlaybackBevyPlugin, LiveAudioPlayerBinding, LiveGlobalVolume,
    };

    let mut app = App::new();
    app.add_plugins(bevy::MinimalPlugins);
    app.add_plugins(EfAudioPlaybackBevyPlugin);
    app.update();

    app.world_mut()
        .resource_mut::<StemMixerResource>()
        .set_distribution_profile(DistributionProfile::Commercial);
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
    let _ = app
        .world_mut()
        .write_message(AudioCueEvent::music_boss_phase(
            "boss.live.01",
            "doomsday_beast",
            true,
        ));
    let _ = app.world_mut().write_message(AudioCueEvent::dialogue(
        "line.live.stelle",
        "stelle",
        Some([1.0, 1.5, -2.0]),
    ));
    app.update();

    let vol = app.world().resource::<LiveGlobalVolume>();
    assert_eq!(vol.centi_db, Some(-600));
    assert!((vol.linear - 0.501_187_2).abs() < 1e-4);

    let gvol = app.world().resource::<bevy::audio::GlobalVolume>();
    assert!((gvol.volume.to_linear() - 0.501_187_2).abs() < 1e-4);

    let mut query = app.world_mut().query::<(
        &LiveAudioPlayerBinding,
        &ActiveAudioEmitter,
        &bevy::audio::AudioPlayer<bevy::audio::AudioSource>,
        &bevy::audio::PlaybackSettings,
    )>();
    let bindings: Vec<_> = query.iter(app.world()).collect();
    assert_eq!(bindings.len(), 2);

    let (music_b, _, _, music_settings) = bindings
        .iter()
        .find(|(b, _, _, _)| b.cue_id == "boss.live.01")
        .expect("music cue bound");
    assert!(music_b.looping);
    assert!(!music_b.spatial);
    assert!(music_b.bevy_audio_attached);
    assert!(music_b.wav_byte_len > 44);
    assert!(matches!(
        music_settings.mode,
        bevy::audio::PlaybackMode::Loop
    ));

    let (voice_b, voice_emitter, _, voice_settings) = bindings
        .iter()
        .find(|(b, _, _, _)| b.cue_id == "line.live.stelle")
        .expect("dialogue cue bound");
    assert!(voice_b.spatial);
    assert!(voice_b.bevy_audio_attached);
    assert!(voice_settings.spatial);
    assert_eq!(
        voice_emitter.descriptor.resolved_voice_id.as_deref(),
        Some(CANONICAL_NARRATOR_FALLBACK_ID)
    );
    assert!(voice_emitter.descriptor.fallback_applied);
}

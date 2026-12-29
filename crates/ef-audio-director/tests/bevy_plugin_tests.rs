#![cfg(feature = "bevy-plugin")]
#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use ef_audio_director::{
    AudioAssetLicense, AudioBus, AudioDirectorBevyPlugin, AudioDirectorCueSettings,
    AudioDirectorResource, AudioDirectorTickCommand, CANONICAL_NARRATOR_FALLBACK_ID,
    DistributionProfile, LicenseAuditCommand, MusicCueEvent, MusicState, MusicTransitionCommand,
    TriggerBusCueCommand, VoiceSourceKind,
};

fn build_headless_app() -> App {
    let mut app = App::new();
    app.add_plugins(AudioDirectorBevyPlugin);
    app.update();
    app
}

#[test]
fn plugin_registers_with_minimal_plugins_and_real_bevy_audio_plugin() {
    let mut app = App::new();
    app.add_plugins(bevy::MinimalPlugins);
    app.add_plugins(AudioDirectorBevyPlugin);
    assert!(app.is_plugin_added::<AudioPlugin>());
    assert!(app.world().contains_resource::<AudioDirectorResource>());
    assert!(app.world().contains_resource::<GlobalVolume>());

    for _ in 0..4 {
        app.update();
    }
}

#[test]
fn plugin_updates_global_volume_music_transitions_and_ducking_recovery() {
    let mut app = build_headless_app();

    // Verify master gain trim syncs to bevy::audio::GlobalVolume.
    app.world_mut()
        .resource_mut::<AudioDirectorResource>()
        .mixer
        .set_bus_gain_db(AudioBus::Master, -6.0)
        .expect("valid gain");
    app.update();

    let gvol = app.world().resource::<GlobalVolume>();
    assert!((gvol.volume.to_linear() - 0.501_187_2).abs() < 1e-4);

    // Transition to BossPhaseTwoTransition -> must emit mandatory stinger + crossfade + start track.
    let _ = app.world_mut().write_message(MusicTransitionCommand {
        next_state: MusicState::BossPhaseTwoTransition,
        beat_sync: true,
    });
    // Trigger Voice cue -> ducks Music bus by -6.0 dB and spawns PlaybackSettings entity.
    let _ = app.world_mut().write_message(TriggerBusCueCommand {
        bus: AudioBus::Voice,
        cue_id: "vo.stelle.boss_p2".to_owned(),
        duration_ms: 400,
    });
    let _ = app
        .world_mut()
        .write_message(AudioDirectorTickCommand { dt_ms: 100 });
    app.update();

    let res = app.world().resource::<AudioDirectorResource>();
    assert_eq!(
        res.music_director.active_state(),
        MusicState::BossPhaseTwoTransition
    );
    assert!(
        res.emitted_music_cues
            .iter()
            .any(|e| matches!(e, MusicCueEvent::FireStinger { .. }))
    );
    assert!(res.music_linear_volume < 0.6);

    // Verify spawned entity carries AudioDirectorCueSettings with canonical narrator fallback
    // and live bevy::audio::PlaybackSettings.
    let mut query = app
        .world_mut()
        .query::<(&AudioDirectorCueSettings, &PlaybackSettings)>();
    let spawned: Vec<_> = query.iter(app.world()).collect();
    assert_eq!(spawned.len(), 1);
    let (meta, settings) = spawned[0];
    assert_eq!(meta.cue_id, "vo.stelle.boss_p2");
    assert_eq!(
        meta.resolved_voice_id.as_deref(),
        Some(CANONICAL_NARRATOR_FALLBACK_ID)
    );
    assert!(matches!(settings.mode, PlaybackMode::Despawn));
    assert!(matches!(settings.volume, Volume::Linear(_)));

    // Advance well past hold + release -> music recovers smoothly to unity.
    let _ = app
        .world_mut()
        .write_message(AudioDirectorTickCommand { dt_ms: 1_500 });
    app.update();
    let recovered = app
        .world()
        .resource::<AudioDirectorResource>()
        .music_linear_volume;
    assert!((recovered - 1.0).abs() < 1e-4);
}

#[test]
fn plugin_enforces_commercial_fallback_gate_fail_closed() {
    let mut app = build_headless_app();

    // Unbacked wiki-cloned voice MUST fail closed under Commercial profile.
    let _ = app.world_mut().write_message(LicenseAuditCommand {
        assets: vec![AudioAssetLicense {
            asset_id: "vo.wiki.unbacked".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: None,
            narrator_fallback_id: None,
        }],
        profile: Some(DistributionProfile::Commercial),
    });
    app.update();

    let res = app.world().resource::<AudioDirectorResource>();
    let report = res
        .latest_gate_report
        .as_ref()
        .expect("audit report produced");
    assert!(!report.passed);
    assert_eq!(res.blocked_assets, vec!["vo.wiki.unbacked".to_owned()]);
    assert_eq!(res.substituted_fallback_count, 0);

    // Backed wiki-cloned voice with OmniVoice prompt + canonical fallback ID MUST resolve cleanly.
    let _ = app.world_mut().write_message(LicenseAuditCommand {
        assets: vec![AudioAssetLicense {
            asset_id: "vo.wiki.backed".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: Some("calm poised alto storyteller".to_owned()),
            narrator_fallback_id: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
        }],
        profile: Some(DistributionProfile::Commercial),
    });
    app.update();

    let res = app.world().resource::<AudioDirectorResource>();
    let report = res
        .latest_gate_report
        .as_ref()
        .expect("audit report produced");
    assert!(report.passed);
    assert!(res.blocked_assets.is_empty());
    assert_eq!(res.substituted_fallback_count, 1);
}

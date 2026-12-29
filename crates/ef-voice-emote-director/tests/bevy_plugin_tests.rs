#![cfg(feature = "bevy-plugin")]
#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use ef_stage3d_core::DistributionProfile;
use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, FALLBACK_VOICE_ID, SuppressionReason, VoiceEmoteCueEmission,
    VoiceEmoteDirectorBevyPlugin, VoiceEmoteDirectorResource, VoiceEmoteEventCommand,
    VoiceEmoteProfileCommand, VoiceEmoteTickCommand, VoiceEventKind,
};

fn build_headless_app() -> App {
    let mut app = App::new();
    app.add_plugins(VoiceEmoteDirectorBevyPlugin);
    app.update();
    app
}

#[test]
fn plugin_registers_with_minimal_plugins_and_real_bevy_audio_plugin() {
    let mut app = App::new();
    app.add_plugins(bevy::MinimalPlugins);
    app.add_plugins(VoiceEmoteDirectorBevyPlugin);
    assert!(app.is_plugin_added::<AudioPlugin>());
    assert!(
        app.world()
            .contains_resource::<VoiceEmoteDirectorResource>()
    );
    assert!(app.world().contains_resource::<GlobalVolume>());

    for _ in 0..4 {
        app.update();
    }
}

#[test]
fn plugin_enforces_commercial_fallback_gate_cooldown_and_ducking() {
    let mut app = build_headless_app();

    // Ensure Commercial profile is active and trigger Stelle's non-commercial cloned line.
    let _ = app.world_mut().write_message(VoiceEmoteProfileCommand {
        profile: DistributionProfile::Commercial,
    });
    let _ = app.world_mut().write_message(VoiceEmoteEventCommand {
        event_kind: VoiceEventKind::CommanderCast,
        speaker_id: Some("stelle".to_owned()),
        delta_ms: 100,
    });
    app.update();

    let res = app.world().resource::<VoiceEmoteDirectorResource>();
    assert!(res.commercial_gate_clean());
    assert!(res.duck_active);
    assert!(res.bgm_duck_linear_volume < 1.0);
    assert_eq!(res.dispatched_decisions.len(), 1);
    let played = &res.dispatched_decisions[0];
    assert!(played.played);
    let cue = played.cue.as_ref().expect("cue played");
    assert!(cue.commercial_safe);
    assert!(cue.fallback_applied);
    assert_eq!(cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(cue.fallback_voice_id, FALLBACK_VOICE_ID);
    assert_eq!(FALLBACK_VOICE_ID, "00613a3b-6460-4b4c-81df-13b06418310e");

    // Verify ECS emission entity + live PlaybackSettings.
    let mut query = app
        .world_mut()
        .query::<(&VoiceEmoteCueEmission, &PlaybackSettings)>();
    let spawned: Vec<_> = query.iter(app.world()).collect();
    assert_eq!(spawned.len(), 1);
    let (emission, settings) = spawned[0];
    assert!(emission.fallback_applied);
    assert_eq!(emission.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(emission.resolved_voice_id, FALLBACK_VOICE_ID);
    assert!(matches!(settings.mode, PlaybackMode::Despawn));
    assert!(matches!(settings.volume, Volume::Linear(_)));

    // Immediate same-priority repeat from Stelle must be suppressed by active cue / cooldown.
    let _ = app.world_mut().write_message(VoiceEmoteEventCommand {
        event_kind: VoiceEventKind::CommanderCast,
        speaker_id: Some("stelle".to_owned()),
        delta_ms: 200,
    });
    app.update();

    let res = app.world().resource::<VoiceEmoteDirectorResource>();
    assert_eq!(res.dispatched_decisions.len(), 2);
    assert!(!res.dispatched_decisions[1].played);
    assert!(matches!(
        res.dispatched_decisions[1].suppression,
        Some(SuppressionReason::ActiveCuePriority | SuppressionReason::SpeakerCooldown)
    ));

    // Advance past duration + duck release -> ducking resets to unity (1.0).
    let _ = app
        .world_mut()
        .write_message(VoiceEmoteTickCommand { delta_ms: 5_000 });
    app.update();

    let res = app.world().resource::<VoiceEmoteDirectorResource>();
    assert!(!res.duck_active);
    assert_eq!(res.bgm_duck_linear_volume, 1.0);
    assert_eq!(
        app.world().resource::<GlobalVolume>().volume.to_linear(),
        1.0
    );
}

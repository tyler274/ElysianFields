#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::AssetPlugin;
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackSettings, Volume};
use ef_voice_cast_bridge::{
    DEFAULT_FALLBACK_NARRATOR_ID, DistributionProfile, NonVerbalTag, VoiceCastBridgeBevyPlugin,
    VoiceCastBridgeResource, VoiceCastCueEmission, VoiceCastProfileCommand,
    VoiceCastResolveCommand, VoiceCastVolumeCommand, VoiceResolutionMode,
};

#[test]
fn commercial_mode_fails_closed_to_narrator_fallback() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.add_plugins(VoiceCastBridgeBevyPlugin::default());
    assert!(app.is_plugin_added::<AudioPlugin>());

    app.world_mut().write_message(VoiceCastResolveCommand {
        speaker_id: "stelle".to_owned(),
        line_text: Some("The Stellaron hums.".to_owned()),
        tags: vec![NonVerbalTag::PauseMs(200)],
    });
    app.world_mut().write_message(VoiceCastVolumeCommand {
        master_linear_volume: 0.75,
    });
    app.update();

    let res = app.world().resource::<VoiceCastBridgeResource>();
    assert_eq!(res.distribution_profile, DistributionProfile::Commercial);
    assert!(res.commercial_gate_clean());
    assert_eq!(res.resolved_cues.len(), 1);
    let cue = &res.resolved_cues[0];
    assert!(cue.fallback_applied);
    assert_eq!(cue.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(
        DEFAULT_FALLBACK_NARRATOR_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(cue.offline_asset_path.is_none());
    assert_eq!(cue.mode, VoiceResolutionMode::OmniVoiceDesignFallback);

    let gvol = app.world().resource::<GlobalVolume>();
    assert_eq!(gvol.volume, Volume::Linear(0.75));

    let mut q = app
        .world_mut()
        .query::<(&VoiceCastCueEmission, &PlaybackSettings)>();
    let items: Vec<_> = q.iter(app.world()).collect();
    assert_eq!(items.len(), 1);
    assert!(items[0].0.fallback_applied);
    assert_eq!(items[0].0.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert!(items[0].0.formatted_line.is_some());
}

#[test]
fn non_commercial_mode_uses_offline_asset_and_unknown_speaker_errors() {
    let mut app = App::new();
    app.add_plugins(VoiceCastBridgeBevyPlugin::default());

    app.world_mut().write_message(VoiceCastProfileCommand {
        profile: DistributionProfile::NonCommercial,
    });
    app.world_mut().write_message(VoiceCastResolveCommand {
        speaker_id: "dan_heng".to_owned(),
        line_text: None,
        tags: Vec::new(),
    });
    app.update();

    {
        let res = app.world().resource::<VoiceCastBridgeResource>();
        assert_eq!(res.resolved_cues.len(), 1);
        assert!(!res.resolved_cues[0].fallback_applied);
        assert!(res.resolved_cues[0].offline_asset_path.is_some());
        assert_eq!(
            res.resolved_cues[0].mode,
            VoiceResolutionMode::ClonedOfflineProfile
        );
        assert!(res.last_error.is_none());
    }

    app.world_mut().write_message(VoiceCastResolveCommand {
        speaker_id: "unknown_character".to_owned(),
        line_text: None,
        tags: Vec::new(),
    });
    app.update();

    let res = app.world().resource::<VoiceCastBridgeResource>();
    assert!(res.last_error.is_some());
}

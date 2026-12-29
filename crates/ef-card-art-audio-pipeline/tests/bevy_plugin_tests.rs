#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetPlugin, Assets};
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackSettings, Volume};
use ef_card_art_audio_pipeline::{
    AssetKind, AudioTriggerKind, CANONICAL_NARRATOR_VOICE_ID, CardArtAudioPipelineBevyPlugin,
    CardArtAudioPipelineResource, CardArtAudioVoiceCommand, CardArtAudioVoiceEmission,
    CardArtAudioVolumeCommand, CardArtCatalogManifestAsset, CardArtMirrorResolveCommand,
    CardArtProfileCommand, DistributionProfile, MirrorResolutionMode, ResolvedMirrorAsset,
    VoiceCueRequest, VoiceEngine, VoiceLicenseSpec,
};

#[test]
fn commercial_gate_registers_catalog_asset_and_reroutes_clones() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.add_plugins(CardArtAudioPipelineBevyPlugin::default());
    assert!(app.is_plugin_added::<AudioPlugin>());

    let handle = app
        .world()
        .resource::<CardArtAudioPipelineResource>()
        .catalog_handle
        .clone()
        .expect("catalog asset handle registered");
    let manifest_asset = app
        .world()
        .resource::<Assets<CardArtCatalogManifestAsset>>()
        .get(&handle)
        .expect("catalog asset present");
    assert_eq!(
        manifest_asset.distribution_profile,
        DistributionProfile::Commercial
    );
    assert!(!manifest_asset.mirror.entries.is_empty());
    assert!(!manifest_asset.lfs_manifest.pointers.is_empty());

    let clone_spec = VoiceLicenseSpec {
        speaker_id: "stelle".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: Some("dry deadpan alto trailblazer".to_owned()),
        fallback_voice_id: Some(CANONICAL_NARRATOR_VOICE_ID.to_owned()),
        sample_rate_hz: 24_000,
    };
    app.world_mut().write_message(CardArtAudioVoiceCommand {
        request: VoiceCueRequest {
            cue_id: "vo.test.stelle".to_owned(),
            trigger: AudioTriggerKind::NarratorLine,
            text: "Rules are made to be broken.".to_owned(),
            non_verbal_tags: vec!["deadpan".to_owned()],
            asset_id: Some("voice.stelle.ult_lance_24k".to_owned()),
        },
        spec: clone_spec,
    });
    app.world_mut().write_message(CardArtAudioVolumeCommand {
        master_linear_volume: 0.5,
    });
    app.update();

    let res = app.world().resource::<CardArtAudioPipelineResource>();
    assert!(res.commercial_gate_clean());
    assert_eq!(res.resolved_voice_cues.len(), 1);
    let cue = &res.resolved_voice_cues[0];
    assert!(cue.fallback_applied);
    assert_eq!(cue.effective_engine, VoiceEngine::CanonicalNarratorFallback);
    assert_eq!(
        cue.effective_voice_id,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(cue.asset_id.is_none());

    assert_eq!(
        app.world().resource::<GlobalVolume>().volume,
        Volume::Linear(0.5)
    );

    let mut q = app
        .world_mut()
        .query::<(&CardArtAudioVoiceEmission, &PlaybackSettings)>();
    let emissions: Vec<_> = q.iter(app.world()).collect();
    assert_eq!(emissions.len(), 1);
    assert!(emissions[0].0.fallback_applied);
    assert_eq!(
        emissions[0].0.effective_voice_id,
        CANONICAL_NARRATOR_VOICE_ID
    );
}

#[test]
fn missing_asset_fails_closed_then_allows_procedural_fallback_and_blocks_incomplete_voice() {
    let mut app = App::new();
    app.add_plugins(CardArtAudioPipelineBevyPlugin::default());

    app.world_mut().write_message(CardArtMirrorResolveCommand {
        asset_id: "art.does.not.exist".to_owned(),
        kind: AssetKind::CardArtCg,
        expected_sha256: None,
    });
    app.update();

    {
        let res = app.world().resource::<CardArtAudioPipelineResource>();
        assert!(res.resolved_assets.is_empty());
        assert!(res.last_error.is_some());
    }

    // Incomplete clone spec (no fallback_voice_id) must fail closed under Commercial.
    let bad_spec = VoiceLicenseSpec {
        speaker_id: "cocolia".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: Some("frost soprano".to_owned()),
        fallback_voice_id: None,
        sample_rate_hz: 24_000,
    };
    app.world_mut().write_message(CardArtAudioVoiceCommand {
        request: VoiceCueRequest {
            cue_id: "vo.bad".to_owned(),
            trigger: AudioTriggerKind::VictoryStinger,
            text: "Blocked".to_owned(),
            non_verbal_tags: Vec::new(),
            asset_id: Some("voice.cocolia.phase2_decree_24k".to_owned()),
        },
        spec: bad_spec,
    });
    app.update();
    assert!(
        app.world()
            .resource::<CardArtAudioPipelineResource>()
            .resolved_voice_cues
            .is_empty()
    );

    // Switch to ProceduralFallback + NonCommercial.
    app.world_mut().write_message(CardArtProfileCommand {
        profile: DistributionProfile::NonCommercial,
        resolution_mode: Some(MirrorResolutionMode::ProceduralFallback),
    });
    app.world_mut().write_message(CardArtMirrorResolveCommand {
        asset_id: "art.does.not.exist".to_owned(),
        kind: AssetKind::CardArtCg,
        expected_sha256: None,
    });
    app.update();

    let res = app.world().resource::<CardArtAudioPipelineResource>();
    assert_eq!(res.resolved_assets.len(), 1);
    assert!(matches!(
        res.resolved_assets[0],
        ResolvedMirrorAsset::Fallback { .. }
    ));
}

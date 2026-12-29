//! Integration tests for WGSL shaders, Path/Element palettes, summon camera rail,
//! boss-phase audio crossfades, and headless Bevy `0.20.1` plugin execution.

#![forbid(unsafe_code)]

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::color::LinearRgba;
use bevy::prelude::{App, Messages};
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use ef_hsr_sets::{ElementalType, PathIdentity, hss_set, jarilo_set};
use ef_vfx_summon::{
    ActiveSummons, AudioCrossfadeCommand, BETRAYAL_STINGER_CUE_ID, BossPhaseAudioDirector,
    CameraRailPose, DEFAULT_BOSS_CROSSFADE_MS, DEFAULT_MISCHIEF_TRACK_ID, LinearColorRgba,
    ShaderAssetCatalog, ShaderValidationError, SummonPhase, SummonSequence, SummonVfxPlugin,
    element_palette, path_palette,
};

#[test]
fn wgsl_shaders_embedded_and_valid() {
    let catalog = ShaderAssetCatalog::embedded();
    for (name, source) in catalog.entries() {
        assert!(!source.trim().is_empty(), "{name} must not be empty");
        assert!(source.contains("@vertex"), "{name} missing @vertex");
        assert!(source.contains("vs_main"), "{name} missing vs_main");
        assert!(source.contains("@fragment"), "{name} missing @fragment");
        assert!(source.contains("fs_main"), "{name} missing fs_main");
    }
    assert_eq!(catalog.validate_catalog(), Ok(()));
}

#[test]
fn shader_catalog_validation_catches_invalid_wgsl() {
    let mut empty = ShaderAssetCatalog::embedded();
    empty.summon_circle = "   ";
    assert_eq!(
        empty.validate_catalog(),
        Err(ShaderValidationError::EmptySource {
            name: "summon_circle.wgsl"
        })
    );

    let mut missing_fs = ShaderAssetCatalog::embedded();
    missing_fs.hologram_avatar = "@vertex fn vs_main() {}";
    assert_eq!(
        missing_fs.validate_catalog(),
        Err(ShaderValidationError::MissingToken {
            name: "hologram_avatar.wgsl",
            token: "@fragment"
        })
    );

    let mut unbalanced = ShaderAssetCatalog::embedded();
    unbalanced.weakness_break_flash = "@vertex fn vs_main() { @fragment fn fs_main() {}";
    assert_eq!(
        unbalanced.validate_catalog(),
        Err(ShaderValidationError::UnbalancedBraces {
            name: "weakness_break_flash.wgsl"
        })
    );
}

#[test]
fn path_and_element_palettes_distinct_and_hdr_safe() {
    let path_colors: Vec<LinearColorRgba> =
        PathIdentity::ALL.into_iter().map(path_palette).collect();
    assert_eq!(path_colors.len(), 10);
    for (i, &color) in path_colors.iter().enumerate() {
        assert!(
            color.is_hdr_safe(),
            "path color {i} out of HDR bounds: {color:?}"
        );
        let bevy_color: LinearRgba = color.into();
        assert_eq!(LinearColorRgba::from(bevy_color), color);
        for (j, &other) in path_colors.iter().enumerate().skip(i + 1) {
            assert_ne!(
                color,
                other,
                "paths {:?} and {:?} share identical color",
                PathIdentity::ALL[i],
                PathIdentity::ALL[j]
            );
        }
    }

    let element_colors: Vec<LinearColorRgba> = ElementalType::ALL
        .into_iter()
        .map(element_palette)
        .collect();
    assert_eq!(element_colors.len(), 7);
    for (i, &color) in element_colors.iter().enumerate() {
        assert!(
            color.is_hdr_safe(),
            "element color {i} out of HDR bounds: {color:?}"
        );
        for (j, &other) in element_colors.iter().enumerate().skip(i + 1) {
            assert_ne!(
                color,
                other,
                "elements {:?} and {:?} share identical color",
                ElementalType::ALL[i],
                ElementalType::ALL[j]
            );
        }
    }
}

#[test]
fn summon_sequence_sample_at_progresses_monotonically_through_all_phases() {
    let mut seq = SummonSequence::new(
        "seq-cocolia-01",
        "Cocolia, Mother of Deception",
        PathIdentity::Remembrance,
        Some(ElementalType::Ice),
        4.0,
    );
    assert_eq!(seq.accent_color(), element_palette(ElementalType::Ice));

    let mut seen_phases = Vec::new();
    let mut prev_phase = SummonPhase::CardZoom;
    let mut prev_progress = 0.0_f32;
    let steps = 80;

    for i in 0..=steps {
        let t = seq.duration_secs * (i as f32 / steps as f32);
        let pose = seq.sample_at(t);
        assert!(pose.fov_deg.is_finite() && pose.fov_deg > 10.0 && pose.fov_deg < 120.0);
        assert!(pose.position.into_iter().all(f32::is_finite));
        assert!(pose.look_at.into_iter().all(f32::is_finite));
        assert!((0.0..=1.0).contains(&pose.hologram_progress));
        assert!(
            pose.hologram_progress + f32::EPSILON >= prev_progress,
            "hologram progress decreased at t={t}: {prev_progress} -> {}",
            pose.hologram_progress
        );
        assert!(
            pose.phase >= prev_phase,
            "phase regressed at t={t}: {prev_phase:?} -> {:?}",
            pose.phase
        );
        if seen_phases.last().copied() != Some(pose.phase) {
            seen_phases.push(pose.phase);
        }
        prev_phase = pose.phase;
        prev_progress = pose.hologram_progress;
    }

    assert_eq!(
        seen_phases,
        vec![
            SummonPhase::CardZoom,
            SummonPhase::CircleIgnite,
            SummonPhase::HologramRise,
            SummonPhase::BossRoar,
            SummonPhase::TabletopReturn,
            SummonPhase::Completed,
        ]
    );

    assert_eq!(seq.advance(1.0), SummonPhase::CircleIgnite);
    assert_eq!(seq.advance(-2.0), SummonPhase::CircleIgnite);
    assert_eq!(seq.advance(f32::NAN), SummonPhase::CircleIgnite);
    assert_eq!(seq.advance(3.5), SummonPhase::Completed);
    assert!(seq.is_completed());
    assert_eq!(seq.elapsed_secs, seq.duration_secs);
}

#[test]
fn doomsday_beast_and_cocolia_boss_sagas_emit_expected_crossfades() {
    let mut doomsday_saga = hss_set()
        .into_iter()
        .find(|card| card.id.as_str() == "hss-009")
        .and_then(|card| card.boss_saga)
        .expect("Doomsday Beast boss saga must exist");

    let mut director = BossPhaseAudioDirector::with_initial_track("hoyo-space-walk");
    assert_eq!(director.evaluate_boss_saga(&mut doomsday_saga, 35), None);
    let doomsday_cmd = director
        .evaluate_boss_saga(&mut doomsday_saga, 20)
        .expect("phase 2 must emit crossfade");
    assert_eq!(
        doomsday_cmd,
        AudioCrossfadeCommand {
            from_track: Some("hoyo-space-walk".to_owned()),
            to_track: "hoyo-dawn-of-disaster".to_owned(),
            crossfade_ms: DEFAULT_BOSS_CROSSFADE_MS,
            stinger_cue_id: Some("hss-00-boss-phase-2".to_owned()),
        }
    );
    assert_eq!(director.evaluate_boss_saga(&mut doomsday_saga, 5), None);

    let mut cocolia_saga = jarilo_set()
        .into_iter()
        .find(|card| card.id.as_str() == "jrl-011")
        .and_then(|card| card.boss_saga)
        .expect("Cocolia boss saga must exist");

    let start_cmd = director.trigger_track("hoyo-eternal-freeze", 900);
    assert_eq!(
        start_cmd.from_track.as_deref(),
        Some("hoyo-dawn-of-disaster")
    );
    assert_eq!(start_cmd.to_track, "hoyo-eternal-freeze");
    assert_eq!(start_cmd.crossfade_ms, 900);

    assert_eq!(director.evaluate_boss_saga(&mut cocolia_saga, 21), None);
    let cocolia_cmd = director
        .evaluate_boss_saga(&mut cocolia_saga, 18)
        .expect("Wildfire phase transition must emit crossfade");
    assert_eq!(
        cocolia_cmd,
        AudioCrossfadeCommand {
            from_track: Some("hoyo-eternal-freeze".to_owned()),
            to_track: "hoyo-wildfire".to_owned(),
            crossfade_ms: DEFAULT_BOSS_CROSSFADE_MS,
            stinger_cue_id: Some("jarilo-01-boss-phase-2".to_owned()),
        }
    );
    assert_eq!(director.active_track.as_deref(), Some("hoyo-wildfire"));
    assert_eq!(director.emitted_commands.len(), 3);
}

#[test]
fn trigger_betrayal_stinger_emits_aha_cue() {
    let mut silent_director = BossPhaseAudioDirector::new();
    let silent_cmd = silent_director.trigger_betrayal_stinger();
    assert_eq!(silent_cmd.from_track, None);
    assert_eq!(silent_cmd.to_track, DEFAULT_MISCHIEF_TRACK_ID);
    assert_eq!(
        silent_cmd.stinger_cue_id.as_deref(),
        Some(BETRAYAL_STINGER_CUE_ID)
    );
    assert_eq!(
        silent_cmd.stinger_cue_id.as_deref(),
        Some("aha-trashcan-betrayal-stinger")
    );

    let mut active_director = BossPhaseAudioDirector::with_initial_track("hoyo-wildfire");
    let active_cmd = active_director.trigger_betrayal_stinger();
    assert_eq!(active_cmd.from_track.as_deref(), Some("hoyo-wildfire"));
    assert_eq!(active_cmd.to_track, "hoyo-wildfire");
    assert_eq!(
        active_cmd.stinger_cue_id.as_deref(),
        Some("aha-trashcan-betrayal-stinger")
    );
}

#[test]
fn headless_bevy_app_advances_and_retires_summon_sequence() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SummonVfxPlugin));
    // Stay within Bevy's default 250ms virtual `max_delta` per frame.
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        200,
    )));

    app.world_mut()
        .resource_mut::<ActiveSummons>()
        .push(SummonSequence::new(
            "seq-doomsday-01",
            "Doomsday Beast, Engine of Ruin",
            PathIdentity::Destruction,
            Some(ElementalType::Imaginary),
            1.2,
        ));

    // Frame 1 initializes Bevy's clock; frames 2-4 advance 600ms into HologramRise.
    for _ in 0..4 {
        app.update();
    }
    {
        let active = app.world().resource::<ActiveSummons>();
        assert_eq!(active.len(), 1);
        assert!(active.completed_ids.is_empty());
        let pose = active.latest_pose.as_ref().expect("pose must be updated");
        assert_eq!(pose.phase, SummonPhase::HologramRise);
        assert!(pose.hologram_progress > 0.0);
    }

    // Frames 5-8 finish and retire the sequence.
    for _ in 0..4 {
        app.update();
    }
    let mut active = app.world_mut().resource_mut::<ActiveSummons>();
    assert!(active.is_empty());
    assert_eq!(
        active.latest_pose.as_ref().map(|p| p.phase),
        Some(SummonPhase::Completed)
    );
    assert_eq!(active.drain_completed_ids(), vec!["seq-doomsday-01"]);
    assert!(active.completed_ids.is_empty());
}

#[test]
fn audio_crossfade_command_is_registered_as_bevy_message() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SummonVfxPlugin));
    let cmd = AudioCrossfadeCommand {
        from_track: Some("hoyo-space-walk".to_owned()),
        to_track: "hoyo-dawn-of-disaster".to_owned(),
        crossfade_ms: 1_200,
        stinger_cue_id: Some(BETRAYAL_STINGER_CUE_ID.to_owned()),
    };
    app.world_mut().write_message(cmd.clone());
    let messages = app.world().resource::<Messages<AudioCrossfadeCommand>>();
    let mut cursor = messages.get_cursor();
    let received: Vec<&AudioCrossfadeCommand> = cursor.read(messages).collect();
    assert_eq!(received, vec![&cmd]);
}

#[test]
fn serde_json_round_trip_audio_command_and_camera_rail_pose() {
    let cmd = AudioCrossfadeCommand {
        from_track: Some("hoyo-eternal-freeze".to_owned()),
        to_track: "hoyo-wildfire".to_owned(),
        crossfade_ms: 1_200,
        stinger_cue_id: Some("aha-trashcan-betrayal-stinger".to_owned()),
    };
    let cmd_json = serde_json::to_string(&cmd).expect("serialize AudioCrossfadeCommand");
    let cmd_back: AudioCrossfadeCommand =
        serde_json::from_str(&cmd_json).expect("deserialize AudioCrossfadeCommand");
    assert_eq!(cmd_back, cmd);

    let seq = SummonSequence::new(
        "seq-stelle-01",
        "Stelle, Trailblazer of Destruction",
        PathIdentity::Destruction,
        None,
        2.0,
    );
    let pose = seq.sample_at(1.1);
    let pose_json = serde_json::to_string(&pose).expect("serialize CameraRailPose");
    let pose_back: CameraRailPose =
        serde_json::from_str(&pose_json).expect("deserialize CameraRailPose");
    assert_eq!(pose_back, pose);
}

#[test]
fn summon_burst_event_spawns_expands_and_retires_entity() {
    use ef_vfx_summon::{SummonBurstEntity, SummonBurstEvent, VfxBurstMetrics};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SummonVfxPlugin));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        200,
    )));

    app.world_mut().write_message(SummonBurstEvent {
        burst_id: "burst-doomsday-roar".to_owned(),
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Imaginary),
        position: [0.0, 0.5, 0.0],
        radius: 1.0,
        duration_secs: 0.5,
        intensity: 1.5,
        is_boss_phase_transition: true,
    });

    // Tick 1: spawns burst and advances by 0s/initial virtual delta.
    app.update();
    // Tick 2: advances 200ms -> still active and radius expanded.
    app.update();
    {
        let metrics = app.world().resource::<VfxBurstMetrics>();
        assert_eq!(metrics.total_spawned, 1);
        assert_eq!(metrics.active_count, 1);
        assert_eq!(metrics.total_retired, 0);

        let mut q = app.world_mut().query::<&SummonBurstEntity>();
        let burst = q.iter(app.world()).next().expect("burst entity spawned");
        assert_eq!(burst.burst_id, "burst-doomsday-roar");
        assert!(burst.radius > 1.0);
        assert!(burst.progress() > 0.0 && burst.progress() < 1.0);
    }

    // Ticks 3-5: retire burst after duration_secs expires.
    for _ in 0..3 {
        app.update();
    }
    let metrics = app.world().resource::<VfxBurstMetrics>();
    assert_eq!(metrics.total_spawned, 1);
    assert_eq!(metrics.total_retired, 1);
    assert_eq!(metrics.active_count, 0);
}

#[test]
fn deterministic_snapshot_and_ascii_safe_shader_and_audio_outputs() {
    let catalog = ShaderAssetCatalog::embedded();
    for (name, source) in catalog.entries() {
        assert!(name.is_ascii(), "shader name not ASCII: {name}");
        assert!(source.is_ascii(), "shader source not ASCII: {name}");
    }

    let seq_a = SummonSequence::new(
        "seq-snapshot-01",
        "Cocolia, Mother of Deception",
        PathIdentity::Remembrance,
        Some(ElementalType::Ice),
        4.0,
    );
    let seq_b = SummonSequence::new(
        "seq-snapshot-01",
        "Cocolia, Mother of Deception",
        PathIdentity::Remembrance,
        Some(ElementalType::Ice),
        4.0,
    );
    let pose_a = serde_json::to_string(&seq_a.sample_at(2.15)).expect("serialize pose a");
    let pose_b = serde_json::to_string(&seq_b.sample_at(2.15)).expect("serialize pose b");
    assert_eq!(pose_a, pose_b);
    assert!(pose_a.is_ascii(), "camera pose JSON must be strictly ASCII");

    let mut director = BossPhaseAudioDirector::with_initial_track("hoyo-space-walk");
    let cmd = director.trigger_betrayal_stinger();
    let cmd_json = serde_json::to_string(&cmd).expect("serialize audio command");
    assert!(
        cmd_json.is_ascii(),
        "audio command JSON must be strictly ASCII"
    );
    let cmd_again: AudioCrossfadeCommand =
        serde_json::from_str(&cmd_json).expect("deserialize audio command");
    assert_eq!(cmd_again, cmd);
}

#![forbid(unsafe_code)]
//! End-to-end verification of `ef-game-shell` across all top-level modes,
//! AccessKit ASCII sanitization, bounded error logging, and overlay/focus invariants.

use std::collections::BTreeMap;

use accesskit::Role;
use bevy::prelude::State;
use ef_game_shell::{
    ActiveModeSummary, CurrencyWarsResource, DORMANT_CLINIC_STATUS_NOTE, FocusStackState,
    GameModeState, MAX_SHELL_FOCUS_DEPTH, RoguelikeResource, ShellBoundsError, ShellCommand,
    ShellErrorLog, ShellOverlayState, ShellPanelSlot, Stage3dActResource, build_headless_shell_app,
    sanitize_ascii_ui_text,
};
use ef_mtg_rules::PlayerId;
use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace,
    STAGE3D_SCHEMA_VERSION, SceneEntry, Stage3dAct, StageZone, VocalFx, VoiceBaseline,
};

fn dispatch(app: &mut bevy::prelude::App, command: ShellCommand) {
    app.world_mut().write_message(command);
    app.update();
    app.update();
}

fn current_mode(app: &bevy::prelude::App) -> GameModeState {
    *app.world().resource::<State<GameModeState>>().get()
}

fn valid_stage3d_act() -> Stage3dAct {
    Stage3dAct {
        schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: "book-01".to_owned(),
        book_title: "Book 1: The Astral Departure".to_owned(),
        act_number: 1,
        act_title: "Parlor Car Prelude".to_owned(),
        narrator_persona: "aeon_aha_frame".to_owned(),
        narrator_voice_id: "narrator-default".to_owned(),
        distribution_profile: DistributionProfile::NonCommercial,
        cast: vec![CastEntry {
            id: "stelle".to_owned(),
            voice_id: "voice-stelle".to_owned(),
            voicebox_zip: None,
            avatar_path: Some("art/characters/stelle.png".to_owned()),
            baseline: VoiceBaseline::Measured,
            style: "Grounded deadpan".to_owned(),
            non_commercial_only: true,
            default_stage_zone: StageZone::Center,
        }],
        scenes: vec![SceneEntry {
            scene_id: "scene-01".to_owned(),
            chapter_id: "ch-01".to_owned(),
            title: "Tea in the Parlor Car".to_owned(),
            pov: "Stelle".to_owned(),
            location: "Astral Express Parlor Car".to_owned(),
            lighting_mood: "warm_lantern".to_owned(),
            participants: vec!["stelle".to_owned()],
        }],
        beats: vec![BeatEntry {
            audio_cue_id: "cue-001".to_owned(),
            chapter_id: "ch-01".to_owned(),
            scene_id: "scene-01".to_owned(),
            speaker: "stelle".to_owned(),
            is_frame_narrator: false,
            kind: BeatKind::Dialogue,
            stage_zone: StageZone::Center,
            stereo_pan: 0.0,
            camera_shot: CameraShot::MediumTwoShot,
            lighting_mood: "warm_lantern".to_owned(),
            mood: Mood::Neutral,
            intensity: 1,
            pace: Pace::Normal,
            pause_ms: 250,
            nv_tags: Vec::new(),
            facial_expression: "neutral".to_owned(),
            blendshape_hint: BTreeMap::new(),
            vocal_fx: VocalFx::None,
            text: "Looks like the stars kept our seats warm.".to_owned(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        }],
        sound_events: Vec::new(),
    }
}

#[test]
fn game_shell_transitions_cleanly_through_all_playable_modes_and_hub_cycle() {
    assert_eq!(GameModeState::ALL.len(), 7);
    let mut mode = GameModeState::ParlorCarHub;
    for expected in GameModeState::ALL {
        assert_eq!(mode, expected);
        assert_eq!(mode.next().prev(), mode);
        mode = mode.next();
    }
    assert_eq!(mode, GameModeState::ParlorCarHub);

    let mut app = build_headless_shell_app();
    app.update();
    assert_eq!(current_mode(&app), GameModeState::ParlorCarHub);

    dispatch(&mut app, ShellCommand::LaunchAct0Tutorial);
    assert_eq!(current_mode(&app), GameModeState::GuidedTutorial);

    dispatch(&mut app, ShellCommand::LaunchCommanderPod);
    assert_eq!(current_mode(&app), GameModeState::MultiplayerCommander);

    dispatch(
        &mut app,
        ShellCommand::LoadStage3dAct(Box::new(valid_stage3d_act())),
    );
    assert_eq!(current_mode(&app), GameModeState::StagePlayTheater);
    assert!(app.world().resource::<Stage3dActResource>().0.is_some());

    dispatch(
        &mut app,
        ShellCommand::StartRoguelikeRun {
            seed: 42,
            protocol: 0,
            coop_seats: vec![PlayerId(0), PlayerId(1)],
        },
    );
    assert_eq!(current_mode(&app), GameModeState::EndgameRoguelike);
    assert!(app.world().resource::<RoguelikeResource>().0.is_some());
    assert!(app.world().resource::<CurrencyWarsResource>().0.is_some());

    dispatch(&mut app, ShellCommand::InspectDormantClinicCartridge);
    assert_eq!(current_mode(&app), GameModeState::DormantClinicCartridge);
    let summary = app.world().resource::<ActiveModeSummary>();
    assert_eq!(summary.status_note, DORMANT_CLINIC_STATUS_NOTE);
    let node = summary.to_accesskit_node();
    assert_eq!(node.role(), Role::Region);
    assert!(node.label().is_some_and(|s| s.is_ascii()));
    assert!(node.description().is_some_and(|s| s.is_ascii()));
    assert!(node.value().is_some_and(|s| s.is_ascii()));

    dispatch(&mut app, ShellCommand::ReturnToParlor);
    assert_eq!(current_mode(&app), GameModeState::ParlorCarHub);
    assert!(app.world().resource::<ShellErrorLog>().0.is_empty());
}

#[test]
fn error_log_bounds_ascii_sanitization_and_overlay_focus_invariants_hold() {
    let mut app = build_headless_shell_app();
    app.update();

    dispatch(
        &mut app,
        ShellCommand::LaunchStoryEncounter {
            encounter_id: String::new(),
        },
    );
    dispatch(
        &mut app,
        ShellCommand::LaunchStoryEncounter {
            encounter_id: "missing-encounter-id".to_owned(),
        },
    );
    dispatch(
        &mut app,
        ShellCommand::StartRoguelikeRun {
            seed: 7,
            protocol: 255,
            coop_seats: (0..20).map(PlayerId).collect(),
        },
    );
    assert_eq!(current_mode(&app), GameModeState::ParlorCarHub);
    assert!(app.world().resource::<ShellErrorLog>().0.len() >= 3);

    let mut log = ShellErrorLog::default();
    for i in 0..300_usize {
        log.push(format!("err_{i}_line"));
    }
    assert_eq!(log.0.len(), 256);
    assert!(log.0.iter().all(|s| s.is_ascii()));
    assert_eq!(sanitize_ascii_ui_text("A\u{2014}B\u{2192}C"), "A-B->C");

    let mut overlay = ShellOverlayState::close_all_pure();
    for slot in [
        ShellPanelSlot::Settings,
        ShellPanelSlot::Pause,
        ShellPanelSlot::Glossary,
        ShellPanelSlot::Social,
        ShellPanelSlot::RewardSummary,
    ] {
        overlay = overlay.toggle_panel_pure(slot);
        assert!(overlay.is_mutually_exclusive());
        assert_eq!(overlay.open_count(), 1);
    }
    overlay = overlay.toggle_panel_pure(ShellPanelSlot::RewardSummary);
    assert_eq!(overlay.open_count(), 0);

    let mut stack = FocusStackState::new(MAX_SHELL_FOCUS_DEPTH);
    assert_eq!(stack.pop_pure(), Err(ShellBoundsError::FocusStackEmpty));
    for _ in 0..MAX_SHELL_FOCUS_DEPTH {
        stack = stack.push_pure().expect("push within cap");
    }
    assert!(matches!(
        stack.push_pure(),
        Err(ShellBoundsError::FocusStackFull { .. })
    ));
}

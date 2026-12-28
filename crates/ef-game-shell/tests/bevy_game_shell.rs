//! Integration tests exercising the headless Bevy `0.20.1` ECS game shell.

use std::collections::{BTreeMap, BTreeSet};

use accesskit::Role;
use bevy::MinimalPlugins;
use bevy::a11y::AccessibilityNode;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use ef_game_shell::{
    ACT0_ENCOUNTER_ID, ActiveModeSummary, CurrencyWarsResource, DORMANT_CLINIC_STATUS_NOTE,
    ElysianGameShellPlugin, GameModeState, HsrCatalogResource, PARLOR_POD_ENCOUNTER_ID,
    RoguelikeResource, RulesEngineResource, ShellCommand, ShellErrorLog, ShellRootNode,
    Stage3dActResource, StoryEncounterResource, TutorialDirectorResource,
};
use ef_mtg_rules::{FormatRules, PlayerId};
use ef_mtg_tutorial::{GuidanceLevel, LessonId};
use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace,
    STAGE3D_SCHEMA_VERSION, SceneEntry, Stage3dAct, StageZone, VocalFx, VoiceBaseline,
};

fn boot_shell_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, ElysianGameShellPlugin));
    app.update();
    app
}

fn send_command_and_tick(app: &mut App, command: ShellCommand) {
    app.world_mut().write_message(command);
    // Tick once to process the command and queue NextState, then once to apply state transition.
    app.update();
    app.update();
}

fn current_mode(app: &App) -> GameModeState {
    *app.world().resource::<State<GameModeState>>().get()
}

fn sample_valid_stage3d_act() -> Stage3dAct {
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
fn default_startup_enters_parlor_hub_with_37_unique_hsr_cards() {
    let mut app = boot_shell_app();

    assert_eq!(current_mode(&app), GameModeState::ParlorCarHub);
    assert!(app.world().resource::<ShellErrorLog>().0.is_empty());

    let catalog = app.world().resource::<HsrCatalogResource>();
    assert_eq!(catalog.cards.len(), 37);

    let unique_ids: BTreeSet<&str> = catalog.cards.iter().map(|card| card.id.as_str()).collect();
    assert_eq!(unique_ids.len(), 37);

    let summary = app.world().resource::<ActiveModeSummary>();
    assert_eq!(summary.mode, GameModeState::ParlorCarHub);
    let node = summary.to_accesskit_node();
    assert_eq!(node.role(), Role::Region);
    assert_eq!(
        node.label(),
        Some(GameModeState::ParlorCarHub.display_title())
    );

    let mut query = app
        .world_mut()
        .query_filtered::<&AccessibilityNode, With<ShellRootNode>>();
    let root_a11y = query.single(app.world()).expect("shell root node spawned");
    assert_eq!(root_a11y.0.role(), Role::Region);
}

#[test]
fn launch_act0_tutorial_loads_hand_held_director_and_encounter() {
    let mut app = boot_shell_app();

    send_command_and_tick(&mut app, ShellCommand::LaunchAct0Tutorial);

    assert_eq!(current_mode(&app), GameModeState::GuidedTutorial);
    assert!(app.world().resource::<ShellErrorLog>().0.is_empty());

    let director = &app.world().resource::<TutorialDirectorResource>().0;
    assert_eq!(director.guidance_level(), GuidanceLevel::HandHeld);
    assert_eq!(director.current_lesson(), Some(LessonId::ManaAndCasting));

    let encounter = app
        .world()
        .resource::<StoryEncounterResource>()
        .0
        .as_ref()
        .expect("Act 0 encounter loaded");
    assert_eq!(encounter.encounter_id, ACT0_ENCOUNTER_ID);

    let engine = app
        .world()
        .resource::<RulesEngineResource>()
        .0
        .as_ref()
        .expect("rules engine initialized");
    assert_eq!(engine.state.game.format, FormatRules::HsrStoryDuel);
    assert_eq!(engine.state.game.players.len(), 2);
}

#[test]
fn launch_story_encounter_transitions_to_story_duel_and_logs_unknown() {
    let mut app = boot_shell_app();

    send_command_and_tick(
        &mut app,
        ShellCommand::LaunchStoryEncounter {
            encounter_id: "nonexistent-encounter-id".to_owned(),
        },
    );
    assert_eq!(current_mode(&app), GameModeState::ParlorCarHub);
    assert_eq!(app.world().resource::<ShellErrorLog>().0.len(), 1);

    send_command_and_tick(
        &mut app,
        ShellCommand::LaunchStoryEncounter {
            encounter_id: "jarilo-act-01-cocolia".to_owned(),
        },
    );
    assert_eq!(current_mode(&app), GameModeState::StoryDuel);

    let encounter = app
        .world()
        .resource::<StoryEncounterResource>()
        .0
        .as_ref()
        .expect("Jarilo story encounter loaded");
    assert_eq!(encounter.encounter_id, "jarilo-act-01-cocolia");
}

#[test]
fn launch_commander_pod_initializes_four_seats_at_forty_life() {
    let mut app = boot_shell_app();

    send_command_and_tick(&mut app, ShellCommand::LaunchCommanderPod);

    assert_eq!(current_mode(&app), GameModeState::MultiplayerCommander);
    assert!(app.world().resource::<ShellErrorLog>().0.is_empty());

    let encounter = app
        .world()
        .resource::<StoryEncounterResource>()
        .0
        .as_ref()
        .expect("Commander pod encounter loaded");
    assert_eq!(encounter.encounter_id, PARLOR_POD_ENCOUNTER_ID);

    let engine = app
        .world()
        .resource::<RulesEngineResource>()
        .0
        .as_ref()
        .expect("Commander engine initialized");
    assert_eq!(engine.state.game.format, FormatRules::Commander);
    assert_eq!(engine.state.game.players.len(), 4);
    for player in engine.state.game.players.values() {
        assert_eq!(player.life, 40);
    }
}

#[test]
fn load_stage3d_act_rejects_invalid_and_accepts_valid_act() {
    let mut app = boot_shell_app();

    let mut invalid_act = sample_valid_stage3d_act();
    invalid_act.schema_version = "9.9".to_owned();
    send_command_and_tick(
        &mut app,
        ShellCommand::LoadStage3dAct(Box::new(invalid_act)),
    );

    assert_eq!(current_mode(&app), GameModeState::ParlorCarHub);
    assert!(app.world().resource::<Stage3dActResource>().0.is_none());
    assert_eq!(app.world().resource::<ShellErrorLog>().0.len(), 1);

    let valid_act = sample_valid_stage3d_act();
    send_command_and_tick(&mut app, ShellCommand::LoadStage3dAct(Box::new(valid_act)));

    assert_eq!(current_mode(&app), GameModeState::StagePlayTheater);
    let loaded = app
        .world()
        .resource::<Stage3dActResource>()
        .0
        .as_ref()
        .expect("valid Stage3D act loaded");
    assert_eq!(loaded.act_title, "Parlor Car Prelude");
}

#[test]
fn start_roguelike_run_initializes_expedition_and_currency_wars_ledger() {
    let mut app = boot_shell_app();

    send_command_and_tick(
        &mut app,
        ShellCommand::StartRoguelikeRun {
            seed: 42,
            protocol: 99,
            coop_seats: vec![PlayerId(0)],
        },
    );
    assert_eq!(current_mode(&app), GameModeState::ParlorCarHub);
    assert_eq!(app.world().resource::<ShellErrorLog>().0.len(), 1);

    let coop_seats = vec![PlayerId(0), PlayerId(1), PlayerId(2)];
    send_command_and_tick(
        &mut app,
        ShellCommand::StartRoguelikeRun {
            seed: 2026,
            protocol: 3,
            coop_seats: coop_seats.clone(),
        },
    );

    assert_eq!(current_mode(&app), GameModeState::EndgameRoguelike);
    let run = app
        .world()
        .resource::<RoguelikeResource>()
        .0
        .as_ref()
        .expect("roguelike run initialized");
    assert_eq!(run.protocol.level(), 3);
    assert_eq!(run.mode.seats(), coop_seats.as_slice());

    let ledger = app
        .world()
        .resource::<CurrencyWarsResource>()
        .0
        .as_ref()
        .expect("Currency Wars ledger initialized");
    assert_eq!(ledger.seat_count(), 3);
}

#[test]
fn inspect_dormant_clinic_cartridge_sets_inactive_status_and_accesskit_label() {
    let mut app = boot_shell_app();

    send_command_and_tick(&mut app, ShellCommand::InspectDormantClinicCartridge);

    assert_eq!(current_mode(&app), GameModeState::DormantClinicCartridge);
    assert!(app.world().resource::<ShellErrorLog>().0.is_empty());

    let summary = app.world().resource::<ActiveModeSummary>();
    assert_eq!(summary.status_note, DORMANT_CLINIC_STATUS_NOTE);

    let node = summary.to_accesskit_node();
    assert_eq!(node.role(), Role::Region);
    assert_eq!(
        node.label(),
        Some(GameModeState::DormantClinicCartridge.display_title())
    );
    assert_eq!(node.value(), Some(DORMANT_CLINIC_STATUS_NOTE));

    let mut query = app
        .world_mut()
        .query_filtered::<&AccessibilityNode, With<ShellRootNode>>();
    let root_a11y = query.single(app.world()).expect("shell root node updated");
    assert_eq!(
        root_a11y.0.label(),
        Some(GameModeState::DormantClinicCartridge.display_title())
    );
}

#[test]
fn return_to_parlor_restores_hub_state_from_active_mode() {
    let mut app = boot_shell_app();

    send_command_and_tick(&mut app, ShellCommand::LaunchCommanderPod);
    assert_eq!(current_mode(&app), GameModeState::MultiplayerCommander);

    send_command_and_tick(&mut app, ShellCommand::ReturnToParlor);
    assert_eq!(current_mode(&app), GameModeState::ParlorCarHub);
    assert_eq!(
        app.world().resource::<ActiveModeSummary>().mode,
        GameModeState::ParlorCarHub
    );
}

fn assert_shell_surface_ascii(app: &mut App, context: &str) {
    let summary = app.world().resource::<ActiveModeSummary>();
    assert!(
        summary.title.is_ascii(),
        "[{context}] non-ASCII summary.title: {}",
        summary.title
    );
    assert!(
        summary.accessible_description.is_ascii(),
        "[{context}] non-ASCII summary.accessible_description: {}",
        summary.accessible_description
    );
    assert!(
        summary.status_note.is_ascii(),
        "[{context}] non-ASCII summary.status_note: {}",
        summary.status_note
    );

    let mut query = app
        .world_mut()
        .query_filtered::<(&Text, &AccessibilityNode), With<ShellRootNode>>();
    let (text, a11y) = query.single(app.world()).expect("shell root node exists");
    assert!(text.0.is_ascii(), "[{context}] non-ASCII Text: {}", text.0);
    if let Some(label) = a11y.0.label() {
        assert!(label.is_ascii(), "[{context}] non-ASCII label: {label}");
    }
    if let Some(desc) = a11y.0.description() {
        assert!(desc.is_ascii(), "[{context}] non-ASCII description: {desc}");
    }
    if let Some(val) = a11y.0.value() {
        assert!(val.is_ascii(), "[{context}] non-ASCII value: {val}");
    }
    for err in &app.world().resource::<ShellErrorLog>().0 {
        assert!(err.is_ascii(), "[{context}] non-ASCII error log: {err}");
    }
}

#[test]
fn snapshot_all_modes_emit_zero_non_ascii_ui_and_accesskit_strings() {
    for mode in GameModeState::ALL {
        assert!(
            mode.display_title().is_ascii(),
            "non-ASCII display_title for {mode:?}: {}",
            mode.display_title()
        );
    }

    let mut app = boot_shell_app();
    assert_shell_surface_ascii(&mut app, "startup-parlor");

    send_command_and_tick(&mut app, ShellCommand::LaunchAct0Tutorial);
    assert_shell_surface_ascii(&mut app, "act0-tutorial");

    send_command_and_tick(
        &mut app,
        ShellCommand::LaunchStoryEncounter {
            encounter_id: "jarilo-act-01-cocolia".to_owned(),
        },
    );
    assert_shell_surface_ascii(&mut app, "story-duel");

    send_command_and_tick(&mut app, ShellCommand::LaunchCommanderPod);
    assert_shell_surface_ascii(&mut app, "commander-pod");

    let mut act = sample_valid_stage3d_act();
    act.act_title = "Prelude \u{2014} Starlight \u{2022} 2\u{00D7}".to_owned();
    send_command_and_tick(&mut app, ShellCommand::LoadStage3dAct(Box::new(act)));
    assert_shell_surface_ascii(&mut app, "stage3d-theater");

    send_command_and_tick(
        &mut app,
        ShellCommand::StartRoguelikeRun {
            seed: 7,
            protocol: 2,
            coop_seats: vec![PlayerId(0)],
        },
    );
    assert_shell_surface_ascii(&mut app, "roguelike");

    send_command_and_tick(&mut app, ShellCommand::InspectDormantClinicCartridge);
    assert_shell_surface_ascii(&mut app, "dormant-clinic");

    send_command_and_tick(&mut app, ShellCommand::ReturnToParlor);
    assert_shell_surface_ascii(&mut app, "return-parlor");
}

#[test]
fn game_mode_state_cycles_and_wraps_deterministically() {
    let mut current = GameModeState::ParlorCarHub;
    let mut visited = Vec::new();
    for _ in 0..GameModeState::ALL.len() {
        visited.push(current);
        current = current.next();
    }
    assert_eq!(visited.as_slice(), &GameModeState::ALL);
    assert_eq!(current, GameModeState::ParlorCarHub);
    assert_eq!(
        GameModeState::ParlorCarHub.prev(),
        GameModeState::DormantClinicCartridge
    );
    assert_eq!(
        GameModeState::DormantClinicCartridge.next(),
        GameModeState::ParlorCarHub
    );

    let mut back = GameModeState::ParlorCarHub;
    for expected in GameModeState::ALL.iter().rev() {
        back = back.prev();
        assert_eq!(back, *expected);
    }
}

#[test]
fn sanitize_ascii_ui_text_maps_common_typography_glyphs() {
    let sanitized = ef_game_shell::sanitize_ascii_ui_text(
        "A \u{2014} B \u{2013} C \u{00B7} D \u{2022} E \u{2605} F \u{2192} G \u{00D7} \u{201C}hi\u{201D} \u{2018}ok\u{2019}\u{2026}",
    );
    assert_eq!(sanitized, "A - B - C | D * E * F -> G x \"hi\" 'ok'...");
    assert!(sanitized.is_ascii());
}

#[test]
fn mode_transitions_apply_immediately_with_zero_ms_delay_invariant() {
    // Headless shell has zero transition timer / tween lag: every command commits
    // within a single command + state-apply step (0 ms reduced-motion invariant).
    let mut app = boot_shell_app();
    let targets = [
        (
            ShellCommand::LaunchAct0Tutorial,
            GameModeState::GuidedTutorial,
        ),
        (
            ShellCommand::LaunchCommanderPod,
            GameModeState::MultiplayerCommander,
        ),
        (
            ShellCommand::InspectDormantClinicCartridge,
            GameModeState::DormantClinicCartridge,
        ),
        (ShellCommand::ReturnToParlor, GameModeState::ParlorCarHub),
    ];
    for (cmd, expected_mode) in targets {
        send_command_and_tick(&mut app, cmd);
        assert_eq!(current_mode(&app), expected_mode);
        assert_eq!(
            app.world().resource::<ActiveModeSummary>().mode,
            expected_mode
        );
    }
}

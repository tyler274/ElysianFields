//! Bevy `0.20.1` headless plugin, command handler system, and accessible shell node wiring.

use bevy::MinimalPlugins;
use bevy::a11y::AccessibilityNode;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use ef_currency_wars::CoOpRaidLedger;
use ef_mtg_rules::{GameEngine, PlayerId};
use ef_mtg_tutorial::{GuidanceLevel, LessonId};
use ef_roguelike_core::{ExpeditionMode, RoguelikeRunState, ThresholdProtocol};
use ef_stage3d_core::validate_act;
use ef_story_duel::{EncounterMode, StoryEncounterSpec, find_encounter};

use crate::state::{
    ACT0_ENCOUNTER_ID, ActiveModeSummary, CurrencyWarsResource, DEFAULT_CURRENCY_WARS_INITIAL_GOLD,
    DEFAULT_ROGUELIKE_MAX_SQUAD_HP, DORMANT_CLINIC_STATUS_NOTE, GameModeState, HsrCatalogResource,
    PARLOR_POD_ENCOUNTER_ID, RoguelikeResource, RulesEngineResource, ShellCommand, ShellErrorLog,
    Stage3dActResource, StoryEncounterResource, TutorialDirectorResource, sanitize_ascii_ui_text,
};

/// Hard input ceiling on `coop_seats` before allocating a seat list for validation.
const MAX_ROGUELIKE_COOP_SEATS_INPUT: usize = 16;

/// Marker component for the root accessible game shell UI node.
#[derive(Debug, Component)]
pub struct ShellRootNode;

/// Bevy plugin registering all headless game shell states, messages, resources, and systems.
#[derive(Debug, Default, Clone, Copy)]
pub struct ElysianGameShellPlugin;

impl Plugin for ElysianGameShellPlugin {
    fn build(&self, app: &mut App) {
        let catalog = HsrCatalogResource::default();
        let initial_summary = ActiveModeSummary::parlor_hub(catalog.cards.len());

        app.init_state::<GameModeState>()
            .add_message::<ShellCommand>()
            .insert_resource(catalog)
            .insert_resource(initial_summary)
            .init_resource::<ShellErrorLog>()
            .init_resource::<RulesEngineResource>()
            .init_resource::<TutorialDirectorResource>()
            .init_resource::<StoryEncounterResource>()
            .init_resource::<Stage3dActResource>()
            .init_resource::<RoguelikeResource>()
            .init_resource::<CurrencyWarsResource>()
            .add_systems(Startup, spawn_shell_root)
            .add_systems(Update, (handle_shell_commands, sync_shell_a11y).chain());
    }
}

/// Builds a ready-to-update headless Bevy `0.20.1` application with [`ElysianGameShellPlugin`].
pub fn build_headless_shell_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, ElysianGameShellPlugin));
    app
}

fn spawn_shell_root(mut commands: Commands, summary: Res<ActiveModeSummary>) {
    commands.spawn((
        ShellRootNode,
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        Text::new(sanitize_ascii_ui_text(&summary.title)),
        AccessibilityNode(summary.to_accesskit_node()),
    ));
}

fn sync_shell_a11y(
    summary: Res<ActiveModeSummary>,
    mut query: Query<(&mut Text, &mut AccessibilityNode), With<ShellRootNode>>,
) {
    if !summary.is_changed() {
        return;
    }

    let safe_title = sanitize_ascii_ui_text(&summary.title);
    for (mut text, mut a11y) in &mut query {
        text.0.clear();
        text.0.push_str(&safe_title);
        a11y.0 = summary.to_accesskit_node();
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct ShellContext<'w> {
    next_state: ResMut<'w, NextState<GameModeState>>,
    summary: ResMut<'w, ActiveModeSummary>,
    errors: ResMut<'w, ShellErrorLog>,
    engine: ResMut<'w, RulesEngineResource>,
    tutorial: ResMut<'w, TutorialDirectorResource>,
    encounter: ResMut<'w, StoryEncounterResource>,
    stage3d: ResMut<'w, Stage3dActResource>,
    roguelike: ResMut<'w, RoguelikeResource>,
    currency_wars: ResMut<'w, CurrencyWarsResource>,
    catalog: Res<'w, HsrCatalogResource>,
}

fn handle_shell_commands(mut commands: MessageReader<ShellCommand>, mut ctx: ShellContext<'_>) {
    for command in commands.read() {
        match command {
            ShellCommand::ReturnToParlor => {
                *ctx.summary = ActiveModeSummary::parlor_hub(ctx.catalog.cards.len());
                ctx.next_state.set(GameModeState::ParlorCarHub);
            }
            ShellCommand::LaunchAct0Tutorial => {
                handle_launch_act0_tutorial(&mut ctx);
            }
            ShellCommand::LaunchStoryEncounter { encounter_id } => {
                handle_launch_story_encounter(encounter_id, &mut ctx);
            }
            ShellCommand::LaunchCommanderPod => {
                handle_launch_commander_pod(&mut ctx);
            }
            ShellCommand::LoadStage3dAct(act) => {
                handle_load_stage3d_act(act, &mut ctx);
            }
            ShellCommand::StartRoguelikeRun {
                seed,
                protocol,
                coop_seats,
            } => {
                handle_start_roguelike_run(*seed, *protocol, coop_seats, &mut ctx);
            }
            ShellCommand::InspectDormantClinicCartridge => {
                *ctx.summary = ActiveModeSummary {
                    mode: GameModeState::DormantClinicCartridge,
                    title: GameModeState::DormantClinicCartridge
                        .display_title()
                        .to_owned(),
                    accessible_description:
                        "Dormant clinic minigame cartridge inspection gate. No clinical domain crates are linked."
                            .to_owned(),
                    status_note: DORMANT_CLINIC_STATUS_NOTE.to_owned(),
                };
                ctx.next_state.set(GameModeState::DormantClinicCartridge);
            }
        }
    }
}

fn build_engine_for_encounter(spec: &StoryEncounterSpec) -> Result<GameEngine, String> {
    let seats: Vec<PlayerId> = spec.seats.iter().map(|seat| seat.seat_id).collect();
    GameEngine::new(spec.format, seats).map_err(|err| {
        format!(
            "failed to initialize rules engine for `{}`: {err}",
            spec.encounter_id
        )
    })
}

fn mode_for_encounter(mode: EncounterMode) -> GameModeState {
    match mode {
        EncounterMode::GuidedTutorial => GameModeState::GuidedTutorial,
        EncounterMode::SinglePlayerStory => GameModeState::StoryDuel,
        EncounterMode::MultiplayerCommanderPod { .. } => GameModeState::MultiplayerCommander,
    }
}

fn handle_launch_act0_tutorial(ctx: &mut ShellContext<'_>) {
    let Some(spec) = find_encounter(ACT0_ENCOUNTER_ID) else {
        ctx.errors.push(format!(
            "missing Act 0 tutorial encounter `{ACT0_ENCOUNTER_ID}`"
        ));
        return;
    };

    let engine = match build_engine_for_encounter(&spec) {
        Ok(engine) => engine,
        Err(message) => {
            ctx.errors.push(message);
            return;
        }
    };

    ctx.tutorial.0.set_guidance_level(GuidanceLevel::HandHeld);
    if let Err(err) = ctx.tutorial.0.start_lesson(LessonId::ManaAndCasting) {
        ctx.errors
            .push(format!("failed to start Act 0 lesson: {err}"));
        return;
    }

    let title = sanitize_ascii_ui_text(&spec.title);
    let seat_count = spec.seats.len();
    ctx.engine.0 = Some(engine);
    ctx.encounter.0 = Some(spec);
    *ctx.summary = ActiveModeSummary {
        mode: GameModeState::GuidedTutorial,
        title: title.clone(),
        accessible_description: format!(
            "Guided tutorial active with HandHeld coaching across {seat_count} seats."
        ),
        status_note: format!("Act 0 loaded: {title} (GuidanceLevel::HandHeld)."),
    };
    ctx.next_state.set(GameModeState::GuidedTutorial);
}

fn handle_launch_story_encounter(encounter_id: &str, ctx: &mut ShellContext<'_>) {
    if encounter_id.trim().is_empty() {
        ctx.errors.push("empty story encounter id");
        return;
    }
    let Some(spec) = find_encounter(encounter_id) else {
        ctx.errors
            .push(format!("unknown story encounter `{encounter_id}`"));
        return;
    };

    let engine = match build_engine_for_encounter(&spec) {
        Ok(engine) => engine,
        Err(message) => {
            ctx.errors.push(message);
            return;
        }
    };

    let target_mode = mode_for_encounter(spec.mode);
    let title = sanitize_ascii_ui_text(&spec.title);
    let seat_count = spec.seats.len();
    let starting_life = spec.format.starting_life();
    ctx.engine.0 = Some(engine);
    ctx.encounter.0 = Some(spec);
    *ctx.summary = ActiveModeSummary {
        mode: target_mode,
        title: title.clone(),
        accessible_description: format!(
            "{title} active with {seat_count} seats at {starting_life} starting life."
        ),
        status_note: format!(
            "Encounter loaded: {}.",
            sanitize_ascii_ui_text(encounter_id)
        ),
    };
    ctx.next_state.set(target_mode);
}

fn handle_launch_commander_pod(ctx: &mut ShellContext<'_>) {
    let Some(spec) = find_encounter(PARLOR_POD_ENCOUNTER_ID) else {
        ctx.errors.push(format!(
            "missing Commander pod encounter `{PARLOR_POD_ENCOUNTER_ID}`"
        ));
        return;
    };

    let engine = match build_engine_for_encounter(&spec) {
        Ok(engine) => engine,
        Err(message) => {
            ctx.errors.push(message);
            return;
        }
    };

    let title = sanitize_ascii_ui_text(&spec.title);
    let seat_count = spec.seats.len();
    let starting_life = spec.format.starting_life();
    ctx.engine.0 = Some(engine);
    ctx.encounter.0 = Some(spec);
    *ctx.summary = ActiveModeSummary {
        mode: GameModeState::MultiplayerCommander,
        title,
        accessible_description: format!(
            "Four-player Commander pod ready with {seat_count} seats at {starting_life} starting life."
        ),
        status_note: format!("Commander pod active ({seat_count} seats, {starting_life} life)."),
    };
    ctx.next_state.set(GameModeState::MultiplayerCommander);
}

fn handle_load_stage3d_act(act: &ef_stage3d_core::Stage3dAct, ctx: &mut ShellContext<'_>) {
    if let Err(validation_errors) = validate_act(act) {
        let joined = validation_errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        ctx.errors.push(format!(
            "rejected Stage3D act `{}` (volume `{}`): {joined}",
            act.act_title, act.volume_id
        ));
        return;
    }

    let act_title = sanitize_ascii_ui_text(&act.act_title);
    let volume_id = sanitize_ascii_ui_text(&act.volume_id);
    let beat_count = act.beats.len();
    ctx.stage3d.0 = Some(act.clone());
    *ctx.summary = ActiveModeSummary {
        mode: GameModeState::StagePlayTheater,
        title: format!("Stage3D Act {}: {act_title}", act.act_number),
        accessible_description: format!(
            "Validated Stage3D audio-play act from volume {volume_id} with {beat_count} beats."
        ),
        status_note: format!("Stage3D act loaded: {volume_id} / {act_title} ({beat_count} beats)."),
    };
    ctx.next_state.set(GameModeState::StagePlayTheater);
}

fn handle_start_roguelike_run(
    seed: u64,
    protocol: u8,
    coop_seats: &[PlayerId],
    ctx: &mut ShellContext<'_>,
) {
    let threshold_protocol = match ThresholdProtocol::new(protocol) {
        Ok(value) => value,
        Err(err) => {
            ctx.errors.push(format!(
                "failed to start roguelike run (seed {seed}): {err}"
            ));
            return;
        }
    };

    let (mode, ledger_seats) = if coop_seats.is_empty() {
        let solo = PlayerId(0);
        (ExpeditionMode::solo(solo), vec![solo])
    } else if coop_seats.len() == 1 {
        let solo = coop_seats[0];
        (ExpeditionMode::solo(solo), vec![solo])
    } else if coop_seats.len() > MAX_ROGUELIKE_COOP_SEATS_INPUT {
        ctx.errors.push(format!(
            "rejected roguelike run (seed {seed}): too many co-op seats ({})",
            coop_seats.len()
        ));
        return;
    } else {
        let seats = coop_seats.to_vec();
        let leader = seats[0];
        match ExpeditionMode::co_op(seats.clone(), leader) {
            Ok(co_op) => (co_op, seats),
            Err(err) => {
                ctx.errors.push(format!(
                    "failed to configure co-op roguelike seats (seed {seed}): {err}"
                ));
                return;
            }
        }
    };

    let run = match RoguelikeRunState::new(
        seed,
        mode,
        threshold_protocol,
        DEFAULT_ROGUELIKE_MAX_SQUAD_HP,
        Vec::new(),
    ) {
        Ok(state) => state,
        Err(err) => {
            ctx.errors.push(format!(
                "failed to initialize roguelike run (seed {seed}): {err}"
            ));
            return;
        }
    };

    let ledger = match CoOpRaidLedger::new(
        ledger_seats.clone(),
        DEFAULT_CURRENCY_WARS_INITIAL_GOLD,
        seed,
    ) {
        Ok(ledger) => ledger,
        Err(err) => {
            ctx.errors.push(format!(
                "failed to initialize Currency Wars ledger (seed {seed}): {err}"
            ));
            return;
        }
    };

    let seat_count = ledger.seat_count();
    ctx.roguelike.0 = Some(run);
    ctx.currency_wars.0 = Some(ledger);
    *ctx.summary = ActiveModeSummary {
        mode: GameModeState::EndgameRoguelike,
        title: GameModeState::EndgameRoguelike.display_title().to_owned(),
        accessible_description: format!(
            "Divergent Universe expedition and Currency Wars ledger active for {seat_count} seat(s) at Threshold Protocol {protocol}."
        ),
        status_note: format!(
            "Expedition started (seed {seed}, protocol {protocol}, {seat_count} seat(s))."
        ),
    };
    ctx.next_state.set(GameModeState::EndgameRoguelike);
}

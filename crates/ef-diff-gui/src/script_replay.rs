//! Declarative headless Bevy GUI interaction script recording and deterministic replay.

use accesskit::{Node as AccessKitNode, Role};
use bevy::a11y::AccessibilityNode;
use bevy::prelude::{App, Component, Name, NextState, With};
use ef_arena_ux::{
    ControlMode, ManaSourceSpec, PauseDecision, PriorityStopConfig, SourcePriority,
    auto_tap_for_cost, should_pause_for_player,
};
use ef_game_shell::{
    ActiveModeSummary, GameModeState, ShellCommand, ShellErrorLog, TutorialDirectorResource,
    build_headless_shell_app,
};
use ef_mtg_rules::{
    Color, FormatRules, GameState, ManaCost, ManaSymbol, ObjectId, PlayerId, TapState,
};
use ef_mtg_tutorial::{GuidanceLevel, LessonId, PlayerEvent};
use ef_scene_studio::{
    EfSceneDoc, GizmoAxis, GizmoDragInput, GizmoMode, NodeKind, SceneHistoryStack, SceneNode,
    SnapMode, SnapSettings, apply_edit, compute_gizmo_edit, compute_scene_digest,
    inspect_scene_hierarchy, undo,
};
use serde::{Deserialize, Serialize};

use crate::DiffGuiError;
use crate::a11y_audit::{A11yViolation, audit_gui_snapshot_a11y};
use crate::snapshot::{
    GuiTreeSnapshot, capture_shell_gui_snapshot, fnv1a_64, format_guidance_tooltip,
    push_len_prefixed,
};

/// Upper bound on actions replayed in a single headless GUI script.
pub const MAX_SCRIPT_ACTIONS: usize = 10_000;

/// Built-in single-player story encounter identifier used when navigating to `StoryDuel`.
const DEFAULT_STORY_ENCOUNTER_ID: &str = "jarilo-act-01-cocolia";

/// Deterministic seed used when starting a roguelike expedition in script replay.
const DEFAULT_ROGUELIKE_SEED: u64 = 0xE175_1A4F;

/// Marker component for the replay-only accessible Arena UX control-mode status node.
#[derive(Debug, Component)]
struct ReplayControlOverlayNode;

/// Single declarative input action executed against a headless Bevy game shell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GuiInputAction {
    /// Transitions the shell to the specified [`GameModeState`].
    NavigateMode(GameModeState),
    /// Switches the active adaptive [`GuidanceLevel`] tier live.
    SetGuidance(GuidanceLevel),
    /// Exercises deterministic `auto_tap_for_cost` with manual-lock preservation.
    CheckAutoTap,
    /// Switches Arena UX [`ControlMode`] and evaluates priority-stop parity.
    ToggleControlMode(ControlMode),
    /// Advances the active tutorial lesson by matching the current step goal.
    StepTutorial,
    /// Runs a snapped X-axis gizmo translate drag, applies the edit, and verifies exact Undo parity.
    GizmoDragAndUndo {
        /// Raw drag delta in scene units before grid snapping.
        delta: f32,
    },
}

/// Declarative script replayed deterministically over a headless `ef-game-shell` app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuiInteractionScript {
    /// Stable identifier for this interaction script.
    pub script_id: String,
    /// Initial [`GuidanceLevel`] configured before the first frame is captured.
    pub initial_guidance: GuidanceLevel,
    /// Ordered sequence of GUI actions to replay.
    pub actions: Vec<GuiInputAction>,
}

/// Captured trace emitted after replaying a [`GuiInteractionScript`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiReplayTrace {
    /// Script identifier echoed from [`GuiInteractionScript::script_id`].
    pub script_id: String,
    /// Snapshots captured at frame 0 and after every replayed action.
    pub frames: Vec<GuiTreeSnapshot>,
    /// All accessibility and clinic-isolation violations observed across `frames`.
    pub a11y_violations: Vec<A11yViolation>,
    /// Ordered execution notes emitted by each action handler.
    pub notes: Vec<String>,
    /// Deterministic 64-bit FNV-1a hash over all frames, violations, and notes.
    pub trace_hash: u64,
}

fn dispatch_shell_command(app: &mut App, command: ShellCommand) {
    app.world_mut().write_message(command);
    app.update();
    app.update();
}

fn check_shell_errors(app: &App) -> Result<(), DiffGuiError> {
    let errors = &app.world().resource::<ShellErrorLog>().0;
    if errors.is_empty() {
        Ok(())
    } else {
        Err(DiffGuiError::ShellError(errors.join("; ")))
    }
}

fn navigate_mode(
    app: &mut App,
    mode: GameModeState,
    current_guidance: GuidanceLevel,
) -> Result<String, DiffGuiError> {
    match mode {
        GameModeState::ParlorCarHub => {
            dispatch_shell_command(app, ShellCommand::ReturnToParlor);
        }
        GameModeState::GuidedTutorial => {
            dispatch_shell_command(app, ShellCommand::LaunchAct0Tutorial);
            // Re-apply caller guidance tier because LaunchAct0Tutorial resets to HandHeld.
            app.world_mut()
                .resource_mut::<TutorialDirectorResource>()
                .0
                .set_guidance_level(current_guidance);
            app.update();
        }
        GameModeState::StoryDuel => {
            dispatch_shell_command(
                app,
                ShellCommand::LaunchStoryEncounter {
                    encounter_id: DEFAULT_STORY_ENCOUNTER_ID.to_owned(),
                },
            );
        }
        GameModeState::MultiplayerCommander => {
            dispatch_shell_command(app, ShellCommand::LaunchCommanderPod);
        }
        GameModeState::StagePlayTheater => {
            *app.world_mut().resource_mut::<ActiveModeSummary>() = ActiveModeSummary {
                mode: GameModeState::StagePlayTheater,
                title: GameModeState::StagePlayTheater.display_title().to_owned(),
                accessible_description:
                    "Headless Stage3D audio-play theater ready for script playback.".to_owned(),
                status_note: "Stage3D theater shell state active.".to_owned(),
            };
            app.world_mut()
                .resource_mut::<NextState<GameModeState>>()
                .set(GameModeState::StagePlayTheater);
            app.update();
            app.update();
        }
        GameModeState::EndgameRoguelike => {
            dispatch_shell_command(
                app,
                ShellCommand::StartRoguelikeRun {
                    seed: DEFAULT_ROGUELIKE_SEED,
                    protocol: 2,
                    coop_seats: vec![PlayerId(1), PlayerId(2)],
                },
            );
        }
        GameModeState::DormantClinicCartridge => {
            dispatch_shell_command(app, ShellCommand::InspectDormantClinicCartridge);
        }
    }

    check_shell_errors(app)?;
    Ok(format!("navigate:{mode:?}"))
}

pub(crate) fn run_canonical_auto_tap_check() -> Result<(Vec<u64>, bool), DiffGuiError> {
    let sources = vec![
        ManaSourceSpec {
            object_id: ObjectId(101),
            produces: vec![Color::White],
            produces_colorless: false,
            priority: SourcePriority::Basic,
            tapped: TapState::Untapped,
        },
        ManaSourceSpec {
            object_id: ObjectId(102),
            produces: vec![Color::Red],
            produces_colorless: false,
            priority: SourcePriority::Basic,
            tapped: TapState::Untapped,
        },
        ManaSourceSpec {
            object_id: ObjectId(103),
            produces: vec![Color::White, Color::Red],
            produces_colorless: false,
            priority: SourcePriority::Dual,
            tapped: TapState::Untapped,
        },
    ];
    let locked_id = ObjectId(102);
    let cost = ManaCost {
        symbols: vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)],
    };
    let plan = auto_tap_for_cost(&sources, &cost, &[locked_id])
        .map_err(|err| DiffGuiError::AutoTap(err.to_string()))?;
    let lock_preserved = !plan.tapped_sources.contains(&locked_id);
    if !lock_preserved || plan.tapped_sources.len() != 2 {
        return Err(DiffGuiError::AutoTap(format!(
            "unexpected tap plan: {:?}, lock_preserved={lock_preserved}",
            plan.tapped_sources
        )));
    }
    Ok((
        plan.tapped_sources.into_iter().map(|id| id.0).collect(),
        lock_preserved,
    ))
}

pub(crate) fn evaluate_control_mode(mode: ControlMode) -> Result<PauseDecision, DiffGuiError> {
    let state = GameState::new_game(FormatRules::Commander, vec![PlayerId(0), PlayerId(1)])
        .map_err(|err| DiffGuiError::Rules(err.to_string()))?;
    let config = PriorityStopConfig {
        control_mode: mode,
        ..PriorityStopConfig::default()
    };
    Ok(should_pause_for_player(
        &state,
        PlayerId(0),
        1,
        false,
        &config,
    ))
}

fn upsert_control_overlay_node(app: &mut App, mode: ControlMode, decision: &PauseDecision) {
    let decision_summary = match decision {
        PauseDecision::AutoPass => "auto_pass".to_owned(),
        PauseDecision::Pause { reason } => format!("pause ({reason})"),
    };
    let mut node = AccessKitNode::new(Role::Status);
    node.set_label(format!("Control Mode: {mode:?}"));
    node.set_description(format!("Priority stop evaluation: {decision_summary}"));
    node.set_value(decision_summary);

    let existing = {
        let mut query = app
            .world_mut()
            .query_filtered::<&mut AccessibilityNode, With<ReplayControlOverlayNode>>();
        if let Some(mut a11y) = query.iter_mut(app.world_mut()).next() {
            a11y.0 = node.clone();
            true
        } else {
            false
        }
    };

    if !existing {
        let _ = app.world_mut().spawn((
            ReplayControlOverlayNode,
            Name::new("shell.control_mode"),
            AccessibilityNode(node),
        ));
    }
}

pub(crate) fn run_gizmo_drag_undo_check(delta: f32) -> Result<(u64, u64, u64, f32), DiffGuiError> {
    if !delta.is_finite() {
        return Err(DiffGuiError::SceneParity(format!(
            "gizmo drag delta must be finite, got {delta}"
        )));
    }
    let mut doc = EfSceneDoc::new("diff-gui-stage-01", "Diff GUI Parity Stage");
    let root = SceneNode::new("stage_root", "Stage Root", NodeKind::StageRoot);
    let mut actor = SceneNode::new("actor_stelle", "Stelle", NodeKind::CharacterActor);
    actor.parent_id = Some("stage_root".to_owned());
    actor.asset_ref = Some("characters/stelle.vrm".to_owned());
    doc.nodes.push(root);
    doc.nodes.push(actor);

    let before_digest = compute_scene_digest(&doc);
    let before_inspector = inspect_scene_hierarchy(&doc, Some("actor_stelle"));

    let mut history = SceneHistoryStack::default();
    let drag = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "actor_stelle".to_owned(),
            mode: GizmoMode::Translate,
            axis: GizmoAxis::X,
            delta,
            snap: SnapSettings {
                translate_step: 0.25,
                mode: SnapMode::Grid,
                ..SnapSettings::default()
            },
        },
    )
    .map_err(|err| DiffGuiError::SceneParity(err.to_string()))?;

    let snapped_x = drag.after.translation[0];
    let apply_outcome = apply_edit(&mut doc, &mut history, drag.command)
        .map_err(|err| DiffGuiError::SceneParity(err.to_string()))?;
    let after_edit_digest = apply_outcome.digest_after;
    let after_edit_inspector = inspect_scene_hierarchy(&doc, Some("actor_stelle"));

    if snapped_x.abs() > 1e-6 && after_edit_digest == before_digest {
        return Err(DiffGuiError::SceneParity(
            "apply_edit did not change scene digest for non-zero snapped delta".to_owned(),
        ));
    }
    if !after_edit_inspector.validation.is_valid() {
        return Err(DiffGuiError::SceneParity(
            "scene inspector reported validation errors after gizmo edit".to_owned(),
        ));
    }

    let undo_outcome =
        undo(&mut doc, &mut history).map_err(|err| DiffGuiError::SceneParity(err.to_string()))?;
    let after_undo_digest = undo_outcome.digest_after;
    let after_undo_inspector = inspect_scene_hierarchy(&doc, Some("actor_stelle"));

    if after_undo_digest != before_digest {
        return Err(DiffGuiError::SceneParity(format!(
            "undo digest mismatch: before={before_digest:#x}, after_undo={after_undo_digest:#x}"
        )));
    }
    if after_undo_inspector != before_inspector {
        return Err(DiffGuiError::SceneParity(
            "undo did not restore exact EntityInspectorSnapshot".to_owned(),
        ));
    }

    Ok((
        before_digest,
        after_edit_digest,
        after_undo_digest,
        snapped_x,
    ))
}

fn compute_trace_hash(
    script_id: &str,
    frames: &[GuiTreeSnapshot],
    violations: &[A11yViolation],
    notes: &[String],
) -> u64 {
    let mut buf = String::new();
    push_len_prefixed(&mut buf, script_id);
    for frame in frames {
        buf.push('|');
        buf.push_str(&frame.tree_hash.to_string());
    }
    for violation in violations {
        buf.push('|');
        push_len_prefixed(&mut buf, &violation.rule);
        buf.push(':');
        push_len_prefixed(&mut buf, &violation.node_id);
    }
    for note in notes {
        buf.push('|');
        push_len_prefixed(&mut buf, note);
    }
    fnv1a_64(buf.as_bytes())
}

/// Replays a declarative [`GuiInteractionScript`] against a real headless Bevy `0.20.1` shell app.
pub fn replay_gui_script(script: &GuiInteractionScript) -> Result<GuiReplayTrace, DiffGuiError> {
    if script.actions.len() > MAX_SCRIPT_ACTIONS {
        return Err(DiffGuiError::ScenarioFailed {
            scenario: script.script_id.clone(),
            reason: format!(
                "action count {} exceeds MAX_SCRIPT_ACTIONS ({MAX_SCRIPT_ACTIONS})",
                script.actions.len()
            ),
        });
    }
    let mut app = build_headless_shell_app();
    let mut current_guidance = script.initial_guidance;
    app.world_mut()
        .resource_mut::<TutorialDirectorResource>()
        .0
        .set_guidance_level(current_guidance);
    app.update();

    let mut frames = Vec::with_capacity(script.actions.len().saturating_add(1));
    let mut a11y_violations = Vec::new();
    let mut notes = Vec::with_capacity(script.actions.len());

    let initial_frame = capture_shell_gui_snapshot(&mut app, 0, current_guidance);
    a11y_violations.extend(audit_gui_snapshot_a11y(&initial_frame));
    frames.push(initial_frame);

    for (idx, action) in script.actions.iter().enumerate() {
        let note = match action {
            GuiInputAction::NavigateMode(mode) => navigate_mode(&mut app, *mode, current_guidance)?,
            GuiInputAction::SetGuidance(level) => {
                current_guidance = *level;
                app.world_mut()
                    .resource_mut::<TutorialDirectorResource>()
                    .0
                    .set_guidance_level(current_guidance);
                app.update();
                format!(
                    "guidance:{level:?}:{}",
                    format_guidance_tooltip(current_guidance)
                )
            }
            GuiInputAction::CheckAutoTap => {
                let (tapped, lock_preserved) = run_canonical_auto_tap_check()?;
                format!("auto_tap:sources={tapped:?}:lock_preserved={lock_preserved}")
            }
            GuiInputAction::ToggleControlMode(mode) => {
                let decision = evaluate_control_mode(*mode)?;
                upsert_control_overlay_node(&mut app, *mode, &decision);
                app.update();
                format!("control_mode:{mode:?}:decision={decision:?}")
            }
            GuiInputAction::StepTutorial => {
                let step_note = {
                    let mut director = app.world_mut().resource_mut::<TutorialDirectorResource>();
                    if director.0.current_lesson().is_none() {
                        director
                            .0
                            .start_lesson(LessonId::ManaAndCasting)
                            .map_err(|err| DiffGuiError::Tutorial(err.to_string()))?;
                    }
                    let Some(step) = director.0.current_step().cloned() else {
                        return Err(DiffGuiError::Tutorial(
                            "tutorial has no remaining step to advance".to_owned(),
                        ));
                    };
                    let _ = director.0.on_player_event(PlayerEvent::MatchedGoal {
                        step_id: step.step_id.clone(),
                    });
                    format!(
                        "step_tutorial:completed={}:next_index={}",
                        step.step_id,
                        director.0.current_step_index()
                    )
                };
                app.update();
                step_note
            }
            GuiInputAction::GizmoDragAndUndo { delta } => {
                let (before, after_edit, after_undo, snapped_x) =
                    run_gizmo_drag_undo_check(*delta)?;
                format!(
                    "gizmo_undo:delta={delta:.2}:snapped_x={snapped_x:.2}:before={before:#x}:after_edit={after_edit:#x}:after_undo={after_undo:#x}"
                )
            }
        };

        notes.push(note);
        let frame = capture_shell_gui_snapshot(&mut app, idx + 1, current_guidance);
        a11y_violations.extend(audit_gui_snapshot_a11y(&frame));
        frames.push(frame);
    }

    let trace_hash = compute_trace_hash(&script.script_id, &frames, &a11y_violations, &notes);
    Ok(GuiReplayTrace {
        script_id: script.script_id.clone(),
        frames,
        a11y_violations,
        notes,
        trace_hash,
    })
}

//! Canonical four-scenario headless GUI differential verification suite.

use std::collections::BTreeSet;

use ef_arena_ux::{ControlMode, PauseDecision, build_action_tooltip};
use ef_game_shell::GameModeState;
use ef_mtg_rules::ActionLegality;
use ef_mtg_tutorial::GuidanceLevel;
use serde::{Deserialize, Serialize};

use crate::DiffGuiError;
use crate::script_replay::{
    GuiInputAction, GuiInteractionScript, evaluate_control_mode, replay_gui_script,
    run_canonical_auto_tap_check, run_gizmo_drag_undo_check,
};
use crate::snapshot::{diff_gui_snapshots, fnv1a_64, push_len_prefixed};

/// Verification summary for a single canonical GUI differential scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiScenarioReport {
    /// Stable canonical scenario name.
    pub name: String,
    /// `true` when all scenario invariants and zero-violation checks passed.
    pub passed: bool,
    /// Number of captured frames in the scenario trace.
    pub frame_count: usize,
    /// Total accessibility and clinic-isolation violations observed.
    pub a11y_violations: usize,
    /// Total structural/field diff entries detected across scenario comparisons.
    pub diff_entries_detected: usize,
    /// Deterministic FNV-1a hash of the scenario replay trace.
    pub trace_hash: u64,
}

/// Aggregated report produced by [`run_gui_diff_suite`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiDiffSuiteReport {
    /// `true` when every canonical scenario passed with zero violations.
    pub passed: bool,
    /// Ordered reports for all four canonical GUI differential scenarios.
    pub scenarios: Vec<GuiScenarioReport>,
    /// `true` when all four [`GuidanceLevel`] tiers produce distinct GUI snapshots and tooltips.
    pub guidance_matrix_distinct: bool,
    /// Sum of `a11y_violations` across all scenarios.
    pub total_a11y_violations: usize,
    /// Deterministic FNV-1a digest summarizing the entire suite execution.
    pub suite_hash: u64,
}

fn count_consecutive_diffs(frames: &[crate::snapshot::GuiTreeSnapshot]) -> usize {
    frames.windows(2).fold(0usize, |acc, pair| {
        acc.saturating_add(diff_gui_snapshots(&pair[0], &pair[1]).entries.len())
    })
}

fn run_mode_navigation_and_clinic_isolation() -> Result<GuiScenarioReport, DiffGuiError> {
    let script = GuiInteractionScript {
        script_id: "ModeNavigationAndClinicIsolation".to_owned(),
        initial_guidance: GuidanceLevel::HandHeld,
        actions: vec![
            GuiInputAction::NavigateMode(GameModeState::GuidedTutorial),
            GuiInputAction::NavigateMode(GameModeState::StoryDuel),
            GuiInputAction::NavigateMode(GameModeState::MultiplayerCommander),
            GuiInputAction::NavigateMode(GameModeState::StagePlayTheater),
            GuiInputAction::NavigateMode(GameModeState::EndgameRoguelike),
            GuiInputAction::NavigateMode(GameModeState::DormantClinicCartridge),
            GuiInputAction::NavigateMode(GameModeState::ParlorCarHub),
        ],
    };

    let trace = replay_gui_script(&script)?;
    let diff_entries_detected = count_consecutive_diffs(&trace.frames);
    let a11y_violations = trace.a11y_violations.len();

    // Every consecutive mode transition must yield a non-empty structural diff.
    let every_transition_diffed = trace
        .frames
        .windows(2)
        .all(|pair| !diff_gui_snapshots(&pair[0], &pair[1]).identical);

    let passed = a11y_violations == 0 && every_transition_diffed && diff_entries_detected > 0;
    Ok(GuiScenarioReport {
        name: script.script_id,
        passed,
        frame_count: trace.frames.len(),
        a11y_violations,
        diff_entries_detected,
        trace_hash: trace.trace_hash,
    })
}

fn run_guidance_tier_differential_matrix() -> Result<(GuiScenarioReport, bool), DiffGuiError> {
    let script = GuiInteractionScript {
        script_id: "GuidanceTierDifferentialMatrix".to_owned(),
        initial_guidance: GuidanceLevel::HandHeld,
        actions: vec![
            GuiInputAction::NavigateMode(GameModeState::GuidedTutorial),
            GuiInputAction::SetGuidance(GuidanceLevel::HandHeld),
            GuiInputAction::SetGuidance(GuidanceLevel::ContextualHints),
            GuiInputAction::SetGuidance(GuidanceLevel::CoachOnDemand),
            GuiInputAction::SetGuidance(GuidanceLevel::Experienced),
        ],
    };

    let trace = replay_gui_script(&script)?;
    let tier_frames = &trace.frames[2..6];
    let mut diff_entries_detected = 0usize;
    let mut all_pairs_distinct = tier_frames.len() == GuidanceLevel::ALL.len();

    for i in 0..tier_frames.len() {
        for j in (i + 1)..tier_frames.len() {
            let report = diff_gui_snapshots(&tier_frames[i], &tier_frames[j]);
            if report.identical {
                all_pairs_distinct = false;
            }
            diff_entries_detected = diff_entries_detected.saturating_add(report.entries.len());
        }
    }

    let mut unique_tooltips: BTreeSet<(String, String)> = BTreeSet::new();
    for level in GuidanceLevel::ALL {
        let card = build_action_tooltip("Cast Spell", &ActionLegality::Legal, level);
        let _ = unique_tooltips.insert((card.headline, card.body));
    }
    let guidance_matrix_distinct =
        all_pairs_distinct && unique_tooltips.len() == GuidanceLevel::ALL.len();

    let a11y_violations = trace.a11y_violations.len();
    let passed = a11y_violations == 0 && guidance_matrix_distinct && diff_entries_detected > 0;
    Ok((
        GuiScenarioReport {
            name: script.script_id,
            passed,
            frame_count: trace.frames.len(),
            a11y_violations,
            diff_entries_detected,
            trace_hash: trace.trace_hash,
        },
        guidance_matrix_distinct,
    ))
}

fn run_arena_ux_control_and_auto_tap_parity() -> Result<GuiScenarioReport, DiffGuiError> {
    let script = GuiInteractionScript {
        script_id: "ArenaUxControlAndAutoTapParity".to_owned(),
        initial_guidance: GuidanceLevel::ContextualHints,
        actions: vec![
            GuiInputAction::NavigateMode(GameModeState::GuidedTutorial),
            GuiInputAction::CheckAutoTap,
            GuiInputAction::ToggleControlMode(ControlMode::SmartPass),
            GuiInputAction::ToggleControlMode(ControlMode::FullControl),
        ],
    };

    let trace = replay_gui_script(&script)?;
    let smart = evaluate_control_mode(ControlMode::SmartPass)?;
    let full = evaluate_control_mode(ControlMode::FullControl)?;
    let control_diff_ok = matches!(smart, PauseDecision::AutoPass)
        && matches!(full, PauseDecision::Pause { .. })
        && smart != full;

    let first_tap = run_canonical_auto_tap_check()?;
    let second_tap = run_canonical_auto_tap_check()?;
    let auto_tap_deterministic = first_tap == second_tap && first_tap.1;

    // Diff the SmartPass frame (index 3) against the FullControl frame (index 4).
    let control_frame_diff = diff_gui_snapshots(&trace.frames[3], &trace.frames[4]);
    let diff_entries_detected = control_frame_diff.entries.len();
    let a11y_violations = trace.a11y_violations.len();

    let passed = a11y_violations == 0
        && control_diff_ok
        && auto_tap_deterministic
        && !control_frame_diff.identical;

    Ok(GuiScenarioReport {
        name: script.script_id,
        passed,
        frame_count: trace.frames.len(),
        a11y_violations,
        diff_entries_detected,
        trace_hash: trace.trace_hash,
    })
}

fn run_scene_studio_gizmo_undo_gui_parity() -> Result<GuiScenarioReport, DiffGuiError> {
    let raw_delta = 1.37_f32;
    let script = GuiInteractionScript {
        script_id: "SceneStudioGizmoUndoGuiParity".to_owned(),
        initial_guidance: GuidanceLevel::CoachOnDemand,
        actions: vec![
            GuiInputAction::NavigateMode(GameModeState::ParlorCarHub),
            GuiInputAction::GizmoDragAndUndo { delta: raw_delta },
        ],
    };

    let trace = replay_gui_script(&script)?;
    let (before_digest, after_edit_digest, after_undo_digest, snapped_x) =
        run_gizmo_drag_undo_check(raw_delta)?;

    let snap_ok = (snapped_x - 1.25).abs() <= 1e-5;
    let edit_changed = after_edit_digest != before_digest;
    let undo_restored = after_undo_digest == before_digest;
    let diff_entries_detected = usize::from(edit_changed) + usize::from(undo_restored);
    let a11y_violations = trace.a11y_violations.len();

    let passed = a11y_violations == 0 && snap_ok && edit_changed && undo_restored;
    Ok(GuiScenarioReport {
        name: script.script_id,
        passed,
        frame_count: trace.frames.len(),
        a11y_violations,
        diff_entries_detected,
        trace_hash: trace.trace_hash,
    })
}

/// Runs all four canonical headless GUI differential verification scenarios.
pub fn run_gui_diff_suite() -> Result<GuiDiffSuiteReport, DiffGuiError> {
    let scenario_1 = run_mode_navigation_and_clinic_isolation()?;
    let (scenario_2, guidance_matrix_distinct) = run_guidance_tier_differential_matrix()?;
    let scenario_3 = run_arena_ux_control_and_auto_tap_parity()?;
    let scenario_4 = run_scene_studio_gizmo_undo_gui_parity()?;

    let scenarios = vec![scenario_1, scenario_2, scenario_3, scenario_4];
    let total_a11y_violations = scenarios
        .iter()
        .fold(0usize, |acc, s| acc.saturating_add(s.a11y_violations));
    let passed = scenarios.iter().all(|s| s.passed)
        && guidance_matrix_distinct
        && total_a11y_violations == 0;

    let mut hash_input = String::new();
    hash_input.push_str(if passed { "pass" } else { "fail" });
    hash_input.push('|');
    hash_input.push_str(if guidance_matrix_distinct { "1" } else { "0" });
    hash_input.push('|');
    hash_input.push_str(&total_a11y_violations.to_string());
    for scenario in &scenarios {
        hash_input.push('|');
        push_len_prefixed(&mut hash_input, &scenario.name);
        hash_input.push(':');
        hash_input.push_str(&scenario.trace_hash.to_string());
        hash_input.push(':');
        hash_input.push_str(&scenario.diff_entries_detected.to_string());
    }
    let suite_hash = fnv1a_64(hash_input.as_bytes());

    Ok(GuiDiffSuiteReport {
        passed,
        scenarios,
        guidance_matrix_distinct,
        total_a11y_violations,
        suite_hash,
    })
}

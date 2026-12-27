//! Unified turn-by-turn [`InteractiveSession`] bridging Tutorial, Story, 4-player Commander,
//! Roguelike, PvPvE Betrayal, and Stage3D Theater Archive.
#![forbid(unsafe_code)]

pub mod interactive_turn_and_action_menu_bounds;
mod modes;
mod session;

use ef_arena_ux::UiTooltipCard;
use ef_mtg_tutorial::{GuidanceLevel, TutorialPrompt};
use ef_playable_shell::{LaunchModeId, SaveProfileV1, ShellError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use interactive_turn_and_action_menu_bounds::{
    BoundedReplayLog, DEFAULT_REPLAY_LOG_CAP, INTERACTIVE_DUEL_BOUNDS_KANI_HARNESS_COUNT,
    InteractiveBoundsError, MAX_INTERACTIVE_TURN_NUMBER, MAX_LEGAL_ACTION_MENU_ITEMS,
    MAX_REPLAY_LOG_ENTRIES, advance_turn_monotonic_pure, bounded_replay_len_pure,
    clamp_legal_action_index_pure, clamp_turn_number_pure, select_legal_action_index_pure,
    validate_action_menu_selection,
};
pub use session::{DEFAULT_PLAYER_ID, InteractiveSession};

/// Canonical seed used by [`run_interactive_duel_showcase`] and default CLI runs.
pub const DEFAULT_SESSION_SEED: u64 = 2026_1226;

/// All 6 playable interactive modes supported by [`InteractiveSession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayMode {
    /// Guided Herta Space Station onboarding tutorial (`ef-mtg-tutorial` + `ef-story-duel`).
    Tutorial,
    /// Single-player Jarilo-VI story duel with boss phase transitions (`ef-story-duel`).
    Story,
    /// 4-player Astral Express Parlor Commander pod (`ef-mtg-rules` + `ef-story-duel` + `ef-arena-ux`).
    Commander,
    /// Branching Divergent Universe roguelike expedition (`ef-roguelike-run-engine`).
    Roguelike,
    /// 4-player Co-Op + Trashy Raccoon betrayal raid (`ef-pvpve-betrayal-engine`).
    PvPvE,
    /// 51-act Theater Archive replay honoring Spoiler Firewall and 0 ms skip (`ef-playable-shell`).
    Stage3d,
}

impl PlayMode {
    /// All 6 play modes in canonical menu order.
    pub const ALL: [Self; 6] = [
        Self::Tutorial,
        Self::Story,
        Self::Commander,
        Self::Roguelike,
        Self::PvPvE,
        Self::Stage3d,
    ];

    /// Stable CLI/serialization slug for this mode.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Tutorial => "tutorial",
            Self::Story => "story",
            Self::Commander => "commander",
            Self::Roguelike => "roguelike",
            Self::PvPvE => "pvpve",
            Self::Stage3d => "stage3d",
        }
    }

    /// Human-readable display label for UI and logs.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Tutorial => "Tutorial",
            Self::Story => "Story",
            Self::Commander => "Commander",
            Self::Roguelike => "Roguelike",
            Self::PvPvE => "PvPvE",
            Self::Stage3d => "Stage3D",
        }
    }

    /// Corresponding launcher shell mode identifier in `ef-playable-shell`.
    #[must_use]
    pub const fn launch_mode_id(self) -> LaunchModeId {
        match self {
            Self::Tutorial | Self::Story => LaunchModeId::StoryCampaign,
            Self::Commander => LaunchModeId::CommanderPod,
            Self::Roguelike => LaunchModeId::RoguelikeEndgame,
            Self::PvPvE => LaunchModeId::PvpveBetrayal,
            Self::Stage3d => LaunchModeId::TheaterArchive,
        }
    }
}

/// Player-facing legal action descriptor returned by [`InteractiveSession::legal_actions`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalAction {
    /// Stable action identifier accepted by [`InteractiveSession::apply_action`].
    pub action_id: String,
    /// Short display label.
    pub label: String,
    /// Plain-language explanation of the action's effect.
    pub description: String,
    /// Comprehensive Rules or mode rule reference.
    pub cr_rule_ref: String,
    /// Adaptive tooltip built via `ef-arena-ux`.
    pub tooltip: UiTooltipCard,
    /// Active tutorial prompt when guidance is enabled.
    pub guidance_prompt: Option<TutorialPrompt>,
}

/// Outcome returned by [`InteractiveSession::apply_action`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionOutcome {
    /// Applied action identifier.
    pub action_id: String,
    /// Zero-based index inside the session replay log.
    pub step_index: usize,
    /// Turn or progression index after applying the action.
    pub turn_number: u32,
    /// Phase label after applying the action.
    pub phase_label: String,
    /// Concise summary of the state transition.
    pub summary: String,
    /// Audio/stage/narrative cues emitted by this step.
    pub emitted_cues: Vec<String>,
    /// Whether this step completed the session.
    pub session_complete: bool,
    /// Optional updated tutorial coaching prompt.
    pub guidance_prompt: Option<TutorialPrompt>,
    /// Deterministic FNV-1a 64-bit state digest after applying the action.
    pub state_digest: u64,
}

/// One deterministic step inside a scripted action sequence (`--script <actions.json>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptedAction {
    /// Action identifier to apply.
    pub action_id: String,
    /// Optional mid-session tutorial guidance toggle applied prior to the action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle_guidance: Option<bool>,
}

impl ScriptedAction {
    /// Convenience constructor for a plain scripted action.
    #[must_use]
    pub fn new(action_id: impl Into<String>) -> Self {
        Self {
            action_id: action_id.into(),
            toggle_guidance: None,
        }
    }

    /// Convenience constructor toggling tutorial guidance before executing `action_id`.
    #[must_use]
    pub fn with_guidance(action_id: impl Into<String>, enabled: bool) -> Self {
        Self {
            action_id: action_id.into(),
            toggle_guidance: Some(enabled),
        }
    }
}

/// Recorded entry inside [`InteractiveSession::replay_log`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayEntry {
    /// Zero-based step index.
    pub step_index: usize,
    /// Applied action identifier.
    pub action_id: String,
    /// Turn or progression index after executing the step.
    pub turn_number: u32,
    /// Phase label after executing the step.
    pub phase_label: String,
    /// Deterministic FNV-1a 64-bit digest captured immediately after executing the step.
    pub state_digest: u64,
}

/// Typed errors emitted by [`InteractiveSession`] and scripted runners.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InteractiveError {
    /// Requested action is not legal in the active mode or phase.
    #[error("invalid action `{action_id}` for mode {mode:?}")]
    InvalidAction {
        /// Offending action identifier.
        action_id: String,
        /// Mode rejecting the action.
        mode: PlayMode,
    },
    /// Session has already reached a terminal state.
    #[error("interactive session for mode {mode:?} is already complete")]
    SessionComplete {
        /// Completed mode.
        mode: PlayMode,
    },
    /// Underlying `ef-mtg-rules` failure.
    #[error("rules engine error: {0}")]
    Rules(String),
    /// Underlying `ef-playable-shell` save or launcher error.
    #[error(transparent)]
    Shell(#[from] ShellError),
    /// Underlying `ef-story-duel` or `ef-mtg-tutorial` failure.
    #[error("story/tutorial error: {0}")]
    Story(String),
    /// Underlying `ef-roguelike-run-engine` failure.
    #[error("roguelike error: {0}")]
    Roguelike(String),
    /// Underlying `ef-pvpve-betrayal-engine` failure.
    #[error("pvpve raid error: {0}")]
    PvPvE(String),
    /// Serialization error.
    #[error("serialization error: {0}")]
    Serialization(String),
}

/// Serializable summary report emitted by [`run_scripted_session`] and `--play-mode`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractiveSessionReport {
    /// Executed play mode.
    pub mode: PlayMode,
    /// Deterministic seed used for the session.
    pub seed: u64,
    /// Number of scripted actions executed.
    pub actions_executed: usize,
    /// Final turn or progression number.
    pub final_turn: u32,
    /// Final phase label.
    pub final_phase: String,
    /// Whether the session completed cleanly.
    pub session_complete: bool,
    /// Final tutorial guidance flag.
    pub guidance_enabled: bool,
    /// Final [`GuidanceLevel`].
    pub guidance_level: GuidanceLevel,
    /// Legal actions still available at report time.
    pub legal_actions_remaining: usize,
    /// Ordered cues emitted during the session.
    pub emitted_cues: Vec<String>,
    /// Ordered deterministic replay log.
    pub replay_log: Vec<ReplayEntry>,
    /// Deterministic FNV-1a 64-bit state digest.
    pub state_digest: u64,
    /// Verified `SaveProfileV1` schema version.
    pub save_schema_version: u32,
    /// Verified `SaveProfileV1` FNV-1a 64-bit checksum.
    pub save_checksum_fnv1a64: u64,
    /// Campaign volumes marked cleared in `SaveProfileV1`.
    pub save_cleared_volumes: u32,
    /// Tutorial lesson IDs marked cleared in `SaveProfileV1`.
    pub save_completed_lessons: usize,
}

/// Per-mode verification summary included in [`InteractiveDuelShowcaseReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeShowcaseSummary {
    /// Verified mode.
    pub mode: PlayMode,
    /// Actions executed in the scripted run.
    pub actions_executed: usize,
    /// Whether the session completed cleanly.
    pub session_complete: bool,
    /// Whether re-running the same script produced an identical state digest.
    pub replay_deterministic: bool,
    /// Whether `SaveProfileV1` encode/decode verification succeeded.
    pub save_roundtrip_verified: bool,
    /// Deterministic final state digest.
    pub state_digest: u64,
    /// Verified save checksum.
    pub save_checksum_fnv1a64: u64,
}

/// Consolidated report returned by [`run_interactive_duel_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report exposes independent verification booleans across all modes"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractiveDuelShowcaseReport {
    /// Deterministic showcase seed.
    pub seed: u64,
    /// Number of play modes exercised (`6`).
    pub modes_exercised: usize,
    /// Per-mode scripted playthrough summaries.
    pub mode_summaries: Vec<ModeShowcaseSummary>,
    /// Whether toggling tutorial guidance mid-session was verified.
    pub guidance_toggle_verified: bool,
    /// Whether every mode passed replay determinism verification.
    pub all_replays_deterministic: bool,
    /// Whether every mode passed `SaveProfileV1` checksum round-trip verification.
    pub all_saves_verified: bool,
    /// `true` iff every mode and invariant passed.
    pub all_passed: bool,
}

/// Returns a deterministic default scripted playthrough for `mode`.
#[must_use]
pub fn default_script_for_mode(mode: PlayMode) -> Vec<ScriptedAction> {
    match mode {
        PlayMode::Tutorial => vec![
            ScriptedAction::new("play_land"),
            ScriptedAction::with_guidance("tap_land_for_mana", false),
            ScriptedAction::with_guidance("cast_spell", true),
            ScriptedAction::new("pass_priority"),
            ScriptedAction::new("complete_duel"),
        ],
        PlayMode::Story => vec![
            ScriptedAction::new("pass_priority"),
            ScriptedAction::new("advance_turn"),
            ScriptedAction::new("strike_boss"),
            ScriptedAction::new("strike_boss"),
            ScriptedAction::new("simulate_encounter"),
        ],
        PlayMode::Commander => vec![
            ScriptedAction::new("pass_priority"),
            ScriptedAction::new("toggle_full_control"),
            ScriptedAction::new("advance_turn"),
            ScriptedAction::new("deal_commander_damage"),
            ScriptedAction::new("simulate_pod"),
        ],
        PlayMode::Roguelike => vec![
            ScriptedAction::new("enter_node:0"),
            ScriptedAction::new("clear_node"),
            ScriptedAction::new("pick_draft:0"),
        ],
        PlayMode::PvPvE => vec![
            ScriptedAction::new("start_boss_fight"),
            ScriptedAction::new("contribute_vault"),
            ScriptedAction::new("arm_betrayal"),
            ScriptedAction::new("attack_boss"),
            ScriptedAction::new("trigger_betrayal"),
            ScriptedAction::new("survivors_finish_raid"),
        ],
        PlayMode::Stage3d => vec![
            ScriptedAction::new("replay_next_act"),
            ScriptedAction::new("probe_spoiler_block"),
            ScriptedAction::new("instant_skip"),
            ScriptedAction::new("toggle_clarity"),
            ScriptedAction::new("cycle_color_vision"),
            ScriptedAction::new("finish_theater"),
        ],
    }
}

/// Runs a scripted sequence of actions on `mode` using [`DEFAULT_SESSION_SEED`].
pub fn run_scripted_session(
    mode: PlayMode,
    actions: &[ScriptedAction],
) -> Result<InteractiveSessionReport, InteractiveError> {
    run_scripted_session_with_seed(mode, DEFAULT_SESSION_SEED, actions)
}

/// Runs a scripted sequence of actions on `mode` with an explicit deterministic `seed`.
pub fn run_scripted_session_with_seed(
    mode: PlayMode,
    seed: u64,
    actions: &[ScriptedAction],
) -> Result<InteractiveSessionReport, InteractiveError> {
    let mut session = InteractiveSession::new(mode, seed)?;
    for step in actions {
        if let Some(enabled) = step.toggle_guidance {
            session.toggle_tutorial_guidance(enabled);
        }
        let _outcome = session.apply_action(&step.action_id)?;
    }
    Ok(session.summary_report())
}

/// Runs the end-to-end showcase across all 6 play modes, verifying scripted play-throughs,
/// guidance toggling, replay determinism, and checksummed `SaveProfileV1` round-trips.
#[must_use]
pub fn run_interactive_duel_showcase() -> InteractiveDuelShowcaseReport {
    let seed = DEFAULT_SESSION_SEED;
    let mut mode_summaries = Vec::with_capacity(PlayMode::ALL.len());
    let mut guidance_toggle_verified = false;

    for mode in PlayMode::ALL {
        let script = default_script_for_mode(mode);
        let first = run_scripted_session_with_seed(mode, seed, &script);
        let second = run_scripted_session_with_seed(mode, seed, &script);

        if mode == PlayMode::Tutorial
            && let Ok(mut session) = InteractiveSession::new(mode, seed)
        {
            let initial = session.tutorial_guidance_enabled();
            session.toggle_tutorial_guidance(false);
            let after_off = session.tutorial_guidance_enabled();
            session.toggle_tutorial_guidance(true);
            let after_on = session.tutorial_guidance_enabled();
            guidance_toggle_verified = initial && !after_off && after_on;
        }

        let (Ok(r1), Ok(r2)) = (first, second) else {
            mode_summaries.push(ModeShowcaseSummary {
                mode,
                actions_executed: 0,
                session_complete: false,
                replay_deterministic: false,
                save_roundtrip_verified: false,
                state_digest: 0,
                save_checksum_fnv1a64: 0,
            });
            continue;
        };

        let replay_deterministic =
            r1.state_digest == r2.state_digest && r1.replay_log == r2.replay_log;
        let save_roundtrip_verified = match InteractiveSession::new(mode, seed) {
            Ok(mut s) => s
                .save_snapshot_bytes()
                .and_then(|bytes| {
                    SaveProfileV1::decode_and_verify(&bytes).map_err(InteractiveError::from)
                })
                .is_ok_and(|decoded| decoded.schema_version == r1.save_schema_version),
            Err(_) => false,
        };

        mode_summaries.push(ModeShowcaseSummary {
            mode,
            actions_executed: r1.actions_executed,
            session_complete: r1.session_complete,
            replay_deterministic,
            save_roundtrip_verified,
            state_digest: r1.state_digest,
            save_checksum_fnv1a64: r1.save_checksum_fnv1a64,
        });
    }

    let all_replays_deterministic = mode_summaries.iter().all(|s| s.replay_deterministic);
    let all_saves_verified = mode_summaries.iter().all(|s| s.save_roundtrip_verified);
    let all_passed = mode_summaries.len() == PlayMode::ALL.len()
        && guidance_toggle_verified
        && all_replays_deterministic
        && all_saves_verified;

    InteractiveDuelShowcaseReport {
        seed,
        modes_exercised: mode_summaries.len(),
        mode_summaries,
        guidance_toggle_verified,
        all_replays_deterministic,
        all_saves_verified,
        all_passed,
    }
}

#[cfg(test)]
mod tests {
    use ef_playable_shell::SAVE_PROFILE_SCHEMA_V1;

    use super::*;

    #[test]
    fn tutorial_mode_initializes_with_handheld_guidance_and_legal_actions() {
        let session = InteractiveSession::new(PlayMode::Tutorial, 7).expect("tutorial session");
        assert_eq!(session.mode(), PlayMode::Tutorial);
        assert!(session.tutorial_guidance_enabled());
        assert_eq!(session.guidance_level(), GuidanceLevel::HandHeld);
        let actions = session.legal_actions();
        assert!(actions.iter().any(|a| a.action_id == "play_land"));
        assert!(actions.iter().any(|a| a.guidance_prompt.is_some()));
    }

    #[test]
    fn tutorial_mode_completes_mana_and_casting_lesson_and_marks_save() {
        let report = run_scripted_session(
            PlayMode::Tutorial,
            &default_script_for_mode(PlayMode::Tutorial),
        )
        .expect("tutorial script");
        assert!(report.session_complete);
        assert_eq!(report.actions_executed, 5);
        assert_eq!(report.save_completed_lessons, 1);
        assert_eq!(report.save_schema_version, SAVE_PROFILE_SCHEMA_V1);
        assert!(
            report
                .emitted_cues
                .iter()
                .any(|c| c == "hss-00-lesson-complete")
        );
    }

    #[test]
    fn tutorial_hint_and_safe_rewind_work_without_completing_session() {
        let mut session = InteractiveSession::new(PlayMode::Tutorial, 11).expect("tutorial");
        let hint = session.apply_action("request_hint").expect("hint");
        assert!(!hint.session_complete);
        assert!(hint.guidance_prompt.is_some());
        let rewind = session.apply_action("safe_rewind").expect("rewind");
        assert!(!rewind.session_complete);
        assert!(
            rewind
                .emitted_cues
                .iter()
                .any(|c| c == "ui.tutorial.safe_rewind")
        );
    }

    #[test]
    fn tutorial_guidance_toggle_switches_tiers_live_without_losing_progress() {
        let mut session = InteractiveSession::new(PlayMode::Tutorial, 99).expect("tutorial");
        let _ = session.apply_action("play_land").expect("play land");
        assert_eq!(session.replay_log().len(), 1);
        session.toggle_tutorial_guidance(false);
        assert!(!session.tutorial_guidance_enabled());
        assert_eq!(session.guidance_level(), GuidanceLevel::Experienced);
        let after_off = session.apply_action("tap_land_for_mana").expect("tap land");
        assert!(after_off.guidance_prompt.is_none());
        session.toggle_tutorial_guidance(true);
        assert!(session.tutorial_guidance_enabled());
        assert_eq!(session.guidance_level(), GuidanceLevel::HandHeld);
        assert_eq!(session.replay_log().len(), 2);
    }

    #[test]
    fn story_mode_strikes_cocolia_triggers_phase_two_and_completes() {
        let mut session = InteractiveSession::new(PlayMode::Story, 42).expect("story");
        let _ = session.apply_action("strike_boss").expect("strike 1");
        let strike2 = session.apply_action("strike_boss").expect("strike 2");
        assert!(
            strike2
                .emitted_cues
                .iter()
                .any(|c| c == "jarilo-01-boss-phase-2")
        );
        let sim = session
            .apply_action("simulate_encounter")
            .expect("simulate");
        assert!(sim.session_complete);
        assert_eq!(session.save_snapshot().cleared_volume_count(), 1);
    }

    #[test]
    fn story_mode_default_script_succeeds_and_is_deterministic() {
        let script = default_script_for_mode(PlayMode::Story);
        let r1 = run_scripted_session(PlayMode::Story, &script).expect("story 1");
        let r2 = run_scripted_session(PlayMode::Story, &script).expect("story 2");
        assert!(r1.session_complete);
        assert_eq!(r1.state_digest, r2.state_digest);
        assert_eq!(r1.replay_log, r2.replay_log);
    }

    #[test]
    fn commander_mode_rotates_priority_toggles_control_and_tracks_commander_damage() {
        let mut session = InteractiveSession::new(PlayMode::Commander, 100).expect("commander");
        let _ = session.apply_action("pass_priority").expect("pass");
        let ctrl = session
            .apply_action("toggle_full_control")
            .expect("toggle control");
        assert!(ctrl.summary.contains("FullControl"));
        let _ = session
            .apply_action("deal_commander_damage")
            .expect("hit 1");
        let _ = session
            .apply_action("deal_commander_damage")
            .expect("hit 2");
        let hit3 = session
            .apply_action("deal_commander_damage")
            .expect("hit 3");
        assert!(hit3.session_complete);
        assert!(
            hit3.emitted_cues
                .iter()
                .any(|c| c == "commander.lethal.cr_903_10a")
        );
    }

    #[test]
    fn commander_mode_simulate_pod_runs_four_turns() {
        let mut session = InteractiveSession::new(PlayMode::Commander, 200).expect("commander");
        let outcome = session.apply_action("simulate_pod").expect("simulate pod");
        assert!(outcome.session_complete);
        assert!(outcome.emitted_cues.iter().any(|c| c == "parlor-01-start"));
    }

    #[test]
    fn roguelike_mode_enters_node_clears_and_offers_draft_pick() {
        let mut session = InteractiveSession::new(PlayMode::Roguelike, 777).expect("roguelike");
        let first_node = session
            .legal_actions()
            .into_iter()
            .find(|a| a.action_id.starts_with("enter_node:"))
            .expect("entry node");
        let _ = session.apply_action(&first_node.action_id).expect("enter");
        let _ = session.apply_action("clear_node").expect("clear");
        assert!(
            session
                .legal_actions()
                .iter()
                .any(|a| a.action_id == "pick_draft:0")
        );
        let picked = session.apply_action("pick_draft:0").expect("draft");
        assert!(picked.emitted_cues.iter().any(|c| c == "du.draft.picked"));
    }

    #[test]
    fn roguelike_mode_supports_skip_draft_and_card_upgrade() {
        let mut session = InteractiveSession::new(PlayMode::Roguelike, 888).expect("roguelike");
        let first_node = session.legal_actions()[0].action_id.clone();
        let _ = session.apply_action(&first_node).expect("enter");
        let upgraded = session.apply_action("upgrade_card").expect("upgrade");
        assert!(
            upgraded
                .emitted_cues
                .iter()
                .any(|c| c == "du.forge.upgrade")
        );
        let _ = session.apply_action("clear_node").expect("clear");
        let skipped = session.apply_action("skip_draft").expect("skip");
        assert!(skipped.summary.contains("skipped draft"));
    }

    #[test]
    fn roguelike_mode_reaches_final_boss_and_completes_run() {
        let mut session = InteractiveSession::new(PlayMode::Roguelike, 12345).expect("roguelike");
        for _ in 0..32 {
            if session.is_complete() {
                break;
            }
            let actions = session.legal_actions();
            let next = actions
                .iter()
                .find(|a| a.action_id == "skip_draft")
                .or_else(|| actions.iter().find(|a| a.action_id == "clear_node"))
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| a.action_id.starts_with("enter_node:"))
                })
                .expect("legal roguelike action")
                .action_id
                .clone();
            let _ = session.apply_action(&next).expect("step roguelike");
        }
        assert!(session.is_complete());
        assert_eq!(session.phase_label(), "run_complete");
    }

    #[test]
    fn pvpve_mode_survivors_win_branch_conserves_economy() {
        let report =
            run_scripted_session(PlayMode::PvPvE, &default_script_for_mode(PlayMode::PvPvE))
                .expect("pvpve script");
        assert!(report.session_complete);
        assert!(
            report
                .emitted_cues
                .iter()
                .any(|c| c == "pvpve.raid.survivors_win")
        );
    }

    #[test]
    fn pvpve_mode_arch_raccoon_win_branch_completes() {
        let script = vec![
            ScriptedAction::new("start_boss_fight"),
            ScriptedAction::new("contribute_vault"),
            ScriptedAction::new("arm_betrayal"),
            ScriptedAction::new("trigger_betrayal"),
            ScriptedAction::new("betrayer_steal_vault"),
        ];
        let report = run_scripted_session(PlayMode::PvPvE, &script).expect("betrayer win");
        assert!(report.session_complete);
        assert!(
            report
                .emitted_cues
                .iter()
                .any(|c| c == "pvpve.raid.arch_raccoon_win")
        );
    }

    #[test]
    fn stage3d_mode_verifies_spoiler_block_zero_ms_skip_and_accessibility_cycle() {
        let report = run_scripted_session(
            PlayMode::Stage3d,
            &default_script_for_mode(PlayMode::Stage3d),
        )
        .expect("stage3d script");
        assert!(report.session_complete);
        assert!(
            report
                .emitted_cues
                .iter()
                .any(|c| c == "stage3d.firewall.verified")
        );
        assert!(report.emitted_cues.iter().any(|c| c == "stage3d.skip.0ms"));
        assert!(report.emitted_cues.iter().any(|c| c == "ui.wcag.cycled"));
        assert_eq!(report.save_cleared_volumes, 1);
    }

    #[test]
    fn stage3d_mode_can_replay_all_five_book_one_acts() {
        let mut session = InteractiveSession::new(PlayMode::Stage3d, 303).expect("stage3d");
        for _ in 0..5 {
            let _ = session.apply_action("replay_next_act").expect("replay act");
        }
        assert!(
            !session
                .legal_actions()
                .iter()
                .any(|a| a.action_id == "replay_next_act")
        );
        assert!(matches!(
            session.apply_action("replay_next_act"),
            Err(InteractiveError::InvalidAction { .. })
        ));
    }

    #[test]
    fn invalid_action_is_rejected_across_all_six_modes() {
        for mode in PlayMode::ALL {
            let mut session = InteractiveSession::new(mode, 55).expect("session");
            let err = session.apply_action("nonexistent_illegal_action");
            assert!(
                matches!(err, Err(InteractiveError::InvalidAction { mode: m, .. }) if m == mode),
                "expected InvalidAction for {mode:?}, got {err:?}"
            );
            assert!(session.replay_log().is_empty());
        }
    }

    #[test]
    fn action_after_completion_returns_session_complete_error() {
        let mut session = InteractiveSession::new(PlayMode::Tutorial, 1).expect("tutorial");
        let _ = session.apply_action("complete_duel").expect("complete");
        assert!(matches!(
            session.apply_action("pass_priority"),
            Err(InteractiveError::SessionComplete {
                mode: PlayMode::Tutorial
            })
        ));
    }

    #[test]
    fn save_snapshot_produces_verified_checksum_and_roundtrips() {
        let mut session = InteractiveSession::new(PlayMode::Story, 44).expect("story");
        let _ = session
            .apply_action("simulate_encounter")
            .expect("complete");
        let bytes = session.save_snapshot_bytes().expect("save bytes");
        let snapshot = session.save_snapshot();
        assert_eq!(snapshot.schema_version, SAVE_PROFILE_SCHEMA_V1);
        assert_ne!(snapshot.checksum_fnv1a64, 0);
        let restored =
            InteractiveSession::from_saved_profile(PlayMode::Story, 44, &bytes).expect("restore");
        assert_eq!(restored.profile().cleared_volume_count(), 1);
        assert_eq!(
            restored.profile().checksum_fnv1a64,
            snapshot.checksum_fnv1a64
        );
    }

    #[test]
    fn from_saved_profile_rejects_corrupted_checksum() {
        let mut session = InteractiveSession::new(PlayMode::Tutorial, 2).expect("tutorial");
        let bytes = session.save_snapshot_bytes().expect("encode");
        let mut profile: SaveProfileV1 = serde_json::from_slice(&bytes).expect("json");
        profile.checksum_fnv1a64 ^= 0x55;
        let bad = serde_json::to_vec(&profile).expect("encode bad");
        assert!(matches!(
            InteractiveSession::from_saved_profile(PlayMode::Tutorial, 2, &bad),
            Err(InteractiveError::Shell(
                ShellError::SaveChecksumMismatch { .. }
            ))
        ));
    }

    #[test]
    fn replay_determinism_holds_across_identical_seeds_and_diverges_on_different_actions() {
        let script_a = vec![
            ScriptedAction::new("pass_priority"),
            ScriptedAction::new("advance_turn"),
        ];
        let script_b = vec![
            ScriptedAction::new("pass_priority"),
            ScriptedAction::new("strike_boss"),
        ];
        let r1 = run_scripted_session_with_seed(PlayMode::Story, 9001, &script_a).expect("a1");
        let r2 = run_scripted_session_with_seed(PlayMode::Story, 9001, &script_a).expect("a2");
        let r3 = run_scripted_session_with_seed(PlayMode::Story, 9001, &script_b).expect("b");
        assert_eq!(r1.state_digest, r2.state_digest);
        assert_eq!(r1.replay_log, r2.replay_log);
        assert_ne!(r1.state_digest, r3.state_digest);
    }

    #[test]
    fn scripted_action_json_roundtrips_cleanly() {
        let script = default_script_for_mode(PlayMode::Tutorial);
        let json = serde_json::to_string(&script).expect("serialize");
        let parsed: Vec<ScriptedAction> = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, script);
    }

    #[test]
    fn play_mode_slugs_labels_and_shell_mappings_cover_all_six_variants() {
        assert_eq!(PlayMode::ALL.len(), 6);
        let slugs: Vec<&str> = PlayMode::ALL.iter().map(|m| m.slug()).collect();
        assert_eq!(
            slugs,
            vec![
                "tutorial",
                "story",
                "commander",
                "roguelike",
                "pvpve",
                "stage3d"
            ]
        );
        for mode in PlayMode::ALL {
            assert!(!mode.label().is_empty());
            let _ = mode.launch_mode_id();
        }
    }

    #[test]
    fn pvpve_rejects_premature_trigger_before_arming() {
        let mut session = InteractiveSession::new(PlayMode::PvPvE, 17).expect("pvpve");
        let _ = session.apply_action("start_boss_fight").expect("start");
        assert!(matches!(
            session.apply_action("trigger_betrayal"),
            Err(InteractiveError::PvPvE(_))
        ));
    }

    #[test]
    fn interactive_duel_showcase_passes_all_six_modes() {
        let showcase = run_interactive_duel_showcase();
        assert!(showcase.all_passed);
        assert_eq!(showcase.modes_exercised, 6);
        assert!(showcase.guidance_toggle_verified);
        assert!(showcase.all_replays_deterministic);
        assert!(showcase.all_saves_verified);
        assert!(
            showcase
                .mode_summaries
                .iter()
                .all(|s| s.actions_executed >= 3)
        );
    }
}

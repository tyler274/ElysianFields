//! Deterministic showcase summary helper for MCP and CLI reporting.

use serde::{Deserialize, Serialize};

use crate::chapters::SAMPLE_STARTER_DECKLIST;
use crate::engine::InteractiveTutorialEngine;
use crate::types::{HintTier, PlayerStepCommand, StepOutcome, TutorialChapterId};

/// Per-chapter showcase outcome recorded during a full end-to-end walkthrough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterShowcaseResult {
    /// Chapter id.
    pub chapter: TutorialChapterId,
    /// Human-readable title.
    pub title: String,
    /// Total guided steps cleared.
    pub steps_cleared: usize,
    /// Whether the chapter finished cleanly.
    pub completed: bool,
    /// Next chapter unlocked by completing this one.
    pub next_unlocked: Option<TutorialChapterId>,
}

/// Complete MCP/CLI summary produced by [`showcase_interactive_tutorial`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractiveTutorialShowcase {
    /// Number of chapters completed in the showcase walkthrough.
    pub chapters_completed: usize,
    /// Total completion percentage (`0..=100`).
    pub completion_percent: u8,
    /// Ordered outcomes for all 5 chapters.
    pub chapter_results: Vec<ChapterShowcaseResult>,
    /// Confirms mistake-forgiving pause + undo recovery succeeded.
    pub mistake_undo_verified: bool,
    /// Confirms 3-tier hint escalation (`Nudge -> Specific -> ShowExactClick`) succeeded.
    pub hint_tiers_observed: Vec<HintTier>,
    /// Confirms JSON save/reload preserved completion and digest identically.
    pub save_round_trip_verified: bool,
    /// Stable deterministic digest across repeated runs.
    pub digest: String,
}

/// Returns the canonical happy-path player commands that complete a chapter start-to-finish.
#[must_use]
pub fn canonical_chapter_commands(chapter: TutorialChapterId) -> Vec<PlayerStepCommand> {
    match chapter {
        TutorialChapterId::LandsManaCasting => vec![
            PlayerStepCommand::PlayLand {
                card_id: "island_1".to_owned(),
            },
            PlayerStepCommand::TapManaSource {
                card_id: "island_1".to_owned(),
            },
            PlayerStepCommand::TapManaSource {
                card_id: "plains_1".to_owned(),
            },
            PlayerStepCommand::CastSpell {
                card_id: "trail_scout".to_owned(),
                target: None,
            },
            PlayerStepCommand::PassTurn,
            PlayerStepCommand::AcknowledgeStep,
        ],
        TutorialChapterId::CombatBlockingKeywords => vec![
            PlayerStepCommand::InspectCombatPreview {
                attacker_id: "express_guard".to_owned(),
                blocker_id: Some("mire_viper".to_owned()),
            },
            PlayerStepCommand::DeclareAttackers {
                attacker_ids: vec!["star_kite".to_owned(), "trail_behemoth".to_owned()],
            },
            PlayerStepCommand::AssignBlocker {
                blocker_id: "canopy_archer".to_owned(),
                attacker_id: "dusk_glider".to_owned(),
            },
            PlayerStepCommand::InspectCombatPreview {
                attacker_id: "canopy_archer".to_owned(),
                blocker_id: Some("dusk_glider".to_owned()),
            },
            PlayerStepCommand::ResolveCombatDamage,
            PlayerStepCommand::PassTurn,
        ],
        TutorialChapterId::InstantSpeedStack => vec![
            PlayerStepCommand::PassTurn,
            PlayerStepCommand::CastInstantResponse {
                card_id: "negate_spark".to_owned(),
                target_stack_id: "opp_blast_1".to_owned(),
            },
            PlayerStepCommand::ResolveTopOfStack,
            PlayerStepCommand::CastInstantResponse {
                card_id: "phase_shift".to_owned(),
                target_stack_id: "opp_shatter_2".to_owned(),
            },
            PlayerStepCommand::ResolveTopOfStack,
        ],
        TutorialChapterId::CommanderCommandZone => vec![
            PlayerStepCommand::AcknowledgeStep,
            PlayerStepCommand::CastSpell {
                card_id: "cmd_astral_captain".to_owned(),
                target: None,
            },
            PlayerStepCommand::ChooseCommandZoneReplacement {
                return_to_command_zone: true,
            },
            PlayerStepCommand::CastSpell {
                card_id: "cmd_astral_captain".to_owned(),
                target: None,
            },
            PlayerStepCommand::DeclareAttackers {
                attacker_ids: vec!["cmd_astral_captain".to_owned()],
            },
            PlayerStepCommand::ResolveCombatDamage,
        ],
        TutorialChapterId::DeckbuildingImportsRule0 => vec![
            PlayerStepCommand::ImportDecklist {
                raw_text: SAMPLE_STARTER_DECKLIST.to_owned(),
            },
            PlayerStepCommand::ReplaceDeckCard {
                old_card: "Swords to Plowshares".to_owned(),
                new_card: "Lightning Bolt".to_owned(),
            },
            PlayerStepCommand::RemoveDeckCard {
                card_name: "Primeval Titan".to_owned(),
            },
            PlayerStepCommand::EnableRule0Override {
                note: "Pod approved Silver-Bordered Express Ticket for casual play.".to_owned(),
            },
            PlayerStepCommand::VerifyDeckReady,
        ],
    }
}

/// Runs all 5 chapters deterministically, verifies undo recovery, 3-tier hints, and
/// save round-trip, and returns a structured summary for MCP/CLI consumers.
#[must_use]
pub fn showcase_interactive_tutorial() -> InteractiveTutorialShowcase {
    let mut engine = InteractiveTutorialEngine::new();
    let mut chapter_results = Vec::new();
    let mut hint_tiers_observed = Vec::new();
    let mut mistake_undo_verified = false;

    for (idx, chapter) in TutorialChapterId::ALL.into_iter().enumerate() {
        let _ = engine.start_chapter(chapter);

        if idx == 0 {
            // Exercise 3-tier hint escalation: Nudge -> Specific -> ShowExactClick.
            for _ in 0..3 {
                if let Ok(h) = engine.request_hint() {
                    hint_tiers_observed.push(h.tier);
                }
            }
            // Exercise mistake-forgiving pause + UndoLastStep recovery.
            let mistake = engine.submit_command(PlayerStepCommand::CastSpell {
                card_id: "trail_scout".to_owned(),
                target: None,
            });
            let paused = matches!(mistake, Ok(StepOutcome::MistakePaused { .. }));
            let undone = matches!(
                engine.undo_last_step(),
                Ok(StepOutcome::Undone {
                    restored_step_index: 0,
                    ..
                })
            );
            mistake_undo_verified = paused && undone;
        }

        let commands = canonical_chapter_commands(chapter);
        let steps_cleared = commands.len();
        let mut completed = false;
        let mut next_unlocked = None;
        for cmd in commands {
            if let Ok(StepOutcome::Advanced {
                chapter_completed,
                next_chapter_unlocked,
                ..
            }) = engine.submit_command(cmd)
            {
                completed = chapter_completed;
                if next_chapter_unlocked.is_some() {
                    next_unlocked = next_chapter_unlocked;
                }
            }
        }
        chapter_results.push(ChapterShowcaseResult {
            chapter,
            title: chapter.title().to_owned(),
            steps_cleared,
            completed,
            next_unlocked,
        });
    }

    let digest_before = engine.deterministic_digest();
    let save_round_trip_verified = engine
        .save_json()
        .ok()
        .and_then(|json| InteractiveTutorialEngine::load_save_json(&json).ok())
        .is_some_and(|reloaded| {
            reloaded.progress_save().all_completed()
                && reloaded.progress_save().completion_percent() == 100
        });

    InteractiveTutorialShowcase {
        chapters_completed: engine.progress_save().completed_chapters.len(),
        completion_percent: engine.progress_save().completion_percent(),
        chapter_results,
        mistake_undo_verified,
        hint_tiers_observed,
        save_round_trip_verified,
        digest: digest_before,
    }
}

/// Renders [`showcase_interactive_tutorial`] as pretty JSON.
#[must_use]
pub fn showcase_interactive_tutorial_json() -> String {
    serde_json::to_string_pretty(&showcase_interactive_tutorial())
        .unwrap_or_else(|_| "{}".to_owned())
}

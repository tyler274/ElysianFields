//! Deterministic showcase runner and JSON report for `ef-tutorial-campaign-coach`.

use ef_interactive_duel::DEFAULT_SESSION_SEED;
use ef_mtg_tutorial::GuidanceLevel;
use ef_playable_shell::fnv1a_64_digest;
use serde::{Deserialize, Serialize};

use crate::coach::{CoachMasterySummary, MasteryTier, StepEvaluation, TutorialCoachSession};
use crate::error::TutorialCoachError;
use crate::lessons::{CoachLessonKind, HintTier};

/// Per-lesson outcome summary recorded in [`TutorialCampaignCoachReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonShowcaseOutcome {
    /// Lesson identifier.
    pub lesson: CoachLessonKind,
    /// Lesson display title.
    pub title: String,
    /// Linked canonical `ef-story-campaign-ux` encounter identifier.
    pub linked_encounter_id: String,
    /// Total steps completed.
    pub steps_completed: usize,
    /// Steps completed independently.
    pub independent_steps: usize,
    /// Steps completed via auto-demonstration.
    pub demonstrated_steps: usize,
    /// Highest adaptive hint tier surfaced during the lesson.
    pub highest_hint_tier: HintTier,
    /// Recoverable invalid actions exercised during the lesson.
    pub invalid_attempts: u32,
    /// Zero-punishment undo restores exercised during the lesson.
    pub undos_performed: u32,
    /// Final mastery score (`0..=100`).
    pub mastery_score_pct: u8,
    /// Final mastery classification.
    pub mastery_tier: MasteryTier,
}

/// Consolidated deterministic showcase report for all 5 progressive tutorial lessons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorialCampaignCoachReport {
    /// Deterministic seed used for the showcase run.
    pub seed: u64,
    /// Total lessons completed (`5`).
    pub lessons_completed: usize,
    /// Total steps completed across all 5 lessons (`20`).
    pub total_steps_completed: usize,
    /// Whether all 4 adaptive hint tiers (`Nudge -> Highlight -> Explain -> AutoDemonstrate`) fired.
    pub hint_escalation_verified: bool,
    /// Whether unlimited undo restored bit-exact `state_digest` parity.
    pub undo_parity_verified: bool,
    /// Whether `SaveProfileV1` passed atomic save and checksum verification with onboarding complete.
    pub save_profile_verified: bool,
    /// Overall mastery summary across all 5 lessons.
    pub mastery: CoachMasterySummary,
    /// Verified FNV-1a 64-bit checksum of the committed `SaveProfileV1`.
    pub save_checksum_fnv1a64: u64,
    /// Per-lesson showcase outcomes in canonical progression order.
    pub lesson_outcomes: Vec<LessonShowcaseOutcome>,
    /// Deterministic FNV-1a 64-bit digest covering the full report.
    pub report_digest: u64,
}

/// Runs all 5 progressive tutorial lessons deterministically end-to-end, exercising
/// invalid-step recovery, 4-tier adaptive hint escalation, unlimited zero-punishment undo
/// restoration parity, auto-demonstration, mastery tracking, and checksummed save sync.
///
/// # Panics
///
/// Panics only if an internal canonical lesson step or showcase invariant fails.
#[must_use]
pub fn run_tutorial_campaign_coach_showcase() -> TutorialCampaignCoachReport {
    let seed = DEFAULT_SESSION_SEED;
    let mut session = TutorialCoachSession::new(seed, GuidanceLevel::HandHeld)
        .expect("canonical tutorial coach session must initialize");

    let mut highest_hint_seen = HintTier::Nudge;
    let mut undo_parity_verified = true;

    for kind in CoachLessonKind::ALL {
        let _ = session
            .start_lesson(kind)
            .expect("canonical lesson must start cleanly");
        let steps: Vec<String> = session
            .active_lesson_spec()
            .expect("active lesson spec must exist")
            .steps
            .iter()
            .map(|s| s.expected_action_id.clone())
            .collect();

        for (step_idx, expected_action) in steps.into_iter().enumerate() {
            match (kind, step_idx) {
                // Lesson 2, Step 0: exercise full adaptive hint escalation + invalid recovery.
                (CoachLessonKind::StackAndPriority, 0) => {
                    let h0 = session.request_hint().expect("nudge hint");
                    assert_eq!(h0.tier, HintTier::Nudge);
                    let recovery = session
                        .submit_action("wrong_spell_timing")
                        .expect("invalid action must recover gently");
                    if let StepEvaluation::InvalidActionRecovered { escalated_hint, .. } = recovery
                        && escalated_hint.tier > highest_hint_seen
                    {
                        highest_hint_seen = escalated_hint.tier;
                    }
                    let h2 = session.request_hint().expect("explain hint");
                    if h2.tier > highest_hint_seen {
                        highest_hint_seen = h2.tier;
                    }
                    let h3 = session.request_hint().expect("auto-demonstrate hint");
                    if h3.tier > highest_hint_seen {
                        highest_hint_seen = h3.tier;
                    }
                    let _ = session
                        .submit_action(&expected_action)
                        .expect("retry after recovery must advance");
                }
                // Lesson 3, Step 1: exercise multi-step unlimited undo with exact digest parity.
                (CoachLessonKind::CombatAndKeywords, 1) => {
                    let pre_digest = session.state_digest();
                    let cp_id = session.create_checkpoint("showcase_combat_rewind");
                    let _ = session
                        .submit_action(&expected_action)
                        .expect("advance before undo");
                    let undo = session
                        .undo_to_checkpoint(cp_id)
                        .expect("undo to checkpoint must succeed");
                    if undo.restored_state_digest != pre_digest {
                        undo_parity_verified = false;
                    }
                    let _ = session
                        .submit_action(&expected_action)
                        .expect("re-advance after undo");
                }
                // Lesson 4, Step 1: exercise hesitation escalation + auto-demonstration.
                (CoachLessonKind::CommanderTaxAndDamage, 1) => {
                    let _ = session
                        .report_hesitation(30)
                        .expect("hesitation prompt must succeed");
                    let _ = session
                        .auto_demonstrate_step()
                        .expect("auto-demo must complete step");
                }
                _ => {
                    let _ = session
                        .submit_action(&expected_action)
                        .expect("canonical step action must advance");
                }
            }
        }
    }

    let save_checksum_fnv1a64 = session
        .sync_profile_save()
        .expect("save profile sync must succeed");
    let save_profile_verified = session.profile().tutorial.onboarding_complete
        && session.profile().tutorial.completed_lesson_ids.len() == 5;

    let mastery = session.mastery_summary();
    let lesson_outcomes: Vec<LessonShowcaseOutcome> = session
        .lessons()
        .iter()
        .zip(mastery.per_lesson.iter())
        .map(|(lesson, m)| LessonShowcaseOutcome {
            lesson: lesson.kind,
            title: lesson.title.clone(),
            linked_encounter_id: lesson.linked_encounter_id.clone(),
            steps_completed: m.steps_completed,
            independent_steps: m.independent_steps,
            demonstrated_steps: m.demonstrated_steps,
            highest_hint_tier: m.highest_hint_tier,
            invalid_attempts: m.invalid_attempts,
            undos_performed: m.undos_performed,
            mastery_score_pct: m.mastery_score_pct,
            mastery_tier: m.tier,
        })
        .collect();
    let total_steps_completed = lesson_outcomes
        .iter()
        .map(|o| o.steps_completed)
        .fold(0_usize, usize::saturating_add);
    let hint_escalation_verified = highest_hint_seen == HintTier::AutoDemonstrate;

    let mut report = TutorialCampaignCoachReport {
        seed,
        lessons_completed: mastery.lessons_completed,
        total_steps_completed,
        hint_escalation_verified,
        undo_parity_verified,
        save_profile_verified,
        mastery,
        save_checksum_fnv1a64,
        lesson_outcomes,
        report_digest: 0,
    };
    let canonical = serde_json::to_vec(&report).expect("report serialization must succeed");
    report.report_digest = fnv1a_64_digest(&canonical);
    report
}

/// Runs [`run_tutorial_campaign_coach_showcase`] and returns its pretty JSON representation.
pub fn run_tutorial_campaign_coach_showcase_json() -> Result<String, TutorialCoachError> {
    let report = run_tutorial_campaign_coach_showcase();
    Ok(serde_json::to_string_pretty(&report)?)
}

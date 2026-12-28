//! Core guidance tiers, highlight targets, prompts, and player feedback events.

use std::fmt;

use ef_mtg_rules::{ObjectId, StepOrPhase};
use serde::{Deserialize, Serialize};

/// Adaptive tutorial assistance tier, switchable live mid-match without restarting.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum GuidanceLevel {
    /// Always surfaces the active step prompt, safe rewind, and immediate recovery.
    #[default]
    HandHeld,
    /// Surfaces prompts on hesitation or wrong actions while staying quiet during streaks.
    ContextualHints,
    /// Quiet unless the player asks for a hint or makes repeated wrong moves.
    CoachOnDemand,
    /// Silent unless the player explicitly asks for a hint.
    Experienced,
}

impl GuidanceLevel {
    /// All four guidance levels ordered from highest support to lowest.
    pub const ALL: [Self; 4] = [
        Self::HandHeld,
        Self::ContextualHints,
        Self::CoachOnDemand,
        Self::Experienced,
    ];

    /// Short player-facing display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HandHeld => "Hand-Held",
            Self::ContextualHints => "Contextual Hints",
            Self::CoachOnDemand => "Coach on Demand",
            Self::Experienced => "Experienced",
        }
    }

    /// Plain-language summary of what this guidance tier does during a duel.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::HandHeld => {
                "Step-by-step highlights, safe rewind, and gentle recovery every turn."
            }
            Self::ContextualHints => {
                "Quiet while you flow smoothly; steps in if you pause or misclick."
            }
            Self::CoachOnDemand => "Waits until you ask for help or miss twice in a row.",
            Self::Experienced => "Stays out of the way unless you press the hint button.",
        }
    }

    /// Returns the next calmer tier when stepping down by one level, if any.
    #[must_use]
    pub const fn step_down(self) -> Option<Self> {
        match self {
            Self::HandHeld => Some(Self::ContextualHints),
            Self::ContextualHints => Some(Self::CoachOnDemand),
            Self::CoachOnDemand => Some(Self::Experienced),
            Self::Experienced => None,
        }
    }

    /// Returns the next more supportive tier when stepping up by one level, if any.
    #[must_use]
    pub const fn step_up(self) -> Option<Self> {
        match self {
            Self::HandHeld => None,
            Self::ContextualHints => Some(Self::HandHeld),
            Self::CoachOnDemand => Some(Self::ContextualHints),
            Self::Experienced => Some(Self::CoachOnDemand),
        }
    }

    /// Suggests stepping down one level after a clean mastery streak.
    ///
    /// This only produces a recommendation for the UI and never forces a tier change
    /// or removes [`GuidanceLevel::HandHeld`].
    #[must_use]
    pub const fn recommend_step_down(self, mastery_streak: u32, threshold: u32) -> Option<Self> {
        if threshold == 0 || mastery_streak < threshold {
            return None;
        }
        self.step_down()
    }

    /// Returns `true` when this tier enables safe rewind by default.
    #[must_use]
    pub const fn allows_safe_rewind_by_default(self) -> bool {
        matches!(self, Self::HandHeld | Self::ContextualHints)
    }

    /// Returns `true` when active lesson prompts are shown proactively.
    #[must_use]
    pub const fn shows_active_step_automatically(self) -> bool {
        matches!(self, Self::HandHeld)
    }
}

impl fmt::Display for GuidanceLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// UI element the presentation shell should gently highlight for the current prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightTarget {
    /// Card currently in the player's hand.
    HandCard(ObjectId),
    /// Permanent currently on the battlefield.
    BattlefieldPermanent(ObjectId),
    /// Commander or emblem sitting in the command zone.
    CommandZone(ObjectId),
    /// Player's floating mana pool readout.
    ManaPool,
    /// Shared LIFO stack rail.
    StackRail,
    /// Turn-phase badge matching a CR 500-514 step or phase.
    PhaseBadge(StepOrPhase),
    /// Primary pass-priority action button.
    PassPriorityButton,
    /// Declare-attackers action button.
    AttackButton,
    /// Story/tutorial safe rewind undo button.
    UndoButton,
}

/// Plain-language coaching card emitted by the tutorial director.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorialPrompt {
    /// Stable identifier of the curriculum step producing this prompt.
    pub step_id: String,
    /// Short encouraging headline for the callout banner.
    pub headline: String,
    /// Warm, jargon-light explanation of what to do next.
    pub plain_language_explanation: String,
    /// One-sentence explanation of why this rule or timing choice helps the player.
    pub why_this_matters: String,
    /// Comprehensive Rules reference backing this prompt (for example, `CR 305.2`).
    pub cr_reference: String,
    /// Target UI element to emphasize gently.
    pub highlight_target: HighlightTarget,
    /// Optional voice-line cue hook for voiced coach nudges.
    pub voice_cue_id: Option<String>,
    /// Whether the UI should expose a safe rewind button alongside this prompt.
    pub allow_safe_rewind: bool,
    /// Short button or prompt label for the recommended next action.
    pub suggested_action_label: String,
}

impl TutorialPrompt {
    /// Returns a copy of this prompt with the specified safe-rewind flag.
    #[must_use]
    pub fn with_safe_rewind(mut self, allow: bool) -> Self {
        self.allow_safe_rewind = allow;
        self
    }

    /// Returns a gentle recovery variant referencing what was attempted and how to recover.
    #[must_use]
    pub fn for_gentle_recovery(
        mut self,
        attempted_label: &str,
        reason: &str,
        recovery_hint: &str,
    ) -> Self {
        let safe_attempt = sanitize_prompt_fragment(attempted_label, MAX_PROMPT_FRAGMENT_CHARS);
        let safe_reason = sanitize_prompt_fragment(reason, MAX_PROMPT_FRAGMENT_CHARS);
        self.headline = format!("No worries - let's try: {}", self.suggested_action_label);
        self.plain_language_explanation = format!(
            "You tried \"{safe_attempt}\", which didn't work right now because {safe_reason} {recovery_hint}"
        );
        self.allow_safe_rewind = true;
        self
    }
}

const MAX_PROMPT_FRAGMENT_CHARS: usize = 256;

fn is_forbidden_prompt_char(ch: char) -> bool {
    ef_core::spoiler_norm::is_invisible_format_char(ch)
}

fn sanitize_prompt_fragment(raw: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_chars));
    let mut count = 0usize;
    for ch in raw.chars() {
        if count >= max_chars {
            break;
        }
        if is_forbidden_prompt_char(ch) {
            continue;
        }
        if ch == '\r' || ch == '\n' || ch == '\t' {
            out.push(' ');
            count = count.saturating_add(1);
        } else if !ch.is_control() {
            out.push(ch);
            count = count.saturating_add(1);
        }
    }
    out
}

/// Discrete player interactions reported to the headless guidance director.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerEvent {
    /// Player completed the expected action for `step_id`.
    MatchedGoal {
        /// Identifier of the completed step.
        step_id: String,
    },
    /// Player attempted an action that was illegal or off-goal for the active step.
    WrongAction {
        /// Friendly label of the action the player attempted.
        attempted_label: String,
        /// Plain-language reason the action could not advance the step.
        reason: String,
    },
    /// Player paused on the current step for `elapsed_secs`.
    Hesitated {
        /// Seconds elapsed since the last action or prompt update.
        elapsed_secs: u32,
    },
    /// Player explicitly pressed the on-demand hint or coach button.
    AskedForHint,
    /// Player triggered a safe rewind back to the start of the current decision.
    RequestedRewind,
}

/// Explains why the director surfaced a particular [`TutorialPrompt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HintTriggerReason {
    /// Proactive coaching for the active lesson step in `HandHeld` mode.
    ActiveLessonStep,
    /// Gentle nudge triggered after the hesitation threshold elapsed.
    HesitationAssist,
    /// Encouraging recovery card after a wrong or illegal action.
    GentleRecovery,
    /// Explicitly requested by the player via the coach button.
    PlayerRequestedCoach,
}

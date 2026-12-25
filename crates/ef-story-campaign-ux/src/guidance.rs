//! Adaptive `GuidanceLevel` hand-holding wrapping `ef-mtg-tutorial` with contextual
//! step tips, safe-undo recovery offers, and scored legal-play highlights.

use ef_match_controller::LegalActionSnapshot;
use ef_mtg_rules::{GameAction, ObjectId};
use ef_mtg_tutorial::{GuidanceDirector, GuidanceLevel as TutorialGuidanceLevel, PlayerEvent};
use serde::{Deserialize, Serialize};

/// Player-selectable hand-holding tier during HSR story duel encounters.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum GuidanceLevel {
    /// Proactive step-by-step tips, safe undo offers, and highlighted legal plays.
    #[default]
    FullHandHolding,
    /// Quiet during clean lines; surfaces contextual tips and safe undo on misplays.
    ContextualTips,
    /// Light reminders only on repeated mistakes or missed lethal lines.
    MinimalReminders,
    /// All automatic tips, highlights, and undo offers suppressed.
    ExpertOff,
}

impl GuidanceLevel {
    /// All four guidance levels ordered from highest support to lowest.
    pub const ALL: [Self; 4] = [
        Self::FullHandHolding,
        Self::ContextualTips,
        Self::MinimalReminders,
        Self::ExpertOff,
    ];

    /// Maps this UX tier onto the underlying `ef-mtg-tutorial` director tier.
    #[must_use]
    pub const fn to_tutorial_level(self) -> TutorialGuidanceLevel {
        match self {
            Self::FullHandHolding => TutorialGuidanceLevel::HandHeld,
            Self::ContextualTips => TutorialGuidanceLevel::ContextualHints,
            Self::MinimalReminders => TutorialGuidanceLevel::CoachOnDemand,
            Self::ExpertOff => TutorialGuidanceLevel::Experienced,
        }
    }

    /// Maps an `ef-mtg-tutorial` director tier back into this UX tier.
    #[must_use]
    pub const fn from_tutorial_level(level: TutorialGuidanceLevel) -> Self {
        match level {
            TutorialGuidanceLevel::HandHeld => Self::FullHandHolding,
            TutorialGuidanceLevel::ContextualHints => Self::ContextualTips,
            TutorialGuidanceLevel::CoachOnDemand => Self::MinimalReminders,
            TutorialGuidanceLevel::Experienced => Self::ExpertOff,
        }
    }

    /// Whether proactive step tips should be displayed automatically.
    #[must_use]
    pub const fn shows_proactive_tips(self) -> bool {
        matches!(self, Self::FullHandHolding | Self::ContextualTips)
    }

    /// Whether recommended-play highlights are enabled.
    #[must_use]
    pub const fn highlights_legal_plays(self) -> bool {
        !matches!(self, Self::ExpertOff)
    }
}

/// Concise, rules-backed coaching tip surfaced at a duel step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextualStepTip {
    /// Short phase or step label (e.g., `"Main Phase 1"` or `"Declare Attackers"`).
    pub step_label: String,
    /// Short encouraging headline.
    pub headline: String,
    /// Plain-language tactical explanation.
    pub body: String,
    /// Comprehensive Rules reference backing this advice.
    pub cr_ref: String,
    /// Tabletop object IDs to illuminate gently in the UI shell.
    pub highlight_object_ids: Vec<ObjectId>,
}

/// Mistake classification triggering a [`SafeUndoOffer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafeUndoReason {
    /// Player passed or mis-sequenced while lethal damage was available.
    MissedLethalLine,
    /// Player tapped lands for the wrong mana color to cast their planned spell.
    WrongManaColorTapped,
    /// Player stepped directly into an avoidable combat or removal trap.
    WalkedIntoTrap,
}

impl SafeUndoReason {
    /// Friendly headline for this undo classification.
    #[must_use]
    pub const fn headline(self) -> &'static str {
        match self {
            Self::MissedLethalLine => "Rewind: Lethal line spotted",
            Self::WrongManaColorTapped => "Rewind: Wrong mana color tapped",
            Self::WalkedIntoTrap => "Rewind: Avoidable combat trap",
        }
    }
}

/// Gentle rewind offer surfaced when a player makes a recoverable misplay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeUndoOffer {
    /// Classification of the recoverable mistake.
    pub reason: SafeUndoReason,
    /// Encouraging banner headline.
    pub headline: String,
    /// Plain-language explanation of what went sideways and how to fix it.
    pub explanation: String,
    /// Short label for the suggested better play.
    pub recommended_action_label: String,
    /// Turn number associated with the rewind snapshot.
    pub snapshot_turn: u32,
}

/// Scored legal play recommendation for beginner-friendly action highlighting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightedLegalPlay {
    /// Index into the frame's `legal_actions` list.
    pub action_index: usize,
    /// Player-facing action label.
    pub action_label: String,
    /// Comprehensive Rules citation.
    pub cr_ref: String,
    /// Relative heuristic priority score (`0..=100`).
    pub score: u32,
    /// Short explanation for why this line ranks where it does.
    pub rationale: String,
    /// Whether this entry is the top-recommended action.
    pub is_recommended: bool,
}

/// Stateful adaptive guidance wrapper combining `ef-mtg-tutorial` with story duel UX cues.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidanceState {
    level: GuidanceLevel,
    director: GuidanceDirector,
    mistakes_on_step: u32,
    tips_shown: u32,
    undo_offers_made: u32,
    emitted_tips: Vec<ContextualStepTip>,
    emitted_undo_offers: Vec<SafeUndoOffer>,
}

impl GuidanceState {
    /// Creates a new guidance state at `level`.
    #[must_use]
    pub fn new(level: GuidanceLevel) -> Self {
        Self {
            level,
            director: GuidanceDirector::new(level.to_tutorial_level()),
            mistakes_on_step: 0,
            tips_shown: 0,
            undo_offers_made: 0,
            emitted_tips: Vec::new(),
            emitted_undo_offers: Vec::new(),
        }
    }

    /// Returns the active [`GuidanceLevel`].
    #[must_use]
    pub const fn level(&self) -> GuidanceLevel {
        self.level
    }

    /// Switches [`GuidanceLevel`] live without discarding emitted history.
    pub fn set_level(&mut self, level: GuidanceLevel) {
        self.level = level;
        self.director.set_guidance_level(level.to_tutorial_level());
    }

    /// Read-only access to the underlying `ef-mtg-tutorial::GuidanceDirector`.
    #[must_use]
    pub const fn director(&self) -> &GuidanceDirector {
        &self.director
    }

    /// Total number of contextual tips emitted during the encounter.
    #[must_use]
    pub const fn tips_shown(&self) -> u32 {
        self.tips_shown
    }

    /// Total number of safe undo offers emitted during the encounter.
    #[must_use]
    pub const fn undo_offers_made(&self) -> u32 {
        self.undo_offers_made
    }

    /// All contextual tips emitted so far.
    #[must_use]
    pub fn emitted_tips(&self) -> &[ContextualStepTip] {
        &self.emitted_tips
    }

    /// All safe undo offers emitted so far.
    #[must_use]
    pub fn emitted_undo_offers(&self) -> &[SafeUndoOffer] {
        &self.emitted_undo_offers
    }

    /// Forwards a discrete tutorial player event into the wrapped [`GuidanceDirector`].
    pub fn record_player_event(&mut self, event: PlayerEvent) {
        let _ = self.director.on_player_event(event);
    }

    /// Emits a [`ContextualStepTip`] if the active [`GuidanceLevel`] permits proactive tips.
    pub fn emit_step_tip(
        &mut self,
        step_label: impl Into<String>,
        headline: impl Into<String>,
        body: impl Into<String>,
        cr_ref: impl Into<String>,
        highlight_object_ids: Vec<ObjectId>,
    ) -> Option<ContextualStepTip> {
        let should_show = match self.level {
            GuidanceLevel::FullHandHolding => true,
            GuidanceLevel::ContextualTips => self.tips_shown == 0 || self.mistakes_on_step > 0,
            GuidanceLevel::MinimalReminders | GuidanceLevel::ExpertOff => false,
        };
        if !should_show {
            return None;
        }
        let tip = ContextualStepTip {
            step_label: step_label.into(),
            headline: headline.into(),
            body: body.into(),
            cr_ref: cr_ref.into(),
            highlight_object_ids,
        };
        self.tips_shown = self.tips_shown.saturating_add(1);
        self.emitted_tips.push(tip.clone());
        Some(tip)
    }

    /// Evaluates whether a recoverable mistake should produce a [`SafeUndoOffer`].
    pub fn evaluate_safe_undo(
        &mut self,
        reason: SafeUndoReason,
        context_detail: &str,
        snapshot_turn: u32,
        recommended_action_label: impl Into<String>,
    ) -> Option<SafeUndoOffer> {
        self.mistakes_on_step = self.mistakes_on_step.saturating_add(1);
        let rec_label = recommended_action_label.into();
        let _ = self.director.on_player_event(PlayerEvent::WrongAction {
            attempted_label: format!("{reason:?}"),
            reason: context_detail.to_owned(),
        });

        let should_offer = match self.level {
            GuidanceLevel::FullHandHolding | GuidanceLevel::ContextualTips => true,
            GuidanceLevel::MinimalReminders => {
                reason == SafeUndoReason::MissedLethalLine || self.mistakes_on_step >= 2
            }
            GuidanceLevel::ExpertOff => false,
        };
        if !should_offer {
            return None;
        }

        let offer = SafeUndoOffer {
            reason,
            headline: reason.headline().to_owned(),
            explanation: format!(
                "{context_detail} You can rewind cleanly to turn {snapshot_turn}."
            ),
            recommended_action_label: rec_label,
            snapshot_turn,
        };
        self.undo_offers_made = self.undo_offers_made.saturating_add(1);
        self.emitted_undo_offers.push(offer.clone());
        Some(offer)
    }

    /// Resets the per-step mistake counter after a clean goal match or rewind.
    pub fn clear_step_mistakes(&mut self) {
        self.mistakes_on_step = 0;
        let _ = self.director.on_player_event(PlayerEvent::RequestedRewind);
    }

    /// Scores legal actions for the player seat so the UI can gently highlight strong lines.
    #[must_use]
    pub fn score_legal_plays(
        &self,
        legal_actions: &[LegalActionSnapshot],
    ) -> Vec<HighlightedLegalPlay> {
        if !self.level.highlights_legal_plays() || legal_actions.is_empty() {
            return Vec::new();
        }

        let mut scored: Vec<HighlightedLegalPlay> = legal_actions
            .iter()
            .enumerate()
            .map(|(action_index, snap)| {
                let (score, rationale) = match &snap.action {
                    GameAction::PlayLand { .. } => (
                        95,
                        "Playing a land early unlocks mana every turn.".to_owned(),
                    ),
                    GameAction::CastSpell { .. } => (
                        85,
                        "Develops board presence or answers an opposing threat.".to_owned(),
                    ),
                    GameAction::DeclareAttackers { .. } => (
                        80,
                        "Pressures the boss HP toward its Phase 2 threshold.".to_owned(),
                    ),
                    GameAction::DeclareBlockers { .. } => (
                        75,
                        "Reduces incoming combat damage to protect your life total.".to_owned(),
                    ),
                    GameAction::ActivateAbility { .. } => (
                        65,
                        "Converts available resources into immediate value.".to_owned(),
                    ),
                    GameAction::PassPriority => (
                        20,
                        "Advances cleanly when no stronger play is available.".to_owned(),
                    ),
                    _ => (50, "Valid rules action for the current step.".to_owned()),
                };
                HighlightedLegalPlay {
                    action_index,
                    action_label: snap.label.clone(),
                    cr_ref: snap.cr_rule_ref.clone(),
                    score,
                    rationale,
                    is_recommended: false,
                }
            })
            .collect();

        scored.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.action_index.cmp(&b.action_index))
        });
        if let Some(best) = scored.first_mut() {
            best.is_recommended = true;
        }
        scored
    }
}

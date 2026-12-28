//! Five progressive interactive tutorial lessons bridging `ef-mtg-tutorial`
//! and `ef-story-campaign-ux` canonical encounters.

use std::fmt;

use ef_mtg_tutorial::{HighlightTarget, LessonId, LessonSpec, LessonStep, TutorialCurriculum};
use ef_story_campaign_ux::{SafeUndoReason, find_encounter};
use serde::{Deserialize, Serialize};

/// Adaptive hint escalation ladder from lightest nudge to full auto-demonstration.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum HintTier {
    /// Subtle gentle reminder pointing toward the current goal.
    #[default]
    Nudge,
    /// Explicitly highlights the UI element and recommended action label.
    Highlight,
    /// Full plain-language rules explanation with `why_this_matters` and CR citation.
    Explain,
    /// Walks through and optionally performs the exact step with zero penalty.
    AutoDemonstrate,
}

impl HintTier {
    /// All four hint tiers ordered from lightest support to full demonstration.
    pub const ALL: [Self; 4] = [
        Self::Nudge,
        Self::Highlight,
        Self::Explain,
        Self::AutoDemonstrate,
    ];

    /// Escalates one tier up the ladder, clamping at [`HintTier::AutoDemonstrate`].
    #[must_use]
    pub const fn escalate(self) -> Self {
        match self {
            Self::Nudge => Self::Highlight,
            Self::Highlight => Self::Explain,
            Self::Explain | Self::AutoDemonstrate => Self::AutoDemonstrate,
        }
    }

    /// Zero-based escalation ordinal (`0..=3`).
    #[must_use]
    pub const fn ordinal(self) -> u8 {
        match self {
            Self::Nudge => 0,
            Self::Highlight => 1,
            Self::Explain => 2,
            Self::AutoDemonstrate => 3,
        }
    }

    /// Stable snake_case label for telemetry and UI badges.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Nudge => "nudge",
            Self::Highlight => "highlight",
            Self::Explain => "explain",
            Self::AutoDemonstrate => "auto_demonstrate",
        }
    }

    /// Human-readable tier title.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Nudge => "Nudge",
            Self::Highlight => "Highlight",
            Self::Explain => "Explain",
            Self::AutoDemonstrate => "Auto-Demonstrate",
        }
    }
}

impl fmt::Display for HintTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// The five progressive interactive lessons owned by the tutorial campaign coach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoachLessonKind {
    /// Lesson 1: Turn structure, land drops, mana pools, and casting spells.
    TurnStructure,
    /// Lesson 2: LIFO stack ordering, instants, and priority hand-offs.
    StackAndPriority,
    /// Lesson 3: Combat steps, blockers, damage previews, and keywords.
    CombatAndKeywords,
    /// Lesson 4: Command zone, Commander tax (+2 per recast), 21 combat damage, and APNAP.
    CommanderTaxAndDamage,
    /// Lesson 5: HSR Paths, color identity, mana value planning, and Weakness Break.
    HsrPathMechanics,
}

impl CoachLessonKind {
    /// Canonical progression order covering all 5 lessons.
    pub const ALL: [Self; 5] = [
        Self::TurnStructure,
        Self::StackAndPriority,
        Self::CombatAndKeywords,
        Self::CommanderTaxAndDamage,
        Self::HsrPathMechanics,
    ];

    /// Zero-based curriculum index (`0..=4`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::TurnStructure => 0,
            Self::StackAndPriority => 1,
            Self::CombatAndKeywords => 2,
            Self::CommanderTaxAndDamage => 3,
            Self::HsrPathMechanics => 4,
        }
    }

    /// Stable snake_case identifier shared with `SaveProfileV1::tutorial.completed_lesson_ids`.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::TurnStructure => "turn_structure",
            Self::StackAndPriority => "stack_and_priority",
            Self::CombatAndKeywords => "combat_and_keywords",
            Self::CommanderTaxAndDamage => "commander_tax_and_damage",
            Self::HsrPathMechanics => "hsr_path_mechanics",
        }
    }

    /// Parses a lesson kind from its slug or underlying `ef-mtg-tutorial` lesson slug.
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "turn_structure" | "mana_and_casting" => Some(Self::TurnStructure),
            "stack_and_priority" | "instants_and_the_stack" => Some(Self::StackAndPriority),
            "combat_and_keywords" | "combat_and_blocking" => Some(Self::CombatAndKeywords),
            "commander_tax_and_damage" | "commander_and_politics" => {
                Some(Self::CommanderTaxAndDamage)
            }
            "hsr_path_mechanics" | "hsr_paths_and_weakness_break" => Some(Self::HsrPathMechanics),
            _ => None,
        }
    }

    /// Corresponding lesson identifier in `ef-mtg-tutorial`.
    #[must_use]
    pub const fn tutorial_lesson_id(self) -> LessonId {
        match self {
            Self::TurnStructure => LessonId::ManaAndCasting,
            Self::StackAndPriority => LessonId::InstantsAndTheStack,
            Self::CombatAndKeywords => LessonId::CombatAndBlocking,
            Self::CommanderTaxAndDamage => LessonId::CommanderAndPolitics,
            Self::HsrPathMechanics => LessonId::HsrPathsAndWeaknessBreak,
        }
    }

    /// Maps an `ef-mtg-tutorial::LessonId` back into a [`CoachLessonKind`].
    #[must_use]
    pub const fn from_tutorial_lesson_id(id: LessonId) -> Self {
        match id {
            LessonId::ManaAndCasting => Self::TurnStructure,
            LessonId::InstantsAndTheStack => Self::StackAndPriority,
            LessonId::CombatAndBlocking => Self::CombatAndKeywords,
            LessonId::CommanderAndPolitics => Self::CommanderTaxAndDamage,
            LessonId::HsrPathsAndWeaknessBreak => Self::HsrPathMechanics,
        }
    }

    /// Linked canonical encounter identifier from `ef-story-campaign-ux`.
    #[must_use]
    pub const fn linked_encounter_id(self) -> &'static str {
        match self {
            Self::TurnStructure => "hss-act-00-doomsday-beast",
            Self::StackAndPriority => "jarilo-act-01-cocolia",
            Self::CombatAndKeywords => "xlu-act-02-phantylia",
            Self::CommanderTaxAndDamage => "pnc-act-03-sunday-choir",
            Self::HsrPathMechanics => "amp-act-04-titan-cycle-guardian",
        }
    }

    /// Safe undo classification emitted when a learner missteps inside this lesson.
    #[must_use]
    pub const fn default_undo_reason(self) -> SafeUndoReason {
        match self {
            Self::TurnStructure | Self::CommanderTaxAndDamage => {
                SafeUndoReason::WrongManaColorTapped
            }
            Self::StackAndPriority | Self::CombatAndKeywords => SafeUndoReason::WalkedIntoTrap,
            Self::HsrPathMechanics => SafeUndoReason::MissedLethalLine,
        }
    }

    /// Concise coaching focus summary shown in lesson selection cards.
    #[must_use]
    pub const fn focus_summary(self) -> &'static str {
        match self {
            Self::TurnStructure => {
                "Main phase land drops, mana pool timing, casting, and combat transition."
            }
            Self::StackAndPriority => {
                "LIFO stack inspection, instant-speed responses, priority, and end-step windows."
            }
            Self::CombatAndKeywords => {
                "Attackers, blockers, First Strike damage preview, and postcombat main phase."
            }
            Self::CommanderTaxAndDamage => {
                "Command zone casting, +2 Commander tax, 21 combat damage, and APNAP order."
            }
            Self::HsrPathMechanics => {
                "HSR Paths, color identity, mana value planning, Weakness Break, and cleanup."
            }
        }
    }
}

impl fmt::Display for CoachLessonKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.slug())
    }
}

/// Four-tier adaptive hint bundle authored for a single [`CoachStep`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepHintLadder {
    /// Tier 0: gentle directional nudge.
    pub nudge: String,
    /// Tier 1: exact UI element and action label highlight.
    pub highlight: String,
    /// Tier 2: full plain-language explanation with rules rationale and CR reference.
    pub explain: String,
    /// Tier 3: concrete step-by-step demonstration script.
    pub auto_demonstrate: String,
}

impl StepHintLadder {
    /// Returns the coaching text for the requested [`HintTier`].
    #[must_use]
    pub fn text_for(&self, tier: HintTier) -> &str {
        match tier {
            HintTier::Nudge => &self.nudge,
            HintTier::Highlight => &self.highlight,
            HintTier::Explain => &self.explain,
            HintTier::AutoDemonstrate => &self.auto_demonstrate,
        }
    }
}

/// Single interactive coaching step derived from `ef-mtg-tutorial::LessonStep`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachStep {
    /// Unique identifier matching `ef-mtg-tutorial`'s `step_id`.
    pub step_id: String,
    /// Action identifier accepted as completing this step.
    pub expected_action_id: String,
    /// Short player-facing action label.
    pub suggested_action_label: String,
    /// Turn step or phase label associated with this step, if phase-bound.
    pub target_phase: Option<String>,
    /// Comprehensive Rules citation backing this step.
    pub cr_reference: String,
    /// UI target element illuminated when guidance highlights are enabled.
    pub highlight_target: HighlightTarget,
    /// Optional voice cue identifier for spoken coach prompts.
    pub voice_cue_id: Option<String>,
    /// Recovery hint shown after an invalid or off-goal action.
    pub recovery_hint: String,
    /// Four-tier escalating hint bundle (`Nudge -> Highlight -> Explain -> AutoDemonstrate`).
    pub hints: StepHintLadder,
}

/// Complete progressive interactive lesson ready for [`crate::TutorialCoachSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachLesson {
    /// Stable coach lesson kind.
    pub kind: CoachLessonKind,
    /// Backing `ef-mtg-tutorial` lesson ID.
    pub tutorial_lesson_id: LessonId,
    /// Player-facing title.
    pub title: String,
    /// Story setting displayed in the lesson header.
    pub story_setting: String,
    /// Astral Express crew guide presenting this lesson.
    pub guide_speaker: String,
    /// Linked `ef-story-campaign-ux` encounter ID.
    pub linked_encounter_id: String,
    /// Linked boss display name resolved from `ef-story-campaign-ux` when available.
    pub linked_boss_name: String,
    /// Focus summary explaining the mechanics taught.
    pub focus_summary: String,
    /// Ordered interactive steps.
    pub steps: Vec<CoachStep>,
}

/// Materialized adaptive hint returned when a player hesitates, misses a step, or asks for help.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdaptiveHint {
    /// Active lesson kind.
    pub lesson: CoachLessonKind,
    /// Active step index.
    pub step_index: usize,
    /// Active step identifier.
    pub step_id: String,
    /// Current escalated hint tier.
    pub tier: HintTier,
    /// Player-facing hint message for `tier`.
    pub message: String,
    /// Highlighted UI element when tier is `Highlight` or higher.
    pub highlight_target: Option<HighlightTarget>,
    /// Action identifier suggested at `AutoDemonstrate` tier.
    pub auto_demo_action_id: Option<String>,
    /// Comprehensive Rules reference backing this hint.
    pub cr_reference: String,
    /// Whether safe zero-punishment undo is available (always `true` during coaching).
    pub undo_available: bool,
}

/// Builds the full 5-lesson progressive coach curriculum in canonical order:
/// 1. Turn Structure
/// 2. Stack & Priority
/// 3. Combat & Keywords
/// 4. Commander Tax & 21 Damage
/// 5. HSR Path Mechanics
#[must_use]
pub fn canonical_coach_lessons() -> Vec<CoachLesson> {
    let curriculum = TutorialCurriculum::default_hss_curriculum();
    CoachLessonKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let spec = curriculum.lesson(kind.tutorial_lesson_id())?;
            Some(build_coach_lesson(kind, spec))
        })
        .collect()
}

/// Looks up one canonical [`CoachLesson`] by its [`CoachLessonKind`].
#[must_use]
pub fn coach_lesson(kind: CoachLessonKind) -> CoachLesson {
    let curriculum = TutorialCurriculum::default_hss_curriculum();
    let spec = curriculum
        .lesson(kind.tutorial_lesson_id())
        .expect("default HSS curriculum always defines all 5 lessons");
    build_coach_lesson(kind, spec)
}

/// Builds an `ef-mtg-tutorial::TutorialCurriculum` ordered to match [`CoachLessonKind::ALL`].
#[must_use]
pub fn ordered_tutorial_curriculum() -> TutorialCurriculum {
    let base = TutorialCurriculum::default_hss_curriculum();
    let ordered: Vec<LessonSpec> = CoachLessonKind::ALL
        .into_iter()
        .filter_map(|kind| base.lesson(kind.tutorial_lesson_id()).cloned())
        .collect();
    TutorialCurriculum::new(ordered)
}

fn sanitize_ascii_display(input: &str) -> String {
    if input.is_ascii() {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\u{2014}' => out.push_str(" - "),
            '\u{2013}' => out.push('-'),
            '\u{00B7}' | '\u{2022}' => out.push('|'),
            '\u{2605}' | '\u{2606}' => out.push('*'),
            '\u{2192}' => out.push_str("->"),
            '\u{00D7}' => out.push('x'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            c if c.is_ascii() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

fn build_coach_lesson(kind: CoachLessonKind, spec: &LessonSpec) -> CoachLesson {
    let linked_encounter_id = kind.linked_encounter_id().to_owned();
    let linked_boss_name = find_encounter(&linked_encounter_id)
        .map_or_else(|| "Simulated Encounter Boss".to_owned(), |e| e.boss_name);
    let steps = spec.steps.iter().map(build_coach_step).collect();

    CoachLesson {
        kind,
        tutorial_lesson_id: kind.tutorial_lesson_id(),
        title: sanitize_ascii_display(&spec.title),
        story_setting: sanitize_ascii_display(&spec.story_setting),
        guide_speaker: sanitize_ascii_display(&spec.guide_speaker),
        linked_encounter_id,
        linked_boss_name: sanitize_ascii_display(&linked_boss_name),
        focus_summary: sanitize_ascii_display(kind.focus_summary()),
        steps,
    }
}

fn build_coach_step(step: &LessonStep) -> CoachStep {
    let target_phase = step.target_phase.map(|p| format!("{p:?}"));
    let phase_note = target_phase.as_deref().unwrap_or("current window");
    let headline = sanitize_ascii_display(&step.prompt.headline);
    let suggested_action_label = sanitize_ascii_display(&step.prompt.suggested_action_label);
    let plain_explanation = sanitize_ascii_display(&step.prompt.plain_language_explanation);
    let why_this_matters = sanitize_ascii_display(&step.prompt.why_this_matters);
    let cr_reference = sanitize_ascii_display(&step.prompt.cr_reference);
    let recovery_hint = sanitize_ascii_display(&step.recovery_hint);
    let hints = StepHintLadder {
        nudge: format!("{headline} - check the {phase_note} before choosing your next move."),
        highlight: format!(
            "Focus on {:?} and select \"{}\" ({}).",
            step.prompt.highlight_target, suggested_action_label, phase_note
        ),
        explain: format!("{plain_explanation} {why_this_matters} [{cr_reference}]"),
        auto_demonstrate: format!(
            "Auto-demo ready: executing `{}` ({}) satisfies {}. You can undo anytime with zero penalty.",
            step.expected_action_tag, suggested_action_label, cr_reference
        ),
    };

    CoachStep {
        step_id: step.step_id.clone(),
        expected_action_id: step.expected_action_tag.clone(),
        suggested_action_label,
        target_phase,
        cr_reference,
        highlight_target: step.prompt.highlight_target,
        voice_cue_id: step.prompt.voice_cue_id.clone(),
        recovery_hint,
        hints,
    }
}

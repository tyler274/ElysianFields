//! Five-lesson Herta Space Station guided tutorial curriculum.

use std::fmt;

use ef_mtg_rules::{CombatStep, EndingStep, ObjectId, Phase, StepOrPhase};
use serde::{Deserialize, Serialize};

use crate::guidance::{HighlightTarget, TutorialPrompt};

/// Ordered identifier for each lesson in the Herta Space Station curriculum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonId {
    /// Playing lands, floating mana, and casting spells during a main phase.
    ManaAndCasting,
    /// Declaring attackers, blocking, and previewing combat damage.
    CombatAndBlocking,
    /// Responding at instant speed and reading the LIFO stack.
    InstantsAndTheStack,
    /// Command zone basics, commander tax, 21 combat damage, and APNAP politics.
    CommanderAndPolitics,
    /// Path flavor mapped to color identity, mana value planning, and cleanup.
    HsrPathsAndWeaknessBreak,
}

impl LessonId {
    /// All five lessons in recommended play order.
    pub const ALL: [Self; 5] = [
        Self::ManaAndCasting,
        Self::CombatAndBlocking,
        Self::InstantsAndTheStack,
        Self::CommanderAndPolitics,
        Self::HsrPathsAndWeaknessBreak,
    ];

    /// Stable snake_case identifier for save files and telemetry hooks.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::ManaAndCasting => "mana_and_casting",
            Self::CombatAndBlocking => "combat_and_blocking",
            Self::InstantsAndTheStack => "instants_and_the_stack",
            Self::CommanderAndPolitics => "commander_and_politics",
            Self::HsrPathsAndWeaknessBreak => "hsr_paths_and_weakness_break",
        }
    }
}

impl fmt::Display for LessonId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.slug())
    }
}

/// Single ordered coaching step inside a [`LessonSpec`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonStep {
    /// Unique identifier for this step within the curriculum.
    pub step_id: String,
    /// Action tag matched by the game shell when reporting `MatchedGoal`.
    pub expected_action_tag: String,
    /// Turn step or phase where this action normally happens, if phase-bound.
    pub target_phase: Option<StepOrPhase>,
    /// Player-facing prompt card for this step.
    pub prompt: TutorialPrompt,
    /// Encouraging guidance displayed after a wrong click or illegal attempt.
    pub recovery_hint: String,
}

/// Self-contained guided lesson authored around a Herta Space Station scene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonSpec {
    /// Stable lesson identifier.
    pub id: LessonId,
    /// Warm, player-facing lesson title.
    pub title: String,
    /// Story location setting the mood for the lesson.
    pub story_setting: String,
    /// Character speaker voicing or presenting the tips.
    pub guide_speaker: String,
    /// Ordered sequence of coaching steps.
    pub steps: Vec<LessonStep>,
}

/// Ordered collection of guided tutorial lessons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorialCurriculum {
    lessons: Vec<LessonSpec>,
}

impl TutorialCurriculum {
    /// Builds a curriculum from an explicit list of lessons.
    #[must_use]
    pub fn new(lessons: Vec<LessonSpec>) -> Self {
        Self { lessons }
    }

    /// Returns the default five-lesson Herta Space Station guided curriculum.
    #[must_use]
    pub fn default_hss_curriculum() -> Self {
        Self {
            lessons: vec![
                mana_and_casting_lesson(),
                combat_and_blocking_lesson(),
                instants_and_the_stack_lesson(),
                commander_and_politics_lesson(),
                hsr_paths_and_weakness_break_lesson(),
            ],
        }
    }

    /// Returns all lessons in order.
    #[must_use]
    pub fn lessons(&self) -> &[LessonSpec] {
        &self.lessons
    }

    /// Looks up a lesson by its typed [`LessonId`].
    #[must_use]
    pub fn lesson(&self, id: LessonId) -> Option<&LessonSpec> {
        self.lessons.iter().find(|lesson| lesson.id == id)
    }

    /// Number of lessons in this curriculum.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lessons.len()
    }

    /// Returns `true` when the curriculum contains no lessons.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lessons.is_empty()
    }
}

struct StepBlueprint {
    step_id: &'static str,
    expected_action_tag: &'static str,
    target_phase: Option<StepOrPhase>,
    headline: &'static str,
    explanation: &'static str,
    why: &'static str,
    cr_reference: &'static str,
    highlight_target: HighlightTarget,
    voice_cue_id: &'static str,
    suggested_action_label: &'static str,
    recovery_hint: &'static str,
}

fn build_step(spec: StepBlueprint) -> LessonStep {
    LessonStep {
        step_id: spec.step_id.to_owned(),
        expected_action_tag: spec.expected_action_tag.to_owned(),
        target_phase: spec.target_phase,
        prompt: TutorialPrompt {
            step_id: spec.step_id.to_owned(),
            headline: spec.headline.to_owned(),
            plain_language_explanation: spec.explanation.to_owned(),
            why_this_matters: spec.why.to_owned(),
            cr_reference: spec.cr_reference.to_owned(),
            highlight_target: spec.highlight_target,
            voice_cue_id: Some(spec.voice_cue_id.to_owned()),
            allow_safe_rewind: true,
            suggested_action_label: spec.suggested_action_label.to_owned(),
        },
        recovery_hint: spec.recovery_hint.to_owned(),
    }
}

fn mana_and_casting_lesson() -> LessonSpec {
    LessonSpec {
        id: LessonId::ManaAndCasting,
        title: "Powering the Curio Terminal".to_owned(),
        story_setting: "Herta Space Station - Master Control Zone".to_owned(),
        guide_speaker: "Asta".to_owned(),
        steps: vec![
            build_step(StepBlueprint {
                step_id: "mana-01-play-land",
                expected_action_tag: "play_land",
                target_phase: Some(Phase::PrecombatMain),
                headline: "Set down a land to power up",
                explanation: "Drag the highlighted land from your hand onto the board. You normally get one land play during your own main phase.",
                why: "Lands are your steady energy source every turn, and playing one first unlocks the rest of your hand.",
                cr_reference: "CR 305.1, CR 305.2",
                highlight_target: HighlightTarget::HandCard(ObjectId(101)),
                voice_cue_id: "vo.hss.asta.mana_01",
                suggested_action_label: "Play Land",
                recovery_hint: "Select the highlighted land card during your main phase while the stack is empty.",
            }),
            build_step(StepBlueprint {
                step_id: "mana-02-tap-for-mana",
                expected_action_tag: "tap_land_for_mana",
                target_phase: Some(Phase::PrecombatMain),
                headline: "Tap your land to add mana",
                explanation: "Tap the energy source to place mana into your pool. Watch the glowing pip appear in your mana readout.",
                why: "Unspent mana clears when a step or phase ends, so tap only what you plan to spend right now.",
                cr_reference: "CR 605.3a, CR 500.4",
                highlight_target: HighlightTarget::ManaPool,
                voice_cue_id: "vo.hss.asta.mana_02",
                suggested_action_label: "Add Mana",
                recovery_hint: "Click the Mana Pool preview or an untapped land to generate energy for your spell.",
            }),
            build_step(StepBlueprint {
                step_id: "mana-03-cast-creature",
                expected_action_tag: "cast_spell",
                target_phase: Some(Phase::PrecombatMain),
                headline: "Cast your first ally onto the field",
                explanation: "Choose the highlighted card in your hand and pay its mana cost to summon it onto the stack.",
                why: "Casting puts your plan on the board so you can defend the station or lead an attack next turn.",
                cr_reference: "CR 601.2",
                highlight_target: HighlightTarget::HandCard(ObjectId(102)),
                voice_cue_id: "vo.hss.asta.mana_03",
                suggested_action_label: "Cast Ally",
                recovery_hint: "Make sure you have enough mana floating or untapped lands available, then select the highlighted ally.",
            }),
            build_step(StepBlueprint {
                step_id: "mana-04-advance-to-combat",
                expected_action_tag: "pass_priority",
                target_phase: Some(Phase::Combat(CombatStep::BeginningOfCombat)),
                headline: "Pass priority to enter combat",
                explanation: "Tap Pass Priority when you finish your main-phase plays so the turn can move smoothly into combat.",
                why: "Passing priority gives everyone a fair pause before creatures start swinging.",
                cr_reference: "CR 505.1, CR 117.4",
                highlight_target: HighlightTarget::PassPriorityButton,
                voice_cue_id: "vo.hss.asta.mana_04",
                suggested_action_label: "Pass Priority",
                recovery_hint: "Press the Pass Priority button to hand off the pause and advance the phase.",
            }),
        ],
    }
}

fn combat_and_blocking_lesson() -> LessonSpec {
    LessonSpec {
        id: LessonId::CombatAndBlocking,
        title: "Holding the Storage Zone Corridor".to_owned(),
        story_setting: "Herta Space Station - Storage Zone".to_owned(),
        guide_speaker: "Dan Heng".to_owned(),
        steps: vec![
            build_step(StepBlueprint {
                step_id: "combat-01-declare-attackers",
                expected_action_tag: "declare_attackers",
                target_phase: Some(Phase::Combat(CombatStep::DeclareAttackers)),
                headline: "Send ready allies forward to attack",
                explanation: "During Declare Attackers, choose which untapped creatures without summoning sickness will attack and press Attack.",
                why: "Attacking pressures your opponent's life total and forces them to commit defenders.",
                cr_reference: "CR 508.1",
                highlight_target: HighlightTarget::AttackButton,
                voice_cue_id: "vo.hss.danheng.combat_01",
                suggested_action_label: "Declare Attackers",
                recovery_hint: "Only untapped creatures you controlled since your turn began can attack unless they have haste.",
            }),
            build_step(StepBlueprint {
                step_id: "combat-02-declare-blockers",
                expected_action_tag: "declare_blockers",
                target_phase: Some(Phase::Combat(CombatStep::DeclareBlockers)),
                headline: "Intercept an attacker with a blocker",
                explanation: "Select your highlighted defender to stand in front of an incoming attacker before damage is dealt.",
                why: "Blocking protects your life total and lets you trade creatures on favorable terms.",
                cr_reference: "CR 509.1",
                highlight_target: HighlightTarget::BattlefieldPermanent(ObjectId(201)),
                voice_cue_id: "vo.hss.danheng.combat_02",
                suggested_action_label: "Assign Blocker",
                recovery_hint: "Pick an untapped defender on your side of the battlefield, then confirm the block.",
            }),
            build_step(StepBlueprint {
                step_id: "combat-03-combat-damage",
                expected_action_tag: "confirm_combat_damage",
                target_phase: Some(Phase::Combat(CombatStep::CombatDamage)),
                headline: "Read the combat damage preview",
                explanation: "Watch the Combat Damage badge and check the preview arrows. First Strike lands ahead of normal combat damage.",
                why: "Checking the preview first keeps surprises out of math-heavy fights.",
                cr_reference: "CR 510.1, CR 702.7",
                highlight_target: HighlightTarget::PhaseBadge(Phase::Combat(
                    CombatStep::CombatDamage,
                )),
                voice_cue_id: "vo.hss.danheng.combat_03",
                suggested_action_label: "Resolve Damage",
                recovery_hint: "Check the combat preview overlay on the phase badge, then confirm to resolve damage.",
            }),
            build_step(StepBlueprint {
                step_id: "combat-04-postcombat-main",
                expected_action_tag: "enter_postcombat_main",
                target_phase: Some(Phase::PostcombatMain),
                headline: "Regroup in your second main phase",
                explanation: "After combat wraps up, you get another calm main phase to cast spells using what you learned from the skirmish.",
                why: "Saving spells until after combat keeps your opponent guessing during blocks.",
                cr_reference: "CR 505.1, CR 511.1",
                highlight_target: HighlightTarget::PhaseBadge(Phase::PostcombatMain),
                voice_cue_id: "vo.hss.danheng.combat_04",
                suggested_action_label: "Continue to Main 2",
                recovery_hint: "Pass priority through the End of Combat step to reach your Postcombat Main phase.",
            }),
        ],
    }
}

fn instants_and_the_stack_lesson() -> LessonSpec {
    LessonSpec {
        id: LessonId::InstantsAndTheStack,
        title: "Counter-Timing on the Stack".to_owned(),
        story_setting: "Herta Space Station - Base Zone Relay".to_owned(),
        guide_speaker: "March 7th".to_owned(),
        steps: vec![
            build_step(StepBlueprint {
                step_id: "stack-01-spot-the-stack",
                expected_action_tag: "inspect_stack",
                target_phase: Some(Phase::Combat(CombatStep::DeclareBlockers)),
                headline: "Spot the waiting spell on the Stack",
                explanation: "Spells don't happen instantaneously! They line up on the Stack rail so everyone gets a chance to react.",
                why: "Reading the Stack rail tells you what is about to resolve next and what window you have to answer it.",
                cr_reference: "CR 405.1, CR 405.2",
                highlight_target: HighlightTarget::StackRail,
                voice_cue_id: "vo.hss.march.stack_01",
                suggested_action_label: "Inspect Stack",
                recovery_hint: "Select the glowing Stack rail on the side to see the spell waiting to resolve.",
            }),
            build_step(StepBlueprint {
                step_id: "stack-02-cast-instant",
                expected_action_tag: "cast_instant",
                target_phase: Some(Phase::Combat(CombatStep::DeclareBlockers)),
                headline: "Snap an Instant on top to respond",
                explanation: "Cast the highlighted Instant while you hold priority. It lands right on top of the opponent's spell.",
                why: "The Stack works last-in, first-out, so your response resolves before the danger beneath it.",
                cr_reference: "CR 117.1a, CR 405.5",
                highlight_target: HighlightTarget::HandCard(ObjectId(301)),
                voice_cue_id: "vo.hss.march.stack_02",
                suggested_action_label: "Cast Instant",
                recovery_hint: "Choose the Instant card highlighted in your hand while the opposing spell is still on the Stack.",
            }),
            build_step(StepBlueprint {
                step_id: "stack-03-lifo-resolve",
                expected_action_tag: "pass_priority",
                target_phase: Some(Phase::Combat(CombatStep::DeclareBlockers)),
                headline: "Pass priority to resolve top-first",
                explanation: "Tap Pass Priority so both sides agree to resolve the newest item at the top of the Stack first.",
                why: "Every single item resolves one at a time, giving you a fresh pause before the next spell underneath happens.",
                cr_reference: "CR 117.4, CR 608.2",
                highlight_target: HighlightTarget::PassPriorityButton,
                voice_cue_id: "vo.hss.march.stack_03",
                suggested_action_label: "Resolve Top Item",
                recovery_hint: "Hit Pass Priority to let your response resolve cleanly from the top of the Stack.",
            }),
            build_step(StepBlueprint {
                step_id: "stack-04-end-step-window",
                expected_action_tag: "end_step_action",
                target_phase: Some(Phase::Ending(EndingStep::End)),
                headline: "Try a safe rewind or pass at End Step",
                explanation: "Notice the Undo button if you ever want to test another timing line in Story mode. Otherwise, hold Instants until the End Step right before your turn.",
                why: "Waiting until the End Step keeps your mana open for surprises all round long.",
                cr_reference: "CR 513.1, CR 117.3a",
                highlight_target: HighlightTarget::UndoButton,
                voice_cue_id: "vo.hss.march.stack_04",
                suggested_action_label: "Finish Timing Drill",
                recovery_hint: "Use the highlighted safe rewind preview or press Pass Priority at the End Step to wrap up this drill.",
            }),
        ],
    }
}

fn commander_and_politics_lesson() -> LessonSpec {
    LessonSpec {
        id: LessonId::CommanderAndPolitics,
        title: "The Parlor Table Pact".to_owned(),
        story_setting: "Herta Space Station - Astral Express Docking Bay".to_owned(),
        guide_speaker: "Welt".to_owned(),
        steps: vec![
            build_step(StepBlueprint {
                step_id: "cmd-01-command-zone",
                expected_action_tag: "inspect_command_zone",
                target_phase: Some(Phase::PrecombatMain),
                headline: "Meet your Commander in the Command Zone",
                explanation: "Your Commander begins the game face up in the Command Zone, ready to lead your 100-card deck whenever you can afford them.",
                why: "Unlike cards in your hand, everyone can see your Commander, making them the centerpiece of your plan.",
                cr_reference: "CR 903.3, CR 903.6",
                highlight_target: HighlightTarget::CommandZone(ObjectId(401)),
                voice_cue_id: "vo.hss.welt.cmd_01",
                suggested_action_label: "Open Command Zone",
                recovery_hint: "Select your Commander card slot inside the Command Zone to inspect its cost and identity.",
            }),
            build_step(StepBlueprint {
                step_id: "cmd-02-commander-tax",
                expected_action_tag: "review_commander_tax",
                target_phase: Some(Phase::PrecombatMain),
                headline: "Keep an eye on Commander Tax",
                explanation: "Each time you cast your Commander from the Command Zone again, it costs 2 extra generic mana on top of its printed cost.",
                why: "Returning a Commander to safety feels great, and planning for the extra mana keeps your mid-game smooth.",
                cr_reference: "CR 903.8, CR 903.9",
                highlight_target: HighlightTarget::CommandZone(ObjectId(401)),
                voice_cue_id: "vo.hss.welt.cmd_02",
                suggested_action_label: "Check Tax Badge",
                recovery_hint: "Hover or tap the Commander Tax badge next to your Commander in the Command Zone.",
            }),
            build_step(StepBlueprint {
                step_id: "cmd-03-commander-damage",
                expected_action_tag: "review_commander_damage",
                target_phase: Some(Phase::Combat(CombatStep::CombatDamage)),
                headline: "Track the 21-point Commander clock",
                explanation: "If a single Commander deals 21 or more combat damage to a player over the whole game, that player loses - even at high life.",
                why: "In a 40-life pod, the per-commander tracker badges help everyone spot threats early.",
                cr_reference: "CR 903.10a",
                highlight_target: HighlightTarget::PhaseBadge(Phase::Combat(
                    CombatStep::CombatDamage,
                )),
                voice_cue_id: "vo.hss.welt.cmd_03",
                suggested_action_label: "Check 21-Damage Tracker",
                recovery_hint: "Check the Combat Damage phase readout to view each Commander's damage tally against the table.",
            }),
            build_step(StepBlueprint {
                step_id: "cmd-04-apnap-politics",
                expected_action_tag: "pass_priority",
                target_phase: Some(Phase::Ending(EndingStep::End)),
                headline: "Respect the seat ring and APNAP order",
                explanation: "In a 4-player pod, choices and priority travel clockwise from the active player. Talk openly and watch the glowing turn ring.",
                why: "Knowing who acts next makes alliances, bluffs, and timely saves feel crisp and fair.",
                cr_reference: "CR 101.4, CR 117.3d",
                highlight_target: HighlightTarget::PassPriorityButton,
                voice_cue_id: "vo.hss.welt.cmd_04",
                suggested_action_label: "Pass Around the Table",
                recovery_hint: "Press Pass Priority to hand the decision clockwise to the next seated player.",
            }),
        ],
    }
}

fn hsr_paths_and_weakness_break_lesson() -> LessonSpec {
    LessonSpec {
        id: LessonId::HsrPathsAndWeaknessBreak,
        title: "Elements, Paths & Weakness Break".to_owned(),
        story_setting: "Herta Space Station - Supply Zone Platform".to_owned(),
        guide_speaker: "Himeko".to_owned(),
        steps: vec![
            build_step(StepBlueprint {
                step_id: "hsr-01-color-identity",
                expected_action_tag: "inspect_color_identity",
                target_phase: Some(Phase::PrecombatMain),
                headline: "Match your Path to color identity",
                explanation: "Every card in a Commander deck stays within its Commander's color identity - your crew's shared resonance colors.",
                why: "Color identity shapes how your deck feels, just like assembling a balanced Trailblaze squad.",
                cr_reference: "CR 903.4, CR 202.2",
                highlight_target: HighlightTarget::CommandZone(ObjectId(501)),
                voice_cue_id: "vo.hss.himeko.hsr_01",
                suggested_action_label: "View Color Identity",
                recovery_hint: "Select your Commander in the Command Zone to highlight the allowed colors for this deck.",
            }),
            build_step(StepBlueprint {
                step_id: "hsr-02-mana-value-planning",
                expected_action_tag: "plan_mana_value",
                target_phase: Some(Phase::PrecombatMain),
                headline: "Read mana value before committing",
                explanation: "Check the total mana value of a spell against your Mana Pool preview before locking in your turn.",
                why: "Smooth energy budgeting lets you weave two light plays together instead of getting stuck short.",
                cr_reference: "CR 202.3, CR 601.2f",
                highlight_target: HighlightTarget::ManaPool,
                voice_cue_id: "vo.hss.himeko.hsr_02",
                suggested_action_label: "Preview Mana Cost",
                recovery_hint: "Open the Mana Pool preview to compare available mana against your card's total cost.",
            }),
            build_step(StepBlueprint {
                step_id: "hsr-03-weakness-break-window",
                expected_action_tag: "trigger_weakness_break",
                target_phase: Some(Phase::Combat(CombatStep::DeclareAttackers)),
                headline: "Press a Weakness Break opening",
                explanation: "Time your attack with matching pressure while shields are thin - our story encounters reward clean combat windows.",
                why: "Breaking momentum creates safe breathing room for your follow-up main phase.",
                cr_reference: "CR 508.1, CR 510.1",
                highlight_target: HighlightTarget::AttackButton,
                voice_cue_id: "vo.hss.himeko.hsr_03",
                suggested_action_label: "Launch Break Attack",
                recovery_hint: "Use the Attack button during Declare Attackers to open your Weakness Break window.",
            }),
            build_step(StepBlueprint {
                step_id: "hsr-04-cleanup-reset",
                expected_action_tag: "complete_cleanup",
                target_phase: Some(Phase::Ending(EndingStep::Cleanup)),
                headline: "Wrap up cleanly at the Cleanup step",
                explanation: "At Cleanup, non-lethal marked damage wears off surviving creatures, preparing the field for the next player's turn.",
                why: "Remembering that damage resets each turn prevents you from leaving an attacker stranded without a follow-up.",
                cr_reference: "CR 514.2, CR 704.5g",
                highlight_target: HighlightTarget::PhaseBadge(Phase::Ending(EndingStep::Cleanup)),
                voice_cue_id: "vo.hss.himeko.hsr_04",
                suggested_action_label: "Finish Turn",
                recovery_hint: "Review the Cleanup step indicator to see temporary damage clear before ending the round.",
            }),
        ],
    }
}

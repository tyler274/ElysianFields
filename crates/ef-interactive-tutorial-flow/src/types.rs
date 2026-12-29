//! Core types for the 5-chapter hand-holding interactive tutorial engine.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The five progressive onboarding chapters of the interactive tutorial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TutorialChapterId {
    /// Chapter 1: Playing a land, tapping mana, casting your first creature, passing the turn.
    LandsManaCasting,
    /// Chapter 2: Declaring attackers, flying/reach, trample/deathtouch/lifelink/first-strike, lethal previews.
    CombatBlockingKeywords,
    /// Chapter 3: Responding at Instant speed on the LIFO stack, counterspells, and fizzling targets.
    InstantSpeedStack,
    /// Chapter 4: 100-card singleton, color identity, commander tax, CR 903.9a replacement, 21 commander damage.
    CommanderCommandZone,
    /// Chapter 5: Importing a decklist, fixing color-identity/banlist violations, and Lobby Admin Rule-0 override.
    DeckbuildingImportsRule0,
}

impl TutorialChapterId {
    /// All five chapters in strict progression order.
    pub const ALL: [Self; 5] = [
        Self::LandsManaCasting,
        Self::CombatBlockingKeywords,
        Self::InstantSpeedStack,
        Self::CommanderCommandZone,
        Self::DeckbuildingImportsRule0,
    ];

    /// Zero-based index (`0..=4`).
    #[must_use]
    pub const fn ordinal(self) -> usize {
        match self {
            Self::LandsManaCasting => 0,
            Self::CombatBlockingKeywords => 1,
            Self::InstantSpeedStack => 2,
            Self::CommanderCommandZone => 3,
            Self::DeckbuildingImportsRule0 => 4,
        }
    }

    /// One-based display chapter number (`1..=5`).
    #[must_use]
    pub const fn number(self) -> u8 {
        (self.ordinal() as u8) + 1
    }

    /// Stable snake_case identifier suitable for save keys and telemetry.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::LandsManaCasting => "chapter_1_lands_mana_casting",
            Self::CombatBlockingKeywords => "chapter_2_combat_blocking_keywords",
            Self::InstantSpeedStack => "chapter_3_instant_speed_stack",
            Self::CommanderCommandZone => "chapter_4_commander_command_zone",
            Self::DeckbuildingImportsRule0 => "chapter_5_deckbuilding_imports_rule0",
        }
    }

    /// Human-readable chapter title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::LandsManaCasting => "Chapter 1: Lands, Mana & Casting",
            Self::CombatBlockingKeywords => "Chapter 2: Combat, Blocking & Keywords",
            Self::InstantSpeedStack => "Chapter 3: Instant Speed & The Stack",
            Self::CommanderCommandZone => "Chapter 4: Commander & The Command Zone",
            Self::DeckbuildingImportsRule0 => "Chapter 5: Deckbuilding, Imports & Rule-0",
        }
    }

    /// Short subtitle describing the core skill mastered in this chapter.
    #[must_use]
    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::LandsManaCasting => "Land drops, mana pools, first creature, and passing turns",
            Self::CombatBlockingKeywords => {
                "Attackers, flying/reach, trample, deathtouch, lifelink, first strike & lethal math"
            }
            Self::InstantSpeedStack => {
                "LIFO stack responses, counterspells, priority, and fizzling targets"
            }
            Self::CommanderCommandZone => {
                "Singleton, color identity, +2 tax, CR 903.9a replacement, and 21 damage"
            }
            Self::DeckbuildingImportsRule0 => {
                "Decklist import, fixing violations, and Lobby Admin Rule-0 override"
            }
        }
    }

    /// Primary Astral Express guide framing this chapter.
    #[must_use]
    pub const fn primary_narrator(self) -> NarratorPersona {
        match self {
            Self::LandsManaCasting => NarratorPersona::Himeko,
            Self::CombatBlockingKeywords => NarratorPersona::DanHeng,
            Self::InstantSpeedStack => NarratorPersona::DanHeng,
            Self::CommanderCommandZone => NarratorPersona::Stelle,
            Self::DeckbuildingImportsRule0 => NarratorPersona::Himeko,
        }
    }

    /// Next chapter in the progression, if any.
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::LandsManaCasting => Some(Self::CombatBlockingKeywords),
            Self::CombatBlockingKeywords => Some(Self::InstantSpeedStack),
            Self::InstantSpeedStack => Some(Self::CommanderCommandZone),
            Self::CommanderCommandZone => Some(Self::DeckbuildingImportsRule0),
            Self::DeckbuildingImportsRule0 => None,
        }
    }

    /// Previous chapter in the progression, if any.
    #[must_use]
    pub const fn prev(self) -> Option<Self> {
        match self {
            Self::LandsManaCasting => None,
            Self::CombatBlockingKeywords => Some(Self::LandsManaCasting),
            Self::InstantSpeedStack => Some(Self::CombatBlockingKeywords),
            Self::CommanderCommandZone => Some(Self::InstantSpeedStack),
            Self::DeckbuildingImportsRule0 => Some(Self::CommanderCommandZone),
        }
    }
}

impl fmt::Display for TutorialChapterId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.title())
    }
}

/// Spoiler-safe Astral Express guide delivering dry onboarding commentary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NarratorPersona {
    /// Archivist offering crisp, rules-accurate tactical notes.
    DanHeng,
    /// Navigator offering warm, steady big-picture coaching.
    Himeko,
    /// Trailblazer offering deadpan, grounded one-liners.
    Stelle,
}

impl NarratorPersona {
    /// Display name shown on the coach nameplate.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::DanHeng => "Dan Heng",
            Self::Himeko => "Himeko",
            Self::Stelle => "Stelle",
        }
    }

    /// Spoiler-safe role descriptor.
    #[must_use]
    pub const fn role(self) -> &'static str {
        match self {
            Self::DanHeng => "Express Archivist",
            Self::Himeko => "Express Navigator",
            Self::Stelle => "Trailblazer",
        }
    }
}

impl fmt::Display for NarratorPersona {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Pointer arrow direction anchored to a [`SpotlightHighlight`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrowDirection {
    /// Arrow points upward toward a target above the callout.
    Up,
    /// Arrow points downward toward a target below the callout.
    Down,
    /// Arrow points left toward a target beside the callout.
    Left,
    /// Arrow points right toward a target beside the callout.
    Right,
    /// Centered ring highlight without an offset arrow.
    Center,
}

/// Animation pulse cadence signaling urgency for a [`SpotlightHighlight`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PulseHint {
    /// Soft steady glow for passive inspection.
    Gentle,
    /// Medium ring pulse for recommended next actions.
    Attention,
    /// Crisp double pulse pointing to the exact clickable control.
    ExactClick,
    /// Bright urgent halo during mistake recovery (e.g. Undo button).
    Recovery,
}

/// Hand-holding spotlight directive pointing the UI to the EXACT control to click next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotlightHighlight {
    /// Exact widget identifier in the client HUD / board / modal layer.
    pub target_widget_id: String,
    /// Direction the visual coach arrow should point toward the widget.
    pub arrow_direction: ArrowDirection,
    /// Animation pulse style matching how strongly the UI should draw focus.
    pub pulse_hint: PulseHint,
}

impl SpotlightHighlight {
    /// Constructs a new spotlight highlight directive.
    #[must_use]
    pub fn new(
        target_widget_id: impl Into<String>,
        arrow_direction: ArrowDirection,
        pulse_hint: PulseHint,
    ) -> Self {
        Self {
            target_widget_id: target_widget_id.into(),
            arrow_direction,
            pulse_hint,
        }
    }
}

/// 3-tier adaptive hint escalation ladder (`Nudge -> Specific -> ShowExactClick`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum HintTier {
    /// Tier 1: Light directional nudge toward the current goal.
    #[default]
    Nudge,
    /// Tier 2: Specific card, keyword, or rule explanation.
    Specific,
    /// Tier 3: Exact UI control click instruction paired with `PulseHint::ExactClick`.
    ShowExactClick,
}

impl HintTier {
    /// All three tiers ordered from lightest nudge to exact click instruction.
    pub const ALL: [Self; 3] = [Self::Nudge, Self::Specific, Self::ShowExactClick];

    /// Escalates one tier up, clamping at [`HintTier::ShowExactClick`].
    #[must_use]
    pub const fn escalate(self) -> Self {
        match self {
            Self::Nudge => Self::Specific,
            Self::Specific | Self::ShowExactClick => Self::ShowExactClick,
        }
    }

    /// Zero-based tier ordinal (`0..=2`).
    #[must_use]
    pub const fn ordinal(self) -> u8 {
        match self {
            Self::Nudge => 0,
            Self::Specific => 1,
            Self::ShowExactClick => 2,
        }
    }

    /// Stable snake_case label.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Nudge => "nudge",
            Self::Specific => "specific",
            Self::ShowExactClick => "show_exact_click",
        }
    }

    /// Human-readable label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Nudge => "Nudge",
            Self::Specific => "Specific",
            Self::ShowExactClick => "Show Exact Click",
        }
    }
}

impl fmt::Display for HintTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Structured adaptive hint emitted when a player asks for help or pauses on a mistake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HintPayload {
    /// Escalation tier of this hint.
    pub tier: HintTier,
    /// Coach text for this tier.
    pub text: String,
    /// Spotlight directive accompanying this hint.
    pub spotlight: SpotlightHighlight,
    /// Optional MTG Comprehensive Rules citation.
    pub cr_reference: Option<String>,
}

/// Simplified tutorial turn phase or onboarding screen mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TutorialPhase {
    /// First main phase.
    Main1,
    /// Declare attackers step.
    CombatDeclareAttackers,
    /// Declare blockers step.
    CombatDeclareBlockers,
    /// Combat damage resolution step.
    CombatDamage,
    /// End of turn / priority pass step.
    EndStep,
    /// Scripted opponent turn executing between player actions.
    OpponentTurn,
    /// Stack priority window while opponent spell is pending.
    StackResponse,
    /// Command-zone replacement choice prompt (CR 903.9a).
    CommandZoneChoice,
    /// Deckbuilder import & validation screen.
    Deckbuilder,
    /// Pre-game Lobby Admin Rule-0 override dialog.
    LobbyRule0,
}

/// Lightweight card representation displayed on the guided tutorial board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorialCardRef {
    /// Unique instance id referenced by player commands and widget spotlights.
    pub instance_id: String,
    /// Card display name.
    pub name: String,
    /// Printed mana cost (or empty string for lands).
    pub mana_cost: String,
    /// Card zone classification (`land`, `creature`, `instant`, `artifact`, `commander`).
    pub card_kind: String,
    /// Optional power for creatures.
    pub power: Option<i32>,
    /// Optional toughness for creatures.
    pub toughness: Option<i32>,
    /// Keyword abilities displayed as badges (`Flying`, `Reach`, `Trample`, `Deathtouch`, etc.).
    pub keywords: Vec<String>,
    /// Color identity pips (`W`, `U`, `B`, `R`, `G`).
    pub color_identity: Vec<String>,
}

/// Single entry on the LIFO stack during Chapter 3 (and scripted spells elsewhere).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackEntry {
    /// Unique stack object identifier.
    pub id: String,
    /// Spell name shown on the stack rail.
    pub spell_name: String,
    /// Controller label (`"player"` or `"opponent"`).
    pub controller: String,
    /// Current target widget/card id, if any.
    pub target: Option<String>,
    /// Resolution status (`"pending"`, `"countered"`, `"fizzled"`, `"resolved"`).
    pub status: String,
}

/// Lethal combat math preview surfaced by the hand-holding combat overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LethalPreview {
    /// Attacking creature id.
    pub attacker_id: String,
    /// Blocking creature id, if blocked.
    pub blocker_id: Option<String>,
    /// Attacker total combat power.
    pub attacker_power: i32,
    /// Blocker toughness, if blocked.
    pub blocker_toughness: Option<i32>,
    /// Excess damage carried over to the defending player via Trample.
    pub excess_trample_damage: i32,
    /// Life gained by the controller via Lifelink.
    pub life_gained_from_lifelink: i32,
    /// Cumulative commander damage applied if this attacker connects.
    pub projected_commander_damage: i32,
    /// Outcome summary flag (`"attacker_survives_blocker_dies"`, `"mutual_death"`, `"deathtouch_kills_attacker"`, `"unblocked_lethal"`).
    pub outcome_tag: String,
}

/// Category of deck validation issue taught in Chapter 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckIssueKind {
    /// Card color identity falls outside the Commander's color identity (CR 903.5c).
    ColorIdentityViolation,
    /// Card appears on the format banlist.
    BanlistViolation,
    /// Duplicate non-basic card violates singleton rule (CR 903.5b).
    SingletonViolation,
    /// Card requires pre-game Lobby Admin Rule-0 approval.
    Rule0ApprovalNeeded,
}

/// Validation finding shown in Chapter 5's deckbuilder checklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckValidationIssue {
    /// Offending card name.
    pub card_name: String,
    /// Plain-language explanation of the issue.
    pub reason: String,
    /// Classification of violation.
    pub kind: DeckIssueKind,
    /// Whether the player has resolved or Rule-0 approved this issue.
    pub resolved: bool,
}

/// Complete live snapshot of the tutorial table / stack / deckbuilder state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSnapshot {
    /// Current turn counter inside the chapter.
    pub turn: u32,
    /// Current UI/rules phase.
    pub phase: TutorialPhase,
    /// Active player (`"player"` or `"opponent"`).
    pub active_player: String,
    /// Player life total (20 in 1v1 chapters, 40 in Commander chapter).
    pub player_life: i32,
    /// Opponent life total.
    pub opponent_life: i32,
    /// Floating mana available in the player's pool.
    pub player_mana_available: u32,
    /// Whether the player has already used their once-per-turn land drop.
    pub player_land_dropped: bool,
    /// Cards currently in the player's hand.
    pub hand: Vec<TutorialCardRef>,
    /// Permanents on the player's battlefield.
    pub player_battlefield: Vec<TutorialCardRef>,
    /// Permanents on the opponent's battlefield.
    pub opponent_battlefield: Vec<TutorialCardRef>,
    /// Names of cards in the player's graveyard.
    pub graveyard: Vec<String>,
    /// Cards currently sitting in the Command Zone.
    pub command_zone: Vec<TutorialCardRef>,
    /// Current extra generic mana tax for casting the Commander (`0, 2, 4, ...`).
    pub commander_tax: u32,
    /// Cumulative combat damage dealt to the opponent by the player's Commander.
    pub commander_damage_dealt: i32,
    /// LIFO stack ordered bottom-to-top (last element resolves first).
    pub stack: Vec<StackEntry>,
    /// Instance ids of currently tapped permanents.
    pub tapped_ids: Vec<String>,
    /// Last inspected lethal combat preview, if any.
    pub combat_preview: Option<LethalPreview>,
    /// Name or detected format label of the imported decklist in Chapter 5.
    pub imported_deck_format: Option<String>,
    /// Total card count parsed from the imported decklist in Chapter 5.
    pub imported_card_count: usize,
    /// Current deck validation issues in Chapter 5.
    pub deck_issues: Vec<DeckValidationIssue>,
    /// Whether Lobby Admin Rule-0 override is active.
    pub rule0_override_enabled: bool,
    /// Table agreement note recorded with the Rule-0 override.
    pub rule0_note: Option<String>,
    /// Commander color identity active in Chapters 4 & 5.
    pub commander_color_identity: Vec<String>,
}

/// Coach speech bubble delivered by Dan Heng, Himeko, or Stelle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachMessage {
    /// Astral Express narrator delivering the line.
    pub speaker: NarratorPersona,
    /// Short headline shown in the coach card header.
    pub headline: String,
    /// Concise body guidance or dry commentary.
    pub body: String,
    /// Optional MTG Comprehensive Rules citation.
    pub cr_reference: Option<String>,
    /// Whether this message is a mistake-recovery pause banner.
    pub is_mistake_pause: bool,
}

/// Deterministic scripted opponent action executed between player steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptedOpponentEvent {
    /// Turn number on which the opponent acted.
    pub turn: u32,
    /// Plain-language event log description.
    pub description: String,
    /// Machine-readable event category.
    pub action_kind: String,
    /// Spell placed on the stack by this event, if any.
    pub stack_spell: Option<String>,
    /// Life loss dealt to the player by this event (0 if none).
    pub damage_dealt: i32,
}

/// Player step commands accepted by [`crate::InteractiveTutorialEngine`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlayerStepCommand {
    /// Play a land card from hand.
    PlayLand { card_id: String },
    /// Tap a land or mana artifact on the battlefield to add mana.
    TapManaSource { card_id: String },
    /// Cast a spell from hand or from the Command Zone.
    CastSpell {
        card_id: String,
        target: Option<String>,
    },
    /// Pass the current turn to the opponent.
    PassTurn,
    /// Pass priority on the stack or during a step.
    PassPriority,
    /// Inspect the lethal combat math overlay for an attacker/blocker pair.
    InspectCombatPreview {
        attacker_id: String,
        blocker_id: Option<String>,
    },
    /// Declare one or more attacking creatures.
    DeclareAttackers { attacker_ids: Vec<String> },
    /// Assign a blocking creature against an incoming attacker.
    AssignBlocker {
        blocker_id: String,
        attacker_id: String,
    },
    /// Proceed through combat damage resolution.
    ResolveCombatDamage,
    /// Cast an Instant from hand in response to a spell on the stack.
    CastInstantResponse {
        card_id: String,
        target_stack_id: String,
    },
    /// Resolve the topmost item currently on the LIFO stack.
    ResolveTopOfStack,
    /// Answer the CR 903.9a command-zone replacement choice prompt.
    ChooseCommandZoneReplacement { return_to_command_zone: bool },
    /// Import a raw decklist string (parsed via `ef-decklist-import`).
    ImportDecklist { raw_text: String },
    /// Replace an offending card in the imported decklist.
    ReplaceDeckCard { old_card: String, new_card: String },
    /// Remove a banned or unwanted card from the imported decklist.
    RemoveDeckCard { card_name: String },
    /// Enable the Lobby Admin Rule-0 override with a pre-game table note.
    EnableRule0Override { note: String },
    /// Verify the deck is legal and ready for play.
    VerifyDeckReady,
    /// Acknowledge a rules briefing step and proceed.
    AcknowledgeStep,
    /// Mistake-forgiving undo: rewind cleanly with zero penalty.
    UndoLastStep,
    /// Request the next escalating adaptive hint tier (`Nudge -> Specific -> ShowExactClick`).
    RequestHint,
}

/// Outcome returned after executing a [`PlayerStepCommand`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum StepOutcome {
    /// Step succeeded and the tutorial advanced (or completed the chapter).
    Advanced {
        step_index: usize,
        total_steps: usize,
        step_id: String,
        message: CoachMessage,
        opponent_events: Vec<ScriptedOpponentEvent>,
        chapter_completed: bool,
        next_chapter_unlocked: Option<TutorialChapterId>,
    },
    /// Player made a suboptimal or wrong move; paused gently with Undo + escalating hint.
    MistakePaused {
        mistake_kind: String,
        explanation: String,
        speaker: NarratorPersona,
        current_hint_tier: HintTier,
        hint: HintPayload,
        undo_available: bool,
        undo_widget_id: String,
    },
    /// Rewound the last step or mistake pause cleanly.
    Undone {
        restored_step_index: usize,
        message: String,
    },
    /// Issued an adaptive hint for the current step.
    HintIssued {
        hint: HintPayload,
        total_hints_used_in_chapter: u32,
    },
    /// Updated the lethal combat preview overlay without penalizing the player.
    PreviewUpdated {
        preview: LethalPreview,
        coach_note: String,
    },
    /// Command had no effect on the current step (non-punitive).
    NoOp { reason: String },
}

/// Errors returned by the interactive tutorial engine.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TutorialError {
    /// Attempted to enter a chapter that has not been unlocked yet.
    #[error("tutorial chapter `{0}` is locked; complete the previous chapter first")]
    ChapterLocked(TutorialChapterId),
    /// Attempted an action that requires an active chapter session.
    #[error("no tutorial chapter is currently active")]
    NoActiveChapter,
    /// Attempted to undo when no checkpoint exists on the undo stack.
    #[error("no step available to undo")]
    NothingToUndo,
    /// Save JSON serialization or deserialization failed.
    #[error("tutorial save serialization error: {0}")]
    Serialization(String),
}

/// Chapter picker summary row returned by [`crate::InteractiveTutorialEngine::available_chapters`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterSummary {
    /// Chapter identifier.
    pub id: TutorialChapterId,
    /// One-based chapter number (`1..=5`).
    pub number: u8,
    /// Chapter title.
    pub title: String,
    /// Chapter subtitle.
    pub subtitle: String,
    /// Primary Astral Express narrator.
    pub narrator: NarratorPersona,
    /// Number of guided steps inside this chapter.
    pub step_count: usize,
    /// Whether this chapter can currently be started or replayed.
    pub unlocked: bool,
    /// Whether this chapter has been completed at least once.
    pub completed: bool,
    /// Number of times completed (tracks replay mastery).
    pub completions: u32,
}

/// Per-chapter telemetry and completion metrics stored inside [`TutorialProgressSave`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterProgressRecord {
    /// Chapter id.
    pub chapter: TutorialChapterId,
    /// Whether the player has unlocked this chapter.
    pub unlocked: bool,
    /// Whether the player has completed this chapter at least once.
    pub completed: bool,
    /// Total completions (supports replay counting).
    pub completions: u32,
    /// Total adaptive hints requested in this chapter.
    pub hints_used: u32,
    /// Total mistake pauses encountered in this chapter.
    pub mistakes_made: u32,
    /// Total undo recoveries performed in this chapter.
    pub undos_used: u32,
}

impl ChapterProgressRecord {
    /// Creates a fresh progress record for the given chapter.
    #[must_use]
    pub const fn new(chapter: TutorialChapterId, unlocked: bool) -> Self {
        Self {
            chapter,
            unlocked,
            completed: false,
            completions: 0,
            hints_used: 0,
            mistakes_made: 0,
            undos_used: 0,
        }
    }
}

/// Persistent onboarding save state supporting JSON round-trip, skip, resume, and replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorialProgressSave {
    /// Save schema version for forward compatibility.
    pub schema_version: u32,
    /// Ordered list of unlocked chapters.
    pub unlocked_chapters: Vec<TutorialChapterId>,
    /// Ordered list of completed chapters.
    pub completed_chapters: Vec<TutorialChapterId>,
    /// Lifetime count of adaptive hints used across all chapters.
    pub hints_used_total: u32,
    /// Lifetime count of mistake pauses triggered.
    pub mistakes_total: u32,
    /// Lifetime count of zero-penalty undos executed.
    pub undos_total: u32,
    /// Player opted to skip the onboarding tutorial (can still resume anytime).
    pub skip_tutorial: bool,
    /// Currently active chapter, if resuming mid-lesson.
    pub active_chapter: Option<TutorialChapterId>,
    /// Step index within `active_chapter` to resume from.
    pub active_step_index: usize,
    /// Deterministic map keyed by `TutorialChapterId::slug()`.
    pub records: BTreeMap<String, ChapterProgressRecord>,
}

impl Default for TutorialProgressSave {
    fn default() -> Self {
        Self::new()
    }
}

impl TutorialProgressSave {
    /// Current save format version.
    pub const SCHEMA_VERSION: u32 = 1;

    /// Creates a brand-new progress save with only Chapter 1 unlocked.
    #[must_use]
    pub fn new() -> Self {
        let mut records = BTreeMap::new();
        for chapter in TutorialChapterId::ALL {
            let unlocked = chapter == TutorialChapterId::LandsManaCasting;
            records.insert(
                chapter.slug().to_owned(),
                ChapterProgressRecord::new(chapter, unlocked),
            );
        }
        Self {
            schema_version: Self::SCHEMA_VERSION,
            unlocked_chapters: vec![TutorialChapterId::LandsManaCasting],
            completed_chapters: Vec::new(),
            hints_used_total: 0,
            mistakes_total: 0,
            undos_total: 0,
            skip_tutorial: false,
            active_chapter: None,
            active_step_index: 0,
            records,
        }
    }

    /// Returns `true` if `chapter` is unlocked and playable (or replayable).
    #[must_use]
    pub fn is_chapter_unlocked(&self, chapter: TutorialChapterId) -> bool {
        self.unlocked_chapters.contains(&chapter)
    }

    /// Returns `true` if `chapter` has been completed at least once.
    #[must_use]
    pub fn is_chapter_completed(&self, chapter: TutorialChapterId) -> bool {
        self.completed_chapters.contains(&chapter)
    }

    /// Returns `true` when all five tutorial chapters have been completed.
    #[must_use]
    pub fn all_completed(&self) -> bool {
        self.completed_chapters.len() == TutorialChapterId::ALL.len()
    }

    /// Returns completion percentage as an integer `0..=100`.
    #[must_use]
    pub fn completion_percent(&self) -> u8 {
        ((self.completed_chapters.len() * 100) / TutorialChapterId::ALL.len()) as u8
    }

    /// Unlocks a chapter idempotently in deterministic progression order.
    pub fn unlock(&mut self, chapter: TutorialChapterId) {
        if !self.unlocked_chapters.contains(&chapter) {
            self.unlocked_chapters.push(chapter);
            self.unlocked_chapters.sort();
        }
        if let Some(rec) = self.records.get_mut(chapter.slug()) {
            rec.unlocked = true;
        }
    }

    /// Marks a chapter completed, increments its replay counter, and unlocks the next chapter.
    pub fn mark_completed(&mut self, chapter: TutorialChapterId) -> Option<TutorialChapterId> {
        if !self.completed_chapters.contains(&chapter) {
            self.completed_chapters.push(chapter);
            self.completed_chapters.sort();
        }
        if let Some(rec) = self.records.get_mut(chapter.slug()) {
            rec.unlocked = true;
            rec.completed = true;
            rec.completions = rec.completions.saturating_add(1);
        }
        if let Some(next) = chapter.next() {
            let was_unlocked = self.is_chapter_unlocked(next);
            self.unlock(next);
            if !was_unlocked {
                return Some(next);
            }
        }
        None
    }

    /// Serializes this save state to deterministic pretty JSON.
    pub fn to_json(&self) -> Result<String, TutorialError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| TutorialError::Serialization(err.to_string()))
    }

    /// Deserializes a save state from JSON.
    pub fn from_json(json: &str) -> Result<Self, TutorialError> {
        serde_json::from_str(json).map_err(|err| TutorialError::Serialization(err.to_string()))
    }
}

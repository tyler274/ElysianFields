//! Typed player actions, legality explanations, deterministic simulation engine, and rewind checkpoints.
//!
//! Wraps the G0 [`GameState`] inside [`SimulationState`] without modifying any G0 public
//! types or signatures. Every illegal action yields a structured [`IllegalityReason`]
//! with both a friendly plain-language hint and an exact Comprehensive Rules citation.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::combat::{
    AttackValidationError, AttackerDeclaration, BlockValidationError, BlockerDeclaration,
    CombatCreature, CombatResolutionSummary, CommanderStatus, KeywordAbility, SummoningSickness,
    resolve_combat_damage, validate_attackers, validate_blockers,
};
use crate::ids::{AbilityId, CardDefId, ObjectId, PlayerId, ZoneId};
use crate::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, EffectiveCharacteristics,
    evaluate_layers,
};
use crate::mana::{
    Color, ColorIdentity, ComputedTotalCost, CostPaymentChoices, CostPipelineSpec, ManaCost,
    ManaError, ManaPool, ManaSpendFilter, ManaSymbol, ManaUnit, compute_total_cost_cr601_2f,
};
use crate::stack::{
    AsThoughCastMetadata, SpellResolutionDestination, StackItem, StackItemKind,
    resolve_nonpermanent_zone,
};
use crate::state::{
    CounterKind, FormatRules, GameState, LossReason, PermanentState, PlayerStatus, SbaAction,
    TapState,
};
use crate::triggers::{
    PendingTrigger, ReplacementEffect, ReplacementEvent, ReplacementKind, ReplacementOutcome,
    ReplacementState, TriggeredEntry, apply_replacement, push_triggers_apnap,
};
use crate::turn::{BeginningStep, CombatStep, Phase, PriorityOutcome, TurnOrder, TurnOrderError};
use crate::zones::{ZoneContents, ZoneKind};

/// Target selected for a spell or activated ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionTarget {
    /// Targets a player.
    Player(PlayerId),
    /// Targets a permanent on the battlefield.
    Permanent(ObjectId),
    /// Targets an entry index on the stack (0 = bottom, `len - 1` = top).
    StackItem(usize),
}

/// Complete typed action surface submitted by players or bots to [`GameEngine`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameAction {
    /// Plays a land card from hand onto the battlefield (CR 305.2).
    PlayLand {
        /// Land card object ID in hand.
        object_id: ObjectId,
    },
    /// Taps a controlled permanent to produce colored mana (CR 605).
    TapForMana {
        /// Mana source permanent object ID.
        object_id: ObjectId,
        /// Color of mana to add to the pool.
        color: Color,
    },
    /// Casts a spell from hand or the command zone (CR 601.2, CR 903.8).
    CastSpell {
        /// Spell card object ID.
        object_id: ObjectId,
        /// Chosen targets for the spell.
        targets: Vec<ActionTarget>,
        /// Whether the spell is being cast from the command zone.
        from_command_zone: bool,
    },
    /// Activates an ability of a controlled permanent (CR 602.2).
    ActivateAbility {
        /// Source permanent object ID.
        source: ObjectId,
        /// Activated ability identifier on that permanent.
        ability_id: AbilityId,
        /// Chosen targets for the ability.
        targets: Vec<ActionTarget>,
    },
    /// Declares attacking creatures during the declare attackers step (CR 508.1).
    DeclareAttackers {
        /// List of attacker-to-defender declarations.
        declarations: Vec<AttackerDeclaration>,
    },
    /// Declares blocking creatures during the declare blockers step (CR 509.1).
    DeclareBlockers {
        /// List of blocker-to-attacker declarations.
        declarations: Vec<BlockerDeclaration>,
    },
    /// Passes priority to the next player in APNAP order (CR 117.3d).
    PassPriority,
    /// Resolves the top item on the LIFO stack (CR 405.5).
    ResolveTopOfStack,
    /// Concedes the game immediately (CR 104.3a).
    Concede,
}

/// Structured, explainable reasons why a [`GameAction`] cannot be performed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IllegalityReason {
    /// The game already ended or the acting player has lost.
    GameOver,
    /// Another player currently holds priority (or this step grants no priority).
    NotYourPriority,
    /// Sorcery-speed action attempted outside own main phase or with a non-empty stack.
    WrongPhaseForSorcerySpeed,
    /// Player already used their land drop(s) for this turn.
    LandDropAlreadyUsed,
    /// Player lacks the required mana to pay the cost.
    InsufficientMana {
        /// Unpaid generic mana remaining after accounting for pool total.
        missing_generic: u32,
        /// Unpaid colored mana broken down by color.
        missing_colored: BTreeMap<Color, u32>,
    },
    /// Creature has summoning sickness and lacks haste.
    SummoningSickness,
    /// Permanent is already tapped.
    AlreadyTapped,
    /// Creature has defender and cannot attack.
    HasDefender,
    /// One or more chosen targets are invalid for this spell or ability.
    InvalidTarget,
    /// Player can pay the base cost, but still owes additional commander tax.
    CommanderTaxRequired {
        /// Extra generic mana required by commander tax (CR 903.8).
        tax: u32,
    },
    /// Non-flying, non-reach creature attempted to block a flyer.
    InvalidBlockerFlying,
    /// Menace attacker was assigned only one blocker instead of two or more.
    MenaceRequiresTwoBlockers,
    /// Attempted to resolve the stack when it is empty.
    EmptyStack,
    /// Referenced object is not in the required zone.
    ObjectNotInZone,
    /// Player does not control the referenced object.
    NotController,
}

impl IllegalityReason {
    /// Returns a warm, clear explanation suitable for brand-new players.
    #[must_use]
    pub fn plain_language_hint(&self) -> String {
        match self {
            Self::GameOver => {
                "This match is already over, so no further actions can be taken.".to_owned()
            }
            Self::NotYourPriority => {
                "It is not your turn to act right now. Wait for your priority window to open."
                    .to_owned()
            }
            Self::WrongPhaseForSorcerySpeed => {
                "This can only be played on your own main phase when the stack is empty."
                    .to_owned()
            }
            Self::LandDropAlreadyUsed => {
                "You have already played your land for this turn. You can play another on your next turn."
                    .to_owned()
            }
            Self::InsufficientMana {
                missing_generic,
                missing_colored,
            } => {
                if missing_colored.is_empty() {
                    format!(
                        "You need {missing_generic} more mana of any color. Try tapping more lands first."
                    )
                } else {
                    let colors = missing_colored
                        .iter()
                        .map(|(color, amt)| format!("{amt} {}", color.code()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    if *missing_generic > 0 {
                        format!(
                            "You are short {colors} and {missing_generic} more generic mana. Tap matching mana sources first."
                        )
                    } else {
                        format!("You are short {colors} mana. Tap a matching mana source first.")
                    }
                }
            }
            Self::SummoningSickness => {
                "This creature just arrived this turn and needs to rest before attacking or tapping unless it has Haste."
                    .to_owned()
            }
            Self::AlreadyTapped => {
                "This permanent is already tapped. It will untap at the start of your next turn."
                    .to_owned()
            }
            Self::HasDefender => {
                "Creatures with Defender hold the line and can block, but they cannot attack."
                    .to_owned()
            }
            Self::InvalidTarget => {
                "Pick a valid target that matches what this spell or ability asks for.".to_owned()
            }
            Self::CommanderTaxRequired { tax } => {
                format!(
                    "You can afford the base cost, but casting your commander again adds +{tax} generic Commander Tax."
                )
            }
            Self::InvalidBlockerFlying => {
                "Only creatures with Flying or Reach can block an attacker with Flying.".to_owned()
            }
            Self::MenaceRequiresTwoBlockers => {
                "An attacker with Menace cannot be blocked alone \u{2014} assign at least two blockers."
                    .to_owned()
            }
            Self::EmptyStack => {
                "There are no spells or abilities waiting on the stack to resolve.".to_owned()
            }
            Self::ObjectNotInZone => {
                "That card is not in the right zone for this action right now.".to_owned()
            }
            Self::NotController => {
                "You can only use permanents and cards that you currently control.".to_owned()
            }
        }
    }

    /// Returns the matching Comprehensive Rules reference string.
    #[must_use]
    pub const fn cr_rule_ref(&self) -> &'static str {
        match self {
            Self::GameOver => "CR 104.2",
            Self::NotYourPriority => "CR 117.1",
            Self::WrongPhaseForSorcerySpeed => "CR 307.1",
            Self::LandDropAlreadyUsed => "CR 305.2",
            Self::InsufficientMana { .. } => "CR 601.2f",
            Self::SummoningSickness => "CR 302.6",
            Self::AlreadyTapped => "CR 508.1",
            Self::HasDefender => "CR 508.1c",
            Self::InvalidTarget => "CR 601.2c",
            Self::CommanderTaxRequired { .. } => "CR 903.8",
            Self::InvalidBlockerFlying => "CR 509.1b",
            Self::MenaceRequiresTwoBlockers => "CR 702.111b",
            Self::EmptyStack => "CR 405.5",
            Self::ObjectNotInZone => "CR 400.1",
            Self::NotController => "CR 108.4",
        }
    }
}

/// Legality verdict returned by [`GameEngine::explain_action_legality`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionLegality {
    /// Action may be executed immediately.
    Legal,
    /// Action is currently illegal for the structured reason.
    Illegal(IllegalityReason),
}

/// Human-friendly legal action descriptor emitted by [`GameEngine::legal_actions`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegalActionOption {
    /// Concrete action payload that can be passed directly to [`GameEngine::apply_action`].
    pub action: GameAction,
    /// Short player-facing label.
    pub label: String,
    /// Comprehensive Rules citation explaining why the action is allowed.
    pub cr_rule_ref: &'static str,
}

/// Timing restriction governing when a spell or ability may be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpellTiming {
    /// Castable during own main phase with an empty stack.
    #[default]
    Sorcery,
    /// Castable whenever the player has priority.
    Instant,
}

/// High-level card type classification used by the simulation engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    /// Land card (played via special action, does not use the stack).
    Land,
    /// Creature permanent spell.
    Creature,
    /// Instant spell.
    Instant,
    /// Sorcery spell.
    Sorcery,
    /// Artifact permanent spell.
    Artifact,
    /// Enchantment permanent spell.
    Enchantment,
    /// Planeswalker permanent spell.
    Planeswalker,
}

impl CardKind {
    /// Returns `true` if resolving this card puts a permanent onto the battlefield.
    #[must_use]
    pub const fn is_permanent(self) -> bool {
        !matches!(self, Self::Instant | Self::Sorcery)
    }
}

/// Target validation rule for a spell or activated ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TargetRequirement {
    /// Requires zero targets.
    #[default]
    None,
    /// Requires exactly one player target.
    AnyPlayer,
    /// Requires exactly one permanent target on the battlefield.
    AnyPermanent,
    /// Requires exactly one opponent player target.
    Opponent,
    /// Requires exactly one creature permanent on the battlefield.
    Creature,
    /// Requires exactly one item currently on the stack.
    StackItem,
}

/// Built-in deterministic resolution effect for simulation spells and abilities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbilityEffectKind {
    /// Draws `count` cards from controller's library (marks empty-library draw SBA if empty).
    DrawCards(u32),
    /// Deals `amount` damage to target player or permanent (routed through replacements).
    DealDamage(u32),
    /// Controller gains `amount` life.
    GainLife(u32),
    /// Destroys target permanent (commanders redirect to command zone via CR 903.9a).
    DestroyTarget,
    /// Adds one `+1/+1` counter to target permanent.
    AddPlusOneCounter,
    /// Custom named effect hook.
    Custom(String),
}

/// Definition of an activated ability attached to a card/permanent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivatedAbilityDef {
    /// Unique ability identifier.
    pub id: AbilityId,
    /// Display label.
    pub label: String,
    /// Mana cost required to activate.
    pub cost: ManaCost,
    /// Timing speed of activation.
    pub timing: SpellTiming,
    /// Target requirement.
    pub target_requirement: TargetRequirement,
    /// Resolution effect.
    pub effect: AbilityEffectKind,
}

/// Simulation metadata for a card instance across zones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectMetadata {
    /// Unique object ID.
    pub object_id: ObjectId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Display card name.
    pub name: String,
    /// Original owner.
    pub owner: PlayerId,
    /// Current controller.
    pub controller: PlayerId,
    /// High-level card kind.
    pub kind: CardKind,
    /// Spell casting timing.
    pub timing: SpellTiming,
    /// Printed mana cost.
    pub mana_cost: ManaCost,
    /// Colors this permanent can tap to add to mana pool.
    pub mana_production: Vec<Color>,
    /// Optional base `(power, toughness)` for creatures.
    pub power_toughness: Option<(i32, i32)>,
    /// Printed keyword abilities.
    pub keywords: BTreeSet<KeywordAbility>,
    /// Commander designation.
    pub commander_status: CommanderStatus,
    /// Target requirement for casting.
    pub target_requirement: TargetRequirement,
    /// Optional resolution effect for instants/sorceries.
    pub spell_effect: Option<AbilityEffectKind>,
    /// Activated abilities on this permanent.
    pub abilities: Vec<ActivatedAbilityDef>,
    /// Current summoning sickness state.
    pub summoning_sickness: SummoningSickness,
    /// Base type line tags for CR 613 evaluation.
    pub types: Vec<String>,
    /// Color identity mask.
    pub color_identity: ColorIdentity,
}

/// Payload stored alongside an entry on the LIFO [`Stack`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellStackPayload {
    /// Source object ID.
    pub source: ObjectId,
    /// Controller player ID.
    pub controller: PlayerId,
    /// Owner player ID (used when placing resolved instants/sorceries in graveyard).
    pub owner: PlayerId,
    /// Display name.
    pub name: String,
    /// Chosen targets.
    pub targets: Vec<ActionTarget>,
    /// Optional effect executed on resolution.
    pub effect: Option<AbilityEffectKind>,
    /// Permanent metadata when resolving a permanent spell.
    pub enters_as_permanent: Option<ObjectMetadata>,
}

/// Deterministic log entry recorded after applying a legal [`GameAction`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionRecord {
    /// Monotonic sequence number starting at 1.
    pub sequence: u64,
    /// Turn number when the action occurred.
    pub turn_number: u32,
    /// Phase/step when the action occurred.
    pub phase: Phase,
    /// Acting player.
    pub player: PlayerId,
    /// Executed action payload.
    pub action: GameAction,
    /// Concise human-readable description.
    pub summary: String,
}

/// Rich outcome returned by [`GameEngine::apply_action`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionResult {
    /// Recorded action log entry.
    pub record: ActionRecord,
    /// Any triggered abilities queued onto the stack in APNAP order.
    pub spawned_triggers: Vec<TriggeredEntry>,
    /// State-based actions evaluated after the action.
    pub sba_actions: Vec<SbaAction>,
    /// Replacement effects applied during resolution or SBAs.
    pub replacement_outcomes: Vec<ReplacementOutcome>,
    /// Combat damage summary when combat damage resolves automatically.
    pub combat_summary: Option<CombatResolutionSummary>,
    /// Winning player if only one active player remains.
    pub game_over_winner: Option<PlayerId>,
}

/// Complete serializable simulation state wrapping the G0 [`GameState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationState {
    /// Authoritative G0 game state.
    pub game: GameState,
    /// Simulation metadata indexed by [`ObjectId`].
    pub objects: BTreeMap<ObjectId, ObjectMetadata>,
    /// Land drops already played this turn per player.
    pub land_drops_used: BTreeMap<PlayerId, u32>,
    /// Allowed land drops per turn per player (defaults to 1).
    pub max_land_drops: BTreeMap<PlayerId, u32>,
    /// Active CR 613 continuous effects.
    pub continuous_effects: Vec<ContinuousEffect>,
    /// Active CR 614 replacement effects.
    pub replacements: Vec<ReplacementEffect>,
    /// Resolution payloads indexed by stack item [`ObjectId`].
    pub stack_payloads: BTreeMap<ObjectId, SpellStackPayload>,
    /// Attackers declared in the current combat phase.
    pub current_attackers: Vec<AttackerDeclaration>,
    /// Blockers declared in the current combat phase.
    pub current_blockers: Vec<BlockerDeclaration>,
    /// Triggered abilities waiting to be queued in APNAP order.
    pub pending_triggers: Vec<PendingTrigger>,
    /// Deterministic audit log of executed actions.
    pub action_log: Vec<ActionRecord>,
    /// Next stack item object ID counter.
    pub next_stack_item_id: u64,
    /// Next action log sequence counter.
    pub next_sequence: u64,
    /// Next CR 613 timestamp counter.
    pub next_timestamp: u64,
    /// Next replacement effect ID counter.
    pub next_replacement_id: u64,
    /// Active "as though" casting permissions (Flashback, top-of-library, Flash, any-color).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub as_though_permissions: Vec<AsThoughCastPermission>,
}

/// Grants an "as though" casting permission to a player for one card or all cards (CR 601.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsThoughCastPermission {
    /// Player granted the permission.
    pub player: PlayerId,
    /// Specific object ID this permission applies to (`None` applies to all matching objects).
    pub object_id: Option<ObjectId>,
    /// Allows casting from the player's graveyard (for example, Flashback).
    pub allow_from_graveyard: bool,
    /// Replaces putting a resolved non-permanent spell into the graveyard with exile.
    pub resolution_destination: SpellResolutionDestination,
    /// Allows casting the top card of the player's library.
    pub allow_from_top_of_library: bool,
    /// Overrides sorcery-speed timing to allow casting whenever the player has priority.
    pub allow_instant_speed: bool,
    /// Optional alternative mana cost (for example, a Flashback cost).
    pub alternative_cost: Option<ManaCost>,
    /// Mana spend filter granted by this permission.
    pub mana_spend_filter: ManaSpendFilter,
}

impl AsThoughCastPermission {
    /// Creates a Flashback permission for casting `object_id` from `player`'s graveyard
    /// with the exile replacement flag set (CR 702.34a).
    #[must_use]
    pub fn flashback(player: PlayerId, object_id: ObjectId, flashback_cost: ManaCost) -> Self {
        Self {
            player,
            object_id: Some(object_id),
            allow_from_graveyard: true,
            resolution_destination: SpellResolutionDestination::ExileInsteadOfGraveyard,
            allow_from_top_of_library: false,
            allow_instant_speed: false,
            alternative_cost: Some(flashback_cost),
            mana_spend_filter: ManaSpendFilter::Strict,
        }
    }

    /// Creates a permission allowing `player` to cast from the top of their library.
    #[must_use]
    pub fn cast_from_top_of_library(player: PlayerId, object_id: Option<ObjectId>) -> Self {
        Self {
            player,
            object_id,
            allow_from_graveyard: false,
            resolution_destination: SpellResolutionDestination::Default,
            allow_from_top_of_library: true,
            allow_instant_speed: false,
            alternative_cost: None,
            mana_spend_filter: ManaSpendFilter::Strict,
        }
    }

    /// Creates a Flash timing override allowing `player` to cast as though spells had Flash.
    #[must_use]
    pub fn instant_speed_override(player: PlayerId, object_id: Option<ObjectId>) -> Self {
        Self {
            player,
            object_id,
            allow_from_graveyard: false,
            resolution_destination: SpellResolutionDestination::Default,
            allow_from_top_of_library: false,
            allow_instant_speed: true,
            alternative_cost: None,
            mana_spend_filter: ManaSpendFilter::Strict,
        }
    }

    /// Creates a permission allowing `player` to spend mana as though it were any color.
    #[must_use]
    pub fn spend_mana_as_any_color(player: PlayerId, object_id: Option<ObjectId>) -> Self {
        Self {
            player,
            object_id,
            allow_from_graveyard: false,
            resolution_destination: SpellResolutionDestination::Default,
            allow_from_top_of_library: false,
            allow_instant_speed: false,
            alternative_cost: None,
            mana_spend_filter: ManaSpendFilter::AnyColor,
        }
    }
}

/// Aggregated "as though" casting permissions resolved for one player/object/zone cast attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EffectiveAsThough {
    /// Whether casting from the graveyard is permitted.
    pub allow_from_graveyard: bool,
    /// Whether the spell must be exiled instead of returning to the graveyard.
    pub resolution_destination: SpellResolutionDestination,
    /// Whether casting from the top of the library is permitted.
    pub allow_from_top_of_library: bool,
    /// Whether sorcery-speed timing is overridden by Flash/instant speed.
    pub allow_instant_speed: bool,
    /// Alternative cost supplied by a matching zone permission (for example, Flashback).
    pub alternative_cost: Option<ManaCost>,
    /// Effective mana spend filter.
    pub mana_spend_filter: ManaSpendFilter,
}

impl EffectiveAsThough {
    /// Returns `true` if this cast must be exiled instead of returning to the graveyard.
    #[must_use]
    pub const fn exile_instead_of_graveyard(&self) -> bool {
        matches!(
            self.resolution_destination,
            SpellResolutionDestination::ExileInsteadOfGraveyard
        )
    }
}

/// Optional per-cast CR 601.2f modifiers supplied alongside an [`ExtendedCastRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CastCostOverrides {
    /// Explicit alternative cost override (replaces base cost).
    pub alternative_cost: Option<ManaCost>,
    /// Mandatory additional mana costs.
    pub additional_costs: Vec<ManaCost>,
    /// Optional kicker/multikicker cost.
    pub kicker_cost: Option<ManaCost>,
    /// Generic cost increasers (for example, tax effects).
    pub cost_increasers: Vec<u32>,
    /// Generic cost reducers.
    pub cost_reducers_generic: Vec<u32>,
    /// Colored pip reducers.
    pub cost_reducers_colored: BTreeMap<Color, u32>,
    /// Optional minimum total mana floor (Trinisphere pattern).
    pub minimum_total_mana: Option<u32>,
    /// Optional explicit mana spend filter override.
    pub mana_spend_filter: Option<ManaSpendFilter>,
}

/// Extended spell-cast request supporting CR 601.2f costs and "as though" casting zones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtendedCastRequest {
    /// Spell card object ID.
    pub object_id: ObjectId,
    /// Chosen targets.
    pub targets: Vec<ActionTarget>,
    /// Zone from which the spell is being cast.
    pub from_zone: ZoneKind,
    /// Additional CR 601.2f cost modifiers for this cast.
    pub cost_overrides: CastCostOverrides,
    /// Variable, kicker, Convoke, Delve, Affinity, and Phyrexian payment choices.
    pub payment_choices: CostPaymentChoices,
}

/// LIFO rewind stack enabling safe misclick recovery in Story and Tutorial modes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CheckpointStack {
    snapshots: Vec<SimulationState>,
}

impl CheckpointStack {
    /// Creates an empty checkpoint stack.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            snapshots: Vec::new(),
        }
    }

    /// Saves a full snapshot of `state` as the newest rewind point.
    pub fn push_checkpoint(&mut self, state: &SimulationState) {
        self.snapshots.push(state.clone());
    }

    /// Pops and returns the most recently saved snapshot, if any.
    pub fn rewind_to_last_checkpoint(&mut self) -> Option<SimulationState> {
        self.snapshots.pop()
    }

    /// Clears all saved rewind checkpoints.
    pub fn clear_checkpoints(&mut self) {
        self.snapshots.clear();
    }

    /// Number of saved checkpoints available for rewind.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.snapshots.len()
    }
}

/// Stateful rules simulation engine exposing explainable legality checks and execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameEngine {
    /// Authoritative simulation state.
    pub state: SimulationState,
    /// Safe rewind checkpoints for Story and Tutorial modes.
    pub checkpoints: CheckpointStack,
}

impl GameEngine {
    /// Initializes a new simulation engine with all standard zones pre-allocated.
    pub fn new(format: FormatRules, players: Vec<PlayerId>) -> Result<Self, TurnOrderError> {
        let mut game = GameState::new_game(format, players.clone())?;
        let mut next_zone = 1u64;

        for kind in [
            ZoneKind::Battlefield,
            ZoneKind::Stack,
            ZoneKind::Exile,
            ZoneKind::Command,
        ] {
            let zone_id = ZoneId(next_zone);
            next_zone = next_zone.saturating_add(1);
            let _ = game
                .zones
                .insert(zone_id, ZoneContents::new(zone_id, kind, None));
        }

        let mut land_drops_used = BTreeMap::new();
        let mut max_land_drops = BTreeMap::new();
        for player in players {
            for kind in [ZoneKind::Library, ZoneKind::Hand, ZoneKind::Graveyard] {
                let zone_id = ZoneId(next_zone);
                next_zone = next_zone.saturating_add(1);
                let _ = game
                    .zones
                    .insert(zone_id, ZoneContents::new(zone_id, kind, Some(player)));
            }
            let _ = land_drops_used.insert(player, 0);
            let _ = max_land_drops.insert(player, 1);
        }

        let state = SimulationState {
            game,
            objects: BTreeMap::new(),
            land_drops_used,
            max_land_drops,
            continuous_effects: Vec::new(),
            replacements: Vec::new(),
            stack_payloads: BTreeMap::new(),
            current_attackers: Vec::new(),
            current_blockers: Vec::new(),
            pending_triggers: Vec::new(),
            action_log: Vec::new(),
            next_stack_item_id: 900_000,
            next_sequence: 1,
            next_timestamp: 1,
            next_replacement_id: 1,
            as_though_permissions: Vec::new(),
        };

        Ok(Self {
            state,
            checkpoints: CheckpointStack::new(),
        })
    }

    /// Saves a rewind checkpoint of the current simulation state.
    pub fn push_checkpoint(&mut self) {
        self.checkpoints.push_checkpoint(&self.state);
    }

    /// Restores the most recently saved checkpoint, returning `true` if one existed.
    pub fn rewind_to_last_checkpoint(&mut self) -> bool {
        if let Some(restored) = self.checkpoints.rewind_to_last_checkpoint() {
            self.state = restored;
            true
        } else {
            false
        }
    }

    /// Discards all saved rewind checkpoints.
    pub fn clear_checkpoints(&mut self) {
        self.checkpoints.clear_checkpoints();
    }

    /// Returns the number of saved rewind checkpoints.
    #[must_use]
    pub fn checkpoint_depth(&self) -> usize {
        self.checkpoints.depth()
    }

    /// Places a card into a zone and registers its metadata (and commander replacement if applicable).
    pub fn register_card_in_zone(
        &mut self,
        meta: ObjectMetadata,
        zone_kind: ZoneKind,
        zone_owner: Option<PlayerId>,
    ) {
        let object_id = meta.object_id;
        let is_commander = meta.commander_status == CommanderStatus::Commander;

        if zone_kind == ZoneKind::Battlefield {
            let (power, toughness) = meta.power_toughness.unwrap_or((0, 0));
            let _ = self.state.game.permanents.insert(
                object_id,
                PermanentState {
                    object_id,
                    card_def_id: meta.card_def_id.clone(),
                    controller: meta.controller,
                    owner: meta.owner,
                    tapped_state: TapState::Untapped,
                    counters: BTreeMap::new(),
                    power,
                    toughness,
                    marked_damage: 0,
                    is_creature: meta.kind == CardKind::Creature,
                },
            );
        }

        let _ = self.state.objects.insert(object_id, meta);
        if let Some(zone) = self.find_zone_mut(zone_kind, zone_owner) {
            zone.push_top(object_id);
        }

        if is_commander {
            self.ensure_commander_replacement(object_id);
        }
    }

    /// Registers a CR 613 continuous effect with a monotonically assigned timestamp.
    pub fn add_continuous_effect(&mut self, mut effect: ContinuousEffect) {
        effect.timestamp = self.state.next_timestamp;
        self.state.next_timestamp = self.state.next_timestamp.saturating_add(1);
        self.state.continuous_effects.push(effect);
    }

    /// Returns `true` if `object_id` is currently a creature on the battlefield (respecting Layer 4).
    #[must_use]
    pub fn is_effective_creature(&self, object_id: ObjectId) -> bool {
        let Some(perm) = self.state.game.permanents.get(&object_id) else {
            return false;
        };
        let Some(eff) = self.effective_characteristics(object_id) else {
            return false;
        };
        if eff.types.iter().any(|t| t.eq_ignore_ascii_case("Creature")) {
            return true;
        }
        let type_modified = self.state.continuous_effects.iter().any(|ce| {
            ce.target == object_id
                && matches!(
                    ce.effect,
                    EffectModification::RemoveType(_) | EffectModification::SetTypes(_)
                )
        });
        if type_modified {
            return false;
        }
        perm.is_creature
            && self
                .state
                .objects
                .get(&object_id)
                .is_some_and(|m| m.kind == CardKind::Creature)
    }

    /// Evaluates CR 613 effective characteristics for a permanent on the battlefield.
    #[must_use]
    pub fn effective_characteristics(
        &self,
        object_id: ObjectId,
    ) -> Option<EffectiveCharacteristics> {
        let perm = self.state.game.permanents.get(&object_id)?;
        let meta = self.state.objects.get(&object_id)?;
        let base = BaseCharacteristics {
            object_id,
            name: meta.name.clone(),
            controller: perm.controller,
            types: meta.types.clone(),
            colors: meta.color_identity,
            keywords: meta.keywords.clone(),
            power: perm.power,
            toughness: perm.toughness,
            counters: perm.counters.clone(),
            text_tags: Vec::new(),
        };
        Some(evaluate_layers(&base, &self.state.continuous_effects))
    }

    /// Returns the winning player if at most one active player remains.
    #[must_use]
    pub fn winner(&self) -> Option<PlayerId> {
        let active: Vec<PlayerId> = self
            .state
            .game
            .players
            .iter()
            .filter(|(_, p)| p.status == PlayerStatus::Active)
            .map(|(&id, _)| id)
            .collect();
        if active.len() == 1 {
            Some(active[0])
        } else {
            None
        }
    }

    /// Advances to the next CR 500-514 step/phase, handling untap, mana emptying,
    /// turn rollover, and combat damage execution.
    pub fn advance_phase(&mut self) -> Option<CombatResolutionSummary> {
        for player in self.state.game.players.values_mut() {
            player.mana_pool.empty_on_step_end();
        }

        let (next_phase, new_turn) = self.state.game.phase.next_step();
        self.state.game.phase = next_phase;

        if new_turn {
            let _ = self.state.game.turn_order.advance_turn();
            let active = self.state.game.turn_order.active_player();
            let _ = self.state.land_drops_used.insert(active, 0);
        }

        let active = self.state.game.turn_order.active_player();
        let mut combat_summary = None;

        match next_phase {
            Phase::Beginning(BeginningStep::Untap) => {
                for (obj_id, perm) in &mut self.state.game.permanents {
                    if perm.controller == active {
                        perm.tapped_state = TapState::Untapped;
                        if let Some(meta) = self.state.objects.get_mut(obj_id) {
                            meta.summoning_sickness = SummoningSickness::Ready;
                        }
                    }
                }
                self.state.game.priority.grant_to_active(active);
            }
            Phase::Combat(CombatStep::CombatDamage) => {
                if !self.state.current_attackers.is_empty() {
                    combat_summary = Some(self.execute_combat_damage());
                }
                self.state.game.priority.grant_to_active(active);
            }
            Phase::Combat(CombatStep::EndOfCombat) => {
                self.state.current_attackers.clear();
                self.state.current_blockers.clear();
                self.state.game.priority.grant_to_active(active);
            }
            Phase::Ending(crate::turn::EndingStep::Cleanup) => {
                for perm in self.state.game.permanents.values_mut() {
                    perm.marked_damage = 0;
                }
                self.state.game.priority.grant_to_active(active);
            }
            _ => {
                self.state.game.priority.grant_to_active(active);
            }
        }

        combat_summary
    }

    /// Explains whether `player` may legally execute `action` right now.
    #[must_use]
    pub fn explain_action_legality(&self, player: PlayerId, action: &GameAction) -> ActionLegality {
        if self.winner().is_some() {
            return ActionLegality::Illegal(IllegalityReason::GameOver);
        }
        let Some(player_state) = self.state.game.players.get(&player) else {
            return ActionLegality::Illegal(IllegalityReason::GameOver);
        };
        if player_state.status != PlayerStatus::Active {
            return ActionLegality::Illegal(IllegalityReason::GameOver);
        }

        if matches!(action, GameAction::Concede) {
            return ActionLegality::Legal;
        }

        if !matches!(action, GameAction::DeclareBlockers { .. })
            && self.state.game.priority.holder() != Some(player)
        {
            return ActionLegality::Illegal(IllegalityReason::NotYourPriority);
        }

        match action {
            GameAction::Concede => ActionLegality::Legal,
            GameAction::PassPriority => ActionLegality::Legal,
            GameAction::ResolveTopOfStack => {
                if self.state.game.stack.is_empty() {
                    ActionLegality::Illegal(IllegalityReason::EmptyStack)
                } else {
                    ActionLegality::Legal
                }
            }
            GameAction::PlayLand { object_id } => self.check_play_land(player, *object_id),
            GameAction::TapForMana { object_id, color } => {
                self.check_tap_for_mana(player, *object_id, *color)
            }
            GameAction::CastSpell {
                object_id,
                targets,
                from_command_zone,
            } => self.check_cast_spell(player, *object_id, targets, *from_command_zone),
            GameAction::ActivateAbility {
                source,
                ability_id,
                targets,
            } => self.check_activate_ability(player, *source, *ability_id, targets),
            GameAction::DeclareAttackers { declarations } => {
                self.check_declare_attackers(player, declarations)
            }
            GameAction::DeclareBlockers { declarations } => {
                self.check_declare_blockers(player, declarations)
            }
        }
    }

    /// Enumerates clean, human-labeled legal actions currently available to `player`.
    #[must_use]
    pub fn legal_actions(&self, player: PlayerId) -> Vec<LegalActionOption> {
        if self.winner().is_some() {
            return Vec::new();
        }
        let Some(pstate) = self.state.game.players.get(&player) else {
            return Vec::new();
        };
        if pstate.status != PlayerStatus::Active {
            return Vec::new();
        }

        let mut options = Vec::new();

        // Lands and spells in hand.
        if let Some(hand) = self.find_zone(ZoneKind::Hand, Some(player)) {
            for &obj_id in hand.objects() {
                let Some(meta) = self.state.objects.get(&obj_id) else {
                    continue;
                };
                if meta.kind == CardKind::Land {
                    let action = GameAction::PlayLand { object_id: obj_id };
                    if self.explain_action_legality(player, &action) == ActionLegality::Legal {
                        options.push(LegalActionOption {
                            action,
                            label: format!("Play land: {}", meta.name),
                            cr_rule_ref: "CR 305.2",
                        });
                    }
                } else if meta.target_requirement == TargetRequirement::None {
                    let action = GameAction::CastSpell {
                        object_id: obj_id,
                        targets: Vec::new(),
                        from_command_zone: false,
                    };
                    if self.explain_action_legality(player, &action) == ActionLegality::Legal {
                        options.push(LegalActionOption {
                            action,
                            label: format!("Cast {}", meta.name),
                            cr_rule_ref: "CR 601.2",
                        });
                    }
                } else {
                    for target in self.candidate_targets(player, meta.target_requirement) {
                        let action = GameAction::CastSpell {
                            object_id: obj_id,
                            targets: vec![target],
                            from_command_zone: false,
                        };
                        if self.explain_action_legality(player, &action) == ActionLegality::Legal {
                            options.push(LegalActionOption {
                                action,
                                label: format!("Cast {} ({})", meta.name, target_label(target)),
                                cr_rule_ref: "CR 601.2",
                            });
                        }
                    }
                }
            }
        }

        // Commanders castable from command zone.
        if let Some(cmd_zone) = self.find_zone(ZoneKind::Command, None) {
            for &obj_id in cmd_zone.objects() {
                let Some(meta) = self.state.objects.get(&obj_id) else {
                    continue;
                };
                if meta.owner != player {
                    continue;
                }
                let action = GameAction::CastSpell {
                    object_id: obj_id,
                    targets: Vec::new(),
                    from_command_zone: true,
                };
                if self.explain_action_legality(player, &action) == ActionLegality::Legal {
                    let tax = self.state.game.commander_tracker.commander_tax(obj_id);
                    let label = if tax > 0 {
                        format!("Cast Commander {} (+{tax} tax)", meta.name)
                    } else {
                        format!("Cast Commander {}", meta.name)
                    };
                    options.push(LegalActionOption {
                        action,
                        label,
                        cr_rule_ref: "CR 903.8",
                    });
                }
            }
        }

        // Mana tapping and activated abilities on controlled permanents.
        for (&obj_id, perm) in &self.state.game.permanents {
            if perm.controller != player {
                continue;
            }
            let Some(meta) = self.state.objects.get(&obj_id) else {
                continue;
            };
            for &color in &meta.mana_production {
                let action = GameAction::TapForMana {
                    object_id: obj_id,
                    color,
                };
                if self.explain_action_legality(player, &action) == ActionLegality::Legal {
                    options.push(LegalActionOption {
                        action,
                        label: format!("Tap {} for {}", meta.name, color.code()),
                        cr_rule_ref: "CR 605.1",
                    });
                }
            }
            for ability in &meta.abilities {
                if ability.target_requirement == TargetRequirement::None {
                    let action = GameAction::ActivateAbility {
                        source: obj_id,
                        ability_id: ability.id,
                        targets: Vec::new(),
                    };
                    if self.explain_action_legality(player, &action) == ActionLegality::Legal {
                        options.push(LegalActionOption {
                            action,
                            label: format!("{}: {}", meta.name, ability.label),
                            cr_rule_ref: "CR 602.2",
                        });
                    }
                }
            }
        }

        // Stack resolution and priority pass.
        if self.state.game.priority.holder() == Some(player) {
            if !self.state.game.stack.is_empty() {
                options.push(LegalActionOption {
                    action: GameAction::ResolveTopOfStack,
                    label: "Resolve top of stack".to_owned(),
                    cr_rule_ref: "CR 405.5",
                });
            }
            options.push(LegalActionOption {
                action: GameAction::PassPriority,
                label: "Pass priority".to_owned(),
                cr_rule_ref: "CR 117.3d",
            });
        }

        options.push(LegalActionOption {
            action: GameAction::Concede,
            label: "Concede".to_owned(),
            cr_rule_ref: "CR 104.3a",
        });

        options
    }

    /// Validates and executes `action` for `player`, returning an audited [`ActionResult`].
    pub fn apply_action(
        &mut self,
        player: PlayerId,
        action: GameAction,
    ) -> Result<ActionResult, IllegalityReason> {
        if let ActionLegality::Illegal(reason) = self.explain_action_legality(player, &action) {
            return Err(reason);
        }

        let mut spawned_triggers = Vec::new();
        let mut replacement_outcomes = Vec::new();
        let mut combat_summary = None;

        let summary = match &action {
            GameAction::PlayLand { object_id } => {
                let name = self.object_name(*object_id);
                let _ = self.move_object_between_zones(
                    *object_id,
                    ZoneKind::Hand,
                    Some(player),
                    ZoneKind::Battlefield,
                    None,
                );
                if let Some(meta) = self.state.objects.get_mut(object_id) {
                    meta.controller = player;
                    meta.summoning_sickness = SummoningSickness::Ready;
                    let _ = self.state.game.permanents.insert(
                        *object_id,
                        PermanentState {
                            object_id: *object_id,
                            card_def_id: meta.card_def_id.clone(),
                            controller: player,
                            owner: meta.owner,
                            tapped_state: TapState::Untapped,
                            counters: BTreeMap::new(),
                            power: 0,
                            toughness: 0,
                            marked_damage: 0,
                            is_creature: false,
                        },
                    );
                }
                let used = self.state.land_drops_used.entry(player).or_insert(0);
                *used = used.saturating_add(1);
                format!("{player} played land {name}")
            }
            GameAction::TapForMana { object_id, color } => {
                let name = self.object_name(*object_id);
                if let Some(perm) = self.state.game.permanents.get_mut(object_id) {
                    perm.tapped_state = TapState::Tapped;
                }
                if let Some(pstate) = self.state.game.players.get_mut(&player) {
                    pstate.mana_pool.add(ManaUnit::Colored(*color), 1);
                }
                format!("{player} tapped {name} for {}", color.code())
            }
            GameAction::CastSpell {
                object_id,
                targets,
                from_command_zone,
            } => {
                let meta = self
                    .state
                    .objects
                    .get(object_id)
                    .cloned()
                    .ok_or(IllegalityReason::ObjectNotInZone)?;
                let from_zone = if *from_command_zone {
                    ZoneKind::Command
                } else {
                    ZoneKind::Hand
                };
                let effective_as_though =
                    self.effective_as_though_for_cast(player, *object_id, from_zone);
                let mut effective_cost = meta.mana_cost.clone();
                if *from_command_zone {
                    let tax = self.state.game.commander_tracker.commander_tax(*object_id);
                    effective_cost = effective_cost.with_additional_generic(tax);
                }
                let auto_pay_policy = self.state.game.mana_auto_payment;
                if let Some(pstate) = self.state.game.players.get_mut(&player) {
                    pstate
                        .mana_pool
                        .spend_cost_with_policy(
                            &effective_cost,
                            auto_pay_policy,
                            effective_as_though.mana_spend_filter,
                        )
                        .map_err(|err| mana_error_to_illegality(&err))?;
                }
                if *from_command_zone {
                    let _ = self
                        .state
                        .game
                        .commander_tracker
                        .record_cast_from_command_zone(*object_id);
                    let _ = self.move_object_between_zones(
                        *object_id,
                        ZoneKind::Command,
                        None,
                        ZoneKind::Stack,
                        None,
                    );
                } else {
                    let _ = self.move_object_between_zones(
                        *object_id,
                        ZoneKind::Hand,
                        Some(player),
                        ZoneKind::Stack,
                        None,
                    );
                }
                let stack_item_id = self.alloc_stack_item_id();
                let mut permanent_meta = if meta.kind.is_permanent() {
                    let mut cloned = meta.clone();
                    cloned.controller = player;
                    cloned.summoning_sickness = SummoningSickness::Sick;
                    Some(cloned)
                } else {
                    None
                };
                if let Some(ref mut perm_meta) = permanent_meta
                    && perm_meta.commander_status == CommanderStatus::Commander
                {
                    self.ensure_commander_replacement(perm_meta.object_id);
                }
                let used_flash = meta.timing == SpellTiming::Sorcery
                    && effective_as_though.allow_instant_speed
                    && !self.is_sorcery_speed_window(player);
                let used_any_color =
                    effective_as_though.mana_spend_filter == ManaSpendFilter::AnyColor;
                let stack_item = StackItem {
                    id: stack_item_id,
                    kind: StackItemKind::Spell {
                        object_id: *object_id,
                        controller: player,
                        card_def_id: meta.card_def_id.clone(),
                    },
                };
                if used_flash || used_any_color || effective_as_though.exile_instead_of_graveyard()
                {
                    self.state.game.stack.push_with_metadata(
                        stack_item,
                        AsThoughCastMetadata {
                            source_zone: Some(from_zone),
                            exile_instead_of_graveyard: effective_as_though
                                .exile_instead_of_graveyard(),
                            used_flash_override: used_flash,
                            used_any_color_mana: used_any_color,
                        },
                    );
                } else {
                    self.state.game.stack.push(stack_item);
                }
                let _ = self.state.stack_payloads.insert(
                    stack_item_id,
                    SpellStackPayload {
                        source: *object_id,
                        controller: player,
                        owner: meta.owner,
                        name: meta.name.clone(),
                        targets: targets.clone(),
                        effect: meta.spell_effect.clone(),
                        enters_as_permanent: permanent_meta,
                    },
                );
                self.state.game.priority.record_action();
                if *from_command_zone {
                    format!("{player} cast commander {} from command zone", meta.name)
                } else {
                    format!("{player} cast {}", meta.name)
                }
            }
            GameAction::ActivateAbility {
                source,
                ability_id,
                targets,
            } => {
                let meta = self
                    .state
                    .objects
                    .get(source)
                    .cloned()
                    .ok_or(IllegalityReason::ObjectNotInZone)?;
                let ability = meta
                    .abilities
                    .iter()
                    .find(|ab| ab.id == *ability_id)
                    .cloned()
                    .ok_or(IllegalityReason::InvalidTarget)?;
                let auto_pay_policy = self.state.game.mana_auto_payment;
                if let Some(pstate) = self.state.game.players.get_mut(&player) {
                    pstate
                        .mana_pool
                        .spend_cost_with_policy(
                            &ability.cost,
                            auto_pay_policy,
                            ManaSpendFilter::Strict,
                        )
                        .map_err(|err| mana_error_to_illegality(&err))?;
                }
                let stack_item_id = self.alloc_stack_item_id();
                self.state.game.stack.push(StackItem {
                    id: stack_item_id,
                    kind: StackItemKind::ActivatedAbility {
                        source: *source,
                        controller: player,
                        ability_id: *ability_id,
                    },
                });
                let _ = self.state.stack_payloads.insert(
                    stack_item_id,
                    SpellStackPayload {
                        source: *source,
                        controller: player,
                        owner: meta.owner,
                        name: ability.label.clone(),
                        targets: targets.clone(),
                        effect: Some(ability.effect),
                        enters_as_permanent: None,
                    },
                );
                self.state.game.priority.record_action();
                format!("{player} activated {}: {}", meta.name, ability.label)
            }
            GameAction::DeclareAttackers { declarations } => {
                for decl in declarations {
                    if let Some(eff) = self.effective_characteristics(decl.attacker)
                        && !eff.keywords.contains(&KeywordAbility::Vigilance)
                        && let Some(perm) = self.state.game.permanents.get_mut(&decl.attacker)
                    {
                        perm.tapped_state = TapState::Tapped;
                    }
                }
                self.state.current_attackers.clone_from(declarations);
                self.state.game.priority.record_action();
                format!("{player} declared {} attacker(s)", declarations.len())
            }
            GameAction::DeclareBlockers { declarations } => {
                self.state
                    .current_blockers
                    .extend(declarations.iter().copied());
                self.state.game.priority.record_action();
                format!("{player} declared {} blocker(s)", declarations.len())
            }
            GameAction::PassPriority => {
                let apnap = self.state.game.turn_order.apnap_order();
                match self.state.game.priority.pass_priority(&apnap) {
                    PriorityOutcome::NextPlayer(next) => {
                        format!("{player} passed priority to {next}")
                    }
                    PriorityOutcome::ResolveTopOrAdvanceStep => {
                        if !self.state.game.stack.is_empty() {
                            let (resolved_msg, outcomes) = self.resolve_top_stack_item();
                            replacement_outcomes.extend(outcomes);
                            self.state
                                .game
                                .priority
                                .grant_to_active(self.state.game.turn_order.active_player());
                            format!("{player} passed priority; {resolved_msg}")
                        } else {
                            combat_summary = self.advance_phase();
                            format!(
                                "{player} passed priority; advanced to {:?}",
                                self.state.game.phase
                            )
                        }
                    }
                }
            }
            GameAction::ResolveTopOfStack => {
                let (resolved_msg, outcomes) = self.resolve_top_stack_item();
                replacement_outcomes.extend(outcomes);
                self.state
                    .game
                    .priority
                    .grant_to_active(self.state.game.turn_order.active_player());
                resolved_msg
            }
            GameAction::Concede => {
                self.execute_concede(player);
                format!("{player} conceded")
            }
        };

        // Queue any pending triggers in deterministic APNAP order.
        if !self.state.pending_triggers.is_empty() {
            let pending = std::mem::take(&mut self.state.pending_triggers);
            let active = self.state.game.turn_order.active_player();
            spawned_triggers = push_triggers_apnap(
                &mut self.state.game.stack,
                &self.state.game.turn_order,
                active,
                pending,
                &mut self.state.next_stack_item_id,
            );
        }

        let (sba_actions, sba_replacements) = self.run_sba_with_replacements();
        replacement_outcomes.extend(sba_replacements);

        let record = ActionRecord {
            sequence: self.state.next_sequence,
            turn_number: self.state.game.turn_order.turn_number(),
            phase: self.state.game.phase,
            player,
            action,
            summary,
        };
        self.state.next_sequence = self.state.next_sequence.saturating_add(1);
        self.state.action_log.push(record.clone());

        Ok(ActionResult {
            record,
            spawned_triggers,
            sba_actions,
            replacement_outcomes,
            combat_summary,
            game_over_winner: self.winner(),
        })
    }

    /// Runs SBAs and routes destroyed commanders through CR 903.9a command-zone replacement.
    pub fn run_sba_with_replacements(&mut self) -> (Vec<SbaAction>, Vec<ReplacementOutcome>) {
        let sbas = self.state.game.check_state_based_actions();
        let mut applied_sbas = Vec::new();
        let mut outcomes = Vec::new();
        let mut remaining_sbas = Vec::new();

        let mut losing_players = Vec::new();
        for sba in sbas {
            if let SbaAction::DestroyPermanent { object_id, .. } = sba {
                let Some(outcome) = self.destroy_creature_with_replacements(object_id) else {
                    continue;
                };
                outcomes.push(outcome);
                applied_sbas.push(sba);
            } else {
                if let SbaAction::PlayerLoses { player, reason } = sba {
                    losing_players.push((player, reason));
                }
                applied_sbas.push(sba);
                remaining_sbas.push(sba);
            }
        }

        if !losing_players.is_empty() {
            // Mark all simultaneous SBA losses before CR 800.4a cleanup and turn/priority handoff.
            let was_active_lost = losing_players
                .iter()
                .any(|(player, _)| self.state.game.turn_order.active_player() == *player);
            let held_priority_lost = losing_players
                .iter()
                .find(|(player, _)| self.state.game.priority.holder() == Some(*player))
                .map(|(player, _)| *player);
            for &(player, reason) in &losing_players {
                if let Some(pstate) = self.state.game.players.get_mut(&player) {
                    pstate.status = PlayerStatus::Lost(reason);
                }
                self.state.game.turn_order.mark_eliminated(player);
            }
            for &(player, _) in &losing_players {
                self.cleanup_eliminated_player_objects(player);
            }
            self.handoff_after_eliminations(was_active_lost, held_priority_lost);
        } else if !remaining_sbas.is_empty() {
            self.state.game.apply_sba(&remaining_sbas);
        }

        (applied_sbas, outcomes)
    }

    fn destroy_creature_with_replacements(
        &mut self,
        object_id: ObjectId,
    ) -> Option<ReplacementOutcome> {
        if !self.state.game.permanents.contains_key(&object_id) {
            return None;
        }
        let is_creature = self
            .state
            .objects
            .get(&object_id)
            .is_some_and(|m| m.kind == CardKind::Creature);
        if !is_creature {
            // CR 704.5f, CR 704.5g, and CR 704.5h apply only to creatures.
            return None;
        }
        let owner = self
            .state
            .objects
            .get(&object_id)
            .map_or(PlayerId(0), |m| m.owner);
        let commander_status = self
            .state
            .objects
            .get(&object_id)
            .map_or(CommanderStatus::Standard, |m| m.commander_status);
        let outcome = apply_replacement(
            ReplacementEvent::ZoneChange {
                object_id,
                commander_status,
                from: ZoneKind::Battlefield,
                to: ZoneKind::Graveyard,
            },
            &mut self.state.replacements,
        );
        let dest = match outcome {
            ReplacementOutcome::Replaced {
                resulting_event: ReplacementEvent::ZoneChange { to, .. },
                ..
            } => to,
            _ => ZoneKind::Graveyard,
        };
        let _ = self.state.game.permanents.remove(&object_id);
        let dest_owner = if dest == ZoneKind::Command {
            None
        } else {
            Some(owner)
        };
        let _ = self.move_object_between_zones(
            object_id,
            ZoneKind::Battlefield,
            None,
            dest,
            dest_owner,
        );
        Some(outcome)
    }

    /// Ensures a commander permanent carries the CR 903.9a command-zone replacement effect.
    pub fn ensure_commander_replacement(&mut self, commander_id: ObjectId) {
        let exists = self.state.replacements.iter().any(|eff| {
            eff.target == commander_id
                && eff.kind == ReplacementKind::CommanderDeathOrExileToCommandZone
        });
        if !exists {
            let id = self.state.next_replacement_id;
            self.state.next_replacement_id = self.state.next_replacement_id.saturating_add(1);
            self.state.replacements.push(ReplacementEffect {
                id,
                source: commander_id,
                target: commander_id,
                kind: ReplacementKind::CommanderDeathOrExileToCommandZone,
                state: ReplacementState::Active,
            });
        }
    }

    fn execute_combat_damage(&mut self) -> CombatResolutionSummary {
        let mut creatures = self.build_combat_creatures();

        let summary = resolve_combat_damage(
            &self.state.current_attackers,
            &self.state.current_blockers,
            &mut creatures,
            &mut self.state.game.players,
            &mut self.state.game.commander_tracker,
        );

        for (obj_id, c) in creatures {
            if let Some(perm) = self.state.game.permanents.get_mut(&obj_id) {
                perm.marked_damage = c.marked_damage;
            }
        }
        // CR 704.5h: combat damage summary includes deathtouch kills that marked_damage alone cannot represent.
        for &obj_id in &summary.creatures_to_destroy {
            let _ = self.destroy_creature_with_replacements(obj_id);
        }
        let _ = self.run_sba_with_replacements();
        summary
    }

    fn resolve_top_stack_item(&mut self) -> (String, Vec<ReplacementOutcome>) {
        let mut outcomes = Vec::new();
        let Some((item, stack_meta)) = self.state.game.stack.pop_with_metadata() else {
            return ("stack was empty".to_owned(), outcomes);
        };
        let exile_instead = stack_meta.is_some_and(|meta| meta.exile_instead_of_graveyard);
        let Some(payload) = self.state.stack_payloads.remove(&item.id) else {
            return (format!("resolved stack entry {}", item.id), outcomes);
        };

        if let Some(perm_meta) = payload.enters_as_permanent {
            let object_id = perm_meta.object_id;
            let (power, toughness) = perm_meta.power_toughness.unwrap_or((0, 0));
            let _ = self.move_object_between_zones(
                object_id,
                ZoneKind::Stack,
                None,
                ZoneKind::Battlefield,
                None,
            );
            let _ = self.state.game.permanents.insert(
                object_id,
                PermanentState {
                    object_id,
                    card_def_id: perm_meta.card_def_id.clone(),
                    controller: payload.controller,
                    owner: perm_meta.owner,
                    tapped_state: TapState::Untapped,
                    counters: BTreeMap::new(),
                    power,
                    toughness,
                    marked_damage: 0,
                    is_creature: perm_meta.kind == CardKind::Creature,
                },
            );
            let _ = self.state.objects.insert(object_id, perm_meta);
            return (
                format!("{} entered the battlefield", payload.name),
                outcomes,
            );
        }

        if let Some(effect) = payload.effect {
            match effect {
                AbilityEffectKind::DrawCards(count) => {
                    for _ in 0..count {
                        let drawn = self
                            .find_zone_mut(ZoneKind::Library, Some(payload.controller))
                            .and_then(ZoneContents::pop_top);
                        if let Some(card_id) = drawn {
                            if let Some(hand) =
                                self.find_zone_mut(ZoneKind::Hand, Some(payload.controller))
                            {
                                hand.push_top(card_id);
                            }
                        } else if let Some(pstate) =
                            self.state.game.players.get_mut(&payload.controller)
                        {
                            pstate.library_draw_state =
                                crate::state::LibraryDrawState::DrewFromEmpty;
                            break;
                        } else {
                            break;
                        }
                    }
                }
                AbilityEffectKind::GainLife(amount) => {
                    if let Some(pstate) = self.state.game.players.get_mut(&payload.controller) {
                        let gain = i32::try_from(amount).unwrap_or(i32::MAX);
                        pstate.life = pstate.life.saturating_add(gain);
                    }
                }
                AbilityEffectKind::DealDamage(amount) => {
                    if let Some(&target) = payload.targets.first() {
                        match target {
                            ActionTarget::Player(pid) => {
                                if let Some(pstate) = self.state.game.players.get_mut(&pid) {
                                    let loss = i32::try_from(amount).unwrap_or(i32::MAX);
                                    pstate.life = pstate.life.saturating_sub(loss);
                                }
                            }
                            ActionTarget::Permanent(obj_id) => {
                                let outcome = apply_replacement(
                                    ReplacementEvent::Damage {
                                        target: obj_id,
                                        amount,
                                    },
                                    &mut self.state.replacements,
                                );
                                let final_amount = match outcome {
                                    ReplacementOutcome::PreventedAll { .. } => 0,
                                    ReplacementOutcome::Replaced {
                                        resulting_event:
                                            ReplacementEvent::Damage { amount: amt, .. },
                                        ..
                                    } => amt,
                                    _ => amount,
                                };
                                outcomes.push(outcome);
                                if let Some(perm) = self.state.game.permanents.get_mut(&obj_id) {
                                    perm.marked_damage =
                                        perm.marked_damage.saturating_add(final_amount);
                                }
                            }
                            ActionTarget::StackItem(_) => {}
                        }
                    }
                }
                AbilityEffectKind::DestroyTarget => {
                    if let Some(&ActionTarget::Permanent(obj_id)) = payload.targets.first()
                        && self.state.game.permanents.contains_key(&obj_id)
                    {
                        let owner = self
                            .state
                            .objects
                            .get(&obj_id)
                            .map_or(PlayerId(0), |m| m.owner);
                        let commander_status = self
                            .state
                            .objects
                            .get(&obj_id)
                            .map_or(CommanderStatus::Standard, |m| m.commander_status);
                        let outcome = apply_replacement(
                            ReplacementEvent::ZoneChange {
                                object_id: obj_id,
                                commander_status,
                                from: ZoneKind::Battlefield,
                                to: ZoneKind::Graveyard,
                            },
                            &mut self.state.replacements,
                        );
                        let dest = match outcome {
                            ReplacementOutcome::Replaced {
                                resulting_event: ReplacementEvent::ZoneChange { to, .. },
                                ..
                            } => to,
                            _ => ZoneKind::Graveyard,
                        };
                        outcomes.push(outcome);
                        let _ = self.state.game.permanents.remove(&obj_id);
                        let dest_owner = if dest == ZoneKind::Command {
                            None
                        } else {
                            Some(owner)
                        };
                        let _ = self.move_object_between_zones(
                            obj_id,
                            ZoneKind::Battlefield,
                            None,
                            dest,
                            dest_owner,
                        );
                    }
                }
                AbilityEffectKind::AddPlusOneCounter => {
                    if let Some(&ActionTarget::Permanent(obj_id)) = payload.targets.first()
                        && let Some(perm) = self.state.game.permanents.get_mut(&obj_id)
                    {
                        let entry = perm
                            .counters
                            .entry(CounterKind::PlusOnePlusOne)
                            .or_insert(0);
                        *entry = entry.saturating_add(1);
                    }
                }
                AbilityEffectKind::Custom(_) => {}
            }
        }

        if matches!(item.kind, StackItemKind::Spell { .. }) {
            let dest_zone = resolve_nonpermanent_zone(exile_instead);
            let dest_owner = if dest_zone == ZoneKind::Exile {
                None
            } else {
                Some(payload.owner)
            };
            let _ = self.move_object_between_zones(
                payload.source,
                ZoneKind::Stack,
                None,
                dest_zone,
                dest_owner,
            );
        }

        if exile_instead && matches!(item.kind, StackItemKind::Spell { .. }) {
            (format!("resolved {} (exiled)", payload.name), outcomes)
        } else {
            (format!("resolved {}", payload.name), outcomes)
        }
    }

    fn check_play_land(&self, player: PlayerId, object_id: ObjectId) -> ActionLegality {
        let in_hand = self
            .find_zone(ZoneKind::Hand, Some(player))
            .is_some_and(|z| z.contains(object_id));
        if !in_hand {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        }
        let Some(meta) = self.state.objects.get(&object_id) else {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        };
        if meta.kind != CardKind::Land {
            return ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed);
        }
        if !self.is_sorcery_speed_window(player) {
            return ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed);
        }
        let used = self
            .state
            .land_drops_used
            .get(&player)
            .copied()
            .unwrap_or(0);
        let max = self.state.max_land_drops.get(&player).copied().unwrap_or(1);
        if used >= max {
            return ActionLegality::Illegal(IllegalityReason::LandDropAlreadyUsed);
        }
        ActionLegality::Legal
    }

    fn check_tap_for_mana(
        &self,
        player: PlayerId,
        object_id: ObjectId,
        color: Color,
    ) -> ActionLegality {
        let Some(perm) = self.state.game.permanents.get(&object_id) else {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        };
        if perm.controller != player {
            return ActionLegality::Illegal(IllegalityReason::NotController);
        }
        if perm.tapped_state == TapState::Tapped {
            return ActionLegality::Illegal(IllegalityReason::AlreadyTapped);
        }
        let Some(meta) = self.state.objects.get(&object_id) else {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        };
        if !meta.mana_production.contains(&color) {
            let mut missing_colored = BTreeMap::new();
            let _ = missing_colored.insert(color, 1);
            return ActionLegality::Illegal(IllegalityReason::InsufficientMana {
                missing_generic: 0,
                missing_colored,
            });
        }
        if meta.kind == CardKind::Creature
            && meta.summoning_sickness == SummoningSickness::Sick
            && !meta.keywords.contains(&KeywordAbility::Haste)
        {
            return ActionLegality::Illegal(IllegalityReason::SummoningSickness);
        }
        ActionLegality::Legal
    }

    fn check_cast_spell(
        &self,
        player: PlayerId,
        object_id: ObjectId,
        targets: &[ActionTarget],
        from_command_zone: bool,
    ) -> ActionLegality {
        let in_expected_zone = if from_command_zone {
            self.find_zone(ZoneKind::Command, None)
                .is_some_and(|z| z.contains(object_id))
        } else {
            self.find_zone(ZoneKind::Hand, Some(player))
                .is_some_and(|z| z.contains(object_id))
        };
        if !in_expected_zone {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        }

        let Some(meta) = self.state.objects.get(&object_id) else {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        };
        if from_command_zone && meta.owner != player {
            return ActionLegality::Illegal(IllegalityReason::NotController);
        }
        if meta.kind == CardKind::Land {
            return ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed);
        }
        let from_zone = if from_command_zone {
            ZoneKind::Command
        } else {
            ZoneKind::Hand
        };
        let effective = self.effective_as_though_for_cast(player, object_id, from_zone);
        if meta.timing == SpellTiming::Sorcery
            && !effective.allow_instant_speed
            && !self.is_sorcery_speed_window(player)
        {
            return ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed);
        }
        if !self.targets_are_valid(player, meta.target_requirement, targets) {
            return ActionLegality::Illegal(IllegalityReason::InvalidTarget);
        }

        let Some(pool) = self.state.game.players.get(&player).map(|p| p.mana_pool) else {
            return ActionLegality::Illegal(IllegalityReason::GameOver);
        };
        let tax = if from_command_zone {
            self.state.game.commander_tracker.commander_tax(object_id)
        } else {
            0
        };
        let total_cost = meta.mana_cost.with_additional_generic(tax);
        if pool.can_pay_with_filter(&total_cost, effective.mana_spend_filter) {
            return ActionLegality::Legal;
        }
        if from_command_zone
            && tax > 0
            && pool.can_pay_with_filter(&meta.mana_cost, effective.mana_spend_filter)
        {
            return ActionLegality::Illegal(IllegalityReason::CommanderTaxRequired { tax });
        }

        let (missing_generic, missing_colored) = compute_missing_mana(&pool, &total_cost);
        ActionLegality::Illegal(IllegalityReason::InsufficientMana {
            missing_generic,
            missing_colored,
        })
    }

    fn check_activate_ability(
        &self,
        player: PlayerId,
        source: ObjectId,
        ability_id: AbilityId,
        targets: &[ActionTarget],
    ) -> ActionLegality {
        let Some(perm) = self.state.game.permanents.get(&source) else {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        };
        if perm.controller != player {
            return ActionLegality::Illegal(IllegalityReason::NotController);
        }
        let Some(meta) = self.state.objects.get(&source) else {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        };
        let Some(ability) = meta.abilities.iter().find(|ab| ab.id == ability_id) else {
            return ActionLegality::Illegal(IllegalityReason::InvalidTarget);
        };
        if ability.timing == SpellTiming::Sorcery && !self.is_sorcery_speed_window(player) {
            return ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed);
        }
        if !self.targets_are_valid(player, ability.target_requirement, targets) {
            return ActionLegality::Illegal(IllegalityReason::InvalidTarget);
        }
        let Some(pool) = self.state.game.players.get(&player).map(|p| p.mana_pool) else {
            return ActionLegality::Illegal(IllegalityReason::GameOver);
        };
        if !pool.can_pay_with_filter(&ability.cost, ManaSpendFilter::Strict) {
            let (missing_generic, missing_colored) = compute_missing_mana(&pool, &ability.cost);
            return ActionLegality::Illegal(IllegalityReason::InsufficientMana {
                missing_generic,
                missing_colored,
            });
        }
        ActionLegality::Legal
    }

    fn check_declare_attackers(
        &self,
        player: PlayerId,
        declarations: &[AttackerDeclaration],
    ) -> ActionLegality {
        if self.state.game.turn_order.active_player() != player
            || self.state.game.phase != Phase::Combat(CombatStep::DeclareAttackers)
        {
            return ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed);
        }
        let creatures = self.build_combat_creatures();
        let valid_defenders: BTreeSet<PlayerId> = self
            .state
            .game
            .players
            .iter()
            .filter(|(pid, p)| **pid != player && p.status == PlayerStatus::Active)
            .map(|(&pid, _)| pid)
            .collect();
        match validate_attackers(player, declarations, &creatures, &valid_defenders) {
            Ok(()) => ActionLegality::Legal,
            Err(AttackValidationError::SummoningSickness(_)) => {
                ActionLegality::Illegal(IllegalityReason::SummoningSickness)
            }
            Err(AttackValidationError::HasDefender(_)) => {
                ActionLegality::Illegal(IllegalityReason::HasDefender)
            }
            Err(AttackValidationError::AlreadyTapped(_)) => {
                ActionLegality::Illegal(IllegalityReason::AlreadyTapped)
            }
            Err(AttackValidationError::NotController { .. }) => {
                ActionLegality::Illegal(IllegalityReason::NotController)
            }
            Err(AttackValidationError::UnknownAttacker(_)) => {
                ActionLegality::Illegal(IllegalityReason::ObjectNotInZone)
            }
            Err(
                AttackValidationError::DuplicateAttacker(_)
                | AttackValidationError::InvalidDefender(_),
            ) => ActionLegality::Illegal(IllegalityReason::InvalidTarget),
        }
    }

    fn check_declare_blockers(
        &self,
        player: PlayerId,
        declarations: &[BlockerDeclaration],
    ) -> ActionLegality {
        if self.state.game.phase != Phase::Combat(CombatStep::DeclareBlockers) {
            return ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed);
        }
        if self.state.game.turn_order.active_player() == player {
            return ActionLegality::Illegal(IllegalityReason::NotYourPriority);
        }
        if !self.state.current_attackers.is_empty()
            && !self
                .state
                .current_attackers
                .iter()
                .any(|decl| decl.defender == player)
        {
            return ActionLegality::Illegal(IllegalityReason::NotYourPriority);
        }
        if declarations.iter().any(|decl| {
            self.state
                .current_blockers
                .iter()
                .any(|existing| existing.blocker == decl.blocker)
        }) {
            return ActionLegality::Illegal(IllegalityReason::InvalidTarget);
        }
        let creatures = self.build_combat_creatures();
        match validate_blockers(
            player,
            &self.state.current_attackers,
            declarations,
            &creatures,
        ) {
            Ok(()) => ActionLegality::Legal,
            Err(BlockValidationError::FlyingCannotBeBlocked { .. }) => {
                ActionLegality::Illegal(IllegalityReason::InvalidBlockerFlying)
            }
            Err(BlockValidationError::MenaceRequiresTwoBlockers { .. }) => {
                ActionLegality::Illegal(IllegalityReason::MenaceRequiresTwoBlockers)
            }
            Err(BlockValidationError::AlreadyTapped(_)) => {
                ActionLegality::Illegal(IllegalityReason::AlreadyTapped)
            }
            Err(BlockValidationError::NotController { .. }) => {
                ActionLegality::Illegal(IllegalityReason::NotController)
            }
            Err(BlockValidationError::UnknownBlocker(_)) => {
                ActionLegality::Illegal(IllegalityReason::ObjectNotInZone)
            }
            Err(
                BlockValidationError::UnknownAttacker(_)
                | BlockValidationError::DuplicateBlocker(_),
            ) => ActionLegality::Illegal(IllegalityReason::InvalidTarget),
        }
    }

    fn build_combat_creatures(&self) -> BTreeMap<ObjectId, CombatCreature> {
        let mut creatures = BTreeMap::new();
        for (&obj_id, perm) in &self.state.game.permanents {
            if !self.is_effective_creature(obj_id) {
                continue;
            }
            let Some(eff) = self.effective_characteristics(obj_id) else {
                continue;
            };
            let Some(meta) = self.state.objects.get(&obj_id) else {
                continue;
            };
            let _ = creatures.insert(
                obj_id,
                CombatCreature {
                    object_id: obj_id,
                    controller: eff.controller,
                    power: eff.power,
                    toughness: eff.toughness,
                    marked_damage: perm.marked_damage,
                    tapped_state: perm.tapped_state,
                    summoning_sickness: meta.summoning_sickness,
                    commander_status: meta.commander_status,
                    keywords: eff.keywords,
                },
            );
        }
        creatures
    }

    fn is_sorcery_speed_window(&self, player: PlayerId) -> bool {
        self.state.game.turn_order.active_player() == player
            && self.state.game.stack.is_empty()
            && matches!(
                self.state.game.phase,
                Phase::PrecombatMain | Phase::PostcombatMain
            )
    }

    fn targets_are_valid(
        &self,
        caster: PlayerId,
        requirement: TargetRequirement,
        targets: &[ActionTarget],
    ) -> bool {
        match requirement {
            TargetRequirement::None => targets.is_empty(),
            TargetRequirement::AnyPlayer => matches!(
                targets,
                [ActionTarget::Player(pid)]
                    if self
                        .state
                        .game
                        .players
                        .get(pid)
                        .is_some_and(|p| p.status == PlayerStatus::Active)
            ),
            TargetRequirement::Opponent => matches!(
                targets,
                [ActionTarget::Player(pid)]
                    if *pid != caster
                        && self
                            .state
                            .game
                            .players
                            .get(pid)
                            .is_some_and(|p| p.status == PlayerStatus::Active)
            ),
            TargetRequirement::AnyPermanent => matches!(
                targets,
                [ActionTarget::Permanent(id)] if self.state.game.permanents.contains_key(id)
            ),
            TargetRequirement::Creature => matches!(
                targets,
                [ActionTarget::Permanent(id)]
                    if self.state.game.permanents.contains_key(id)
                        && self
                            .state
                            .objects
                            .get(id)
                            .is_some_and(|m| m.kind == CardKind::Creature)
            ),
            TargetRequirement::StackItem => matches!(
                targets,
                [ActionTarget::StackItem(idx)] if *idx < self.state.game.stack.len()
            ),
        }
    }

    fn candidate_targets(
        &self,
        caster: PlayerId,
        requirement: TargetRequirement,
    ) -> Vec<ActionTarget> {
        match requirement {
            TargetRequirement::None => Vec::new(),
            TargetRequirement::AnyPlayer => self
                .state
                .game
                .players
                .iter()
                .filter(|(_, p)| p.status == PlayerStatus::Active)
                .map(|(&pid, _)| ActionTarget::Player(pid))
                .collect(),
            TargetRequirement::Opponent => self
                .state
                .game
                .players
                .iter()
                .filter(|(pid, p)| **pid != caster && p.status == PlayerStatus::Active)
                .map(|(&pid, _)| ActionTarget::Player(pid))
                .collect(),
            TargetRequirement::AnyPermanent => self
                .state
                .game
                .permanents
                .keys()
                .map(|&id| ActionTarget::Permanent(id))
                .collect(),
            TargetRequirement::Creature => self
                .state
                .game
                .permanents
                .keys()
                .filter(|id| {
                    self.state
                        .objects
                        .get(id)
                        .is_some_and(|m| m.kind == CardKind::Creature)
                })
                .map(|&id| ActionTarget::Permanent(id))
                .collect(),
            TargetRequirement::StackItem => (0..self.state.game.stack.len())
                .map(ActionTarget::StackItem)
                .collect(),
        }
    }

    fn find_zone(&self, kind: ZoneKind, owner: Option<PlayerId>) -> Option<&ZoneContents> {
        self.state
            .game
            .zones
            .values()
            .find(|z| z.kind() == kind && z.owner() == owner)
    }

    fn find_zone_mut(
        &mut self,
        kind: ZoneKind,
        owner: Option<PlayerId>,
    ) -> Option<&mut ZoneContents> {
        self.state
            .game
            .zones
            .values_mut()
            .find(|z| z.kind() == kind && z.owner() == owner)
    }

    fn move_object_between_zones(
        &mut self,
        object_id: ObjectId,
        from_kind: ZoneKind,
        from_owner: Option<PlayerId>,
        to_kind: ZoneKind,
        to_owner: Option<PlayerId>,
    ) -> bool {
        let removed = self
            .find_zone_mut(from_kind, from_owner)
            .and_then(|z| z.remove(object_id));
        if removed.is_none() {
            return false;
        }
        if let Some(dest) = self.find_zone_mut(to_kind, to_owner) {
            dest.push_top(object_id);
            true
        } else {
            false
        }
    }

    fn object_name(&self, object_id: ObjectId) -> String {
        self.state
            .objects
            .get(&object_id)
            .map_or_else(|| object_id.to_string(), |m| m.name.clone())
    }

    fn execute_concede(&mut self, player: PlayerId) {
        let was_active = self.state.game.turn_order.active_player() == player;
        let held_priority = (self.state.game.priority.holder() == Some(player)).then_some(player);
        if let Some(pstate) = self.state.game.players.get_mut(&player) {
            pstate.status = PlayerStatus::Lost(LossReason::Conceded);
        }
        self.state.game.turn_order.mark_eliminated(player);
        self.cleanup_eliminated_player_objects(player);
        self.handoff_after_eliminations(was_active, held_priority);
    }

    /// Applies CR 800.4a cleanup for a player who has left the game (via concede or SBA).
    fn cleanup_eliminated_player_objects(&mut self, player: PlayerId) {
        // CR 800.4a: All objects owned by the departing player leave the game, and
        // control-changing effects giving that player control of other objects end.
        let mut owned_permanents = Vec::new();
        let mut returned_permanents = Vec::new();
        for (&obj_id, perm) in &self.state.game.permanents {
            if perm.owner == player {
                owned_permanents.push(obj_id);
            } else if perm.controller == player {
                returned_permanents.push((obj_id, perm.owner));
            }
        }
        for obj_id in &owned_permanents {
            let _ = self.state.game.permanents.remove(obj_id);
        }
        for zone in self.state.game.zones.values_mut() {
            if zone.kind() == ZoneKind::Battlefield {
                for &obj_id in &owned_permanents {
                    let _ = zone.remove(obj_id);
                }
            }
        }
        let mut returned_set = BTreeSet::new();
        for (obj_id, owner) in returned_permanents {
            let _ = returned_set.insert(obj_id);
            if let Some(perm) = self.state.game.permanents.get_mut(&obj_id) {
                perm.controller = owner;
            }
            if let Some(meta) = self.state.objects.get_mut(&obj_id) {
                meta.controller = owner;
            }
        }
        self.state.continuous_effects.retain(|eff| {
            !matches!(eff.effect, EffectModification::ChangeController(ctrl) if ctrl == player)
        });

        // Remove all stack items controlled by `player` or backed by a spell owned by `player`.
        let objects = &self.state.objects;
        let stack_payloads = &self.state.stack_payloads;
        let removed_stack_items = self.state.game.stack.remove_where(|item| {
            if item.controller() == player {
                return true;
            }
            if let StackItemKind::Spell { object_id, .. } = item.kind {
                let owned_by_meta = objects
                    .get(&object_id)
                    .is_some_and(|meta| meta.owner == player);
                let owned_by_payload = stack_payloads
                    .get(&item.id)
                    .is_some_and(|payload| payload.owner == player);
                if owned_by_meta || owned_by_payload {
                    return true;
                }
            }
            false
        });
        for item in &removed_stack_items {
            let _ = self.state.stack_payloads.remove(&item.id);
            if let StackItemKind::Spell { object_id, .. } = item.kind {
                for zone in self.state.game.zones.values_mut() {
                    if zone.kind() == ZoneKind::Stack {
                        let _ = zone.remove(object_id);
                    }
                }
            }
        }

        // Purge pending triggers controlled by `player` and clean up active combat.
        self.state
            .pending_triggers
            .retain(|trig| trig.controller != player);

        let owned_set: BTreeSet<ObjectId> = owned_permanents.iter().copied().collect();
        let mut removed_attackers = BTreeSet::new();
        self.state.current_attackers.retain(|decl| {
            let keep = decl.defender != player
                && !owned_set.contains(&decl.attacker)
                && !returned_set.contains(&decl.attacker);
            if !keep {
                let _ = removed_attackers.insert(decl.attacker);
            }
            keep
        });
        self.state.current_blockers.retain(|decl| {
            !removed_attackers.contains(&decl.attacker)
                && !owned_set.contains(&decl.blocker)
                && !returned_set.contains(&decl.blocker)
        });
    }

    /// Hands turn/priority cleanly to the next active seat after player elimination(s).
    fn handoff_after_eliminations(&mut self, was_active: bool, held_priority_by: Option<PlayerId>) {
        if self.winner().is_some() {
            return;
        }
        if was_active {
            if let Some(next_active) = self.state.game.turn_order.advance_turn() {
                self.state.current_attackers.clear();
                self.state.current_blockers.clear();
                for pstate in self.state.game.players.values_mut() {
                    pstate.mana_pool.empty_on_step_end();
                }
                self.state.game.phase = Phase::Beginning(BeginningStep::Untap);
                for (obj_id, perm) in &mut self.state.game.permanents {
                    if perm.controller == next_active {
                        perm.tapped_state = TapState::Untapped;
                        if let Some(meta) = self.state.objects.get_mut(obj_id) {
                            meta.summoning_sickness = SummoningSickness::Ready;
                        }
                    }
                }
                let _ = self.state.land_drops_used.insert(next_active, 0);
                self.state.game.priority.grant_to_active(next_active);
            }
        } else if let Some(lost_holder) = held_priority_by
            && let Some(next_player) =
                next_active_seat_after(&self.state.game.turn_order, lost_holder)
        {
            self.state.game.priority.grant_to_active(next_player);
        }
    }

    /// Registers an "as though" casting permission for a player.
    pub fn add_as_though_permission(&mut self, permission: AsThoughCastPermission) {
        self.state.as_though_permissions.push(permission);
    }

    /// Removes all "as though" casting permissions scoped specifically to `object_id`.
    pub fn clear_as_though_permissions_for_object(&mut self, object_id: ObjectId) {
        self.state
            .as_though_permissions
            .retain(|perm| perm.object_id != Some(object_id));
    }

    /// Removes all "as though" casting permissions granted to `player`.
    pub fn clear_as_though_permissions_for_player(&mut self, player: PlayerId) {
        self.state
            .as_though_permissions
            .retain(|perm| perm.player != player);
    }

    /// Aggregates active "as though" casting permissions matching `(player, object_id, from_zone)`.
    #[must_use]
    pub fn effective_as_though_for_cast(
        &self,
        player: PlayerId,
        object_id: ObjectId,
        from_zone: ZoneKind,
    ) -> EffectiveAsThough {
        let mut effective = EffectiveAsThough::default();
        for perm in &self.state.as_though_permissions {
            if perm.player != player {
                continue;
            }
            if let Some(target_id) = perm.object_id
                && target_id != object_id
            {
                continue;
            }
            effective.allow_from_graveyard |= perm.allow_from_graveyard;
            effective.allow_from_top_of_library |= perm.allow_from_top_of_library;
            effective.allow_instant_speed |= perm.allow_instant_speed;
            if perm.mana_spend_filter == ManaSpendFilter::AnyColor {
                effective.mana_spend_filter = ManaSpendFilter::AnyColor;
            }
            if from_zone == ZoneKind::Graveyard && perm.allow_from_graveyard {
                if perm.resolution_destination
                    == SpellResolutionDestination::ExileInsteadOfGraveyard
                {
                    effective.resolution_destination =
                        SpellResolutionDestination::ExileInsteadOfGraveyard;
                }
                if effective.alternative_cost.is_none() {
                    effective
                        .alternative_cost
                        .clone_from(&perm.alternative_cost);
                }
            }
        }
        effective
    }

    /// Computes the ordered CR 601.2f total cost for an [`ExtendedCastRequest`].
    pub fn compute_cast_cost(
        &self,
        player: PlayerId,
        request: &ExtendedCastRequest,
    ) -> Result<ComputedTotalCost, IllegalityReason> {
        let meta = self
            .state
            .objects
            .get(&request.object_id)
            .ok_or(IllegalityReason::ObjectNotInZone)?;
        let effective =
            self.effective_as_though_for_cast(player, request.object_id, request.from_zone);
        let previous_commander_casts = if request.from_zone == ZoneKind::Command {
            self.state
                .game
                .commander_tracker
                .casts_from_command_zone(request.object_id)
        } else {
            0
        };
        let alternative_cost = request
            .cost_overrides
            .alternative_cost
            .clone()
            .or(effective.alternative_cost);
        let spend_filter = request
            .cost_overrides
            .mana_spend_filter
            .unwrap_or(effective.mana_spend_filter);
        let spec = CostPipelineSpec {
            base_cost: meta.mana_cost.clone(),
            alternative_cost,
            additional_costs: request.cost_overrides.additional_costs.clone(),
            kicker_cost: request.cost_overrides.kicker_cost.clone(),
            previous_commander_casts,
            cost_increasers: request.cost_overrides.cost_increasers.clone(),
            cost_reducers_generic: request.cost_overrides.cost_reducers_generic.clone(),
            cost_reducers_colored: request.cost_overrides.cost_reducers_colored.clone(),
            minimum_total_mana: request.cost_overrides.minimum_total_mana,
            spend_filter,
        };
        Ok(compute_total_cost_cr601_2f(&spec, &request.payment_choices))
    }

    /// Explains whether `player` may legally perform `request` under CR 601.2f and "as though" rules.
    #[must_use]
    pub fn explain_extended_cast_legality(
        &self,
        player: PlayerId,
        request: &ExtendedCastRequest,
    ) -> ActionLegality {
        if self.winner().is_some() {
            return ActionLegality::Illegal(IllegalityReason::GameOver);
        }
        let Some(player_state) = self.state.game.players.get(&player) else {
            return ActionLegality::Illegal(IllegalityReason::GameOver);
        };
        if player_state.status != PlayerStatus::Active {
            return ActionLegality::Illegal(IllegalityReason::GameOver);
        }
        if self.state.game.priority.holder() != Some(player) {
            return ActionLegality::Illegal(IllegalityReason::NotYourPriority);
        }

        let effective =
            self.effective_as_though_for_cast(player, request.object_id, request.from_zone);
        let zone_ok = match request.from_zone {
            ZoneKind::Hand => self
                .find_zone(ZoneKind::Hand, Some(player))
                .is_some_and(|z| z.contains(request.object_id)),
            ZoneKind::Command => self
                .find_zone(ZoneKind::Command, None)
                .is_some_and(|z| z.contains(request.object_id)),
            ZoneKind::Graveyard => {
                effective.allow_from_graveyard
                    && self
                        .find_zone(ZoneKind::Graveyard, Some(player))
                        .is_some_and(|z| z.contains(request.object_id))
            }
            ZoneKind::Library => {
                effective.allow_from_top_of_library
                    && self
                        .find_zone(ZoneKind::Library, Some(player))
                        .is_some_and(|z| z.objects().last() == Some(&request.object_id))
            }
            _ => false,
        };
        if !zone_ok {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        }

        let Some(meta) = self.state.objects.get(&request.object_id) else {
            return ActionLegality::Illegal(IllegalityReason::ObjectNotInZone);
        };
        if request.from_zone == ZoneKind::Command && meta.owner != player {
            return ActionLegality::Illegal(IllegalityReason::NotController);
        }
        if meta.kind == CardKind::Land {
            return ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed);
        }
        if meta.timing == SpellTiming::Sorcery
            && !effective.allow_instant_speed
            && !self.is_sorcery_speed_window(player)
        {
            return ActionLegality::Illegal(IllegalityReason::WrongPhaseForSorcerySpeed);
        }
        if !self.targets_are_valid(player, meta.target_requirement, &request.targets) {
            return ActionLegality::Illegal(IllegalityReason::InvalidTarget);
        }

        let computed = match self.compute_cast_cost(player, request) {
            Ok(c) => c,
            Err(reason) => return ActionLegality::Illegal(reason),
        };
        if i64::from(player_state.life) < i64::from(computed.life_payment_required) {
            return ActionLegality::Illegal(IllegalityReason::InsufficientMana {
                missing_generic: computed.life_payment_required,
                missing_colored: BTreeMap::new(),
            });
        }
        if player_state
            .mana_pool
            .can_pay_with_filter(&computed.total_mana_cost, computed.spend_filter)
        {
            return ActionLegality::Legal;
        }
        if request.from_zone == ZoneKind::Command
            && computed.commander_tax > 0
            && player_state
                .mana_pool
                .can_pay_with_filter(&meta.mana_cost, computed.spend_filter)
        {
            return ActionLegality::Illegal(IllegalityReason::CommanderTaxRequired {
                tax: computed.commander_tax,
            });
        }
        let (missing_generic, missing_colored) =
            compute_missing_mana(&player_state.mana_pool, &computed.total_mana_cost);
        ActionLegality::Illegal(IllegalityReason::InsufficientMana {
            missing_generic,
            missing_colored,
        })
    }

    /// Validates and executes an [`ExtendedCastRequest`] using CR 601.2f cost calculation
    /// and active "as though" casting permissions.
    pub fn apply_extended_cast(
        &mut self,
        player: PlayerId,
        request: ExtendedCastRequest,
    ) -> Result<(ActionResult, ComputedTotalCost), IllegalityReason> {
        if let ActionLegality::Illegal(reason) =
            self.explain_extended_cast_legality(player, &request)
        {
            return Err(reason);
        }
        let meta = self
            .state
            .objects
            .get(&request.object_id)
            .cloned()
            .ok_or(IllegalityReason::ObjectNotInZone)?;
        let effective =
            self.effective_as_though_for_cast(player, request.object_id, request.from_zone);
        let computed = self.compute_cast_cost(player, &request)?;

        let auto_pay_policy = self.state.game.mana_auto_payment;
        if let Some(pstate) = self.state.game.players.get_mut(&player) {
            let mut working_pool = pstate.mana_pool;
            working_pool
                .spend_cost_with_policy(
                    &computed.total_mana_cost,
                    auto_pay_policy,
                    computed.spend_filter,
                )
                .map_err(|err| mana_error_to_illegality(&err))?;
            let life_loss = i32::try_from(computed.life_payment_required).unwrap_or(i32::MAX);
            pstate.life = pstate.life.saturating_sub(life_loss);
            pstate.mana_pool = working_pool;
        }

        let from_owner = match request.from_zone {
            ZoneKind::Hand | ZoneKind::Graveyard | ZoneKind::Library => Some(player),
            _ => None,
        };
        if request.from_zone == ZoneKind::Command {
            let _ = self
                .state
                .game
                .commander_tracker
                .record_cast_from_command_zone(request.object_id);
        }
        let _ = self.move_object_between_zones(
            request.object_id,
            request.from_zone,
            from_owner,
            ZoneKind::Stack,
            None,
        );

        let stack_item_id = self.alloc_stack_item_id();
        let mut permanent_meta = if meta.kind.is_permanent() {
            let mut cloned = meta.clone();
            cloned.controller = player;
            cloned.summoning_sickness = SummoningSickness::Sick;
            Some(cloned)
        } else {
            None
        };
        if let Some(ref mut perm_meta) = permanent_meta
            && perm_meta.commander_status == CommanderStatus::Commander
        {
            self.ensure_commander_replacement(perm_meta.object_id);
        }
        let used_flash = meta.timing == SpellTiming::Sorcery
            && effective.allow_instant_speed
            && !self.is_sorcery_speed_window(player);
        let used_any_color = computed.spend_filter == ManaSpendFilter::AnyColor;
        self.state.game.stack.push_with_metadata(
            StackItem {
                id: stack_item_id,
                kind: StackItemKind::Spell {
                    object_id: request.object_id,
                    controller: player,
                    card_def_id: meta.card_def_id.clone(),
                },
            },
            AsThoughCastMetadata {
                source_zone: Some(request.from_zone),
                exile_instead_of_graveyard: effective.exile_instead_of_graveyard(),
                used_flash_override: used_flash,
                used_any_color_mana: used_any_color,
            },
        );
        let _ = self.state.stack_payloads.insert(
            stack_item_id,
            SpellStackPayload {
                source: request.object_id,
                controller: player,
                owner: meta.owner,
                name: meta.name.clone(),
                targets: request.targets.clone(),
                effect: meta.spell_effect.clone(),
                enters_as_permanent: permanent_meta,
            },
        );
        self.state.game.priority.record_action();

        let mut spawned_triggers = Vec::new();
        if !self.state.pending_triggers.is_empty() {
            let pending = std::mem::take(&mut self.state.pending_triggers);
            let active = self.state.game.turn_order.active_player();
            spawned_triggers = push_triggers_apnap(
                &mut self.state.game.stack,
                &self.state.game.turn_order,
                active,
                pending,
                &mut self.state.next_stack_item_id,
            );
        }

        let (sba_actions, replacement_outcomes) = self.run_sba_with_replacements();
        let summary = format!(
            "{player} cast {} from {} (mv={}, exile_rep={})",
            meta.name,
            request.from_zone,
            computed.mana_value_locked,
            effective.exile_instead_of_graveyard()
        );
        let record = ActionRecord {
            sequence: self.state.next_sequence,
            turn_number: self.state.game.turn_order.turn_number(),
            phase: self.state.game.phase,
            player,
            action: GameAction::CastSpell {
                object_id: request.object_id,
                targets: request.targets,
                from_command_zone: request.from_zone == ZoneKind::Command,
            },
            summary,
        };
        self.state.next_sequence = self.state.next_sequence.saturating_add(1);
        self.state.action_log.push(record.clone());

        Ok((
            ActionResult {
                record,
                spawned_triggers,
                sba_actions,
                replacement_outcomes,
                combat_summary: None,
                game_over_winner: self.winner(),
            },
            computed,
        ))
    }

    fn alloc_stack_item_id(&mut self) -> ObjectId {
        let id = ObjectId(self.state.next_stack_item_id);
        self.state.next_stack_item_id = self.state.next_stack_item_id.saturating_add(1);
        id
    }
}

fn mana_error_to_illegality(err: &ManaError) -> IllegalityReason {
    match *err {
        ManaError::InsufficientColored {
            color,
            required,
            available,
        } => IllegalityReason::InsufficientMana {
            missing_generic: 0,
            missing_colored: BTreeMap::from([(color, required.saturating_sub(available))]),
        },
        ManaError::InsufficientGeneric {
            required,
            available,
        }
        | ManaError::InsufficientColorless {
            required,
            available,
        } => IllegalityReason::InsufficientMana {
            missing_generic: required.saturating_sub(available),
            missing_colored: BTreeMap::new(),
        },
        ManaError::InsufficientHybrid { .. }
        | ManaError::Overflow
        | ManaError::ManualPaymentRequired => IllegalityReason::InsufficientMana {
            missing_generic: 1,
            missing_colored: BTreeMap::new(),
        },
    }
}

fn compute_missing_mana(pool: &ManaPool, cost: &ManaCost) -> (u32, BTreeMap<Color, u32>) {
    let mut required_colors: BTreeMap<Color, u32> = BTreeMap::new();
    let mut required_generic = 0u32;
    let mut required_colorless = 0u32;

    for &symbol in &cost.symbols {
        match symbol {
            ManaSymbol::Generic(n) => required_generic = required_generic.saturating_add(n),
            ManaSymbol::Colorless => required_colorless = required_colorless.saturating_add(1),
            ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                let entry = required_colors.entry(c).or_insert(0);
                *entry = entry.saturating_add(1);
            }
            ManaSymbol::Hybrid(_, _) => required_generic = required_generic.saturating_add(1),
            ManaSymbol::VariableX => {}
        }
    }

    let mut missing_colored = BTreeMap::new();
    let mut reserved_colored = 0u32;
    for (color, req) in required_colors {
        let avail = pool.amount(ManaUnit::Colored(color));
        if avail < req {
            let _ = missing_colored.insert(color, req - avail);
            reserved_colored = reserved_colored.saturating_add(avail);
        } else {
            reserved_colored = reserved_colored.saturating_add(req);
        }
    }

    let reserved_colorless = required_colorless.min(pool.colorless);
    let missing_colorless = required_colorless.saturating_sub(pool.colorless);
    let remaining_after_reserved = pool
        .total()
        .saturating_sub(reserved_colored)
        .saturating_sub(reserved_colorless);
    let missing_generic =
        missing_colorless.saturating_add(required_generic.saturating_sub(remaining_after_reserved));
    (missing_generic, missing_colored)
}

fn next_active_seat_after(turn_order: &TurnOrder, player: PlayerId) -> Option<PlayerId> {
    let seats = turn_order.seat_order();
    let start = seats.iter().position(|&p| p == player)?;
    for offset in 1..=seats.len() {
        let candidate = seats[(start + offset) % seats.len()];
        if !turn_order.is_eliminated(candidate) {
            return Some(candidate);
        }
    }
    None
}

fn target_label(target: ActionTarget) -> String {
    match target {
        ActionTarget::Player(pid) => format!("target {pid}"),
        ActionTarget::Permanent(id) => format!("target {id}"),
        ActionTarget::StackItem(idx) => format!("stack #{idx}"),
    }
}

/// Typed denial reason returned by [`evaluate_playable_ability`] (CR 602.2 / CR 601.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbilityPlayableBlocker {
    /// The game has already ended or the activating player is absent.
    GameOver,
    /// Source permanent is not on the battlefield.
    NotOnBattlefield,
    /// Activating player does not control the source permanent.
    NotController,
    /// Requested ability id does not exist on the source permanent.
    UnknownAbility,
    /// Sorcery-speed non-mana ability cannot be activated in this window.
    WrongTimingForSorcerySpeed,
    /// Source is already tapped but the ability requires `{T}`.
    AlreadyTapped,
    /// Source is already untapped but the ability requires `{Q}` (untap).
    AlreadyUntapped,
    /// Source creature has summoning sickness without haste for a tap/untap cost.
    SummoningSickness,
    /// Per-turn activation cap has already been reached (CR 602.5b).
    ActivationLimitReached {
        /// Number of activations already used this turn.
        used: u32,
        /// Maximum activations permitted per turn.
        limit: u32,
    },
    /// Supplied targets do not satisfy the ability's targeting requirement.
    InvalidTargets,
    /// Available mana pool cannot pay the activation mana cost.
    InsufficientMana {
        /// Missing generic or colorless mana total.
        missing_generic: u32,
        /// Missing colored mana per color.
        missing_colored: BTreeMap<Color, u32>,
    },
}

/// Tap/untap symbol requirement on an activated ability cost (CR 602.2b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TapCostKind {
    /// Neither `{T}` nor `{Q}` required.
    #[default]
    None,
    /// Requires tapping an untapped permanent (`{T}`).
    Tap,
    /// Requires untapping a tapped permanent (`{Q}`).
    Untap,
}

/// Activation timing profile including CR 605.1a mana-ability exemption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AbilityTimingKind {
    /// Sorcery-speed activation (own main phase, empty stack).
    #[default]
    Sorcery,
    /// Instant-speed activation whenever the player has priority.
    Instant,
    /// Mana ability (CR 605.1a); bypasses sorcery-speed timing locks.
    ManaAbility,
}

/// Zone/control state of an activated ability's source permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SourceControlStatus {
    /// Source is on the battlefield and controlled by the activating player.
    #[default]
    ControlledOnBattlefield,
    /// Source is on the battlefield but controlled by another player.
    OpponentControlled,
    /// Source is not on the battlefield.
    NotOnBattlefield,
}

/// Requirement profile for evaluating whether an activated ability is playable (CR 602.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivatedAbilityRequirements {
    /// Activation timing speed or mana-ability exemption.
    pub timing: AbilityTimingKind,
    /// Optional `{T}` or `{Q}` symbol cost requirement.
    pub tap_cost: TapCostKind,
    /// Mana cost required to activate.
    pub mana_cost: ManaCost,
    /// Target validation rule.
    pub target_requirement: TargetRequirement,
    /// Activations already used during the current turn.
    pub activations_used_this_turn: u32,
    /// Optional per-turn activation limit (for example `Some(1)` for "once each turn").
    pub activation_limit_per_turn: Option<u32>,
    /// Whether the source is currently a creature (subject to CR 302.6 summoning sickness).
    pub is_creature: bool,
    /// Current tapped/untapped state of the source permanent.
    pub tap_state: TapState,
    /// Current summoning sickness state of the source permanent.
    pub summoning_sickness: SummoningSickness,
    /// Whether the source currently has haste.
    pub has_haste: bool,
}

/// State context passed into [`evaluate_playable_ability`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayableAbilityContext {
    /// Whether the game is over or the player is unavailable.
    pub game_over: bool,
    /// Source battlefield and controller status.
    pub source_status: SourceControlStatus,
    /// Whether the requested ability definition exists on the source.
    pub ability_exists: bool,
    /// Open activation speed window (`Sorcery` when own main + empty stack, else `Instant`).
    pub timing_window: SpellTiming,
    /// Whether the supplied targets satisfy the requirement.
    pub targets_valid: bool,
    /// Mana currently available to spend.
    pub mana_pool: ManaPool,
    /// Spend filter applied to `mana_cost`.
    pub spend_filter: ManaSpendFilter,
}

/// Deterministic CR 602.2 / CR 601.3 playable-ability query result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayableAbilityReport {
    /// `true` iff `blockers` is empty.
    pub playable: bool,
    /// All detected blockers collected in deterministic check order.
    pub blockers: Vec<AbilityPlayableBlocker>,
}

/// Evaluates whether an activated ability is legally playable under CR 602.2 and CR 601.3.
///
/// Collects all blockers deterministically instead of short-circuiting on the first failure.
#[must_use]
pub fn evaluate_playable_ability(
    ctx: &PlayableAbilityContext,
    req: &ActivatedAbilityRequirements,
) -> PlayableAbilityReport {
    let mut blockers = Vec::new();
    if ctx.game_over {
        blockers.push(AbilityPlayableBlocker::GameOver);
    }
    match ctx.source_status {
        SourceControlStatus::NotOnBattlefield => {
            blockers.push(AbilityPlayableBlocker::NotOnBattlefield);
        }
        SourceControlStatus::OpponentControlled => {
            blockers.push(AbilityPlayableBlocker::NotController);
            if !ctx.ability_exists {
                blockers.push(AbilityPlayableBlocker::UnknownAbility);
            }
        }
        SourceControlStatus::ControlledOnBattlefield => {
            if !ctx.ability_exists {
                blockers.push(AbilityPlayableBlocker::UnknownAbility);
            }
        }
    }

    if req.timing == AbilityTimingKind::Sorcery && ctx.timing_window != SpellTiming::Sorcery {
        blockers.push(AbilityPlayableBlocker::WrongTimingForSorcerySpeed);
    }

    if req.tap_cost == TapCostKind::Tap && req.tap_state == TapState::Tapped {
        blockers.push(AbilityPlayableBlocker::AlreadyTapped);
    }
    if req.tap_cost == TapCostKind::Untap && req.tap_state == TapState::Untapped {
        blockers.push(AbilityPlayableBlocker::AlreadyUntapped);
    }
    if req.tap_cost != TapCostKind::None
        && req.is_creature
        && req.summoning_sickness == SummoningSickness::Sick
        && !req.has_haste
    {
        blockers.push(AbilityPlayableBlocker::SummoningSickness);
    }

    if let Some(limit) = req.activation_limit_per_turn
        && req.activations_used_this_turn >= limit
    {
        blockers.push(AbilityPlayableBlocker::ActivationLimitReached {
            used: req.activations_used_this_turn,
            limit,
        });
    }

    if !ctx.targets_valid {
        blockers.push(AbilityPlayableBlocker::InvalidTargets);
    }

    if !ctx
        .mana_pool
        .can_pay_with_filter(&req.mana_cost, ctx.spend_filter)
    {
        let (missing_generic, missing_colored) =
            compute_missing_mana(&ctx.mana_pool, &req.mana_cost);
        blockers.push(AbilityPlayableBlocker::InsufficientMana {
            missing_generic,
            missing_colored,
        });
    }

    PlayableAbilityReport {
        playable: blockers.is_empty(),
        blockers,
    }
}

impl GameEngine {
    /// Queries live engine state to determine whether `player` can legally activate
    /// `ability_id` on `source` with `targets` (CR 602.2 / CR 601.3).
    ///
    /// Supply `overrides` to describe `{T}`/`{Q}` costs, mana-ability exemption, or
    /// per-turn activation limits not carried directly on [`ActivatedAbilityDef`].
    #[must_use]
    pub fn query_playable_ability(
        &self,
        player: PlayerId,
        source: ObjectId,
        ability_id: AbilityId,
        targets: &[ActionTarget],
        overrides: Option<ActivatedAbilityRequirements>,
    ) -> PlayableAbilityReport {
        let player_state = self.state.game.players.get(&player);
        let perm = self.state.game.permanents.get(&source);
        let meta = self.state.objects.get(&source);
        let ability = meta.and_then(|m| m.abilities.iter().find(|ab| ab.id == ability_id));

        let req = match overrides {
            Some(mut custom) => {
                if let Some(p) = perm {
                    custom.tap_state = p.tapped_state;
                }
                if let Some(m) = meta {
                    custom.is_creature = m.kind == CardKind::Creature;
                    custom.summoning_sickness = m.summoning_sickness;
                    custom.has_haste = m.keywords.contains(&KeywordAbility::Haste);
                }
                custom
            }
            None => ActivatedAbilityRequirements {
                timing: match ability.map(|ab| ab.timing) {
                    Some(SpellTiming::Sorcery) => AbilityTimingKind::Sorcery,
                    _ => AbilityTimingKind::Instant,
                },
                tap_cost: TapCostKind::None,
                mana_cost: ability.map_or_else(ManaCost::default, |ab| ab.cost.clone()),
                target_requirement: ability
                    .map_or(TargetRequirement::None, |ab| ab.target_requirement),
                activations_used_this_turn: 0,
                activation_limit_per_turn: None,
                is_creature: meta.is_some_and(|m| m.kind == CardKind::Creature),
                tap_state: perm.map_or(TapState::Untapped, |p| p.tapped_state),
                summoning_sickness: meta.map_or(SummoningSickness::Ready, |m| m.summoning_sickness),
                has_haste: meta.is_some_and(|m| m.keywords.contains(&KeywordAbility::Haste)),
            },
        };

        let source_status = match perm {
            None => SourceControlStatus::NotOnBattlefield,
            Some(p) if p.controller == player => SourceControlStatus::ControlledOnBattlefield,
            Some(_) => SourceControlStatus::OpponentControlled,
        };
        let targets_valid = self.targets_are_valid(player, req.target_requirement, targets);
        let ctx = PlayableAbilityContext {
            game_over: player_state.is_none(),
            source_status,
            ability_exists: ability.is_some(),
            timing_window: if self.is_sorcery_speed_window(player) {
                SpellTiming::Sorcery
            } else {
                SpellTiming::Instant
            },
            targets_valid,
            mana_pool: player_state.map_or_else(ManaPool::new, |p| p.mana_pool),
            spend_filter: ManaSpendFilter::Strict,
        };
        evaluate_playable_ability(&ctx, &req)
    }
}

/// One selectable mode inside a CR 700.2 modal spell or ability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellModeDef {
    /// Zero-based printed mode index.
    pub index: usize,
    /// Human-readable mode label.
    pub label: String,
    /// Target requirement for this mode.
    pub target_requirement: TargetRequirement,
    /// Deterministic resolution effect for this mode.
    pub effect: AbilityEffectKind,
}

/// Modal spell specification supporting `Choose one`, `Choose two`, distinct-mode checks,
/// Entwine (CR 702.42), and Escalate (CR 702.120).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalSpellSpec {
    /// Minimum modes required (for example `1` for "Choose one").
    pub min_modes: usize,
    /// Maximum modes permitted without Entwine/Escalate (for example `1` or `2`).
    pub max_modes: usize,
    /// Whether the same mode may be selected more than once (CR 700.2d).
    pub allow_duplicate_modes: bool,
    /// Optional Entwine cost; paying it requires selecting every mode (CR 702.42).
    pub entwine_extra_cost: Option<ManaCost>,
    /// Optional Escalate cost paid once per mode beyond `min_modes` (CR 702.120).
    pub escalate_per_extra_mode: Option<ManaCost>,
    /// Ordered list of printed modes.
    pub modes: Vec<SpellModeDef>,
}

/// Player selection submitted for CR 700.2 modal spell casting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalChoiceSelection {
    /// Chosen zero-based mode indices.
    pub chosen_indices: Vec<usize>,
    /// Whether the player elects to pay Entwine.
    pub entwine_paid: bool,
    /// Number of Escalate payments committed.
    pub escalate_count: u32,
    /// Mana pool available to pay Entwine/Escalate extra costs.
    pub available_mana: ManaPool,
    /// Mana spend filter active for extra mode costs.
    pub spend_filter: ManaSpendFilter,
}

/// Typed validation errors emitted by [`validate_and_execute_modal_choice`] (CR 700.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModalChoiceError {
    /// Modal spell specification contains zero mode definitions.
    EmptyModeDefinitions,
    /// Fewer modes were chosen than the spell requires.
    TooFewModes {
        /// Number of modes supplied.
        chosen: usize,
        /// Minimum required modes.
        min_required: usize,
    },
    /// More modes were chosen than the spell allows.
    TooManyModes {
        /// Number of modes supplied.
        chosen: usize,
        /// Maximum allowed modes.
        max_allowed: usize,
    },
    /// A chosen index is outside `0..modes.len()`.
    ModeOutOfRange {
        /// Invalid mode index.
        mode_index: usize,
        /// Total available modes.
        mode_count: usize,
    },
    /// Same mode was chosen twice when duplicates are disallowed (CR 700.2d).
    DuplicateMode {
        /// Duplicated mode index.
        mode_index: usize,
    },
    /// Entwine was requested on a spell without Entwine.
    EntwineNotAvailable,
    /// Entwine requires choosing all printed modes (CR 702.42a).
    EntwineMustChooseAll {
        /// Modes chosen.
        chosen: usize,
        /// Total modes required.
        total: usize,
    },
    /// Escalate was requested on a spell without Escalate.
    EscalateNotAvailable,
    /// Number of Escalate payments does not match extra modes beyond `min_modes`.
    EscalateMismatch {
        /// Escalate payments supplied.
        paid: u32,
        /// Extra modes selected beyond `min_modes`.
        extra_modes: usize,
    },
    /// Player could not pay the extra Entwine or Escalate mana cost.
    InsufficientExtraModeMana {
        /// Missing generic or colorless mana total.
        missing_generic: u32,
        /// Missing colored mana per color.
        missing_colored: BTreeMap<Color, u32>,
    },
}

/// Successful CR 700.2 modal spell selection ready for stack resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedModalExecution {
    /// Selected modes ordered in canonical printed sequence (CR 608.2c).
    pub selected_modes: Vec<SpellModeDef>,
    /// Extra mana cost paid for Entwine or Escalate.
    pub extra_mana_cost: ManaCost,
    /// Remaining mana pool after atomically paying `extra_mana_cost`.
    pub remaining_mana: ManaPool,
}

/// Validates and atomically executes a CR 700.2 modal spell mode selection,
/// supporting `Choose one`, `Choose two`, distinct-mode rules, Entwine (CR 702.42),
/// and Escalate (CR 702.120).
pub fn validate_and_execute_modal_choice(
    spec: &ModalSpellSpec,
    selection: &ModalChoiceSelection,
) -> Result<ValidatedModalExecution, ModalChoiceError> {
    let mode_count = spec.modes.len();
    if mode_count == 0 {
        return Err(ModalChoiceError::EmptyModeDefinitions);
    }

    if selection.entwine_paid && spec.entwine_extra_cost.is_none() {
        return Err(ModalChoiceError::EntwineNotAvailable);
    }
    if selection.escalate_count > 0 && spec.escalate_per_extra_mode.is_none() {
        return Err(ModalChoiceError::EscalateNotAvailable);
    }

    let chosen_len = selection.chosen_indices.len();
    if selection.entwine_paid {
        if selection.escalate_count > 0 {
            return Err(ModalChoiceError::EscalateMismatch {
                paid: selection.escalate_count,
                extra_modes: 0,
            });
        }
        if chosen_len != mode_count {
            return Err(ModalChoiceError::EntwineMustChooseAll {
                chosen: chosen_len,
                total: mode_count,
            });
        }
    } else if spec.escalate_per_extra_mode.is_some() {
        if chosen_len < spec.min_modes {
            return Err(ModalChoiceError::TooFewModes {
                chosen: chosen_len,
                min_required: spec.min_modes,
            });
        }
        if chosen_len > mode_count && !spec.allow_duplicate_modes {
            return Err(ModalChoiceError::TooManyModes {
                chosen: chosen_len,
                max_allowed: mode_count,
            });
        }
        let extra_modes = chosen_len - spec.min_modes;
        if selection.escalate_count as usize != extra_modes {
            return Err(ModalChoiceError::EscalateMismatch {
                paid: selection.escalate_count,
                extra_modes,
            });
        }
    } else {
        if chosen_len < spec.min_modes {
            return Err(ModalChoiceError::TooFewModes {
                chosen: chosen_len,
                min_required: spec.min_modes,
            });
        }
        if chosen_len > spec.max_modes {
            return Err(ModalChoiceError::TooManyModes {
                chosen: chosen_len,
                max_allowed: spec.max_modes,
            });
        }
    }

    let mut seen = BTreeSet::new();
    let mut picked_positions = Vec::with_capacity(chosen_len);
    for &idx in &selection.chosen_indices {
        if idx >= mode_count {
            return Err(ModalChoiceError::ModeOutOfRange {
                mode_index: idx,
                mode_count,
            });
        }
        if !spec.allow_duplicate_modes && !seen.insert(idx) {
            return Err(ModalChoiceError::DuplicateMode { mode_index: idx });
        }
        picked_positions.push(idx);
    }

    let mut extra_symbols = Vec::new();
    if selection.entwine_paid
        && let Some(ref cost) = spec.entwine_extra_cost
    {
        extra_symbols.extend_from_slice(&cost.symbols);
    }
    if selection.escalate_count > 0
        && let Some(ref cost) = spec.escalate_per_extra_mode
    {
        for _ in 0..selection.escalate_count {
            extra_symbols.extend_from_slice(&cost.symbols);
        }
    }
    let extra_mana_cost = ManaCost::new(extra_symbols);

    let mut remaining_mana = selection.available_mana;
    if remaining_mana
        .spend_cost_with_filter(&extra_mana_cost, selection.spend_filter)
        .is_err()
    {
        let (missing_generic, missing_colored) =
            compute_missing_mana(&selection.available_mana, &extra_mana_cost);
        return Err(ModalChoiceError::InsufficientExtraModeMana {
            missing_generic,
            missing_colored,
        });
    }

    // Resolve modes in printed ascending order (CR 608.2c).
    picked_positions.sort_unstable();
    let selected_modes = picked_positions
        .into_iter()
        .map(|pos| spec.modes[pos].clone())
        .collect();

    Ok(ValidatedModalExecution {
        selected_modes,
        extra_mana_cost,
        remaining_mana,
    })
}

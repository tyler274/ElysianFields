//! Headless clean-room Magic: The Gathering and Commander core rules domain kernel.
//!
//! Covers core identifiers, mana symbols and pools (CR 202.3, CR 500.4), game zones
//! excluding Ante (CR 400.1), turn phases and steps (CR 500–514), APNAP priority
//! passing (CR 117), the LIFO stack (CR 405), Commander deck legality, tax, and
//! lethal combat damage tracking (CR 903.3–903.10a), and deterministic state-based
//! action evaluation (CR 704.5).

pub mod actions;
pub mod combat;
pub mod commander;
pub mod ids;
pub mod layers;
pub mod mana;
pub mod stack;
pub mod state;
pub mod triggers;
pub mod turn;
pub mod zones;

pub use actions::{
    AbilityEffectKind, ActionLegality, ActionRecord, ActionResult, ActionTarget,
    ActivatedAbilityDef, CardKind, CheckpointStack, GameAction, GameEngine, IllegalityReason,
    LegalActionOption, ObjectMetadata, SimulationState, SpellStackPayload, SpellTiming,
    TargetRequirement,
};
pub use combat::{
    AttackValidationError, AttackerDeclaration, BlockValidationError, BlockerDeclaration,
    CombatCreature, CombatDamageEvent, CombatDamageStep, CombatResolutionSummary, CommanderStatus,
    KeywordAbility, SummoningSickness, resolve_combat_damage, validate_attackers,
    validate_blockers,
};
pub use commander::{
    COMMANDER_DECK_SIZE, COMMANDER_TAX_PER_CAST, CardDef, CommanderDeckSpec, CommanderLegality,
    CommanderTracker, DeckValidationError, LETHAL_COMMANDER_DAMAGE, validate_commander_deck,
};
pub use ids::{AbilityId, CardDefId, ObjectId, PlayerId, ZoneId};
pub use layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, EffectiveCharacteristics, Layer,
    PtSublayer, evaluate_layers,
};
pub use mana::{Color, ColorIdentity, ManaCost, ManaError, ManaPool, ManaSymbol, ManaUnit};
pub use stack::{Stack, StackItem, StackItemKind};
pub use state::{
    CounterKind, DestroyReason, FormatRules, GameState, LETHAL_POISON_COUNTERS, LibraryDrawState,
    LossReason, PermanentState, PlayerState, PlayerStatus, SbaAction, TapState,
};
pub use triggers::{
    PendingTrigger, ReplacementEffect, ReplacementEvent, ReplacementKind, ReplacementOutcome,
    ReplacementState, TriggerTiming, TriggeredEntry, apply_replacement, push_triggers_apnap,
    queue_triggers_apnap,
};
pub use turn::{
    BeginningStep, CombatStep, EndingStep, Phase, PriorityOutcome, PriorityState, StepOrPhase,
    TurnOrder, TurnOrderError,
};
pub use zones::{ZoneContents, ZoneKind};

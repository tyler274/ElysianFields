//! Typed intermediate representation for compiled Magic: The Gathering Oracle rules.

use std::str::FromStr;

use ef_mtg_card_factory::MechanicBindingKind;
use ef_mtg_cr::{ComprehensiveRules, RuleNumber, RuleSection};
use ef_mtg_oracle::CardLayout;
use serde::{Deserialize, Serialize};

use crate::error::OracleCompilerError;

/// Validated Comprehensive Rules citation linked to `ef-mtg-cr` identifiers.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CrCitation {
    /// Parsed typed rule number (`major`, optional `sub`, optional `letter`).
    pub rule_number: RuleNumber,
    /// Top-level CR section containing this rule.
    pub section: RuleSection,
    /// Canonical human-readable label (for example, `"CR 603.2"`).
    pub label: String,
}

impl CrCitation {
    /// Builds a validated citation from a typed [`RuleNumber`].
    #[must_use]
    pub fn from_rule(rule_number: RuleNumber) -> Self {
        let section = rule_number
            .section()
            .unwrap_or(RuleSection::SpellsAbilitiesAndEffects);
        Self {
            rule_number,
            section,
            label: format!("CR {rule_number}"),
        }
    }

    /// Parses a citation string such as `"CR 603.2"` or `"704.5s"`.
    pub fn parse(raw: &str) -> Result<Self, OracleCompilerError> {
        let trimmed = raw
            .trim()
            .strip_prefix("CR ")
            .or_else(|| raw.trim().strip_prefix("cr "))
            .unwrap_or_else(|| raw.trim());
        let first_token = trimmed.split_whitespace().next().unwrap_or(trimmed);
        let rule_number = RuleNumber::from_str(first_token).map_err(|source| {
            OracleCompilerError::InvalidCrCitation {
                citation: raw.to_owned(),
                source,
            }
        })?;
        Ok(Self::from_rule(rule_number))
    }

    /// Extracts a citation from an `ef-mtg-mechanics` constant string, returning `None` if unparseable.
    #[must_use]
    pub fn from_mechanics_const(raw: &str) -> Option<Self> {
        Self::parse(raw).ok()
    }
}

/// Checks that every citation in `citations` resolves inside a parsed [`ComprehensiveRules`] document,
/// returning labels that were missing.
#[must_use]
pub fn find_missing_cr_citations(citations: &[CrCitation], cr: &ComprehensiveRules) -> Vec<String> {
    let mut missing = Vec::new();
    for citation in citations {
        let found = cr.get_rule(citation.rule_number).is_some()
            || cr
                .get_extended_rule(&citation.rule_number.to_string())
                .is_some();
        if !found {
            missing.push(citation.label.clone());
        }
    }
    missing
}

/// Duration governing how long an effect or continuous modification lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DurationKind {
    /// Static duration active while the source permanent remains on the battlefield.
    Permanent,
    /// Lasts until the cleanup step of the current turn (CR 514.2).
    UntilEndOfTurn,
    /// Lasts until the beginning of the controller's next turn.
    UntilYourNextTurn,
    /// Lasts until the end of the combat phase.
    UntilEndOfCombat,
    /// One-shot effect resolved immediately.
    OneShot,
    /// Lasts only during the current turn without modifying permanent layers.
    ThisTurn,
    /// Conditional duration while the source remains controlled.
    AsLongAsControlled,
    /// Conditional duration while a linked card remains exiled.
    ForAsLongAsExiled,
}

/// Entity kind matched by a [`TargetSelector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    /// Any legal damageable target (creature, player, planeswalker, or battle).
    AnyTarget,
    /// Creature permanent or spell.
    Creature,
    /// Player target.
    Player,
    /// Opponent target.
    Opponent,
    /// Each player (non-targeted symmetric scope).
    EachPlayer,
    /// Permanent of any type.
    Permanent,
    /// Nonland permanent.
    NonlandPermanent,
    /// Spell on the stack.
    Spell,
    /// Artifact permanent or card.
    Artifact,
    /// Enchantment permanent or card.
    Enchantment,
    /// Land permanent or card.
    Land,
    /// Planeswalker permanent.
    Planeswalker,
    /// Battle permanent.
    Battle,
    /// Card in a graveyard.
    CardInGraveyard,
    /// Attached creature (equipped or enchanted).
    AttachedCreature,
    /// Self-reference (`CARDNAME`).
    SelfCard,
    /// Unclassified target entity preserved verbatim.
    Custom,
}

/// Controller ownership constraint for a [`TargetSelector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerScope {
    /// Any controller.
    Any,
    /// Controlled by the source's controller.
    You,
    /// Controlled by an opponent.
    Opponent,
    /// Applies across every player or controller.
    Each,
}

/// Cardinality matched by a [`TargetSelector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetCount {
    /// Exactly `n` objects or players.
    Exact(u8),
    /// Up to `n` objects or players.
    UpTo(u8),
    /// Every matching object or player.
    All,
    /// Variable `X` objects or players.
    X,
}

/// Structured target or affected-object selector extracted from Oracle text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSelector {
    /// Primary entity kind targeted or affected.
    pub kind: TargetKind,
    /// Controller filter constraint.
    pub controller_scope: ControllerScope,
    /// Cardinality selector.
    pub count: TargetCount,
    /// Additional qualifiers such as `"non-Aura"`, `"tapped"`, or `"attacking"`.
    pub qualifiers: Vec<String>,
    /// Original target phrase snippet.
    pub raw_phrase: String,
}

/// Individual mana or cost symbol token extracted from `{...}` notation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaSymbolIr {
    /// Generic mana amount such as `{2}`.
    Generic(u16),
    /// Variable mana symbol `{X}`.
    VariableX,
    /// Colored mana symbol (`W`, `U`, `B`, `R`, `G`).
    Colored(char),
    /// Colorless mana symbol `{C}`.
    Colorless,
    /// Tap symbol `{T}`.
    Tap,
    /// Untap symbol `{Q}`.
    Untap,
    /// Energy symbol `{E}`.
    Energy,
    /// Snow mana symbol `{S}`.
    Snow,
    /// Hybrid mana symbol such as `{W/U}` or `{2/B}`.
    Hybrid(String),
    /// Phyrexian mana symbol such as `{R/P}`.
    Phyrexian(String),
    /// Any other brace-delimited symbol preserved verbatim.
    Raw(String),
}

/// Variable `X`-cost metadata captured across a card's mana cost, activations, and effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XCostSpec {
    /// `true` if `{X}` appears in the card's printed mana cost.
    pub in_mana_cost: bool,
    /// `true` if `{X}` appears in an activated ability cost.
    pub in_activated_cost: bool,
    /// Number of standalone `X` references inside compiled effects.
    pub effect_x_references: usize,
    /// Optional restriction text such as `"X can't be 0"`.
    pub constraint: Option<String>,
}

/// Event category for a [`TriggerCondition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerKind {
    /// Enters-the-battlefield trigger (CR 603.6a).
    EntersTheBattlefield,
    /// Leaves-the-battlefield trigger (CR 603.6c).
    LeavesTheBattlefield,
    /// Dies trigger (put into a graveyard from the battlefield).
    Dies,
    /// Attack declaration trigger (CR 508.1m).
    Attacks,
    /// Block declaration trigger (CR 509.1h).
    Blocks,
    /// Deals combat damage trigger.
    DealsCombatDamage,
    /// Beginning of upkeep trigger.
    BeginningOfUpkeep,
    /// Beginning of combat trigger.
    BeginningOfCombat,
    /// Beginning of precombat main phase trigger.
    BeginningOfPrecombatMain,
    /// Beginning of end step trigger.
    BeginningOfEndStep,
    /// End of turn trigger.
    EndOfTurn,
    /// Card draw trigger.
    YouDraw,
    /// Spell cast trigger.
    YouCastSpell,
    /// Saga chapter trigger (CR 714).
    SagaChapter,
    /// Delayed triggered ability (CR 603.7).
    Delayed,
    /// Other event trigger preserved verbatim.
    OtherEvent,
}

/// Structured trigger header for a triggered ability (CR 603).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerCondition {
    /// Classified trigger event kind.
    pub kind: TriggerKind,
    /// Normalized subject noun (for example, `"CARDNAME"` or `"a creature"`).
    pub subject: String,
    /// `true` when the trigger schedules a delayed event (CR 603.7).
    pub delayed: bool,
    /// Optional Saga chapter numeral prefix (for example, `"I"`, `"II"`, `"I, II"`).
    pub chapter_spec: Option<String>,
    /// Original normalized trigger header text.
    pub raw_trigger: String,
}

/// Tap/untap cost component inside an [`ActivatedCost`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TapCostKind {
    /// No tap or untap symbol in the cost.
    None,
    /// Requires tapping the source (`{T}`).
    Tap,
    /// Requires untapping the source (`{Q}`).
    Untap,
}

/// Activated ability family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivatedCostKind {
    /// Standard activated ability (CR 602).
    Standard,
    /// Mana-producing activated ability (CR 605).
    ManaAbility,
    /// Planeswalker loyalty ability (CR 306.5).
    Loyalty,
    /// Equipment `Equip` ability (CR 702.6).
    Equip,
}

/// Structured activation cost components (CR 602.2 / CR 605 / CR 306.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivatedCost {
    /// Ability activation family.
    pub kind: ActivatedCostKind,
    /// Tap or untap requirement.
    pub tap_action: TapCostKind,
    /// Mana and symbol tokens present in the cost.
    pub mana_symbols: Vec<ManaSymbolIr>,
    /// `true` when `{X}` appears in the activation cost.
    pub has_x: bool,
    /// Optional sacrifice cost component.
    pub sacrifice: Option<String>,
    /// Optional discard cost component.
    pub discard: Option<String>,
    /// Optional exile cost component.
    pub exile: Option<String>,
    /// Optional life payment amount.
    pub pay_life: Option<u32>,
    /// Optional counter-removal clause.
    pub remove_counters: Option<String>,
    /// Optional planeswalker loyalty delta (for example, `"+1"`, `"-2"`, `"-X"`).
    pub loyalty_delta: Option<String>,
    /// Original normalized cost text.
    pub raw_cost: String,
}

/// Continuous effect mapped onto the CR 613 layer system (`1..=7`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaticLayerEffect {
    /// Primary CR 613 layer (`1` copy .. `7` power/toughness).
    pub layer: u8,
    /// Optional CR 613.4 sublayer label (for example, `"7b"`, `"7c"`, `"7d"`).
    pub sublayer: Option<String>,
    /// Optional additive P/T delta (for example, `(+2, +1)` or `(-1, -1)`).
    pub pt_delta: Option<(i32, i32)>,
    /// Optional base P/T setting (for example, `(1, 1)`).
    pub base_pt: Option<(i32, i32)>,
    /// Keywords granted by this static effect.
    pub granted_keywords: Vec<String>,
    /// `true` when the effect removes all abilities (CR 613.1f).
    pub removes_all_abilities: bool,
    /// Objects affected by this continuous effect.
    pub target: TargetSelector,
    /// Active duration of the effect.
    pub duration: DurationKind,
    /// Original normalized rule text.
    pub raw_rule: String,
}

/// Replacement or prevention pattern family (CR 614–616).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementKind {
    /// Enters the battlefield tapped.
    EntersTapped,
    /// Enters with one or more counters.
    EntersWithCounters,
    /// Damage prevention shield (CR 615).
    PreventDamage,
    /// Damage redirection or replacement.
    ReplaceDamage,
    /// Zone-change redirection (for example, graveyard to exile).
    ZoneChangeRedirect,
    /// Draw event replacement.
    DrawReplacement,
    /// Token or counter multiplier (`twice that many`, `double`).
    TokenOrCounterMultiplier,
    /// Skipped step, phase, or turn.
    SkipStepOrPhase,
    /// Uncounterable spell or ability clause.
    CantBeCountered,
    /// Choice made as the permanent enters the battlefield.
    AsEntersChoice,
    /// Generic `if ... would ..., ... instead` replacement template.
    GenericInstead,
}

/// Structured replacement or prevention effect template (CR 614–616).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementTemplate {
    /// Classified replacement/prevention family.
    pub kind: ReplacementKind,
    /// Event pattern intercepted.
    pub event_pattern: String,
    /// Replacement or prevention action taken.
    pub replacement_action: String,
    /// Optional target or affected object scope.
    pub target: Option<TargetSelector>,
    /// `true` when this is a CR 615 prevention effect rather than a pure CR 614 replacement.
    pub is_prevention: bool,
    /// Original normalized rule text.
    pub raw_rule: String,
}

/// Summary of a resolved effect body attached to triggers, activations, modes, or spells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledEffectSummary {
    /// Damage clause summary, if present.
    pub deal_damage: Option<String>,
    /// Draw clause summary, if present.
    pub draw_cards: Option<String>,
    /// Destroy/exile clause summary, if present.
    pub destroy_or_exile: Option<String>,
    /// Token creation summary, if present.
    pub create_token: Option<String>,
    /// Counter manipulation summary, if present.
    pub counters: Option<String>,
    /// Mana symbols added by this effect.
    pub mana_added: Vec<ManaSymbolIr>,
    /// Targets or affected scopes extracted from the effect text.
    pub targets: Vec<TargetSelector>,
    /// Effect duration.
    pub duration: DurationKind,
    /// `true` when the effect references variable `X`.
    pub uses_x: bool,
    /// Original normalized effect text.
    pub raw_effect: String,
}

/// One selectable option inside a [`ModalChoice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalMode {
    /// Zero-based mode index.
    pub index: usize,
    /// Normalized mode text.
    pub text: String,
    /// Structured summary compiled from the mode text.
    pub compiled_effect: Box<CompiledEffectSummary>,
}

/// Modal choice specification (`Choose one — • ...`, CR 700.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalChoice {
    /// Header selection instruction (for example, `"Choose one"`).
    pub pick_rule: String,
    /// Minimum modes chosen.
    pub min_picks: u8,
    /// Maximum modes chosen.
    pub max_picks: u8,
    /// Ordered selectable modes.
    pub modes: Vec<ModalMode>,
}

/// Root cause recorded in an [`UnsupportedClause`] diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnsupportedReason {
    /// Unbalanced `{` or `}` symbol braces in raw Oracle text.
    MalformedSymbolBrace,
    /// Clause became empty after stripping reminder text.
    EmptyAfterNormalization,
    /// Clause matched a static/exotic phrase with no executable template yet.
    PartialTemplateMatch,
    /// Clause did not match any known rule template.
    UnrecognizedClause,
    /// Exotic/meta rule requiring custom engine intervention (for example, coin-flip or restart).
    ExternalOrMetaRule,
}

/// Structured fallback diagnostic emitted when a clause cannot be fully compiled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedClause {
    /// Zero-based clause index inside the card's Oracle text.
    pub clause_index: usize,
    /// Categorized failure reason.
    pub reason: UnsupportedReason,
    /// Estimated parser confidence in basis points (`0..=10_000`).
    pub confidence_bps: u32,
    /// Original raw clause text before normalization.
    pub raw_text: String,
    /// Normalized text after self-name substitution and reminder stripping.
    pub normalized_text: String,
    /// Human-readable diagnostic explanation.
    pub diagnostic: String,
    /// Best-guess Comprehensive Rules section for follow-up implementation.
    pub suggested_cr_section: Option<RuleSection>,
}

/// Top-level typed IR node emitted for each Oracle clause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompiledRule {
    /// Triggered or delayed triggered ability (CR 603 / CR 714).
    Triggered {
        /// Structured trigger condition.
        trigger: TriggerCondition,
        /// Resolution effect summary.
        effect: CompiledEffectSummary,
        /// Comprehensive Rules citations.
        citations: Vec<CrCitation>,
        /// Compiler confidence in basis points (`0..=10_000`).
        confidence_bps: u32,
    },
    /// Activated ability including mana, loyalty, and Equip abilities (CR 602 / CR 605 / CR 306.5).
    Activated {
        /// Structured activation cost.
        cost: ActivatedCost,
        /// Resolution effect summary.
        effect: CompiledEffectSummary,
        /// `true` when this qualifies as a CR 605 mana ability.
        is_mana_ability: bool,
        /// Comprehensive Rules citations.
        citations: Vec<CrCitation>,
        /// Compiler confidence in basis points (`0..=10_000`).
        confidence_bps: u32,
    },
    /// Continuous static layer effect (CR 613).
    StaticLayer {
        /// Structured layer effect.
        effect: StaticLayerEffect,
        /// Comprehensive Rules citations.
        citations: Vec<CrCitation>,
        /// Compiler confidence in basis points (`0..=10_000`).
        confidence_bps: u32,
    },
    /// Replacement or prevention effect (CR 614–616).
    Replacement {
        /// Structured replacement template.
        template: ReplacementTemplate,
        /// Comprehensive Rules citations.
        citations: Vec<CrCitation>,
        /// Compiler confidence in basis points (`0..=10_000`).
        confidence_bps: u32,
    },
    /// Modal spell or ability choice list (CR 700.2).
    Modal {
        /// Structured modal choice spec.
        modal: ModalChoice,
        /// Comprehensive Rules citations.
        citations: Vec<CrCitation>,
        /// Compiler confidence in basis points (`0..=10_000`).
        confidence_bps: u32,
    },
    /// One-shot imperative spell resolution effect.
    SpellEffect {
        /// Structured effect summary.
        effect: CompiledEffectSummary,
        /// Comprehensive Rules citations.
        citations: Vec<CrCitation>,
        /// Compiler confidence in basis points (`0..=10_000`).
        confidence_bps: u32,
    },
    /// Standalone keyword ability or keyword action line.
    Keyword {
        /// Canonical keyword name.
        keyword: String,
        /// Optional keyword parameter (for example, `"{2}"` in `Ward {2}`).
        parameter: Option<String>,
        /// Comprehensive Rules citations.
        citations: Vec<CrCitation>,
        /// Compiler confidence in basis points (`0..=10_000`).
        confidence_bps: u32,
    },
    /// Alternative or additional casting cost (CR 118.9 / CR 702.34 / CR 702.143).
    AltOrAdditionalCost {
        /// Cost keyword or category (for example, `"flashback"`, `"foretell"`, `"additional_cost"`).
        kind: String,
        /// Mana/symbol tokens parsed from the cost clause.
        cost_symbols: Vec<ManaSymbolIr>,
        /// Original normalized rule text.
        raw_rule: String,
        /// Comprehensive Rules citations.
        citations: Vec<CrCitation>,
        /// Compiler confidence in basis points (`0..=10_000`).
        confidence_bps: u32,
    },
    /// Recursive subgame rule (CR 727).
    Subgame {
        /// Subgame setup rule.
        starting_life_rule: String,
        /// Post-subgame penalty rule.
        penalty_rule: String,
        /// Comprehensive Rules citations.
        citations: Vec<CrCitation>,
        /// Compiler confidence in basis points (`0..=10_000`).
        confidence_bps: u32,
    },
    /// Honest fallback diagnostic for clauses not yet covered by a typed template.
    Unsupported(UnsupportedClause),
}

impl CompiledRule {
    /// Canonical snake_case label identifying this rule variant.
    #[must_use]
    pub const fn kind_label(&self) -> &'static str {
        match self {
            Self::Triggered { .. } => "triggered",
            Self::Activated { .. } => "activated",
            Self::StaticLayer { .. } => "static_layer",
            Self::Replacement { .. } => "replacement",
            Self::Modal { .. } => "modal",
            Self::SpellEffect { .. } => "spell_effect",
            Self::Keyword { .. } => "keyword",
            Self::AltOrAdditionalCost { .. } => "alt_or_additional_cost",
            Self::Subgame { .. } => "subgame",
            Self::Unsupported(_) => "unsupported",
        }
    }

    /// Returns `true` if this clause compiled cleanly to a non-fallback IR node.
    #[must_use]
    pub const fn is_compiled(&self) -> bool {
        !matches!(self, Self::Unsupported(_))
    }

    /// Returns `true` if this clause emitted an [`UnsupportedClause`] diagnostic.
    #[must_use]
    pub const fn is_unsupported(&self) -> bool {
        matches!(self, Self::Unsupported(_))
    }

    /// Returns the compiler confidence score in basis points (`0..=10_000`).
    #[must_use]
    pub const fn confidence_bps(&self) -> u32 {
        match self {
            Self::Triggered { confidence_bps, .. }
            | Self::Activated { confidence_bps, .. }
            | Self::StaticLayer { confidence_bps, .. }
            | Self::Replacement { confidence_bps, .. }
            | Self::Modal { confidence_bps, .. }
            | Self::SpellEffect { confidence_bps, .. }
            | Self::Keyword { confidence_bps, .. }
            | Self::AltOrAdditionalCost { confidence_bps, .. }
            | Self::Subgame { confidence_bps, .. } => *confidence_bps,
            Self::Unsupported(u) => u.confidence_bps,
        }
    }

    /// Returns the CR citations attached to this rule node.
    #[must_use]
    pub fn citations(&self) -> &[CrCitation] {
        match self {
            Self::Triggered { citations, .. }
            | Self::Activated { citations, .. }
            | Self::StaticLayer { citations, .. }
            | Self::Replacement { citations, .. }
            | Self::Modal { citations, .. }
            | Self::SpellEffect { citations, .. }
            | Self::Keyword { citations, .. }
            | Self::AltOrAdditionalCost { citations, .. }
            | Self::Subgame { citations, .. } => citations,
            Self::Unsupported(_) => &[],
        }
    }
}

/// Aggregate compilation outcome for a single card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompilationStatus {
    /// Every clause compiled into a typed non-fallback rule (including vanilla cards with 0 clauses).
    Compiled,
    /// At least one clause compiled AND at least one clause fell back to [`UnsupportedClause`].
    Partial,
    /// Zero clauses compiled cleanly; every clause fell back to [`UnsupportedClause`].
    Fallback,
}

impl CompilationStatus {
    /// Canonical snake_case label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compiled => "compiled",
            Self::Partial => "partial",
            Self::Fallback => "fallback",
        }
    }
}

/// Full compiled rule specification emitted for a single card blueprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledCardRules {
    /// Original canonical card name.
    pub card_name: String,
    /// Set code containing this card.
    pub set_code: String,
    /// Official MTG card layout.
    pub layout: CardLayout,
    /// Aggregate compilation status.
    pub status: CompilationStatus,
    /// Oracle text after `CARDNAME` self-reference normalization.
    pub normalized_oracle_text: String,
    /// Optional variable `X` metadata across mana cost, activations, and effects.
    pub x_cost: Option<XCostSpec>,
    /// Ordered compiled IR nodes covering all clauses.
    pub rules: Vec<CompiledRule>,
    /// Ordered unsupported clause diagnostics (subset matching `CompiledRule::Unsupported`).
    pub unsupported_clauses: Vec<UnsupportedClause>,
    /// Sorted, deduplicated Comprehensive Rules citations across all compiled rules and layout mechanics.
    pub citations: Vec<CrCitation>,
    /// Clause count reported by `ef-mtg-oracle::compile_oracle_text`.
    pub oracle_ir_clause_count: usize,
    /// Fallback clause count reported by `ef-mtg-oracle::compile_oracle_text`.
    pub oracle_ir_fallback_count: usize,
    /// Mechanic binding families inferred by `ef-mtg-card-factory`.
    pub card_factory_bindings: Vec<MechanicBindingKind>,
    /// Average compiler confidence across all clauses in basis points (`0..=10_000`).
    pub confidence_bps: u32,
}

//! Intermediate representation types for synthesized MTG Oracle abilities.

use serde::{Deserialize, Serialize};

/// Minimal card input required by the Oracle ability synthesizer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OracleCardInput {
    /// Printed or Oracle card name.
    pub name: String,
    /// Mana cost string (e.g. `"{2}{U}{U}"`).
    pub mana_cost: String,
    /// Full type line (e.g. `"Legendary Creature — Elf Druid"`).
    pub type_line: String,
    /// Raw Oracle rules text (may include reminder text in parentheses).
    pub oracle_text: String,
    /// Optional printed power string.
    pub power: Option<String>,
    /// Optional printed toughness string.
    pub toughness: Option<String>,
    /// Optional printed starting loyalty string.
    pub loyalty: Option<String>,
}

impl OracleCardInput {
    /// Convenience constructor for a card with name, type line, and Oracle text.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        type_line: impl Into<String>,
        oracle_text: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            mana_cost: String::new(),
            type_line: type_line.into(),
            oracle_text: oracle_text.into(),
            power: None,
            toughness: None,
            loyalty: None,
        }
    }

    /// Builder helper to set the mana cost.
    #[must_use]
    pub fn with_mana_cost(mut self, mana_cost: impl Into<String>) -> Self {
        self.mana_cost = mana_cost.into();
        self
    }

    /// Builder helper to set power and toughness.
    #[must_use]
    pub fn with_pt(mut self, power: impl Into<String>, toughness: impl Into<String>) -> Self {
        self.power = Some(power.into());
        self.toughness = Some(toughness.into());
        self
    }

    /// Builder helper to set starting loyalty.
    #[must_use]
    pub fn with_loyalty(mut self, loyalty: impl Into<String>) -> Self {
        self.loyalty = Some(loyalty.into());
        self
    }
}

/// Comprehensive evergreen, deciduous, and Commander keyword/ability-word recognizer output.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeywordAbility {
    // Evergreen & combat keywords
    Flying,
    FirstStrike,
    DoubleStrike,
    Deathtouch,
    Lifelink,
    Trample,
    Vigilance,
    Haste,
    Reach,
    Menace,
    Indestructible,
    Hexproof,
    HexproofFrom(String),
    Shroud,
    Ward(String),
    ProtectionFrom(String),
    Flash,
    Defender,
    // Commander & deckbuilding keywords
    Partner,
    PartnerWith(String),
    ChooseABackground,
    Companion(String),
    // Alternate & additional costs
    Kicker(String),
    Multikicker(String),
    Flashback(String),
    Overload(String),
    Madness(String),
    Cascade,
    Storm,
    Dredge(u32),
    AffinityFor(String),
    Convoke,
    Delve,
    Cycling(String),
    Unearth(String),
    // Ability words
    Landfall,
    Constellation,
    Prowess,
    // Permanent & combat mechanics
    Equip(String),
    Crew(u32),
    Annihilator(u32),
    Infect,
    Toxic(u32),
    // Additional frequent deciduous/non-evergreen keywords
    Changeling,
    SplitSecond,
    Rebound,
    Buyback(String),
    Extort,
    Myriad,
    Persist,
    Undying,
    Wither,
    Shadow,
    Horsemanship,
    Phasing,
}

impl KeywordAbility {
    /// Canonical lowercase mechanic bucket name used in coverage telemetry histograms.
    #[must_use]
    pub const fn mechanic_key(&self) -> &'static str {
        match self {
            Self::Flying => "flying",
            Self::FirstStrike => "first_strike",
            Self::DoubleStrike => "double_strike",
            Self::Deathtouch => "deathtouch",
            Self::Lifelink => "lifelink",
            Self::Trample => "trample",
            Self::Vigilance => "vigilance",
            Self::Haste => "haste",
            Self::Reach => "reach",
            Self::Menace => "menace",
            Self::Indestructible => "indestructible",
            Self::Hexproof => "hexproof",
            Self::HexproofFrom(_) => "hexproof_from",
            Self::Shroud => "shroud",
            Self::Ward(_) => "ward",
            Self::ProtectionFrom(_) => "protection_from",
            Self::Flash => "flash",
            Self::Defender => "defender",
            Self::Partner => "partner",
            Self::PartnerWith(_) => "partner_with",
            Self::ChooseABackground => "choose_a_background",
            Self::Companion(_) => "companion",
            Self::Kicker(_) => "kicker",
            Self::Multikicker(_) => "multikicker",
            Self::Flashback(_) => "flashback",
            Self::Overload(_) => "overload",
            Self::Madness(_) => "madness",
            Self::Cascade => "cascade",
            Self::Storm => "storm",
            Self::Dredge(_) => "dredge",
            Self::AffinityFor(_) => "affinity_for",
            Self::Convoke => "convoke",
            Self::Delve => "delve",
            Self::Cycling(_) => "cycling",
            Self::Unearth(_) => "unearth",
            Self::Landfall => "landfall",
            Self::Constellation => "constellation",
            Self::Prowess => "prowess",
            Self::Equip(_) => "equip",
            Self::Crew(_) => "crew",
            Self::Annihilator(_) => "annihilator",
            Self::Infect => "infect",
            Self::Toxic(_) => "toxic",
            Self::Changeling => "changeling",
            Self::SplitSecond => "split_second",
            Self::Rebound => "rebound",
            Self::Buyback(_) => "buyback",
            Self::Extort => "extort",
            Self::Myriad => "myriad",
            Self::Persist => "persist",
            Self::Undying => "undying",
            Self::Wither => "wither",
            Self::Shadow => "shadow",
            Self::Horsemanship => "horsemanship",
            Self::Phasing => "phasing",
        }
    }

    /// Returns `true` if this keyword defines an alternate casting or activation cost.
    #[must_use]
    pub const fn is_alternate_cost(&self) -> bool {
        matches!(
            self,
            Self::Flashback(_)
                | Self::Overload(_)
                | Self::Madness(_)
                | Self::Unearth(_)
                | Self::Cycling(_)
                | Self::Buyback(_)
        )
    }
}

/// Trigger event classification for triggered abilities.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerEvent {
    EntersBattlefield,
    Dies,
    Attacks,
    DealsCombatDamage,
    Upkeep,
    EndStep,
    CastSpell,
    Landfall,
    DrawCard,
    Custom(String),
}

impl TriggerEvent {
    /// Canonical lowercase telemetry key.
    #[must_use]
    pub const fn metric_key(&self) -> &'static str {
        match self {
            Self::EntersBattlefield => "trigger_etb",
            Self::Dies => "trigger_dies",
            Self::Attacks => "trigger_attacks",
            Self::DealsCombatDamage => "trigger_combat_damage",
            Self::Upkeep => "trigger_upkeep",
            Self::EndStep => "trigger_end_step",
            Self::CastSpell => "trigger_cast_spell",
            Self::Landfall => "trigger_landfall",
            Self::DrawCard => "trigger_draw_card",
            Self::Custom(_) => "trigger_custom",
        }
    }
}

/// Parsed triggered ability (`When` / `Whenever` / `At the beginning of`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerClause {
    /// Classified event kind.
    pub event: TriggerEvent,
    /// Raw trigger condition phrase before the comma.
    pub condition_note: String,
    /// Whether the effect includes `"you may"`.
    pub optional: bool,
    /// Optional `"unless ..."` tax clause if present.
    pub unless_clause: Option<String>,
    /// Parsed atomic effects triggered on resolution.
    pub effects: Vec<AtomicEffect>,
    /// Original normalized Oracle clause text.
    pub raw_text: String,
}

/// Atomic activation cost element inside `<cost>: <effect>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostAtom {
    Mana(String),
    Tap,
    Untap,
    Sacrifice(String),
    Discard(u32),
    PayLife(u32),
    Loyalty(i32),
    ExileFromGraveyard(u32),
    RemoveCounter(String),
    Custom(String),
}

/// Parsed activated ability (`<cost>: <effect>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivatedClause {
    /// Structured cost elements parsed before the colon.
    pub costs: Vec<CostAtom>,
    /// `true` when this ability adds mana and has no targeting requirements.
    pub is_mana_ability: bool,
    /// Present for planeswalker loyalty abilities (`+N`, `-N`, `0`).
    pub loyalty_delta: Option<i32>,
    /// `true` when restricted with `"Activate only as a sorcery"`.
    pub sorcery_speed_only: bool,
    /// Parsed atomic effects executed on resolution.
    pub effects: Vec<AtomicEffect>,
    /// Original normalized clause text.
    pub raw_text: String,
}

/// Single bullet option inside a modal spell or ability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalModeSpec {
    /// Zero-based mode index.
    pub index: usize,
    /// Atomic effects for this mode.
    pub effects: Vec<AtomicEffect>,
    /// Mode text without the leading bullet.
    pub raw_text: String,
}

/// Parsed modal choice block (`Choose one —`, `Choose two —`, `Choose one or more —`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalClause {
    /// Prompt header text.
    pub selection_prompt: String,
    /// Minimum selectable modes.
    pub min_choices: u8,
    /// Maximum selectable modes.
    pub max_choices: u8,
    /// Whether the same mode may be selected more than once.
    pub allow_repeat: bool,
    /// Available bullet modes.
    pub modes: Vec<ModalModeSpec>,
}

/// Parsed Saga chapter ability (`I —`, `II —`, `III —`, `I, II —`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaChapterClause {
    /// Chapter numbers that trigger this ability.
    pub chapters: Vec<u8>,
    /// Atomic effects for the chapter ability.
    pub effects: Vec<AtomicEffect>,
    /// Raw chapter effect text.
    pub raw_text: String,
}

/// Parsed replacement or entry modification effect (CR 614).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementEffectIr {
    /// Permanent enters the battlefield tapped.
    EntersTapped,
    /// Permanent enters with counters (fixed count or dynamic expression note).
    EntersWithCounters {
        count: EffectAmount,
        counter_type: String,
    },
    /// General `If ... would ..., ... instead` replacement effect.
    WouldReplace {
        condition: String,
        replacement: String,
    },
    /// Damage prevention replacement (`Prevent all/next N damage`).
    PreventDamage { detail: String },
}

/// Numeric quantity used inside atomic effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectAmount {
    Fixed(u32),
    VariableX,
    EachMatching(String),
}

/// Global sweep action used by [`AtomicEffect::BoardWipe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WipeAction {
    Destroy,
    Exile,
    Bounce,
}

/// Tap state change action used by [`AtomicEffect::TapOrUntap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TapAction {
    Tap,
    Untap,
    TapOrUntap,
}

/// Executable core atomic effect emitted by the synthesizer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtomicEffect {
    DrawCards {
        count: EffectAmount,
        target: String,
    },
    DealDamage {
        amount: EffectAmount,
        target: String,
    },
    DestroyTarget {
        target: String,
        cant_regenerate: bool,
    },
    ExileTarget {
        target: String,
    },
    CounterTargetSpell {
        target: String,
        conditional_cost: Option<String>,
    },
    GainLife {
        amount: EffectAmount,
        target: String,
    },
    LoseLife {
        amount: EffectAmount,
        target: String,
    },
    CreateTokens {
        count: EffectAmount,
        power: Option<i32>,
        toughness: Option<i32>,
        name_or_types: String,
    },
    AddMana {
        symbols: String,
    },
    SearchLibrary {
        filter: String,
        destination: String,
        shuffle: bool,
    },
    Mill {
        count: EffectAmount,
        target: String,
    },
    Scry {
        count: u32,
    },
    Surveil {
        count: u32,
    },
    PumpCreature {
        power: i32,
        toughness: i32,
        target: String,
        until_end_of_turn: bool,
        keywords: Vec<String>,
    },
    BoardWipe {
        filter: String,
        action: WipeAction,
        cant_regenerate: bool,
    },
    ReturnFromGraveyard {
        filter: String,
        destination: String,
    },
    BounceToHand {
        target: String,
    },
    StartSubgame,
    BecomeMonarch,
    TakeInitiative,
    ExtraTurn {
        target: String,
    },
    TapOrUntap {
        action: TapAction,
        target: String,
    },
    PutCounters {
        count: EffectAmount,
        counter_type: String,
        target: String,
    },
    Regenerate {
        target: String,
    },
    DiscardCards {
        count: EffectAmount,
        target: String,
    },
    SacrificePermanent {
        filter: String,
        target: String,
    },
    GrantAbility {
        target: String,
        ability: String,
    },
    LookAtTopLibrary {
        count: u32,
        target: String,
    },
}

impl AtomicEffect {
    /// Canonical lowercase telemetry key for effect histograms.
    #[must_use]
    pub const fn metric_key(&self) -> &'static str {
        match self {
            Self::DrawCards { .. } => "effect_draw_cards",
            Self::DealDamage { .. } => "effect_deal_damage",
            Self::DestroyTarget { .. } => "effect_destroy_target",
            Self::ExileTarget { .. } => "effect_exile_target",
            Self::CounterTargetSpell { .. } => "effect_counter_spell",
            Self::GainLife { .. } => "effect_gain_life",
            Self::LoseLife { .. } => "effect_lose_life",
            Self::CreateTokens { .. } => "effect_create_tokens",
            Self::AddMana { .. } => "effect_add_mana",
            Self::SearchLibrary { .. } => "effect_search_library",
            Self::Mill { .. } => "effect_mill",
            Self::Scry { .. } => "effect_scry",
            Self::Surveil { .. } => "effect_surveil",
            Self::PumpCreature { .. } => "effect_pump_creature",
            Self::BoardWipe { .. } => "effect_board_wipe",
            Self::ReturnFromGraveyard { .. } => "effect_return_from_graveyard",
            Self::BounceToHand { .. } => "effect_bounce_to_hand",
            Self::StartSubgame => "effect_start_subgame",
            Self::BecomeMonarch => "effect_become_monarch",
            Self::TakeInitiative => "effect_take_initiative",
            Self::ExtraTurn { .. } => "effect_extra_turn",
            Self::TapOrUntap { .. } => "effect_tap_or_untap",
            Self::PutCounters { .. } => "effect_put_counters",
            Self::Regenerate { .. } => "effect_regenerate",
            Self::DiscardCards { .. } => "effect_discard_cards",
            Self::SacrificePermanent { .. } => "effect_sacrifice_permanent",
            Self::GrantAbility { .. } => "effect_grant_ability",
            Self::LookAtTopLibrary { .. } => "effect_look_top_library",
        }
    }
}

/// Overall synthesis coverage grade for a compiled card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompilationGrade {
    /// Every non-empty clause compiled into structured IR with zero unsupported clauses.
    Full,
    /// At least one clause compiled, and at least one clause remained unsupported.
    Partial,
    /// No structured keywords, abilities, replacements, or effects were recognized.
    Fallback,
}

/// Complete synthesized IR artifact produced from an [`OracleCardInput`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledAbilityIr {
    /// Card name from input.
    pub card_name: String,
    /// Mana cost string from input.
    pub mana_cost: String,
    /// Type line from input.
    pub type_line: String,
    /// Recognized keywords and ability words.
    pub keywords: Vec<KeywordAbility>,
    /// Parsed triggered abilities.
    pub triggers: Vec<TriggerClause>,
    /// Parsed activated abilities (including mana & planeswalker loyalty).
    pub activated: Vec<ActivatedClause>,
    /// Parsed modal choice blocks.
    pub modals: Vec<ModalClause>,
    /// Parsed Saga chapter abilities.
    pub saga_chapters: Vec<SagaChapterClause>,
    /// Parsed replacement and entry-modification effects.
    pub replacements: Vec<ReplacementEffectIr>,
    /// Top-level spell/static atomic effects.
    pub spell_effects: Vec<AtomicEffect>,
    /// Normalized clauses that did not match a structured pattern.
    pub unsupported_clauses: Vec<String>,
    /// Overall compilation grade.
    pub grade: CompilationGrade,
    /// `true` if any alternate casting/activation cost keyword was detected.
    pub has_alternate_cost: bool,
    /// `true` if card qualifies as a commander candidate (`Legendary Creature` or Partner/Background text).
    pub is_commander_candidate: bool,
    /// Deterministic FNV-1a 64-bit digest over the synthesized IR.
    pub ir_digest: u64,
}

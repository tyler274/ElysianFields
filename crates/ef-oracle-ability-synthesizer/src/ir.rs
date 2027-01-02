//! Intermediate representation types for synthesized MTG Oracle abilities.

use serde::{Deserialize, Serialize};

/// Minimal card input required by the Oracle ability synthesizer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OracleCardInput {
    /// Printed or Oracle card name.
    pub name: String,
    /// Mana cost string (e.g. `"{2}{U}{U}"`).
    pub mana_cost: String,
    /// Full type line (e.g. `"Legendary Creature - Elf Druid"`).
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
    // Wave 2 high-ROI keywords
    Entwine(String),
    Megamorph(String),
    Ascend,
    DoctorsCompanion,
    Soulshift(u32),
    Improvise,
    Fuse,
    Prototype(String),
    StartYourEngines,
    Fabricate(u32),
    Rampage(u32),
    Modular(String),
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
            Self::Entwine(_) => "entwine",
            Self::Megamorph(_) => "megamorph",
            Self::Ascend => "ascend",
            Self::DoctorsCompanion => "doctors_companion",
            Self::Soulshift(_) => "soulshift",
            Self::Improvise => "improvise",
            Self::Fuse => "fuse",
            Self::Prototype(_) => "prototype",
            Self::StartYourEngines => "start_your_engines",
            Self::Fabricate(_) => "fabricate",
            Self::Rampage(_) => "rampage",
            Self::Modular(_) => "modular",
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
                | Self::Entwine(_)
                | Self::Megamorph(_)
                | Self::Prototype(_)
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
    LeavesBattlefield,
    Blocks,
    BecomesBlocked,
    BecomesTapped,
    BecomesUntapped,
    GainsLife,
    LosesLife,
    DiscardsCard,
    SacrificesPermanent,
    CounterPlaced,
    SpellTargeted,
    BeginningOfCombat,
    BeginningOfDrawStep,
    EntersGraveyardFromAnywhere,
    LeavesGraveyard,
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
            Self::LeavesBattlefield => "trigger_ltb",
            Self::Blocks => "trigger_blocks",
            Self::BecomesBlocked => "trigger_becomes_blocked",
            Self::BecomesTapped => "trigger_becomes_tapped",
            Self::BecomesUntapped => "trigger_becomes_untapped",
            Self::GainsLife => "trigger_gains_life",
            Self::LosesLife => "trigger_loses_life",
            Self::DiscardsCard => "trigger_discards_card",
            Self::SacrificesPermanent => "trigger_sacrifices",
            Self::CounterPlaced => "trigger_counter_placed",
            Self::SpellTargeted => "trigger_spell_targeted",
            Self::BeginningOfCombat => "trigger_beginning_of_combat",
            Self::BeginningOfDrawStep => "trigger_beginning_of_draw_step",
            Self::EntersGraveyardFromAnywhere => "trigger_enters_gy_anywhere",
            Self::LeavesGraveyard => "trigger_leaves_gy",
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

impl TriggerClause {
    /// Returns the CR 603.4 intervening-`if` condition clause when present in `raw_text`.
    #[must_use]
    pub fn intervening_if(&self) -> Option<String> {
        crate::parser::parse_intervening_if(&self.raw_text)
    }
}

/// Atomic activation cost element inside `<cost>: <effect>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostAtom {
    Mana(String),
    Tap,
    Untap,
    Sacrifice(String),
    SacrificeSelf,
    Discard(u32),
    PayLife(u32),
    Loyalty(i32),
    ExileFromGraveyard(u32),
    ExileSelf,
    ExileFromHand(u32),
    BounceSelf,
    RemoveCounter(String),
    RemoveAnyCounter(u32),
    TapUntappedCreature(u32),
    MillSelf(u32),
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

impl ActivatedClause {
    /// Returns `true` when this ability taps the permanent to produce mana (CR 605.1a).
    #[must_use]
    pub fn is_tap_mana_ability(&self) -> bool {
        self.is_mana_ability && self.costs.contains(&CostAtom::Tap)
    }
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

/// Parsed modal choice block (`Choose one -`, `Choose two -`, `Choose one or more -`).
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

/// Parsed Saga chapter ability (`I -`, `II -`, `III -`, `I, II -`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaChapterClause {
    /// Chapter numbers that trigger this ability.
    pub chapters: Vec<u8>,
    /// Atomic effects for the chapter ability.
    pub effects: Vec<AtomicEffect>,
    /// Raw chapter effect text.
    pub raw_text: String,
}

/// Restriction category for continuous static rules (CR 613 / CR 101.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaticRestrictionKind {
    CantAttack,
    CantBlock,
    CantBeBlocked,
    CantBeCountered,
    CantGainLife,
    CantCast,
    CantLoseGame,
    CantWinGame,
    CantSearchLibraries,
    CantActivateAbilities,
    DoesntUntap,
    MustAttackIfAble,
    MustBlockIfAble,
    Other,
}

/// Structured CR 613 continuous static effect or restriction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaticEffectIr {
    /// CR 613.1a Layer 1: copy or clone static replacement/effect.
    CopyOrClone { subject: String, target: String },
    /// CR 613.1d Layer 4: card type or subtype change.
    TypeChange {
        subject: String,
        types: String,
        additive: bool,
    },
    /// CR 613.1e Layer 5: color change.
    ColorChange {
        subject: String,
        colors: String,
        additive: bool,
    },
    /// CR 613.1f Layer 6: static ability grant.
    AbilityGrant { subject: String, ability: String },
    /// CR 613.1f Layer 6: static ability removal.
    AbilityRemoval { subject: String, ability: String },
    /// CR 613.4a Layer 7a: characteristic-defining power/toughness.
    CharacteristicPt { subject: String, expression: String },
    /// CR 613.4b Layer 7b: set base power and toughness.
    SetPt {
        subject: String,
        power: i32,
        toughness: i32,
    },
    /// CR 613.4c Layer 7c: modify power and toughness.
    ModifyPt {
        subject: String,
        power_delta: i32,
        toughness_delta: i32,
        excludes_self: bool,
    },
    /// CR 613.4d Layer 7d: switch power and toughness.
    SwitchPt { subject: String },
    /// Static gameplay prohibition or requirement.
    Restriction {
        kind: StaticRestrictionKind,
        detail: String,
    },
    /// Static casting or activation cost increase/reduction.
    CostModification {
        is_tax: bool,
        amount: String,
        subject: String,
        is_activation: bool,
    },
}

impl StaticEffectIr {
    /// Canonical lowercase telemetry key.
    #[must_use]
    pub const fn metric_key(&self) -> &'static str {
        match self {
            Self::CopyOrClone { .. } => "static_layer1_copy",
            Self::TypeChange { .. } => "static_layer4_type",
            Self::ColorChange { .. } => "static_layer5_color",
            Self::AbilityGrant { .. } => "static_layer6_grant",
            Self::AbilityRemoval { .. } => "static_layer6_remove",
            Self::CharacteristicPt { .. } => "static_layer7a_cda",
            Self::SetPt { .. } => "static_layer7b_set_pt",
            Self::ModifyPt { .. } => "static_layer7c_modify_pt",
            Self::SwitchPt { .. } => "static_layer7d_switch_pt",
            Self::Restriction { .. } => "static_restriction",
            Self::CostModification { .. } => "static_cost_mod",
        }
    }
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
    /// Replacement exiling a permanent/card instead of letting it die or enter a graveyard.
    DiesExileInstead { scope: String },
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
    GainControl {
        target: String,
        until_end_of_turn: bool,
    },
    CopyObject {
        target: String,
        is_spell: bool,
    },
    Fight {
        subject: String,
        target: String,
    },
    DamagePrevent {
        amount: EffectAmount,
        target: String,
    },
    RemoveCounters {
        count: EffectAmount,
        counter_type: String,
        target: String,
    },
    Proliferate,
    Populate,
    Transform {
        target: String,
    },
    Attach {
        attachment: String,
        target: String,
    },
    FlickerExileReturn {
        target: String,
        delayed_end_step: bool,
    },
    PlayFromExile {
        filter: String,
        duration: String,
    },
    SetBasePt {
        target: String,
        power: i32,
        toughness: i32,
    },
    PhaseOut {
        target: String,
    },
    Goad {
        target: String,
    },
    Investigate {
        count: EffectAmount,
    },
    CreatePredefinedToken {
        count: EffectAmount,
        kind: PredefinedTokenKind,
    },
    MoveZone {
        target: String,
        from: String,
        to: String,
    },
    ChooseColor,
    ChooseCreatureType,
    Conditional {
        condition: String,
        then_effects: Vec<AtomicEffect>,
        else_effects: Vec<AtomicEffect>,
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
            Self::GainControl { .. } => "effect_gain_control",
            Self::CopyObject { .. } => "effect_copy_object",
            Self::Fight { .. } => "effect_fight",
            Self::DamagePrevent { .. } => "effect_damage_prevent",
            Self::RemoveCounters { .. } => "effect_remove_counters",
            Self::Proliferate => "effect_proliferate",
            Self::Populate => "effect_populate",
            Self::Transform { .. } => "effect_transform",
            Self::Attach { .. } => "effect_attach",
            Self::FlickerExileReturn { .. } => "effect_flicker",
            Self::PlayFromExile { .. } => "effect_play_from_exile",
            Self::SetBasePt { .. } => "effect_set_base_pt",
            Self::PhaseOut { .. } => "effect_phase_out",
            Self::Goad { .. } => "effect_goad",
            Self::Investigate { .. } => "effect_investigate",
            Self::CreatePredefinedToken { .. } => "effect_create_predefined_token",
            Self::MoveZone { .. } => "effect_move_zone",
            Self::ChooseColor => "effect_choose_color",
            Self::ChooseCreatureType => "effect_choose_creature_type",
            Self::Conditional { .. } => "effect_conditional",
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
    /// Parsed continuous static effects and restrictions (CR 613).
    #[serde(default)]
    pub static_effects: Vec<StaticEffectIr>,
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

impl CompiledAbilityIr {
    /// Returns `true` if any synthesized trigger is a leaves-the-battlefield trigger.
    #[must_use]
    pub fn has_ltb_trigger(&self) -> bool {
        self.triggers
            .iter()
            .any(|t| t.event == TriggerEvent::LeavesBattlefield)
    }

    /// Returns `true` if any replacement exiles dying/graveyard-bound objects instead.
    #[must_use]
    pub fn has_dies_exile_replacement(&self) -> bool {
        self.replacements
            .iter()
            .any(|r| matches!(r, ReplacementEffectIr::DiesExileInstead { .. }))
    }
}

/// Structured classification of mana produced by a mana ability or ritual effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaKind {
    /// Exactly one colored mana symbol (e.g. `{G}`).
    Single(String),
    /// Fixed multi-mana sequence (e.g. `["{W}", "{U}"]`).
    Multi(Vec<String>),
    /// Choice between discrete mana options (e.g. `["{R}", "{W}"]` from `"{R} or {W}"`).
    Choice(Vec<String>),
    /// Mana of any color (optionally restricted to any one color).
    AnyColor {
        count: EffectAmount,
        same_color: bool,
    },
    /// One mana of each of the five colors (`{W}{U}{B}{R}{G}`).
    EachColor,
    /// Mana of a color chosen on entry or earlier resolution.
    ChosenColor,
    /// Colorless mana (`{C}`, `{C}{C}`, etc.).
    Colorless { count: EffectAmount },
    /// Dynamic amount of mana (e.g. `"for each artifact you control"`).
    Dynamic(String),
}

/// Detailed structured description of a mana-producing clause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaProductionSpec {
    /// Classified mana production shape.
    pub kind: ManaKind,
    /// Total quantity of mana produced when statically known.
    pub amount: EffectAmount,
    /// Optional spending restriction (e.g. `"Spend this mana only to cast..."`).
    pub restriction: Option<String>,
}

/// Predefined artifact token archetypes defined in the Comprehensive Rules (CR 111.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PredefinedTokenKind {
    Treasure,
    Food,
    Clue,
    Blood,
    Powerstone,
    Map,
    Gold,
}

impl PredefinedTokenKind {
    /// Canonical capitalized artifact subtype name.
    #[must_use]
    pub const fn artifact_type(self) -> &'static str {
        match self {
            Self::Treasure => "Treasure",
            Self::Food => "Food",
            Self::Clue => "Clue",
            Self::Blood => "Blood",
            Self::Powerstone => "Powerstone",
            Self::Map => "Map",
            Self::Gold => "Gold",
        }
    }

    /// Returns `true` for predefined artifact tokens that tap/sacrifice for mana.
    #[must_use]
    pub const fn is_mana_source(self) -> bool {
        matches!(self, Self::Treasure | Self::Powerstone | Self::Gold)
    }
}

/// Detailed structured specification for a token-creation clause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSpec {
    /// Number of tokens created.
    pub count: EffectAmount,
    /// Creature power if specified.
    pub power: Option<i32>,
    /// Creature toughness if specified.
    pub toughness: Option<i32>,
    /// Predefined CR 111.10 artifact token kind when applicable.
    pub predefined: Option<PredefinedTokenKind>,
    /// Color words parsed from the token description.
    pub colors: Vec<String>,
    /// Whether the token enters tapped.
    pub tapped: bool,
    /// Whether the token is a copy of another permanent.
    pub is_copy: bool,
    /// Granted keyword names appearing after `"with"`.
    pub keywords: Vec<String>,
    /// Normalized description segment for this token.
    pub raw_description: String,
}

/// Structured cost reduction clause for casting spells or activating abilities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostReductionSpec {
    /// Subject clause before `cost`/`costs` (e.g. `"Artifact spells you cast"`).
    pub subject: String,
    /// Reduced mana expression (e.g. `"{1}"`, `"{2}"`, `"{X}"`, `"{G}"`).
    pub amount: String,
    /// `true` when reducing an activation cost (`less to activate`), `false` for casting.
    pub is_activation: bool,
    /// Optional scaling clause (e.g. `"for each creature you control"`).
    pub per_each_clause: Option<String>,
    /// Optional conditional clause (e.g. `"if you control a Dragon"`).
    pub condition: Option<String>,
    /// Optional floor note (e.g. `"less than one mana"`).
    pub minimum_mana_note: Option<String>,
}

/// Structured static or temporary lord power/toughness buff specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LordBuffSpec {
    /// Target/affected scope phrase (e.g. `"Other Elves you control"`).
    pub scope: String,
    /// `true` when the scope excludes self (`"other"`).
    pub excludes_self: bool,
    /// Signed power modification delta (`0` for `X`).
    pub power_delta: i32,
    /// Signed toughness modification delta (`0` for `X`).
    pub toughness_delta: i32,
    /// Inline keyword names granted alongside the P/T buff.
    pub granted_keywords: Vec<String>,
    /// `true` when the buff lasts only until end of turn.
    pub until_end_of_turn: bool,
}

/// Structured static or temporary keyword-grant clause specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeywordGrantSpec {
    /// Affected permanent/creature scope phrase (e.g. `"Creatures you control"`).
    pub scope: String,
    /// `true` when the scope excludes self (`"other"`).
    pub excludes_self: bool,
    /// Keywords granted by this clause.
    pub keywords: Vec<KeywordAbility>,
    /// `true` when the grant lasts only until end of turn.
    pub until_end_of_turn: bool,
}

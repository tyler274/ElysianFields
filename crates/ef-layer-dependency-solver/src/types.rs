//! Core CR 613.1-613.11 data model for objects, effects, predicates, and layers.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Unique permanent, card, or spell identifier.
pub type ObjectId = u64;
/// Unique player seat identifier.
pub type PlayerId = u64;
/// Unique continuous effect identifier.
pub type EffectId = u64;
/// Shared group identifier linking multi-layer parts of a single effect (CR 613.6).
pub type EffectGroupId = u64;
/// Monotonic CR 613.7 timestamp value (smaller values apply earlier).
pub type Timestamp = u64;

/// Ordered continuous-effect layers covering CR 613.1-613.4, 613.10, and 613.11.
///
/// Layer 7 explicitly distinguishes `Layer7c` (P/T modification effects),
/// `Layer7d` (P/T counters, unified with 7c in modern CR 613.4c but exposed as a
/// distinct sub-phase for legacy 7a-7e clarity), and `Layer7e` (P/T switching,
/// CR 613.4d). Because addition commutes before switching, the resulting P/T is
/// mathematically identical to modern CR 613.4c/d.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// CR 613.2a: Copy effects and merging with permanents.
    Layer1a,
    /// CR 613.2b: Face-down spells and permanents (2/2 colorless nameless creature).
    Layer1b,
    /// CR 613.1b: Control-changing effects.
    Layer2,
    /// CR 613.1c: Text-changing effects.
    Layer3,
    /// CR 613.1d: Type-changing effects (supertypes, card types, subtypes).
    Layer4,
    /// CR 613.1e: Color-changing effects.
    Layer5,
    /// CR 613.1f: Ability-adding, keyword counters, ability-removing, and "can't have" effects.
    Layer6,
    /// CR 613.4a: Characteristic-defining abilities defining power and/or toughness.
    Layer7a,
    /// CR 613.4b: Effects setting base power and/or toughness to specific values.
    Layer7b,
    /// CR 613.4c: Effects modifying power and/or toughness (deltas).
    Layer7c,
    /// Legacy 7d / CR 613.4c counter phase: `+1/+1` and `-1/-1` counters modifying P/T.
    Layer7d,
    /// Legacy 7e / CR 613.4d: Effects switching power and toughness.
    Layer7e,
    /// CR 613.10: Continuous effects affecting players after object characteristics.
    Layer10Player,
    /// CR 613.11: Continuous effects affecting game rules after all other continuous effects.
    Layer11Rule,
}

impl Layer {
    /// Returns every layer in exact CR 613 evaluation order.
    #[must_use]
    pub const fn all_ordered() -> [Self; 14] {
        [
            Self::Layer1a,
            Self::Layer1b,
            Self::Layer2,
            Self::Layer3,
            Self::Layer4,
            Self::Layer5,
            Self::Layer6,
            Self::Layer7a,
            Self::Layer7b,
            Self::Layer7c,
            Self::Layer7d,
            Self::Layer7e,
            Self::Layer10Player,
            Self::Layer11Rule,
        ]
    }

    /// Returns the canonical CR citation string for this layer or sublayer.
    #[must_use]
    pub const fn cr_citation(self) -> &'static str {
        match self {
            Self::Layer1a => "CR 613.2a",
            Self::Layer1b => "CR 613.2b",
            Self::Layer2 => "CR 613.1b",
            Self::Layer3 => "CR 613.1c",
            Self::Layer4 => "CR 613.1d",
            Self::Layer5 => "CR 613.1e",
            Self::Layer6 => "CR 613.1f",
            Self::Layer7a => "CR 613.4a",
            Self::Layer7b => "CR 613.4b",
            Self::Layer7c => "CR 613.4c",
            Self::Layer7d => "CR 613.4c/7d",
            Self::Layer7e => "CR 613.4d/7e",
            Self::Layer10Player => "CR 613.10",
            Self::Layer11Rule => "CR 613.11",
        }
    }

    /// Returns `true` for object characteristic layers 1a through 7e.
    #[must_use]
    pub const fn is_object_layer(self) -> bool {
        !matches!(self, Self::Layer10Player | Self::Layer11Rule)
    }

    /// Returns `true` for layers 2-6 where CDAs apply before non-CDAs (CR 613.3).
    #[must_use]
    pub const fn partitions_cda_first(self) -> bool {
        matches!(
            self,
            Self::Layer2 | Self::Layer3 | Self::Layer4 | Self::Layer5 | Self::Layer6
        )
    }
}

/// The five Magic colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Color {
    /// White (`W`).
    White,
    /// Blue (`U`).
    Blue,
    /// Black (`B`).
    Black,
    /// Red (`R`).
    Red,
    /// Green (`G`).
    Green,
}

/// Deterministic ordered set of colors (empty denotes colorless).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ColorSet {
    /// Active colors sorted canonically.
    pub colors: BTreeSet<Color>,
}

impl ColorSet {
    /// Empty (colorless) set.
    #[must_use]
    pub fn colorless() -> Self {
        Self {
            colors: BTreeSet::new(),
        }
    }

    /// Single-color set.
    #[must_use]
    pub fn single(color: Color) -> Self {
        let mut colors = BTreeSet::new();
        let _ = colors.insert(color);
        Self { colors }
    }

    /// Builds a color set from an iterator of colors.
    #[must_use]
    pub fn from_colors(iter: impl IntoIterator<Item = Color>) -> Self {
        Self {
            colors: iter.into_iter().collect(),
        }
    }

    /// Returns `true` when the object has no colors.
    #[must_use]
    pub fn is_colorless(&self) -> bool {
        self.colors.is_empty()
    }

    /// Returns `true` if `color` is present.
    #[must_use]
    pub fn contains(&self, color: Color) -> bool {
        self.colors.contains(&color)
    }

    /// Adds a color.
    pub fn insert(&mut self, color: Color) {
        let _ = self.colors.insert(color);
    }

    /// Removes a color.
    pub fn remove(&mut self, color: Color) {
        let _ = self.colors.remove(&color);
    }

    /// Returns `true` if both sets share at least one color.
    #[must_use]
    pub fn shares_color_with(&self, other: &Self) -> bool {
        !self.colors.is_disjoint(&other.colors)
    }
}

/// Game zones relevant to CR 613 interactions (e.g., Yixlid Jailer in graveyards).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    /// The battlefield.
    Battlefield,
    /// A player's graveyard.
    Graveyard,
    /// The exile zone.
    Exile,
    /// A player's hand.
    Hand,
    /// A player's library.
    Library,
    /// The stack.
    Stack,
    /// The command zone.
    Command,
}

/// Counter kinds tracked for Layer 6 keyword counters and Layer 7c/7d P/T counters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterKind {
    /// `+1/+1` stat counter.
    PlusOnePlusOne,
    /// `-1/-1` stat counter.
    MinusOneMinusOne,
    /// Keyword counter (CR 613.1f), e.g., `"flying"`, `"trample"`.
    Keyword(String),
}

/// The five basic land subtypes.
pub const BASIC_LAND_TYPES: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];

/// Characteristic snapshot of a game object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameObject {
    /// Unique object identifier.
    pub object_id: ObjectId,
    /// Display name.
    pub name: String,
    /// Current zone.
    pub zone: Zone,
    /// Current controller.
    pub controller: PlayerId,
    /// Owner.
    pub owner: PlayerId,
    /// Printed mana value (converted mana cost).
    pub mana_value: i32,
    /// Supertypes (e.g., `"Basic"`, `"Legendary"`, `"Snow"`).
    pub supertypes: BTreeSet<String>,
    /// Card types (e.g., `"Land"`, `"Creature"`, `"Artifact"`, `"Enchantment"`).
    pub card_types: BTreeSet<String>,
    /// Subtypes (e.g., `"Mountain"`, `"Swamp"`, `"Aura"`, `"Human"`, `"Wizard"`).
    pub subtypes: BTreeSet<String>,
    /// Colors.
    pub colors: ColorSet,
    /// Active abilities (keywords and static ability tags such as `"static:urborg"`).
    pub abilities: BTreeSet<String>,
    /// Abilities explicitly forbidden by "can't have" effects (CR 613.1f).
    pub cant_have_abilities: BTreeSet<String>,
    /// Text tokens representing replaceable rules words (Layer 3 / CR 612).
    pub text_words: BTreeMap<String, String>,
    /// Current power.
    pub power: i32,
    /// Current toughness.
    pub toughness: i32,
    /// Counters on this object.
    pub counters: BTreeMap<CounterKind, u32>,
    /// Current status tags (e.g., `"face_down"`, `"has_lost_printed_abilities"`).
    pub status_tags: BTreeSet<String>,
}

impl GameObject {
    /// Convenience constructor for a battlefield permanent with default empty metadata.
    #[must_use]
    pub fn permanent(
        object_id: ObjectId,
        name: impl Into<String>,
        controller: PlayerId,
        mana_value: i32,
    ) -> Self {
        Self {
            object_id,
            name: name.into(),
            zone: Zone::Battlefield,
            controller,
            owner: controller,
            mana_value,
            supertypes: BTreeSet::new(),
            card_types: BTreeSet::new(),
            subtypes: BTreeSet::new(),
            colors: ColorSet::colorless(),
            abilities: BTreeSet::new(),
            cant_have_abilities: BTreeSet::new(),
            text_words: BTreeMap::new(),
            power: 0,
            toughness: 0,
            counters: BTreeMap::new(),
            status_tags: BTreeSet::new(),
        }
    }

    /// Returns `true` if this object has the given card type.
    #[must_use]
    pub fn is_card_type(&self, card_type: &str) -> bool {
        self.card_types.contains(card_type)
    }

    /// Returns `true` if this object has the given supertype.
    #[must_use]
    pub fn has_supertype(&self, supertype: &str) -> bool {
        self.supertypes.contains(supertype)
    }

    /// Returns `true` if this object has the given subtype.
    #[must_use]
    pub fn has_subtype(&self, subtype: &str) -> bool {
        self.subtypes.contains(subtype)
    }

    /// Returns `true` if this object is a creature on the battlefield.
    #[must_use]
    pub fn is_creature_on_battlefield(&self) -> bool {
        self.zone == Zone::Battlefield && self.card_types.contains("Creature")
    }

    /// Returns `true` if this object is a nonbasic land on the battlefield.
    #[must_use]
    pub fn is_nonbasic_land(&self) -> bool {
        self.zone == Zone::Battlefield
            && self.card_types.contains("Land")
            && !self.supertypes.contains("Basic")
    }
}

/// Player-level state modified by CR 613.10 continuous effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    /// Player identifier.
    pub player_id: PlayerId,
    /// Active protection qualities or player traits (e.g., `"hexproof"`, `"protection_from_red"`).
    pub traits: BTreeSet<String>,
    /// Maximum hand size (may be overridden by CR 613.11 rule effects).
    pub max_hand_size: Option<i32>,
}

impl PlayerState {
    /// Creates a default player state with standard maximum hand size of 7.
    #[must_use]
    pub fn new(player_id: PlayerId) -> Self {
        Self {
            player_id,
            traits: BTreeSet::new(),
            max_hand_size: Some(7),
        }
    }
}

/// Global game-rule modifiers affected by CR 613.11 continuous effects.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRuleState {
    /// Active game rule modifiers (e.g., `"no_max_hand_size"`, `"creatures_attack_each_combat"`).
    pub active_rules: BTreeSet<String>,
    /// Cost modification rules ordered per CR 601.2f reference.
    pub cost_modifiers: Vec<String>,
    /// Global key-value rule parameters (e.g., `"mana_spend_as_any_color": "true"`).
    pub parameters: BTreeMap<String, String>,
}

/// Full board state evaluated by the CR 613 pipeline.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardState {
    /// All objects keyed by [`ObjectId`] for deterministic iteration order.
    pub objects: BTreeMap<ObjectId, GameObject>,
    /// All players keyed by [`PlayerId`].
    pub players: BTreeMap<PlayerId, PlayerState>,
    /// Global game rules state (CR 613.11).
    pub rules: GameRuleState,
}

impl BoardState {
    /// Inserts an object into the board state.
    pub fn insert_object(&mut self, obj: GameObject) {
        let _ = self.objects.insert(obj.object_id, obj);
    }

    /// Inserts a player into the board state.
    pub fn insert_player(&mut self, player: PlayerState) {
        let _ = self.players.insert(player.player_id, player);
    }
}

/// Composable object filter predicate determining which objects an effect applies to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectFilter {
    /// Matches all objects in all zones.
    All,
    /// Matches only the exact object ID.
    ExactId(ObjectId),
    /// Excludes the exact object ID (e.g., Opalescence's "each *other*").
    ExcludeId(ObjectId),
    /// Matches objects in a specific zone.
    InZone(Zone),
    /// Matches objects controlled by a specific player.
    ControlledBy(PlayerId),
    /// Matches objects with a given card type.
    HasCardType(String),
    /// Matches objects without a given card type.
    NotCardType(String),
    /// Matches objects with a given supertype.
    HasSupertype(String),
    /// Matches objects without a given supertype.
    NotSupertype(String),
    /// Matches objects with a given subtype.
    HasSubtype(String),
    /// Matches objects without a given subtype.
    NotSubtype(String),
    /// Matches objects with a given color.
    HasColor(Color),
    /// Matches colorless objects.
    IsColorless,
    /// Matches objects with a given ability.
    HasAbility(String),
    /// Matches objects with a given status tag.
    HasStatusTag(String),
    /// Matches objects whose mana value equals `value`.
    ManaValueEq(i32),
    /// Matches objects where a text word key equals a value.
    TextWordEq {
        /// Key inside `GameObject::text_words`.
        key: String,
        /// Expected token value.
        value: String,
    },
    /// Logical conjunction (all inner filters must match).
    And(Vec<ObjectFilter>),
    /// Logical disjunction (at least one inner filter must match).
    Or(Vec<ObjectFilter>),
    /// Logical negation.
    Not(Box<ObjectFilter>),
}

/// Hard recursion ceiling for nested [`ObjectFilter`] predicates.
const MAX_FILTER_DEPTH: usize = 64;

impl ObjectFilter {
    /// Evaluates whether `obj` satisfies this filter (depth-bounded against stack overflow).
    #[must_use]
    pub fn matches(&self, obj: &GameObject) -> bool {
        self.matches_bounded(obj, 0)
    }

    fn matches_bounded(&self, obj: &GameObject, depth: usize) -> bool {
        if depth > MAX_FILTER_DEPTH {
            return false;
        }
        match self {
            Self::All => true,
            Self::ExactId(id) => obj.object_id == *id,
            Self::ExcludeId(id) => obj.object_id != *id,
            Self::InZone(zone) => obj.zone == *zone,
            Self::ControlledBy(player) => obj.controller == *player,
            Self::HasCardType(ty) => obj.card_types.contains(ty),
            Self::NotCardType(ty) => !obj.card_types.contains(ty),
            Self::HasSupertype(st) => obj.supertypes.contains(st),
            Self::NotSupertype(st) => !obj.supertypes.contains(st),
            Self::HasSubtype(sub) => obj.subtypes.contains(sub),
            Self::NotSubtype(sub) => !obj.subtypes.contains(sub),
            Self::HasColor(color) => obj.colors.contains(*color),
            Self::IsColorless => obj.colors.is_colorless(),
            Self::HasAbility(ability) => obj.abilities.contains(ability),
            Self::HasStatusTag(tag) => obj.status_tags.contains(tag),
            Self::ManaValueEq(mv) => obj.mana_value == *mv,
            Self::TextWordEq { key, value } => obj.text_words.get(key).is_some_and(|v| v == value),
            Self::And(items) => items.iter().all(|f| f.matches_bounded(obj, depth + 1)),
            Self::Or(items) => items.iter().any(|f| f.matches_bounded(obj, depth + 1)),
            Self::Not(inner) => !inner.matches_bounded(obj, depth + 1),
        }
    }

    /// Convenience filter matching all battlefield permanents.
    #[must_use]
    pub fn battlefield() -> Self {
        Self::InZone(Zone::Battlefield)
    }

    /// Convenience filter matching all creatures on the battlefield.
    #[must_use]
    pub fn creatures() -> Self {
        Self::And(vec![
            Self::InZone(Zone::Battlefield),
            Self::HasCardType("Creature".to_owned()),
        ])
    }

    /// Convenience filter matching all lands on the battlefield.
    #[must_use]
    pub fn lands() -> Self {
        Self::And(vec![
            Self::InZone(Zone::Battlefield),
            Self::HasCardType("Land".to_owned()),
        ])
    }

    /// Convenience filter matching all nonbasic lands on the battlefield.
    #[must_use]
    pub fn nonbasic_lands() -> Self {
        Self::And(vec![
            Self::InZone(Zone::Battlefield),
            Self::HasCardType("Land".to_owned()),
            Self::NotSupertype("Basic".to_owned()),
        ])
    }

    /// Convenience filter matching all noncreature artifacts on the battlefield.
    #[must_use]
    pub fn noncreature_artifacts() -> Self {
        Self::And(vec![
            Self::InZone(Zone::Battlefield),
            Self::HasCardType("Artifact".to_owned()),
            Self::NotCardType("Creature".to_owned()),
        ])
    }
}

/// Global condition predicate checked against the current board state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardCondition {
    /// True when the specified object matches the given filter.
    ObjectMatches {
        /// Object to inspect.
        object_id: ObjectId,
        /// Filter to test.
        filter: ObjectFilter,
    },
    /// True when at least one object on the board matches `filter`.
    AnyMatches(ObjectFilter),
}

impl BoardCondition {
    /// Evaluates this condition against `board`.
    #[must_use]
    pub fn is_met(&self, board: &BoardState) -> bool {
        match self {
            Self::ObjectMatches { object_id, filter } => board
                .objects
                .get(object_id)
                .is_some_and(|obj| filter.matches(obj)),
            Self::AnyMatches(filter) => board.objects.values().any(|obj| filter.matches(obj)),
        }
    }
}

/// Text replacement operation for Layer 3 (CR 612 / CR 613.1c).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextReplacement {
    /// Word slot key inside `GameObject::text_words`.
    pub key: String,
    /// Required prior value, or `None` to overwrite unconditionally.
    pub from: Option<String>,
    /// Replacement token.
    pub to: String,
}

/// Concrete transformation applied by a [`ContinuousEffect`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectOperation {
    /// Layer 1a: Overwrites copiable characteristics from a source object on the board.
    CopyFromObject {
        /// Source object to copy printed/Layer-1 values from.
        source_object_id: ObjectId,
    },
    /// Layer 1a: Overwrites copiable characteristics with explicit values.
    CopyLiteral {
        /// Copied name.
        name: String,
        /// Copied mana value.
        mana_value: i32,
        /// Copied supertypes.
        supertypes: BTreeSet<String>,
        /// Copied card types.
        card_types: BTreeSet<String>,
        /// Copied subtypes.
        subtypes: BTreeSet<String>,
        /// Copied colors.
        colors: ColorSet,
        /// Copied abilities.
        abilities: BTreeSet<String>,
        /// Copied base power.
        power: i32,
        /// Copied base toughness.
        toughness: i32,
    },
    /// Layer 1b: Applies face-down characteristics per CR 708.2 (nameless 2/2 colorless creature).
    FaceDown2x2,
    /// Layer 2: Changes controller.
    ChangeController(PlayerId),
    /// Layer 3: Replaces a text word on matching objects.
    ReplaceText(TextReplacement),
    /// Layer 4: Adds a supertype.
    AddSupertype(String),
    /// Layer 4: Adds a card type.
    AddCardType(String),
    /// Layer 4: Removes a card type.
    RemoveCardType(String),
    /// Layer 4: Replaces card types.
    SetCardTypes(BTreeSet<String>),
    /// Layer 4: Adds a subtype.
    AddSubtype(String),
    /// Layer 4: Removes a subtype.
    RemoveSubtype(String),
    /// Layer 4: Replaces subtypes (optionally preserving non-land subtypes).
    SetSubtypes(BTreeSet<String>),
    /// Layer 4: Sets land subtypes to specific types and strips printed/rules-text abilities (e.g., Blood Moon).
    SetLandSubtypesAndStripAbilities {
        /// Replacement land subtypes (e.g., `["Mountain"]`).
        subtypes: BTreeSet<String>,
        /// Mana ability granted by the new basic land subtype (e.g., `"tap_add_r"`).
        granted_ability: Option<String>,
    },
    /// Layer 4: Adds all five basic land types (e.g., Dryad of the Ilysian Grove).
    AddAllBasicLandTypes,
    /// Layer 5: Adds a color.
    AddColor(Color),
    /// Layer 5: Adds a color determined dynamically by a text slot on `source_object_id` (e.g., Painter's Servant + Sleight of Mind).
    AddColorFromSourceText {
        /// Object carrying the chosen color word.
        source_object_id: ObjectId,
        /// Text key in `source.text_words`.
        text_key: String,
        /// Fallback color if the key is missing or unrecognized.
        fallback: Color,
    },
    /// Layer 5: Replaces all colors.
    SetColors(ColorSet),
    /// Layer 6: Grants an ability (unless forbidden by a "can't have" effect).
    GrantAbility(String),
    /// Layer 6: Applies keyword counters present on the object.
    ApplyKeywordCounters,
    /// Layer 6: Removes a specific ability.
    RemoveAbility(String),
    /// Layer 6: Removes all abilities.
    RemoveAllAbilities,
    /// Layer 6: Prevents the object from having the specified ability and strips it.
    CantHaveAbility(String),
    /// Layer 7a: Sets P/T via characteristic-defining ability.
    SetCdaPt {
        /// Defined power.
        power: i32,
        /// Defined toughness.
        toughness: i32,
    },
    /// Layer 7b: Sets base power and toughness to fixed values.
    SetBasePt {
        /// New base power.
        power: i32,
        /// New base toughness.
        toughness: i32,
    },
    /// Layer 7b: Sets base power and toughness equal to the object's mana value.
    SetBasePtToManaValue,
    /// Layer 7c: Modifies power and toughness by relative deltas.
    ModifyPt {
        /// Power delta.
        power_delta: i32,
        /// Toughness delta.
        toughness_delta: i32,
    },
    /// Layer 7d (or CR 613.4c counter phase): Applies `+1/+1` and `-1/-1` counters on matching objects.
    ApplyStatCounters,
    /// Layer 7e (CR 613.4d): Switches power and toughness.
    SwitchPt,
    /// CR 613.10: Adds a continuous trait to a player.
    AddPlayerTrait {
        /// Player affected.
        player_id: PlayerId,
        /// Trait granted (e.g., `"protection_from_red"`).
        trait_name: String,
    },
    /// CR 613.11: Adds a global rule modifier string.
    AddGameRule {
        /// Rule key/name.
        rule_name: String,
        /// Optional cost modifier entry (ordered per CR 601.2f).
        cost_modifier: Option<String>,
        /// Optional parameter key/value pair.
        parameter: Option<(String, String)>,
        /// Optional player maximum hand size override (`None` leaves unchanged).
        max_hand_size_override: Option<(PlayerId, Option<i32>)>,
    },
    /// Wraps any operation behind a live board condition checked during evaluation and CR 613.8a dependency tests.
    Conditional {
        /// Condition that must hold for the inner operation to apply.
        condition: BoardCondition,
        /// Inner operation applied when `condition` is met.
        inner: Box<EffectOperation>,
    },
}

/// Active continuous effect scheduled by the CR 613 solver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContinuousEffect {
    /// Unique identifier for tie-breaking and trace logging.
    pub effect_id: EffectId,
    /// Multi-layer group identifier enabling CR 613.6 lock-in persistence across layers.
    pub group_id: EffectGroupId,
    /// Human-readable label for diagnostics and showcase traces.
    pub label: String,
    /// Source object that generated this effect.
    pub source_id: ObjectId,
    /// Optional zone the source must remain in for the effect to exist.
    pub required_source_zone: Option<Zone>,
    /// Optional static ability tag the source must still possess if the group has not yet locked in.
    pub requires_source_ability: Option<String>,
    /// Layer or sublayer in which this effect applies.
    pub layer: Layer,
    /// Whether this effect originates from a characteristic-defining ability (CR 604.3 / CR 613.3 / CR 613.8a(c)).
    pub is_cda: bool,
    /// Monotonic CR 613.7 timestamp.
    pub timestamp: Timestamp,
    /// Filter selecting affected objects (ignored for CR 613.10 / 613.11 non-object effects).
    pub filter: ObjectFilter,
    /// Transformation to apply.
    pub operation: EffectOperation,
}

impl ContinuousEffect {
    /// Constructs a straightforward static continuous effect whose group equals its `effect_id`.
    #[must_use]
    pub fn new(
        effect_id: EffectId,
        label: impl Into<String>,
        source_id: ObjectId,
        layer: Layer,
        timestamp: Timestamp,
        filter: ObjectFilter,
        operation: EffectOperation,
    ) -> Self {
        Self {
            effect_id,
            group_id: effect_id,
            label: label.into(),
            source_id,
            required_source_zone: Some(Zone::Battlefield),
            requires_source_ability: None,
            layer,
            is_cda: false,
            timestamp,
            filter,
            operation,
        }
    }

    /// Assigns a shared CR 613.6 multi-layer group ID.
    #[must_use]
    pub fn with_group(mut self, group_id: EffectGroupId) -> Self {
        self.group_id = group_id;
        self
    }

    /// Marks this effect as originating from a characteristic-defining ability.
    #[must_use]
    pub fn as_cda(mut self) -> Self {
        self.is_cda = true;
        self
    }

    /// Requires a specific static ability tag on `source_id` before the group locks in.
    #[must_use]
    pub fn requiring_ability(mut self, ability: impl Into<String>) -> Self {
        self.requires_source_ability = Some(ability.into());
        self
    }

    /// Sets the required source zone (`None` means independent of source zone, e.g., resolved spell effects).
    #[must_use]
    pub fn in_source_zone(mut self, zone: Option<Zone>) -> Self {
        self.required_source_zone = zone;
        self
    }
}

/// Canonical 64-bit FNV-1a digest helpers re-exported from `ef-core`.
pub use ef_core::digest::{fnv1a_64, fnv1a_64_hex};

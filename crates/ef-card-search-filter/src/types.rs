//! Core card, color, rarity, layout, AST, and sort types.

use std::fmt;

use serde::{Deserialize, Serialize, de};

/// Compact WUBRG bitmask representing a card's colors or color identity.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ColorSet(u8);

impl ColorSet {
    pub const EMPTY: Self = Self(0);
    pub const WHITE: Self = Self(1 << 0);
    pub const BLUE: Self = Self(1 << 1);
    pub const BLACK: Self = Self(1 << 2);
    pub const RED: Self = Self(1 << 3);
    pub const GREEN: Self = Self(1 << 4);
    pub const ALL: Self = Self(0b1_1111);

    /// Creates a `ColorSet` from raw WUBRG bits (masked to 5 bits).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & 0b1_1111)
    }

    /// Returns the raw WUBRG bitmask.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Parses a string of WUBRG characters (e.g. `"WU"`, `"brg"`), ignoring order.
    #[must_use]
    pub fn from_letters(s: &str) -> Option<Self> {
        let mut bits = 0u8;
        for ch in s.chars() {
            match ch.to_ascii_lowercase() {
                'w' => bits |= Self::WHITE.0,
                'u' => bits |= Self::BLUE.0,
                'b' => bits |= Self::BLACK.0,
                'r' => bits |= Self::RED.0,
                'g' => bits |= Self::GREEN.0,
                _ => return None,
            }
        }
        Some(Self(bits))
    }

    /// Returns true if no colors are present (colorless).
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns true if two or more colors are present (multicolor).
    #[must_use]
    pub const fn is_multicolor(self) -> bool {
        self.len() >= 2
    }

    /// Returns the number of distinct colors.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.0.count_ones()
    }

    /// Returns true if `self` contains all bits of `other`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Returns true if `self` is a subset of `other` (fits within `other`).
    #[must_use]
    pub const fn is_subset_of(self, other: Self) -> bool {
        (self.0 & !other.0) == 0
    }

    /// Returns the union of two color sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns the canonical WUBRG string (e.g. `""`, `"WU"`, `"WUBRG"`).
    #[must_use]
    pub fn to_wubrg_string(self) -> String {
        let mut out = String::with_capacity(5);
        if self.contains(Self::WHITE) {
            out.push('W');
        }
        if self.contains(Self::BLUE) {
            out.push('U');
        }
        if self.contains(Self::BLACK) {
            out.push('B');
        }
        if self.contains(Self::RED) {
            out.push('R');
        }
        if self.contains(Self::GREEN) {
            out.push('G');
        }
        out
    }

    /// Deterministic sort key matching MTG color ordering:
    /// Colorless (0) < mono W/U/B/R/G (1..=5) < multicolor by count then bitmask.
    #[must_use]
    pub const fn sort_key(self) -> (u32, u8) {
        (self.len(), self.0)
    }
}

impl fmt::Display for ColorSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            f.write_str("C")
        } else {
            f.write_str(&self.to_wubrg_string())
        }
    }
}

impl Serialize for ColorSet {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_wubrg_string())
    }
}

impl<'de> Deserialize<'de> for ColorSet {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        if s.is_empty() || s.eq_ignore_ascii_case("C") {
            return Ok(Self::EMPTY);
        }
        Self::from_letters(&s)
            .ok_or_else(|| de::Error::custom(format!("invalid WUBRG color set `{s}`")))
    }
}

/// Primary card types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardType {
    Land,
    Creature,
    Artifact,
    Enchantment,
    Instant,
    Sorcery,
    Planeswalker,
    Battle,
    Kindred,
}

/// Card rarity ordered from Common (lowest) to Mythic (highest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Mythic,
}

impl Rarity {
    /// Parses a rarity keyword or single-letter abbreviation.
    #[must_use]
    pub fn parse_token(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "c" | "common" => Some(Self::Common),
            "u" | "uncommon" => Some(Self::Uncommon),
            "r" | "rare" => Some(Self::Rare),
            "m" | "mythic" | "mythicrare" | "mythic_rare" => Some(Self::Mythic),
            _ => None,
        }
    }

    /// Returns the lowercase canonical label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Common => "common",
            Self::Uncommon => "uncommon",
            Self::Rare => "rare",
            Self::Mythic => "mythic",
        }
    }
}

/// Card layout kind relevant to `is:dfc` and `is:saga`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardLayout {
    #[default]
    Normal,
    Transform,
    ModalDfc,
    Split,
    Adventure,
    Saga,
}

impl CardLayout {
    /// Returns true if the layout represents a double-faced card.
    #[must_use]
    pub const fn is_dfc(self) -> bool {
        matches!(self, Self::Transform | Self::ModalDfc)
    }
}

/// Searchable card record used by the query and facet engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchCard {
    pub card_id: String,
    pub name: String,
    pub mana_cost: String,
    pub mana_value: u32,
    pub colors: ColorSet,
    pub color_identity: ColorSet,
    pub supertypes: Vec<String>,
    pub types: Vec<CardType>,
    pub subtypes: Vec<String>,
    pub type_line: String,
    pub oracle_text: String,
    pub power: Option<String>,
    pub toughness: Option<String>,
    pub set_code: String,
    pub rarity: Rarity,
    pub layout: CardLayout,
    pub can_be_commander: bool,
}

impl SearchCard {
    /// Creates a minimal searchable card record; callers refine fields via builder methods.
    #[must_use]
    pub fn new(
        card_id: impl Into<String>,
        name: impl Into<String>,
        mana_cost: impl Into<String>,
        mana_value: u32,
        colors: ColorSet,
        type_line: impl Into<String>,
    ) -> Self {
        let type_line = type_line.into();
        let (supertypes, types, subtypes) = parse_type_line_parts(&type_line);
        Self {
            card_id: card_id.into(),
            name: name.into(),
            mana_cost: mana_cost.into(),
            mana_value,
            colors,
            color_identity: colors,
            supertypes,
            types,
            subtypes,
            type_line,
            oracle_text: String::new(),
            power: None,
            toughness: None,
            set_code: String::new(),
            rarity: Rarity::Common,
            layout: CardLayout::Normal,
            can_be_commander: false,
        }
    }

    /// Sets the printing set code (normalized uppercase) and rarity.
    #[must_use]
    pub fn with_printing(mut self, set_code: impl Into<String>, rarity: Rarity) -> Self {
        self.set_code = set_code.into().to_ascii_uppercase();
        self.rarity = rarity;
        self
    }

    /// Sets explicit commander color identity.
    #[must_use]
    pub const fn with_color_identity(mut self, id: ColorSet) -> Self {
        self.color_identity = id;
        self
    }

    /// Sets oracle text.
    #[must_use]
    pub fn with_oracle(mut self, oracle: impl Into<String>) -> Self {
        self.oracle_text = oracle.into();
        self
    }

    /// Sets power and toughness strings (e.g. `"3"`, `"*"`).
    #[must_use]
    pub fn with_pt(mut self, power: impl Into<String>, toughness: impl Into<String>) -> Self {
        self.power = Some(power.into());
        self.toughness = Some(toughness.into());
        self
    }

    /// Sets the card layout (e.g. `Transform`, `ModalDfc`, `Saga`).
    #[must_use]
    pub const fn with_layout(mut self, layout: CardLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Explicitly flags whether the card can serve as a commander (e.g. planeswalker commanders).
    #[must_use]
    pub const fn with_can_be_commander(mut self, allowed: bool) -> Self {
        self.can_be_commander = allowed;
        self
    }

    /// Returns true if the card has the given card type.
    #[must_use]
    pub fn has_type(&self, card_type: CardType) -> bool {
        self.types.contains(&card_type)
    }

    /// Returns true if the card has the `Legendary` supertype.
    #[must_use]
    pub fn is_legendary(&self) -> bool {
        self.supertypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("legendary"))
    }

    /// Returns true if the card has the given subtype (case-insensitive).
    #[must_use]
    pub fn has_subtype(&self, subtype: &str) -> bool {
        self.subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case(subtype))
    }

    /// Returns true if the card is a Saga (`CardLayout::Saga` or `Saga` subtype).
    #[must_use]
    pub fn is_saga(&self) -> bool {
        self.layout == CardLayout::Saga || self.has_subtype("saga")
    }

    /// Returns true if the card is a double-faced card.
    #[must_use]
    pub const fn is_dfc(&self) -> bool {
        self.layout.is_dfc()
    }

    /// Returns true if the card can be a Commander (CR 903.3).
    #[must_use]
    pub fn is_commander(&self) -> bool {
        if self.can_be_commander {
            return true;
        }
        if !self.is_legendary() {
            return false;
        }
        self.has_type(CardType::Creature)
            || self
                .oracle_text
                .to_lowercase()
                .contains("can be your commander")
    }
}

fn parse_type_line_parts(type_line: &str) -> (Vec<String>, Vec<CardType>, Vec<String>) {
    let mut supertypes = Vec::new();
    let mut types = Vec::new();
    let mut subtypes = Vec::new();

    // Support em-dash (`U+2014`), en-dash (`U+2013`), and ASCII ` - ` / `--` separators.
    let (left, right) = if let Some((l, r)) = type_line.split_once('\u{2014}') {
        (l, Some(r))
    } else if let Some((l, r)) = type_line.split_once('\u{2013}') {
        (l, Some(r))
    } else if let Some((l, r)) = type_line.split_once(" - ") {
        (l, Some(r))
    } else if let Some((l, r)) = type_line.split_once("--") {
        (l, Some(r))
    } else {
        (type_line, None)
    };

    for word in left.split_whitespace() {
        let lower = word.to_ascii_lowercase();
        match lower.as_str() {
            "legendary" | "basic" | "snow" | "world" | "ongoing" => {
                supertypes.push(word.to_owned());
            }
            "land" => types.push(CardType::Land),
            "creature" => types.push(CardType::Creature),
            "artifact" => types.push(CardType::Artifact),
            "enchantment" => types.push(CardType::Enchantment),
            "instant" => types.push(CardType::Instant),
            "sorcery" => types.push(CardType::Sorcery),
            "planeswalker" => types.push(CardType::Planeswalker),
            "battle" => types.push(CardType::Battle),
            "kindred" | "tribal" => types.push(CardType::Kindred),
            _ => {}
        }
    }

    if let Some(sub) = right {
        for word in sub.split_whitespace() {
            subtypes.push(word.to_owned());
        }
    }

    (supertypes, types, subtypes)
}

/// Comparison operator used in Scryfall-syntax predicates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareOp {
    /// Colon (`:`): field-specific default (`=` for numeric/rarity, superset for `c:`, subset for `id:`).
    Colon,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl CompareOp {
    /// Returns the source symbol representation of this operator.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Colon => ":",
            Self::Eq => "=",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
        }
    }
}

/// Color target parsed from `c:` / `color:` / `id:` / `ci:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ColorTarget {
    Colors(ColorSet),
    Colorless,
    Multicolor,
}

/// Supported `is:` predicate flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IsFlag {
    Commander,
    Legendary,
    Dfc,
    Land,
    Instant,
    Sorcery,
    Creature,
    Artifact,
    Enchantment,
    Planeswalker,
    Saga,
}

impl IsFlag {
    /// Parses a supported `is:` flag name (case-insensitive).
    #[must_use]
    pub fn parse_token(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "commander" => Some(Self::Commander),
            "legendary" => Some(Self::Legendary),
            "dfc" => Some(Self::Dfc),
            "land" => Some(Self::Land),
            "instant" => Some(Self::Instant),
            "sorcery" => Some(Self::Sorcery),
            "creature" => Some(Self::Creature),
            "artifact" => Some(Self::Artifact),
            "enchantment" => Some(Self::Enchantment),
            "planeswalker" => Some(Self::Planeswalker),
            "saga" => Some(Self::Saga),
            _ => None,
        }
    }
}

/// Leaf query predicate inside [`QueryAst`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "predicate", rename_all = "snake_case")]
pub enum QueryPredicate {
    Text { value: String },
    Color { op: CompareOp, target: ColorTarget },
    ColorIdentity { op: CompareOp, target: ColorTarget },
    Type { value: String },
    Oracle { value: String },
    ManaValue { op: CompareOp, value: i32 },
    Power { op: CompareOp, value: i32 },
    Toughness { op: CompareOp, value: i32 },
    Set { value: String },
    Rarity { op: CompareOp, value: Rarity },
    Is { flag: IsFlag },
}

/// Recursive-descent parsed query AST.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node", content = "value", rename_all = "snake_case")]
pub enum QueryAst {
    MatchAll,
    Predicate(QueryPredicate),
    Not(Box<QueryAst>),
    And(Vec<QueryAst>),
    Or(Vec<QueryAst>),
}

/// Deterministic sort orders for matched cards.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    #[default]
    Name,
    ManaValueAsc,
    ManaValueDesc,
    Color,
    Rarity,
    Set,
}

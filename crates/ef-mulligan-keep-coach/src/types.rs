//! Core data types for opening-hand evaluation and London mulligan bottom selection.

use serde::{Deserialize, Serialize};

/// Five primary mana colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
}

impl ManaColor {
    /// All five colors in canonical WUBRG order.
    pub const ALL: [Self; 5] = [Self::White, Self::Blue, Self::Black, Self::Red, Self::Green];

    /// Bit index in [`ColorMask`].
    #[must_use]
    pub const fn bit(self) -> u8 {
        match self {
            Self::White => 1 << 0,
            Self::Blue => 1 << 1,
            Self::Black => 1 << 2,
            Self::Red => 1 << 3,
            Self::Green => 1 << 4,
        }
    }

    /// Single-letter color symbol.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::White => "W",
            Self::Blue => "U",
            Self::Black => "B",
            Self::Red => "R",
            Self::Green => "G",
        }
    }
}

/// Compact 5-bit mask representing a subset of [`ManaColor`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ColorMask(pub u8);

impl ColorMask {
    /// Empty color mask (colorless).
    pub const NONE: Self = Self(0);
    /// All five colors.
    pub const ALL: Self = Self(0b1_1111);

    /// Creates a mask from a slice of colors.
    #[must_use]
    pub fn from_colors(colors: &[ManaColor]) -> Self {
        let mut bits = 0u8;
        for color in colors {
            bits |= color.bit();
        }
        Self(bits)
    }

    /// Inserts a color into the mask.
    #[must_use]
    pub const fn with(self, color: ManaColor) -> Self {
        Self(self.0 | color.bit())
    }

    /// Returns true if `color` is present in this mask.
    #[must_use]
    pub const fn contains(self, color: ManaColor) -> bool {
        (self.0 & color.bit()) != 0
    }

    /// Returns true if no colors are set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        (self.0 & 0b1_1111) == 0
    }

    /// Union of two color masks.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self((self.0 | other.0) & 0b1_1111)
    }

    /// Intersection of two color masks.
    #[must_use]
    pub const fn intersect(self, other: Self) -> Self {
        Self((self.0 & other.0) & 0b1_1111)
    }

    /// Number of distinct colors present.
    #[must_use]
    pub const fn count(self) -> u32 {
        (self.0 & 0b1_1111).count_ones()
    }

    /// Returns true if every color in `required` is covered by `self`.
    #[must_use]
    pub const fn covers(self, required: Self) -> bool {
        (required.0 & 0b1_1111) & !(self.0 & 0b1_1111) == 0
    }
}

/// Format rules governing mulligan generosity and curve expectations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FormatKind {
    /// Standard 60-card constructed match.
    Constructed60,
    /// 40-card draft or sealed deck.
    Limited40,
    /// 100-card multiplayer Commander (first mulligan is free: draw 7, bottom 0).
    Commander,
}

impl FormatKind {
    /// Returns true if the given `mulligan_count` qualifies as a free mulligan.
    #[must_use]
    pub const fn is_free_mulligan(self, mulligan_count: u8) -> bool {
        matches!(self, Self::Commander) && mulligan_count == 1
    }

    /// Returns the number of cards that must be placed on the bottom after keeping.
    #[must_use]
    pub const fn london_bottom_count(self, mulligan_count: u8) -> u8 {
        match self {
            Self::Commander => mulligan_count.saturating_sub(1),
            Self::Constructed60 | Self::Limited40 => mulligan_count,
        }
    }
}

/// Whether the player is acting first (on the play) or second (on the draw).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SeatRole {
    OnThePlay,
    OnTheDraw,
}

/// Functional role of a card in an opening hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardRole {
    Land,
    Ramp,
    Removal,
    Counter,
    BoardWipe,
    Protection,
    Draw,
    Creature,
    Threat,
    Utility,
}

impl CardRole {
    /// Returns true if the card acts as interactive disruption or protection.
    #[must_use]
    pub const fn is_interaction(self) -> bool {
        matches!(
            self,
            Self::Removal | Self::Counter | Self::BoardWipe | Self::Protection
        )
    }

    /// Returns true if the card accelerates mana development.
    #[must_use]
    pub const fn is_ramp(self) -> bool {
        matches!(self, Self::Ramp)
    }
}

/// Deterministic mana cost pip counts for a spell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaPips {
    pub white: u8,
    pub blue: u8,
    pub black: u8,
    pub red: u8,
    pub green: u8,
}

impl ManaPips {
    /// Builds a [`ColorMask`] of all colors with at least one pip.
    #[must_use]
    pub const fn color_mask(self) -> ColorMask {
        let mut bits = 0u8;
        if self.white > 0 {
            bits |= ManaColor::White.bit();
        }
        if self.blue > 0 {
            bits |= ManaColor::Blue.bit();
        }
        if self.black > 0 {
            bits |= ManaColor::Black.bit();
        }
        if self.red > 0 {
            bits |= ManaColor::Red.bit();
        }
        if self.green > 0 {
            bits |= ManaColor::Green.bit();
        }
        ColorMask(bits)
    }

    /// Total number of colored pips required.
    #[must_use]
    pub const fn total_pips(self) -> u32 {
        (self.white as u32)
            + (self.blue as u32)
            + (self.black as u32)
            + (self.red as u32)
            + (self.green as u32)
    }

    /// Pip count for a specific color.
    #[must_use]
    pub const fn count_for(self, color: ManaColor) -> u8 {
        match color {
            ManaColor::White => self.white,
            ManaColor::Blue => self.blue,
            ManaColor::Black => self.black,
            ManaColor::Red => self.red,
            ManaColor::Green => self.green,
        }
    }
}

/// Whether a land enters the battlefield untapped or tapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LandTempo {
    Untapped,
    Tapped,
}

/// Lightweight, deterministic representation of a card in an opening hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandCard {
    pub id: u32,
    pub name: String,
    pub mana_value: u8,
    pub role: CardRole,
    pub pips: ManaPips,
    /// Mana colors this card can produce (for lands and mana rocks).
    pub produces_colors: ColorMask,
    /// For lands, whether it enters untapped or tapped.
    pub land_tempo: LandTempo,
    /// Optional ramp amount produced (e.g. 1 for a mana rock or 1-mana producer).
    pub ramp_amount: u8,
}

impl HandCard {
    /// Constructs a basic or dual untapped land.
    #[must_use]
    pub fn land(id: u32, name: impl Into<String>, produces_colors: ColorMask) -> Self {
        Self {
            id,
            name: name.into(),
            mana_value: 0,
            role: CardRole::Land,
            pips: ManaPips::default(),
            produces_colors,
            land_tempo: LandTempo::Untapped,
            ramp_amount: 0,
        }
    }

    /// Constructs a land that enters the battlefield tapped.
    #[must_use]
    pub fn tapped_land(id: u32, name: impl Into<String>, produces_colors: ColorMask) -> Self {
        Self {
            id,
            name: name.into(),
            mana_value: 0,
            role: CardRole::Land,
            pips: ManaPips::default(),
            produces_colors,
            land_tempo: LandTempo::Tapped,
            ramp_amount: 0,
        }
    }

    /// Constructs a non-land spell card.
    #[must_use]
    pub fn spell(
        id: u32,
        name: impl Into<String>,
        mana_value: u8,
        role: CardRole,
        pips: ManaPips,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            mana_value,
            role,
            pips,
            produces_colors: ColorMask::NONE,
            land_tempo: LandTempo::Untapped,
            ramp_amount: if role.is_ramp() { 1 } else { 0 },
        }
    }

    /// Returns true if this card is a land.
    #[must_use]
    pub const fn is_land(&self) -> bool {
        matches!(self.role, CardRole::Land)
    }

    /// Attaches mana production to a spell (e.g. mana rock or mana creature).
    #[must_use]
    pub const fn with_mana_production(mut self, colors: ColorMask, ramp_amount: u8) -> Self {
        self.produces_colors = colors;
        self.ramp_amount = ramp_amount;
        self
    }
}

/// Evaluation context for an opening hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandContext {
    pub format: FormatKind,
    pub seat: SeatRole,
    /// Number of mulligans already taken (0 = original 7).
    pub mulligan_count: u8,
    /// True if the deck is primarily aggressive and prefers lower curves.
    pub deck_colors: ColorMask,
}

impl Default for HandContext {
    fn default() -> Self {
        Self {
            format: FormatKind::Constructed60,
            seat: SeatRole::OnThePlay,
            mulligan_count: 0,
            deck_colors: ColorMask::NONE,
        }
    }
}

/// Named scoring factor category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FactorId {
    LandCount,
    ColorCoverage,
    CurvePlayability,
    RampAcceleration,
    InteractionPresence,
    MulliganContext,
}

/// Individual integer score contribution for one factor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactorScore {
    pub factor: FactorId,
    pub label: String,
    pub score_bps: u32,
    pub max_bps: u32,
    pub summary: String,
}

/// Human-friendly verdict bucket for an opening hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MulliganVerdict {
    StrongKeep,
    Keep,
    Borderline,
    Mulligan,
}

impl MulliganVerdict {
    /// Short display badge for UI presentation.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::StrongKeep => "Strong Keep",
            Self::Keep => "Keep",
            Self::Borderline => "Borderline",
            Self::Mulligan => "Mulligan",
        }
    }
}

/// Bitflags describing which early turns (T1-T3) have a castable on-color play.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EarlyCurveFlags {
    pub bits: u8,
}

impl EarlyCurveFlags {
    pub const TURN_1: u8 = 1 << 0;
    pub const TURN_2: u8 = 1 << 1;
    pub const TURN_3: u8 = 1 << 2;

    #[must_use]
    pub const fn new(turn_1: bool, turn_2: bool, turn_3: bool) -> Self {
        let mut bits = 0u8;
        if turn_1 {
            bits |= Self::TURN_1;
        }
        if turn_2 {
            bits |= Self::TURN_2;
        }
        if turn_3 {
            bits |= Self::TURN_3;
        }
        Self { bits }
    }

    #[must_use]
    pub const fn has_t1(self) -> bool {
        (self.bits & Self::TURN_1) != 0
    }

    #[must_use]
    pub const fn has_t2(self) -> bool {
        (self.bits & Self::TURN_2) != 0
    }

    #[must_use]
    pub const fn has_t3(self) -> bool {
        (self.bits & Self::TURN_3) != 0
    }

    #[must_use]
    pub const fn count(self) -> u32 {
        (self.bits & 0b111).count_ones()
    }
}

/// Complete deterministic opening-hand evaluation result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandEvaluation {
    /// Overall score in basis points (`0..=10_000`).
    pub score_bps: u32,
    pub verdict: MulliganVerdict,
    pub hand_size: usize,
    pub land_count: usize,
    pub mulligan_count: u8,
    pub free_mulligan_available: bool,
    pub expected_bottom_count: u8,
    pub early_curve: EarlyCurveFlags,
    pub ramp_count: usize,
    pub interaction_count: usize,
    pub color_screw: bool,
    pub factors: Vec<FactorScore>,
    pub coaching_tip: String,
}

/// Single card recommended to go to the bottom of the library on a London mulligan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BottomChoice {
    pub card_id: u32,
    pub card_name: String,
    pub mana_value: u8,
    pub is_land: bool,
    pub keep_value: i32,
    pub rationale: String,
}

/// Complete deterministic London mulligan bottom recommendation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BottomRecommendation {
    pub bottom_count: usize,
    pub remaining_land_count: usize,
    pub bottomed: Vec<BottomChoice>,
    pub kept_card_ids: Vec<u32>,
    pub summary: String,
}

/// Serializable snapshot combining evaluation and optional bottom recommendation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganCoachSnapshot {
    pub hand: Vec<HandCard>,
    pub context: HandContext,
    pub evaluation: HandEvaluation,
    pub bottom_recommendation: Option<BottomRecommendation>,
}

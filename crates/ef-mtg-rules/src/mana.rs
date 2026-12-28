//! Mana colors, color identity bitmasks, mana costs, and player mana pools.
//!
//! Models color identity (CR 903.4), mana value (CR 202.3), and mana pool
//! emptying at step/phase boundaries (CR 500.4).

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// One of the five colors of mana in WUBRG order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Color {
    /// White mana (`W`).
    White,
    /// Blue mana (`U`).
    Blue,
    /// Black mana (`B`).
    Black,
    /// Red mana (`R`).
    Red,
    /// Green mana (`G`).
    Green,
}

impl Color {
    /// All five colors in canonical WUBRG order.
    pub const ALL: [Self; 5] = [Self::White, Self::Blue, Self::Black, Self::Red, Self::Green];

    /// Single-letter mana symbol code.
    #[must_use]
    pub const fn code(self) -> char {
        match self {
            Self::White => 'W',
            Self::Blue => 'U',
            Self::Black => 'B',
            Self::Red => 'R',
            Self::Green => 'G',
        }
    }

    /// Bit flag position for [`ColorIdentity`].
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
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())
    }
}

/// Compact 5-bit mask representing a card's or commander's color identity (CR 903.4).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub struct ColorIdentity(u8);

impl ColorIdentity {
    /// Colorless identity containing no color bits.
    pub const EMPTY: Self = Self(0);

    /// Creates an identity containing a single color.
    #[must_use]
    pub const fn from_color(color: Color) -> Self {
        Self(color.bit())
    }

    /// Returns the union of two color identities.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns `true` if `color` is present in this identity.
    #[must_use]
    pub const fn contains(self, color: Color) -> bool {
        (self.0 & color.bit()) != 0
    }

    /// Returns `true` if every color in `self` is also present in `other`.
    #[must_use]
    pub const fn is_subset_of(self, other: Self) -> bool {
        (self.0 & !other.0) == 0
    }

    /// Returns `true` if no colors are present (colorless identity).
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns the raw 5-bit representation.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Iterates over the contained colors in canonical WUBRG order.
    pub fn colors(self) -> impl Iterator<Item = Color> {
        Color::ALL.into_iter().filter(move |&c| self.contains(c))
    }
}

impl fmt::Display for ColorIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("C");
        }
        for color in self.colors() {
            write!(f, "{color}")?;
        }
        Ok(())
    }
}

/// A single symbol within a card's or spell's mana cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaSymbol {
    /// Generic mana payable with any color or colorless mana.
    Generic(u32),
    /// Strictly colorless mana (`C`).
    Colorless,
    /// One mana of a specific color.
    Colored(Color),
    /// Hybrid mana payable with either of two colors.
    Hybrid(Color, Color),
    /// Phyrexian mana symbol carrying a color identity.
    ///
    /// When spending strictly from a [`ManaPool`], this requires one mana of the color.
    Phyrexian(Color),
    /// Variable generic cost symbol (`X`). Contributes `0` outside the stack (CR 202.3e).
    VariableX,
}

impl ManaSymbol {
    /// Base mana value contribution of this symbol (CR 202.3).
    #[must_use]
    pub const fn mana_value(self) -> u32 {
        match self {
            Self::Generic(amount) => amount,
            Self::Colorless | Self::Colored(_) | Self::Hybrid(_, _) | Self::Phyrexian(_) => 1,
            Self::VariableX => 0,
        }
    }

    /// Color identity contribution of this symbol (CR 903.4).
    #[must_use]
    pub const fn color_identity(self) -> ColorIdentity {
        match self {
            Self::Generic(_) | Self::Colorless | Self::VariableX => ColorIdentity::EMPTY,
            Self::Colored(c) | Self::Phyrexian(c) => ColorIdentity::from_color(c),
            Self::Hybrid(a, b) => ColorIdentity::from_color(a).union(ColorIdentity::from_color(b)),
        }
    }
}

/// Ordered sequence of mana symbols forming a spell or ability cost.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct ManaCost {
    /// Individual symbols comprising the cost.
    pub symbols: Vec<ManaSymbol>,
}

impl ManaCost {
    /// Constructs a mana cost from its symbol list.
    #[must_use]
    pub fn new(symbols: Vec<ManaSymbol>) -> Self {
        Self { symbols }
    }

    /// Total mana value of the cost (CR 202.3).
    #[must_use]
    pub fn mana_value(&self) -> u32 {
        self.symbols
            .iter()
            .copied()
            .fold(0u32, |acc, sym| acc.saturating_add(sym.mana_value()))
    }

    /// Combined color identity of all symbols in this cost (CR 903.4).
    #[must_use]
    pub fn color_identity(&self) -> ColorIdentity {
        self.symbols
            .iter()
            .copied()
            .fold(ColorIdentity::EMPTY, |acc, sym| {
                acc.union(sym.color_identity())
            })
    }

    /// Returns a copy with additional generic mana (for example, commander tax).
    #[must_use]
    pub fn with_additional_generic(&self, extra: u32) -> Self {
        let mut symbols = self.symbols.clone();
        if extra > 0 {
            symbols.push(ManaSymbol::Generic(extra));
        }
        Self { symbols }
    }
}

/// A concrete unit of mana stored inside a [`ManaPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaUnit {
    /// Colorless mana.
    Colorless,
    /// Colored mana.
    Colored(Color),
}

/// Errors produced when attempting to pay a [`ManaCost`] from a [`ManaPool`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ManaError {
    /// Not enough mana of a required color.
    #[error("insufficient {color} mana: need {required}, have {available}")]
    InsufficientColored {
        /// Required color.
        color: Color,
        /// Amount required.
        required: u32,
        /// Amount currently available.
        available: u32,
    },
    /// Not enough strictly colorless mana.
    #[error("insufficient colorless mana: need {required}, have {available}")]
    InsufficientColorless {
        /// Amount required.
        required: u32,
        /// Amount currently available.
        available: u32,
    },
    /// Neither side of a hybrid mana symbol could be satisfied.
    #[error("insufficient hybrid mana for {first}/{second}")]
    InsufficientHybrid {
        /// First acceptable color.
        first: Color,
        /// Second acceptable color.
        second: Color,
    },
    /// Not enough total remaining mana to pay the generic component.
    #[error("insufficient generic mana: need {required}, have {available}")]
    InsufficientGeneric {
        /// Remaining generic amount required.
        required: u32,
        /// Remaining total mana available in the pool.
        available: u32,
    },
    /// Arithmetic overflow while aggregating cost symbols.
    #[error("mana cost calculation overflowed u32")]
    Overflow,
}

/// Deterministic mana pool held by a single player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ManaPool {
    /// White mana.
    pub white: u32,
    /// Blue mana.
    pub blue: u32,
    /// Black mana.
    pub black: u32,
    /// Red mana.
    pub red: u32,
    /// Green mana.
    pub green: u32,
    /// Colorless mana.
    pub colorless: u32,
}

impl ManaPool {
    /// Creates an empty mana pool.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            white: 0,
            blue: 0,
            black: 0,
            red: 0,
            green: 0,
            colorless: 0,
        }
    }

    /// Adds `amount` units of mana to the pool.
    pub fn add(&mut self, unit: ManaUnit, amount: u32) {
        let slot = self.slot_mut(unit);
        *slot = slot.saturating_add(amount);
    }

    /// Returns the amount of a specific mana unit currently available.
    #[must_use]
    pub const fn amount(&self, unit: ManaUnit) -> u32 {
        match unit {
            ManaUnit::Colorless => self.colorless,
            ManaUnit::Colored(Color::White) => self.white,
            ManaUnit::Colored(Color::Blue) => self.blue,
            ManaUnit::Colored(Color::Black) => self.black,
            ManaUnit::Colored(Color::Red) => self.red,
            ManaUnit::Colored(Color::Green) => self.green,
        }
    }

    /// Total mana of all types in the pool.
    #[must_use]
    pub const fn total(&self) -> u32 {
        self.white
            .saturating_add(self.blue)
            .saturating_add(self.black)
            .saturating_add(self.red)
            .saturating_add(self.green)
            .saturating_add(self.colorless)
    }

    /// Returns `true` when no mana remains.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// Empties unspent mana as a step or phase ends (CR 500.4).
    pub fn empty_on_step_end(&mut self) {
        *self = Self::new();
    }

    /// Atomically pays `cost` from this pool.
    ///
    /// On failure, the pool is left unchanged and a typed [`ManaError`] is returned.
    /// Exact colored, colorless, and Phyrexian symbols are paid first, followed by
    /// hybrid symbols (using backtracking search so feasible assignments are always
    /// found), and finally generic mana (draining colorless first, then WUBRG).
    pub fn spend_cost(&mut self, cost: &ManaCost) -> Result<(), ManaError> {
        let mut required_colors = [0u32; 5];
        let mut required_colorless = 0u32;
        let mut required_generic = 0u32;
        let mut hybrids = Vec::new();

        for &symbol in &cost.symbols {
            match symbol {
                ManaSymbol::Generic(n) => {
                    required_generic =
                        required_generic.checked_add(n).ok_or(ManaError::Overflow)?;
                }
                ManaSymbol::Colorless => {
                    required_colorless = required_colorless
                        .checked_add(1)
                        .ok_or(ManaError::Overflow)?;
                }
                ManaSymbol::Colored(color) | ManaSymbol::Phyrexian(color) => {
                    let idx = color_index(color);
                    required_colors[idx] = required_colors[idx]
                        .checked_add(1)
                        .ok_or(ManaError::Overflow)?;
                }
                ManaSymbol::Hybrid(first, second) => {
                    hybrids.push((first, second));
                }
                ManaSymbol::VariableX => {}
            }
        }

        let mut working = *self;

        for color in Color::ALL {
            let required = required_colors[color_index(color)];
            if required == 0 {
                continue;
            }
            let available = working.amount(ManaUnit::Colored(color));
            if available < required {
                return Err(ManaError::InsufficientColored {
                    color,
                    required,
                    available,
                });
            }
            *working.slot_mut(ManaUnit::Colored(color)) = available - required;
        }

        if required_colorless > 0 {
            if working.colorless < required_colorless {
                return Err(ManaError::InsufficientColorless {
                    required: required_colorless,
                    available: working.colorless,
                });
            }
            working.colorless -= required_colorless;
        }

        if !hybrids.is_empty() {
            if (working.total() as usize) < hybrids.len() {
                let (first, second) = hybrids[0];
                return Err(ManaError::InsufficientHybrid { first, second });
            }
            let mut backtrack_nodes = 0u32;
            let solved = resolve_hybrids(&mut working, &hybrids, &mut backtrack_nodes);
            if !solved {
                let (first, second) = hybrids[0];
                return Err(ManaError::InsufficientHybrid { first, second });
            }
        }

        let remaining_total = working.total();
        if remaining_total < required_generic {
            return Err(ManaError::InsufficientGeneric {
                required: required_generic,
                available: remaining_total,
            });
        }

        let mut to_pay = required_generic;
        let drain_colorless = working.colorless.min(to_pay);
        working.colorless -= drain_colorless;
        to_pay -= drain_colorless;

        for color in Color::ALL {
            if to_pay == 0 {
                break;
            }
            let slot = working.slot_mut(ManaUnit::Colored(color));
            let drain = (*slot).min(to_pay);
            *slot -= drain;
            to_pay -= drain;
        }

        *self = working;
        Ok(())
    }

    fn slot_mut(&mut self, unit: ManaUnit) -> &mut u32 {
        match unit {
            ManaUnit::Colorless => &mut self.colorless,
            ManaUnit::Colored(Color::White) => &mut self.white,
            ManaUnit::Colored(Color::Blue) => &mut self.blue,
            ManaUnit::Colored(Color::Black) => &mut self.black,
            ManaUnit::Colored(Color::Red) => &mut self.red,
            ManaUnit::Colored(Color::Green) => &mut self.green,
        }
    }
}

const fn color_index(color: Color) -> usize {
    match color {
        Color::White => 0,
        Color::Blue => 1,
        Color::Black => 2,
        Color::Red => 3,
        Color::Green => 4,
    }
}

const MAX_HYBRID_BACKTRACK_NODES: u32 = 4_096;

fn resolve_hybrids(pool: &mut ManaPool, hybrids: &[(Color, Color)], nodes: &mut u32) -> bool {
    let Some((&(first, second), rest)) = hybrids.split_first() else {
        return true;
    };
    *nodes = nodes.saturating_add(1);
    if *nodes > MAX_HYBRID_BACKTRACK_NODES {
        return false;
    }

    let first_unit = ManaUnit::Colored(first);
    if pool.amount(first_unit) > 0 {
        *pool.slot_mut(first_unit) -= 1;
        if resolve_hybrids(pool, rest, nodes) {
            return true;
        }
        *pool.slot_mut(first_unit) += 1;
    }

    if second != first {
        let second_unit = ManaUnit::Colored(second);
        if pool.amount(second_unit) > 0 {
            *pool.slot_mut(second_unit) -= 1;
            if resolve_hybrids(pool, rest, nodes) {
                return true;
            }
            *pool.slot_mut(second_unit) += 1;
        }
    }
    false
}

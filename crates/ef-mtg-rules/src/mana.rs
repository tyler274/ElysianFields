//! Mana colors, color identity bitmasks, mana costs, and player mana pools.
//!
//! Models color identity (CR 903.4), mana value (CR 202.3), and mana pool
//! emptying at step/phase boundaries (CR 500.4).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander::COMMANDER_TAX_PER_CAST;

/// Standard minimum total mana cost floor (Trinisphere pattern, CR 601.2f).
pub const TRINISPHERE_MINIMUM_MANA: u32 = 3;

/// Maximum number of repeated non-generic symbols expanded into a `ManaCost`
/// vector to prevent unbounded allocations on extreme saturating inputs.
const MAX_EXPANDED_SYMBOLS: usize = 4_096;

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
    /// Manual mana payment policy blocked automatic hybrid choice or colored generic drain.
    #[error("manual mana payment required; automatic drain/hybrid selection is disabled")]
    ManualPaymentRequired,
}

/// Controls whether spending mana from a [`ManaPool`] may automatically pick hybrid
/// colors or drain colored mana for generic costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ManaAutoPaymentPolicy {
    /// Automatically resolves hybrid backtracking and drains colorless then WUBRG for generic.
    #[default]
    Auto,
    /// Disables automatic hybrid selection and colored-for-generic drain; fails closed with
    /// [`ManaError::ManualPaymentRequired`] when explicit manual selection would be needed.
    Manual,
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

    /// Atomically pays `cost` from this pool using the requested [`ManaSpendFilter`].
    ///
    /// When `filter` is [`ManaSpendFilter::Strict`], delegates to [`Self::spend_cost`].
    /// When `filter` is [`ManaSpendFilter::AnyColor`], every colored, hybrid, and
    /// Phyrexian symbol may be paid with any mana unit in the pool; strictly colorless
    /// symbols (`C`) still require colorless mana.
    pub fn spend_cost_with_filter(
        &mut self,
        cost: &ManaCost,
        filter: ManaSpendFilter,
    ) -> Result<(), ManaError> {
        if filter == ManaSpendFilter::Strict {
            return self.spend_cost(cost);
        }

        let mut required_colorless = 0u32;
        let mut required_any = 0u32;
        for &symbol in &cost.symbols {
            match symbol {
                ManaSymbol::Generic(n) => {
                    required_any = required_any.checked_add(n).ok_or(ManaError::Overflow)?;
                }
                ManaSymbol::Colorless => {
                    required_colorless = required_colorless
                        .checked_add(1)
                        .ok_or(ManaError::Overflow)?;
                }
                ManaSymbol::Colored(_) | ManaSymbol::Hybrid(_, _) | ManaSymbol::Phyrexian(_) => {
                    required_any = required_any.checked_add(1).ok_or(ManaError::Overflow)?;
                }
                ManaSymbol::VariableX => {}
            }
        }

        let mut working = *self;
        if required_colorless > 0 {
            if working.colorless < required_colorless {
                return Err(ManaError::InsufficientColorless {
                    required: required_colorless,
                    available: working.colorless,
                });
            }
            working.colorless -= required_colorless;
        }

        let remaining_total = working.total();
        if remaining_total < required_any {
            return Err(ManaError::InsufficientGeneric {
                required: required_any,
                available: remaining_total,
            });
        }

        let mut to_pay = required_any;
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

    /// Returns `true` if this pool can pay `cost` under `filter` without mutating `self`.
    #[must_use]
    pub fn can_pay_with_filter(&self, cost: &ManaCost, filter: ManaSpendFilter) -> bool {
        let mut working = *self;
        working.spend_cost_with_filter(cost, filter).is_ok()
    }

    /// Atomically pays `cost` from this pool honoring [`ManaAutoPaymentPolicy`] and
    /// [`ManaSpendFilter`].
    ///
    /// Under [`ManaAutoPaymentPolicy::Auto`], delegates directly to
    /// [`Self::spend_cost_with_filter`]. Under [`ManaAutoPaymentPolicy::Manual`], exact
    /// colored/colorless/Phyrexian pips are spent directly, generic costs may drain only
    /// strictly colorless mana (never auto-draining colored mana), and any hybrid symbol
    /// returns [`ManaError::ManualPaymentRequired`].
    pub fn spend_cost_with_policy(
        &mut self,
        cost: &ManaCost,
        policy: ManaAutoPaymentPolicy,
        filter: ManaSpendFilter,
    ) -> Result<(), ManaError> {
        if policy == ManaAutoPaymentPolicy::Auto {
            return self.spend_cost_with_filter(cost, filter);
        }

        let mut working = *self;
        let mut required_colorless = 0u32;
        let mut required_generic = 0u32;
        let mut required_colors = [0u32; 5];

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
                ManaSymbol::Hybrid(_, _) => {
                    return Err(ManaError::ManualPaymentRequired);
                }
                ManaSymbol::VariableX => {}
            }
        }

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

        let total_colorless_needed = required_colorless
            .checked_add(required_generic)
            .ok_or(ManaError::Overflow)?;
        if working.colorless < required_colorless {
            return Err(ManaError::InsufficientColorless {
                required: required_colorless,
                available: working.colorless,
            });
        }
        if working.colorless < total_colorless_needed {
            return Err(ManaError::ManualPaymentRequired);
        }
        working.colorless -= total_colorless_needed;
        *self = working;
        Ok(())
    }

    /// Returns `true` if `cost` can be paid under `policy` and `filter` without mutating `self`.
    #[must_use]
    pub fn can_pay_with_policy(
        &self,
        cost: &ManaCost,
        policy: ManaAutoPaymentPolicy,
        filter: ManaSpendFilter,
    ) -> bool {
        let mut working = *self;
        working.spend_cost_with_policy(cost, policy, filter).is_ok()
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

/// Controls whether colored, hybrid, and Phyrexian pips require matching mana colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ManaSpendFilter {
    /// Standard payment rules matching each symbol's color requirements.
    #[default]
    Strict,
    /// Mana may be spent as though it were mana of any color (CR 609.4b).
    /// Strictly colorless symbols (`C`) still require colorless mana.
    AnyColor,
}

/// Optional payment-time and variable selections supplied when locking a CR 601.2f cost.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct CostPaymentChoices {
    /// Chosen value for each `X` symbol in the cost (CR 107.3a).
    pub x_value: u32,
    /// Number of times an optional kicker/multikicker cost is paid (CR 702.33a).
    pub kicker_count: u32,
    /// Generic mana paid by tapping creatures with Convoke (CR 702.51a).
    pub convoke_generic: u32,
    /// Colored creatures tapped to pay Convoke (prefer matching colored/Phyrexian/hybrid pip, else generic).
    pub convoke_colors: Vec<Color>,
    /// Cards exiled from graveyard to pay generic mana with Delve (CR 702.66a).
    pub delve_count: u32,
    /// Matching permanents controlled reducing generic mana with Affinity (CR 702.41a).
    pub affinity_count: u32,
    /// Number of Phyrexian symbols chosen to be paid with 2 life each (CR 107.4f).
    pub phyrexian_life_payments: u32,
}

/// Inputs to the deterministic CR 601.2f total-cost calculation pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CostPipelineSpec {
    /// Printed mana cost of the spell.
    pub base_cost: ManaCost,
    /// Optional alternative cost replacing `base_cost` (for example, Flashback or Overload).
    pub alternative_cost: Option<ManaCost>,
    /// Mandatory additional mana costs added to the base/alternative cost.
    pub additional_costs: Vec<ManaCost>,
    /// Optional kicker/multikicker cost applied `kicker_count` times.
    pub kicker_cost: Option<ManaCost>,
    /// Number of previous casts from the command zone (+2 generic each, CR 903.8).
    pub previous_commander_casts: u32,
    /// Generic cost increasers applied before reducers (CR 601.2f).
    pub cost_increasers: Vec<u32>,
    /// Generic cost reducers applied after increasers and before minimum floor (CR 601.2f).
    pub cost_reducers_generic: Vec<u32>,
    /// Colored pip reducers removing matching `Colored` symbols (never reduces below 0).
    pub cost_reducers_colored: BTreeMap<Color, u32>,
    /// Optional minimum total mana value floor applied last (Trinisphere pattern, CR 601.2f).
    pub minimum_total_mana: Option<u32>,
    /// Active mana spend filter ("as though it were mana of any color").
    pub spend_filter: ManaSpendFilter,
}

/// Full deterministic breakdown emitted by [`compute_total_cost_cr601_2f`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComputedTotalCost {
    /// Locked total cost after CR 601.2f (base/alt + additions + tax + increasers - reducers + floor),
    /// before payment-time substitutions (Phyrexian life, Convoke, Delve).
    pub pre_payment_cost: ManaCost,
    /// Final mana cost remaining to be paid from a [`ManaPool`].
    pub total_mana_cost: ManaCost,
    /// Commander tax added (`previous_commander_casts * 2`, saturating).
    pub commander_tax: u32,
    /// Sum of all generic cost increasers (saturating).
    pub total_increases: u32,
    /// Sum of all generic cost reducers (excluding Affinity, saturating).
    pub total_reductions_generic: u32,
    /// Number of colored pips actually removed by colored cost reducers.
    pub total_reductions_colored: u32,
    /// Generic mana reduced by Affinity (applied before minimum floor).
    pub affinity_reduction: u32,
    /// Extra generic mana added by `minimum_total_mana` floor.
    pub minimum_floor_added: u32,
    /// Generic mana paid via Delve.
    pub delve_applied: u32,
    /// Total pips/generic mana paid via Convoke.
    pub convoke_applied: u32,
    /// Number of Phyrexian symbols converted into 2-life payments.
    pub phyrexian_life_paid: u32,
    /// Total life payment required (`phyrexian_life_paid * 2`, saturating).
    pub life_payment_required: u32,
    /// Chosen value of `X`.
    pub x_value: u32,
    /// Locked mana value of `pre_payment_cost` using saturating `u32` arithmetic.
    pub mana_value_locked: u32,
    /// Mana spend filter active for payment.
    pub spend_filter: ManaSpendFilter,
}

/// Computes a spell's total cost in strict CR 601.2f order using saturating arithmetic.
///
/// Order of operations:
/// 1. Select `alternative_cost` if present, otherwise `base_cost`, expanding `X`.
/// 2. Add `additional_costs`, `kicker_cost * kicker_count`, and Commander tax (`2 * previous_casts`).
/// 3. Apply `cost_increasers`.
/// 4. Apply `cost_reducers_colored`, `cost_reducers_generic`, and Affinity (`CR 702.41a`).
/// 5. Enforce `minimum_total_mana` floor (`Trinisphere` pattern, CR 601.2f).
/// 6. Apply payment-time choices (CR 601.2h): Phyrexian life, Convoke, and Delve.
#[must_use]
pub fn compute_total_cost_cr601_2f(
    spec: &CostPipelineSpec,
    choices: &CostPaymentChoices,
) -> ComputedTotalCost {
    let mut generic = 0u32;
    let mut non_generic: Vec<ManaSymbol> = Vec::new();
    let mut exact_non_generic_count = 0u32;

    // 1. Base or alternative cost, expanding VariableX to chosen X value.
    let chosen_base = spec.alternative_cost.as_ref().unwrap_or(&spec.base_cost);
    ingest_cost_symbols(
        chosen_base,
        1,
        choices.x_value,
        &mut generic,
        &mut non_generic,
        &mut exact_non_generic_count,
    );

    // 2. Additional costs, Kicker/Multikicker, and Commander tax.
    for extra in &spec.additional_costs {
        ingest_cost_symbols(
            extra,
            1,
            choices.x_value,
            &mut generic,
            &mut non_generic,
            &mut exact_non_generic_count,
        );
    }
    if let Some(ref kicker) = spec.kicker_cost
        && choices.kicker_count > 0
    {
        ingest_cost_symbols(
            kicker,
            choices.kicker_count,
            choices.x_value,
            &mut generic,
            &mut non_generic,
            &mut exact_non_generic_count,
        );
    }
    let commander_tax = spec
        .previous_commander_casts
        .saturating_mul(COMMANDER_TAX_PER_CAST);
    generic = generic.saturating_add(commander_tax);

    // 3. Cost increasers.
    let total_increases = spec
        .cost_increasers
        .iter()
        .copied()
        .fold(0u32, u32::saturating_add);
    generic = generic.saturating_add(total_increases);

    // 4. Cost reducers (colored pips first, then generic, then Affinity).
    let mut total_reductions_colored = 0u32;
    for (&color, &reduction) in &spec.cost_reducers_colored {
        let mut remaining = reduction;
        if remaining == 0 {
            continue;
        }
        non_generic.retain(|sym| {
            if remaining > 0 && *sym == ManaSymbol::Colored(color) {
                remaining -= 1;
                total_reductions_colored = total_reductions_colored.saturating_add(1);
                exact_non_generic_count = exact_non_generic_count.saturating_sub(1);
                false
            } else {
                true
            }
        });
    }

    let total_reductions_generic = spec
        .cost_reducers_generic
        .iter()
        .copied()
        .fold(0u32, u32::saturating_add);
    generic = generic.saturating_sub(total_reductions_generic);

    let affinity_reduction = choices.affinity_count.min(generic);
    generic = generic.saturating_sub(affinity_reduction);

    // 5. Minimum total mana floor (Trinisphere pattern) applied after increasers/reducers.
    let mv_before_floor = exact_non_generic_count.saturating_add(generic);
    let minimum_floor_added = match spec.minimum_total_mana {
        Some(min) if mv_before_floor < min => min.saturating_sub(mv_before_floor),
        _ => 0,
    };
    generic = generic.saturating_add(minimum_floor_added);
    let mana_value_locked = mv_before_floor.saturating_add(minimum_floor_added);
    let pre_payment_cost = build_normalized_cost(&non_generic, generic);

    // 6. Payment-time substitutions (CR 601.2h): Phyrexian life, Convoke, Delve.
    let mut pay_non_generic = non_generic;
    let mut pay_generic = generic;

    let mut phyrexian_remaining = choices.phyrexian_life_payments;
    let mut phyrexian_life_paid = 0u32;
    if phyrexian_remaining > 0 {
        pay_non_generic.retain(|sym| {
            if phyrexian_remaining > 0 && matches!(sym, ManaSymbol::Phyrexian(_)) {
                phyrexian_remaining -= 1;
                phyrexian_life_paid = phyrexian_life_paid.saturating_add(1);
                false
            } else {
                true
            }
        });
    }
    let life_payment_required = phyrexian_life_paid.saturating_mul(2);

    let mut convoke_applied = 0u32;
    for &color in &choices.convoke_colors {
        if let Some(pos) = pay_non_generic
            .iter()
            .position(|sym| *sym == ManaSymbol::Colored(color))
        {
            let _ = pay_non_generic.remove(pos);
            convoke_applied = convoke_applied.saturating_add(1);
        } else if let Some(pos) = pay_non_generic
            .iter()
            .position(|sym| *sym == ManaSymbol::Phyrexian(color))
        {
            let _ = pay_non_generic.remove(pos);
            convoke_applied = convoke_applied.saturating_add(1);
        } else if let Some(pos) = pay_non_generic
            .iter()
            .position(|sym| matches!(*sym, ManaSymbol::Hybrid(a, b) if a == color || b == color))
        {
            let _ = pay_non_generic.remove(pos);
            convoke_applied = convoke_applied.saturating_add(1);
        } else if pay_generic > 0 {
            pay_generic = pay_generic.saturating_sub(1);
            convoke_applied = convoke_applied.saturating_add(1);
        }
    }
    let convoke_generic_used = choices.convoke_generic.min(pay_generic);
    pay_generic = pay_generic.saturating_sub(convoke_generic_used);
    convoke_applied = convoke_applied.saturating_add(convoke_generic_used);

    let delve_applied = choices.delve_count.min(pay_generic);
    pay_generic = pay_generic.saturating_sub(delve_applied);

    let total_mana_cost = build_normalized_cost(&pay_non_generic, pay_generic);

    ComputedTotalCost {
        pre_payment_cost,
        total_mana_cost,
        commander_tax,
        total_increases,
        total_reductions_generic,
        total_reductions_colored,
        affinity_reduction,
        minimum_floor_added,
        delve_applied,
        convoke_applied,
        phyrexian_life_paid,
        life_payment_required,
        x_value: choices.x_value,
        mana_value_locked,
        spend_filter: spec.spend_filter,
    }
}

fn ingest_cost_symbols(
    cost: &ManaCost,
    multiplier: u32,
    x_value: u32,
    generic: &mut u32,
    non_generic: &mut Vec<ManaSymbol>,
    exact_non_generic_count: &mut u32,
) {
    if multiplier == 0 {
        return;
    }
    for &symbol in &cost.symbols {
        match symbol {
            ManaSymbol::Generic(n) => {
                *generic = generic.saturating_add(n.saturating_mul(multiplier));
            }
            ManaSymbol::VariableX => {
                *generic = generic.saturating_add(x_value.saturating_mul(multiplier));
            }
            ManaSymbol::Colorless
            | ManaSymbol::Colored(_)
            | ManaSymbol::Hybrid(_, _)
            | ManaSymbol::Phyrexian(_) => {
                *exact_non_generic_count = exact_non_generic_count.saturating_add(multiplier);
                let room = MAX_EXPANDED_SYMBOLS.saturating_sub(non_generic.len());
                let to_push = (multiplier as usize).min(room);
                for _ in 0..to_push {
                    non_generic.push(symbol);
                }
            }
        }
    }
}

fn build_normalized_cost(non_generic: &[ManaSymbol], generic: u32) -> ManaCost {
    let mut symbols = Vec::with_capacity(non_generic.len() + usize::from(generic > 0));
    if generic > 0 {
        symbols.push(ManaSymbol::Generic(generic));
    }
    symbols.extend_from_slice(non_generic);
    ManaCost::new(symbols)
}

/// Hard upper bound on distinct mana pools tracked during CR 601.2f option enumeration
/// to prevent exponential blowup across many multi-color or filter sources.
pub const MAX_MANA_OPTIONS_ENUM: usize = 256;

/// One way a single mana source can produce mana when activated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaSourceOption {
    /// Adds one unit of a fixed mana type (basic land, Mox, etc.).
    Single(ManaUnit),
    /// Adds one unit of any listed mana type (dual/triome land, Command Tower, etc.).
    Choice(Vec<ManaUnit>),
    /// Adds a fixed multi-mana bundle (Sol Ring, bounce land, etc.).
    Bundle(Vec<(ManaUnit, u32)>),
    /// Filter-land style conversion: spends `input_cost` from the current pool to produce
    /// one of the listed output bundles.
    Filter {
        /// Mana cost required from the pool to activate this filter option.
        input_cost: ManaCost,
        /// Alternative output bundles produced if `input_cost` can be paid.
        outputs: Vec<Vec<(ManaUnit, u32)>>,
    },
}

/// Describes a permanent or source eligible for CR 601.2f mana-option enumeration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaSourceSpec {
    /// Human-readable source label for deterministic ordering and diagnostics.
    pub name: String,
    /// Whether the source can currently be activated (untapped, no summoning sickness).
    pub available: bool,
    /// Alternative activation modes provided by this source (at most one used per source).
    pub options: Vec<ManaSourceOption>,
}

/// Deterministically sorted, bounded result of enumerating producible mana pools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaOptionsReport {
    /// Deduplicated producible mana pools sorted by [`mana_pool_sort_key`].
    pub options: Vec<ManaPool>,
    /// `true` if enumeration hit [`MAX_MANA_OPTIONS_ENUM`] before exploring every branch.
    pub truncated: bool,
    /// Maximum total mana present in any single enumerated pool.
    pub max_total_mana: u32,
}

impl ManaOptionsReport {
    /// Returns `true` if any enumerated pool can pay `cost` under `filter`.
    #[must_use]
    pub fn can_pay(&self, cost: &ManaCost, filter: ManaSpendFilter) -> bool {
        self.options
            .iter()
            .any(|pool| pool.can_pay_with_filter(cost, filter))
    }
}

/// Canonical total-ordering key for [`ManaPool`] in `(W, U, B, R, G, C)` order.
#[must_use]
pub const fn mana_pool_sort_key(pool: &ManaPool) -> (u32, u32, u32, u32, u32, u32) {
    (
        pool.white,
        pool.blue,
        pool.black,
        pool.red,
        pool.green,
        pool.colorless,
    )
}

fn is_filter_source(src: &ManaSourceSpec) -> bool {
    src.options
        .iter()
        .any(|opt| matches!(opt, ManaSourceOption::Filter { .. }))
}

fn pool_dominates(lhs: &ManaPool, rhs: &ManaPool) -> bool {
    let ge_all = lhs.white >= rhs.white
        && lhs.blue >= rhs.blue
        && lhs.black >= rhs.black
        && lhs.red >= rhs.red
        && lhs.green >= rhs.green
        && lhs.colorless >= rhs.colorless;
    ge_all && lhs != rhs
}

fn insert_bounded_pool(
    map: &mut BTreeMap<(u32, u32, u32, u32, u32, u32), ManaPool>,
    pool: ManaPool,
    truncated: &mut bool,
) {
    let key = mana_pool_sort_key(&pool);
    if map.contains_key(&key) {
        return;
    }
    if map.len() >= MAX_MANA_OPTIONS_ENUM {
        *truncated = true;
        return;
    }
    let _ = map.insert(key, pool);
}

fn filter_spend_post_pools(base: ManaPool, cost: &ManaCost) -> Vec<ManaPool> {
    let mut required_colors = [0u32; 5];
    let mut required_colorless = 0u32;
    let mut required_generic = 0u32;
    let mut hybrids = Vec::new();

    for &symbol in &cost.symbols {
        match symbol {
            ManaSymbol::Generic(n) => {
                let Some(next) = required_generic.checked_add(n) else {
                    return Vec::new();
                };
                required_generic = next;
            }
            ManaSymbol::Colorless => {
                let Some(next) = required_colorless.checked_add(1) else {
                    return Vec::new();
                };
                required_colorless = next;
            }
            ManaSymbol::Colored(color) | ManaSymbol::Phyrexian(color) => {
                let idx = color_index(color);
                let Some(next) = required_colors[idx].checked_add(1) else {
                    return Vec::new();
                };
                required_colors[idx] = next;
            }
            ManaSymbol::Hybrid(first, second) => {
                hybrids.push((first, second));
            }
            ManaSymbol::VariableX => {}
        }
    }

    let mut working = base;
    for color in Color::ALL {
        let required = required_colors[color_index(color)];
        if required == 0 {
            continue;
        }
        let available = working.amount(ManaUnit::Colored(color));
        if available < required {
            return Vec::new();
        }
        *working.slot_mut(ManaUnit::Colored(color)) = available - required;
    }
    if working.colorless < required_colorless {
        return Vec::new();
    }
    working.colorless -= required_colorless;

    let mut truncated = false;
    let mut hybrid_pools: BTreeMap<(u32, u32, u32, u32, u32, u32), ManaPool> = BTreeMap::new();
    insert_bounded_pool(&mut hybrid_pools, working, &mut truncated);
    for (first, second) in hybrids {
        let mut next: BTreeMap<(u32, u32, u32, u32, u32, u32), ManaPool> = BTreeMap::new();
        for &pool in hybrid_pools.values() {
            let u1 = ManaUnit::Colored(first);
            if pool.amount(u1) > 0 {
                let mut p = pool;
                *p.slot_mut(u1) -= 1;
                insert_bounded_pool(&mut next, p, &mut truncated);
            }
            if second != first {
                let u2 = ManaUnit::Colored(second);
                if pool.amount(u2) > 0 {
                    let mut p = pool;
                    *p.slot_mut(u2) -= 1;
                    insert_bounded_pool(&mut next, p, &mut truncated);
                }
            }
        }
        hybrid_pools = next;
        if hybrid_pools.is_empty() {
            return Vec::new();
        }
    }

    let mut current = hybrid_pools;
    let units = [
        ManaUnit::Colorless,
        ManaUnit::Colored(Color::White),
        ManaUnit::Colored(Color::Blue),
        ManaUnit::Colored(Color::Black),
        ManaUnit::Colored(Color::Red),
        ManaUnit::Colored(Color::Green),
    ];
    for _ in 0..required_generic {
        let mut next: BTreeMap<(u32, u32, u32, u32, u32, u32), ManaPool> = BTreeMap::new();
        for &pool in current.values() {
            for &unit in &units {
                if pool.amount(unit) > 0 {
                    let mut p = pool;
                    *p.slot_mut(unit) -= 1;
                    insert_bounded_pool(&mut next, p, &mut truncated);
                }
            }
        }
        current = next;
        if current.is_empty() {
            return Vec::new();
        }
    }

    current.into_values().collect()
}

fn add_bundle(mut pool: ManaPool, bundle: &[(ManaUnit, u32)]) -> ManaPool {
    for &(unit, amount) in bundle {
        pool.add(unit, amount);
    }
    pool
}

/// Enumerates a deterministically sorted, bounded set of producible [`ManaPool`] values
/// starting from `base_pool` and optionally activating each available source at most once.
///
/// Non-filter sources are ordered before filter sources so filter lands can spend mana
/// generated by regular producers regardless of input slice order.
#[must_use]
pub fn enumerate_mana_options(
    base_pool: ManaPool,
    sources: &[ManaSourceSpec],
) -> ManaOptionsReport {
    let mut ordered: Vec<&ManaSourceSpec> = sources.iter().filter(|s| s.available).collect();
    ordered.sort_by(|a, b| (is_filter_source(a), &a.name).cmp(&(is_filter_source(b), &b.name)));

    let mut frontier: BTreeMap<(u32, u32, u32, u32, u32, u32), ManaPool> = BTreeMap::new();
    let _ = frontier.insert(mana_pool_sort_key(&base_pool), base_pool);
    let mut truncated = false;

    for source in ordered {
        let mut next: BTreeMap<(u32, u32, u32, u32, u32, u32), ManaPool> = BTreeMap::new();
        for &pool in frontier.values() {
            // Option 0: leave this source unused.
            insert_bounded_pool(&mut next, pool, &mut truncated);
            for opt in &source.options {
                match opt {
                    ManaSourceOption::Single(unit) => {
                        let mut p = pool;
                        p.add(*unit, 1);
                        insert_bounded_pool(&mut next, p, &mut truncated);
                    }
                    ManaSourceOption::Choice(units) => {
                        for &unit in units {
                            let mut p = pool;
                            p.add(unit, 1);
                            insert_bounded_pool(&mut next, p, &mut truncated);
                        }
                    }
                    ManaSourceOption::Bundle(bundle) => {
                        let p = add_bundle(pool, bundle);
                        insert_bounded_pool(&mut next, p, &mut truncated);
                    }
                    ManaSourceOption::Filter {
                        input_cost,
                        outputs,
                    } => {
                        for spent in filter_spend_post_pools(pool, input_cost) {
                            for bundle in outputs {
                                let p = add_bundle(spent, bundle);
                                insert_bounded_pool(&mut next, p, &mut truncated);
                            }
                        }
                    }
                }
            }
        }
        frontier = next;
    }

    let options: Vec<ManaPool> = frontier.into_values().collect();
    let max_total_mana = options.iter().map(ManaPool::total).max().unwrap_or(0);
    ManaOptionsReport {
        options,
        truncated,
        max_total_mana,
    }
}

/// Enumerates only Pareto-maximal producible mana pools (no other enumerated pool has
/// `>=` in every color/colorless channel and strictly `>` in at least one channel).
#[must_use]
pub fn enumerate_maximal_mana_options(
    base_pool: ManaPool,
    sources: &[ManaSourceSpec],
) -> ManaOptionsReport {
    let raw = enumerate_mana_options(base_pool, sources);
    let maximal: Vec<ManaPool> = raw
        .options
        .iter()
        .copied()
        .filter(|candidate| {
            !raw.options
                .iter()
                .any(|other| pool_dominates(other, candidate))
        })
        .collect();
    let max_total_mana = maximal.iter().map(ManaPool::total).max().unwrap_or(0);
    ManaOptionsReport {
        options: maximal,
        truncated: raw.truncated,
        max_total_mana,
    }
}

//! Core data model for smart mana auto-tapping and hover payment preview.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::error::AutoTapError;

/// Canonical mana color (the five colors plus explicit colorless `C`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaColor {
    /// White mana.
    W,
    /// Blue mana.
    U,
    /// Black mana.
    B,
    /// Red mana.
    R,
    /// Green mana.
    G,
    /// Explicit colorless mana (`C`).
    C,
}

impl ManaColor {
    /// Ordered slice of all six mana types.
    pub const ALL: [Self; 6] = [Self::W, Self::U, Self::B, Self::R, Self::G, Self::C];

    /// Dense array index in `0..6`.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::W => 0,
            Self::U => 1,
            Self::B => 2,
            Self::R => 3,
            Self::G => 4,
            Self::C => 5,
        }
    }

    /// Reconstructs a color from a dense index in `0..6`.
    #[must_use]
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::W),
            1 => Some(Self::U),
            2 => Some(Self::B),
            3 => Some(Self::R),
            4 => Some(Self::G),
            5 => Some(Self::C),
            _ => None,
        }
    }

    /// Single-character symbol code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::W => "W",
            Self::U => "U",
            Self::B => "B",
            Self::R => "R",
            Self::G => "G",
            Self::C => "C",
        }
    }
}

impl fmt::Display for ManaColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Individual symbol in a mana cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaSymbol {
    /// Requires one mana of the specified color (or colorless if `ManaColor::C`).
    Colored(ManaColor),
    /// Requires `n` mana of any color or colorless.
    Generic(u32),
    /// Requires `n` explicitly colorless mana (`C`).
    Colorless(u32),
    /// Payable with either of two colors.
    Hybrid(ManaColor, ManaColor),
    /// Payable with one mana of the specified color or 2 life.
    Phyrexian(ManaColor),
    /// Number of `{X}` symbols in the cost (multiplied by `PlanningRequest::x_value`).
    X(u32),
}

impl fmt::Display for ManaSymbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Colored(c) => write!(f, "{{{c}}}"),
            Self::Generic(n) => write!(f, "{{{n}}}"),
            Self::Colorless(n) => {
                for _ in 0..*n {
                    f.write_str("{C}")?;
                }
                Ok(())
            }
            Self::Hybrid(a, b) => write!(f, "{{{a}/{b}}}"),
            Self::Phyrexian(c) => write!(f, "{{{c}/P}}"),
            Self::X(n) => {
                for _ in 0..*n {
                    f.write_str("{X}")?;
                }
                Ok(())
            }
        }
    }
}

/// Complete mana cost represented as an ordered list of symbols.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ManaCost {
    /// Cost symbols.
    pub symbols: Vec<ManaSymbol>,
}

impl ManaCost {
    /// Creates a new cost from a list of symbols.
    #[must_use]
    pub const fn new(symbols: Vec<ManaSymbol>) -> Self {
        Self { symbols }
    }

    /// Returns true if the cost contains no symbols.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }

    /// Total mana value for the given value of `X`.
    #[must_use]
    pub fn mana_value(&self, x_value: u32) -> u32 {
        self.symbols.iter().fold(0_u32, |acc, sym| match sym {
            ManaSymbol::Colored(_) | ManaSymbol::Hybrid(_, _) | ManaSymbol::Phyrexian(_) => {
                acc.saturating_add(1)
            }
            ManaSymbol::Generic(n) | ManaSymbol::Colorless(n) => acc.saturating_add(*n),
            ManaSymbol::X(count) => acc.saturating_add(count.saturating_mul(x_value)),
        })
    }
}

/// Fixed-size integer mana pool indexed by [`ManaColor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ManaPool {
    /// Counts for `[W, U, B, R, G, C]`.
    pub amounts: [u32; 6],
}

impl ManaPool {
    /// Creates an empty mana pool.
    #[must_use]
    pub const fn empty() -> Self {
        Self { amounts: [0; 6] }
    }

    /// Adds `count` mana of `color`.
    pub fn add(&mut self, color: ManaColor, count: u32) {
        let slot = &mut self.amounts[color.index()];
        *slot = slot.saturating_add(count);
    }

    /// Returns the amount of `color` currently floating.
    #[must_use]
    pub const fn get(&self, color: ManaColor) -> u32 {
        self.amounts[color.index()]
    }

    /// Attempts to spend `count` mana of `color`, returning `true` on success.
    pub fn try_spend(&mut self, color: ManaColor, count: u32) -> bool {
        let slot = &mut self.amounts[color.index()];
        if *slot >= count {
            *slot -= count;
            true
        } else {
            false
        }
    }

    /// Total mana across all colors and colorless (saturating on overflow).
    #[must_use]
    pub const fn total(&self) -> u32 {
        self.amounts[0]
            .saturating_add(self.amounts[1])
            .saturating_add(self.amounts[2])
            .saturating_add(self.amounts[3])
            .saturating_add(self.amounts[4])
            .saturating_add(self.amounts[5])
    }

    /// Returns true if the pool contains no mana.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// Returns the ordered list of colors with at least 1 mana floating.
    #[must_use]
    pub fn non_empty_colors(&self) -> Vec<ManaColor> {
        ManaColor::ALL
            .into_iter()
            .filter(|&c| self.get(c) > 0)
            .collect()
    }
}

/// Bitflag traits describing a [`ManaSource`] without excessive boolean fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceFlags {
    /// Raw bitmask of source traits.
    pub bits: u16,
}

impl SourceFlags {
    /// Basic land or basic-equivalent source.
    pub const BASIC: u16 = 1 << 0;
    /// Dual or multi-color source.
    pub const DUAL_OR_MULTI: u16 = 1 << 1;
    /// Utility land with strategic value beyond mana.
    pub const UTILITY: u16 = 1 << 2;
    /// Has a non-mana activated ability worth holding open.
    pub const ACTIVATED_ABILITY: u16 = 1 << 3;
    /// Currently tapped.
    pub const TAPPED: u16 = 1 << 4;
    /// Summoning-sick creature (cannot tap for `{T}` mana abilities).
    pub const SUMMONING_SICK_CREATURE: u16 = 1 << 5;
    /// Must be sacrificed to produce mana (e.g. Treasure token).
    pub const SACRIFICE_REQUIRED: u16 = 1 << 6;
    /// Creature source (mana dork; preserved for blocking/attacking).
    pub const CREATURE: u16 = 1 << 7;

    /// Creates an empty flag set.
    #[must_use]
    pub const fn empty() -> Self {
        Self { bits: 0 }
    }

    /// Sets a bitflag and returns the updated set.
    #[must_use]
    pub const fn with(self, flag: u16) -> Self {
        Self {
            bits: self.bits | flag,
        }
    }

    /// Checks whether a bitflag is set.
    #[must_use]
    pub const fn contains(self, flag: u16) -> bool {
        (self.bits & flag) != 0
    }
}

/// A permanent or disposable source capable of producing one mana when tapped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaSource {
    /// Stable unique identifier used for deterministic ordering and UI highlighting.
    pub id: String,
    /// Display name for previews and warnings.
    pub name: String,
    /// Colors (or `C`) this source can produce.
    pub produces: Vec<ManaColor>,
    /// Life paid to activate this source (e.g. pain lands).
    pub life_cost: u32,
    /// Explicit planner priority adjustment (positive = tap earlier, negative = preserve).
    pub priority_override: i32,
    /// Compact trait bitflags.
    pub flags: SourceFlags,
}

impl ManaSource {
    /// Creates an untapped mana source with default flags.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, produces: Vec<ManaColor>) -> Self {
        let mut flags = SourceFlags::empty();
        if produces.len() > 1 {
            flags = flags.with(SourceFlags::DUAL_OR_MULTI);
        }
        Self {
            id: id.into(),
            name: name.into(),
            produces,
            life_cost: 0,
            priority_override: 0,
            flags,
        }
    }

    /// Marks this source as basic.
    #[must_use]
    pub const fn with_basic(mut self) -> Self {
        self.flags = self.flags.with(SourceFlags::BASIC);
        self
    }

    /// Marks this source as dual/multi-color.
    #[must_use]
    pub const fn with_dual_or_multi(mut self) -> Self {
        self.flags = self.flags.with(SourceFlags::DUAL_OR_MULTI);
        self
    }

    /// Marks this source as a utility land.
    #[must_use]
    pub const fn with_utility(mut self) -> Self {
        self.flags = self.flags.with(SourceFlags::UTILITY);
        self
    }

    /// Marks this source as having an activated ability worth preserving.
    #[must_use]
    pub const fn with_activated_ability(mut self) -> Self {
        self.flags = self.flags.with(SourceFlags::ACTIVATED_ABILITY);
        self
    }

    /// Marks this source as already tapped.
    #[must_use]
    pub const fn with_tapped(mut self) -> Self {
        self.flags = self.flags.with(SourceFlags::TAPPED);
        self
    }

    /// Marks this source as a summoning-sick creature.
    #[must_use]
    pub const fn with_summoning_sick_creature(mut self) -> Self {
        self.flags = self
            .flags
            .with(SourceFlags::CREATURE | SourceFlags::SUMMONING_SICK_CREATURE);
        self
    }

    /// Marks this source as a creature (mana dork).
    #[must_use]
    pub const fn with_creature(mut self) -> Self {
        self.flags = self.flags.with(SourceFlags::CREATURE);
        self
    }

    /// Marks this source as requiring sacrifice to produce mana.
    #[must_use]
    pub const fn with_sacrifice_required(mut self) -> Self {
        self.flags = self.flags.with(SourceFlags::SACRIFICE_REQUIRED);
        self
    }

    /// Sets the life cost to activate this source.
    #[must_use]
    pub const fn with_life_cost(mut self, life_cost: u32) -> Self {
        self.life_cost = life_cost;
        self
    }

    /// Sets the explicit priority override (positive = tap earlier, negative = preserve).
    #[must_use]
    pub const fn with_priority_override(mut self, priority_override: i32) -> Self {
        self.priority_override = priority_override;
        self
    }

    /// True if flagged as basic.
    #[must_use]
    pub const fn is_basic(&self) -> bool {
        self.flags.contains(SourceFlags::BASIC)
    }

    /// True if flagged as dual/multi-color or produces more than one color.
    #[must_use]
    pub fn is_dual_or_multi(&self) -> bool {
        self.flags.contains(SourceFlags::DUAL_OR_MULTI) || self.produces.len() > 1
    }

    /// True if flagged as a utility source.
    #[must_use]
    pub const fn is_utility(&self) -> bool {
        self.flags.contains(SourceFlags::UTILITY)
    }

    /// True if flagged as having a useful activated ability.
    #[must_use]
    pub const fn has_activated_ability(&self) -> bool {
        self.flags.contains(SourceFlags::ACTIVATED_ABILITY)
    }

    /// True if already tapped.
    #[must_use]
    pub const fn is_tapped(&self) -> bool {
        self.flags.contains(SourceFlags::TAPPED)
    }

    /// True if this source is a summoning-sick creature.
    #[must_use]
    pub const fn is_summoning_sick_creature(&self) -> bool {
        self.flags.contains(SourceFlags::SUMMONING_SICK_CREATURE)
    }

    /// True if this source is a creature.
    #[must_use]
    pub const fn is_creature(&self) -> bool {
        self.flags.contains(SourceFlags::CREATURE)
    }

    /// True if activating this source requires sacrificing it.
    #[must_use]
    pub const fn requires_sacrifice(&self) -> bool {
        self.flags.contains(SourceFlags::SACRIFICE_REQUIRED)
    }

    /// True if this source can produce `color`.
    #[must_use]
    pub fn can_produce(&self, color: ManaColor) -> bool {
        self.produces.contains(&color)
    }

    /// True if this source is physically usable for mana right now.
    #[must_use]
    pub fn is_eligible(&self) -> bool {
        !self.is_tapped() && !self.is_summoning_sick_creature() && !self.produces.is_empty()
    }
}

/// Remaining color pip demand across other spells in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HandDemand {
    /// Required pip counts indexed by [`ManaColor`].
    pub counts: [u32; 6],
}

impl HandDemand {
    /// Creates an empty demand vector.
    #[must_use]
    pub const fn empty() -> Self {
        Self { counts: [0; 6] }
    }

    /// Adds demand for `count` pips of `color`.
    pub fn add(&mut self, color: ManaColor, count: u32) {
        let slot = &mut self.counts[color.index()];
        *slot = slot.saturating_add(count);
    }

    /// Returns the demand count for `color`.
    #[must_use]
    pub const fn get(&self, color: ManaColor) -> u32 {
        self.counts[color.index()]
    }

    /// Builds demand from a list of remaining spells in hand (excluding generic/X).
    #[must_use]
    pub fn from_costs(costs: &[ManaCost]) -> Self {
        let mut demand = Self::empty();
        for cost in costs {
            for symbol in &cost.symbols {
                match *symbol {
                    ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => demand.add(c, 1),
                    ManaSymbol::Colorless(n) => demand.add(ManaColor::C, n),
                    ManaSymbol::Hybrid(a, b) => {
                        demand.add(a, 1);
                        demand.add(b, 1);
                    }
                    ManaSymbol::Generic(_) | ManaSymbol::X(_) => {}
                }
            }
        }
        demand
    }
}

/// Full Control toggle: when enabled, auto-tapping is bypassed completely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FullControlMode {
    /// Smart auto-tapper active.
    #[default]
    Disabled,
    /// Bypass auto-tapper and prompt for manual source selection.
    Enabled,
}

/// Input specification for [`crate::AutoTapPlanner::plan_payment`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanningRequest {
    /// Mana cost to pay.
    pub cost: ManaCost,
    /// Value chosen for `{X}` symbols.
    pub x_value: u32,
    /// Mana already floating in the player's pool.
    pub floating: ManaPool,
    /// All candidate mana sources on the battlefield.
    pub sources: Vec<ManaSource>,
    /// Remaining color demand from other spells in hand.
    pub hand_color_demand: HandDemand,
    /// Source IDs pinned by the user so the auto-tapper will not tap them.
    pub excluded_sources: BTreeSet<String>,
    /// Full Control mode toggle.
    pub full_control: FullControlMode,
    /// Current player life total for Phyrexian and pain-land warnings.
    pub available_life: u32,
    /// Whether Phyrexian symbols may be paid with 2 life when mana is unavailable.
    pub allow_phyrexian_life: bool,
}

impl PlanningRequest {
    /// Creates a standard planning request with sensible defaults.
    #[must_use]
    pub fn new(cost: ManaCost, sources: Vec<ManaSource>) -> Self {
        Self {
            cost,
            x_value: 0,
            floating: ManaPool::empty(),
            sources,
            hand_color_demand: HandDemand::empty(),
            excluded_sources: BTreeSet::new(),
            full_control: FullControlMode::Disabled,
            available_life: 20,
            allow_phyrexian_life: true,
        }
    }
}

/// Status of an auto-tap payment plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentStatus {
    /// Cost can be fully paid by the planned floating spend and taps.
    AutoPlanned,
    /// Full Control is active; manual selection is required.
    ManualSelectionRequired,
    /// Available mana (and allowed life payment) cannot cover the cost.
    Unpayable,
}

/// Warning badge surfaced on the hover payment preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WarningBadge {
    /// Paying a Phyrexian symbol with 2 life.
    PhyrexianLifePaid {
        /// Color of the Phyrexian symbol paid with life.
        color: ManaColor,
        /// Life spent (2 per symbol).
        life_cost: u32,
    },
    /// Tapping a pain land or life-cost source.
    PainLifeCost {
        /// Source identifier.
        source_id: String,
        /// Life spent to activate.
        life_cost: u32,
    },
    /// Activating a source that requires sacrifice.
    SacrificeRequired {
        /// Source identifier.
        source_id: String,
    },
    /// Tapping a utility land.
    UtilityLandTapped {
        /// Source identifier.
        source_id: String,
    },
    /// Tapping a mana creature.
    ManaCreatureTapped {
        /// Source identifier.
        source_id: String,
    },
    /// Player life drops to 5 or below after planned costs.
    LowLifeWarning {
        /// Remaining life total after paying costs.
        remaining_life: u32,
    },
    /// Full Control mode requires manual mana selection.
    ManualControlRequired,
    /// Cost could not be completely paid.
    UnpayableCost,
}

/// Single planned tap decision with deterministic penalty score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedTap {
    /// Source identifier.
    pub source_id: String,
    /// Source display name.
    pub source_name: String,
    /// Color (or colorless) produced by this tap.
    pub produced: ManaColor,
    /// Life paid when activating this source.
    pub life_cost: u32,
    /// Integer penalty score assigned to this tap decision (lower = preferred).
    pub penalty_score: i64,
    /// Concise human-readable reason for the preview tooltip.
    pub reason: String,
}

/// State snapshot used to cleanly undo an auto-tap action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoSnapshot {
    /// Floating mana pool before payment.
    pub previous_floating: ManaPool,
    /// Player life total before payment.
    pub previous_life: u32,
    /// IDs of sources that were untapped before payment.
    pub previously_untapped_source_ids: Vec<String>,
    /// IDs of sources tapped by this plan.
    pub tapped_source_ids: Vec<String>,
}

impl UndoSnapshot {
    /// Restores the pre-payment floating pool, untapped source list, and life total.
    #[must_use]
    pub fn restore(&self) -> (ManaPool, Vec<String>, u32) {
        (
            self.previous_floating,
            self.previously_untapped_source_ids.clone(),
            self.previous_life,
        )
    }
}

/// Deterministic hover payment preview produced by [`crate::AutoTapPlanner`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapPreview {
    /// Overall planning status.
    pub status: PaymentStatus,
    /// Source IDs to highlight on the battlefield.
    pub highlighted_source_ids: Vec<String>,
    /// Ordered tap instructions.
    pub planned_taps: Vec<PlannedTap>,
    /// Floating mana consumed from the pool.
    pub floating_spent: ManaPool,
    /// Floating mana remaining after payment.
    pub floating_remainder: ManaPool,
    /// Total life cost (pain lands + Phyrexian life payments).
    pub total_life_cost: u32,
    /// Life paid specifically for Phyrexian symbols.
    pub phyrexian_life_paid: u32,
    /// Mana colors still available after payment (from untouched sources or floating remainder).
    pub colors_left_open: Vec<ManaColor>,
    /// Warning badges for the hover UI.
    pub warning_badges: Vec<WarningBadge>,
    /// Prompt shown when manual selection is required.
    pub manual_prompt: Option<String>,
    /// Symbols that could not be paid.
    pub unpaid_symbols: Vec<ManaSymbol>,
    /// Undo snapshot capturing pre-payment state.
    pub undo_snapshot: UndoSnapshot,
    /// Sum of integer penalty scores across all planned taps.
    pub total_penalty_score: i64,
    /// Deterministic 64-bit FNV-1a digest of this preview (computed with this field zeroed).
    pub digest_fnv1a64: u64,
}

impl TapPreview {
    /// Computes the canonical FNV-1a 64-bit digest with `digest_fnv1a64` zeroed.
    pub fn compute_digest(&self) -> Result<u64, AutoTapError> {
        let mut copy = self.clone();
        copy.digest_fnv1a64 = 0;
        Ok(json_digest(&copy)?)
    }

    /// Populates `digest_fnv1a64` in place.
    pub fn seal_digest(&mut self) -> Result<(), AutoTapError> {
        self.digest_fnv1a64 = self.compute_digest()?;
        Ok(())
    }

    /// Serializes this preview as compact JSON.
    pub fn to_json(&self) -> Result<String, AutoTapError> {
        Ok(serde_json::to_string(self)?)
    }

    /// Deserializes a preview from JSON.
    pub fn from_json(json: &str) -> Result<Self, AutoTapError> {
        Ok(serde_json::from_str(json)?)
    }
}

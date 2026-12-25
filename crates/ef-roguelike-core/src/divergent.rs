//! Divergent Universe paths, blessings, dual-path equations, curios, day/night
//! boons, and Threshold Protocol difficulty modifiers.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::run::RoguelikeError;

/// Maximum supported Threshold Protocol escalation tier.
pub const MAX_THRESHOLD_PROTOCOL: u8 = 8;

/// The ten canonical Divergent Universe paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HsrPath {
    /// High-risk damage and health-sacrifice synergy.
    Destruction,
    /// Shields, damage mitigation, and quake retaliation.
    Preservation,
    /// Single-target precision and action advance.
    Hunt,
    /// Healing, overflow conversion, and sustain.
    Abundance,
    /// Damage over time, debuffs, and break amplification.
    Nihility,
    /// Follow-up attacks and chaotic triggers.
    Elation,
    /// Weakness break efficiency and team coordination.
    Harmony,
    /// Ultimate cycling and multi-target bursts.
    Erudition,
    /// Freeze control and memory echo scaling.
    Remembrance,
    /// Basic attack economy and spore proliferation.
    Propagation,
}

impl HsrPath {
    /// All ten paths in stable canonical order.
    pub const ALL: [Self; 10] = [
        Self::Destruction,
        Self::Preservation,
        Self::Hunt,
        Self::Abundance,
        Self::Nihility,
        Self::Elation,
        Self::Harmony,
        Self::Erudition,
        Self::Remembrance,
        Self::Propagation,
    ];
}

impl fmt::Display for HsrPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Destruction => "Destruction",
            Self::Preservation => "Preservation",
            Self::Hunt => "Hunt",
            Self::Abundance => "Abundance",
            Self::Nihility => "Nihility",
            Self::Elation => "Elation",
            Self::Harmony => "Harmony",
            Self::Erudition => "Erudition",
            Self::Remembrance => "Remembrance",
            Self::Propagation => "Propagation",
        };
        f.write_str(label)
    }
}

/// Rarity tier of a Divergent Universe blessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BlessingTier {
    /// Common 1-star blessing.
    OneStar,
    /// Uncommon 2-star blessing.
    TwoStar,
    /// Rare 3-star blessing.
    ThreeStar,
}

/// Upgrade state of a blessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BlessingEnhancement {
    /// Standard unenhanced blessing (contributes `1` toward path counts).
    Base,
    /// Enhanced blessing (contributes `2` toward path counts).
    Enhanced,
}

/// A single blessing acquired during a roguelike run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blessing {
    /// Stable catalog identifier.
    pub id: String,
    /// Display name of the blessing.
    pub name: String,
    /// Associated path.
    pub path: HsrPath,
    /// Rarity tier.
    pub tier: BlessingTier,
    /// Base or enhanced status.
    pub enhancement: BlessingEnhancement,
    /// Concise rules summary.
    pub summary: String,
}

/// Power tier of a dual-path Divergent Equation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EquationTier {
    /// 1-star equation.
    OneStar,
    /// 2-star equation.
    TwoStar,
    /// 3-star equation.
    ThreeStar,
    /// High-threshold boundary equation.
    Boundary,
}

/// Activation state of a [`DivergentEquation`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EquationStatus {
    /// Path blessing requirements have not yet been met.
    Dormant,
    /// Minimum primary and secondary path requirements are satisfied.
    Active,
    /// Both required path thresholds are exceeded via extra or enhanced blessings.
    Expanded,
}

/// Dual-path synergy formula evaluated against collected blessing path counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergentEquation {
    /// Stable equation identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Equation tier.
    pub tier: EquationTier,
    /// Primary path contributing to activation.
    pub primary_path: HsrPath,
    /// Minimum weighted count required in `primary_path`.
    pub primary_required: u32,
    /// Secondary path contributing to activation.
    pub secondary_path: HsrPath,
    /// Minimum weighted count required in `secondary_path`.
    pub secondary_required: u32,
    /// Concise rules summary when active.
    pub effect_summary: String,
}

/// Returns the weighted path contribution of a single blessing.
///
/// [`BlessingEnhancement::Base`] contributes `1` and
/// [`BlessingEnhancement::Enhanced`] contributes `2`, allowing either extra
/// blessings or enhancements to expand an active equation.
#[must_use]
pub const fn blessing_path_weight(enhancement: BlessingEnhancement) -> u32 {
    match enhancement {
        BlessingEnhancement::Base => 1,
        BlessingEnhancement::Enhanced => 2,
    }
}

/// Accumulates weighted path counts from `blessings` into `counts`.
pub fn add_blessing_counts(counts: &mut BTreeMap<HsrPath, u32>, blessings: &[Blessing]) {
    for blessing in blessings {
        let entry = counts.entry(blessing.path).or_insert(0);
        *entry = entry.saturating_add(blessing_path_weight(blessing.enhancement));
    }
}

/// Evaluates equation activation statuses directly from pre-aggregated path counts.
///
/// This is the single owner shared by solo evaluation and co-op pooled evaluation.
#[must_use]
pub fn evaluate_equations_from_counts(
    counts: &BTreeMap<HsrPath, u32>,
    catalog: &[DivergentEquation],
) -> Vec<(String, EquationStatus)> {
    catalog
        .iter()
        .map(|eq| {
            let status = if eq.primary_path == eq.secondary_path {
                let total = counts.get(&eq.primary_path).copied().unwrap_or(0);
                let required = eq.primary_required.saturating_add(eq.secondary_required);
                if total < required {
                    EquationStatus::Dormant
                } else if total >= required.saturating_add(2) {
                    EquationStatus::Expanded
                } else {
                    EquationStatus::Active
                }
            } else {
                let primary = counts.get(&eq.primary_path).copied().unwrap_or(0);
                let secondary = counts.get(&eq.secondary_path).copied().unwrap_or(0);
                if primary < eq.primary_required || secondary < eq.secondary_required {
                    EquationStatus::Dormant
                } else if primary >= eq.primary_required.saturating_add(1)
                    && secondary >= eq.secondary_required.saturating_add(1)
                {
                    EquationStatus::Expanded
                } else {
                    EquationStatus::Active
                }
            };
            (eq.id.clone(), status)
        })
        .collect()
}

/// Evaluates equation activation statuses for a flat list of blessings.
#[must_use]
pub fn evaluate_equations(
    blessings: &[Blessing],
    catalog: &[DivergentEquation],
) -> Vec<(String, EquationStatus)> {
    let mut counts = BTreeMap::new();
    add_blessing_counts(&mut counts, blessings);
    evaluate_equations_from_counts(&counts, catalog)
}

/// Classification of a Divergent Universe curio relic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CurioKind {
    /// Positive or utility relic with general run impact.
    Standard,
    /// Weighted relic that biases future offerings toward `target_path`.
    Weighted {
        /// Path boosted by this weighted curio.
        target_path: HsrPath,
    },
    /// Detrimental relic imposing a penalty or hazard.
    Negative,
}

/// Relic item carried during a roguelike run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Curio {
    /// Stable curio identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Classification (standard, weighted, or negative).
    pub kind: CurioKind,
    /// Concise effect summary.
    pub summary: String,
}

impl Curio {
    /// Returns the target path when this curio is weighted, otherwise `None`.
    #[must_use]
    pub const fn weighted_path(&self) -> Option<HsrPath> {
        match self.kind {
            CurioKind::Weighted { target_path } => Some(target_path),
            CurioKind::Standard | CurioKind::Negative => None,
        }
    }

    /// Returns whether this curio is classified as negative.
    #[must_use]
    pub const fn is_negative(&self) -> bool {
        matches!(self.kind, CurioKind::Negative)
    }
}

/// Alternating ambient cycle controlling Golden Blood Boon effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DayNightPhase {
    /// Daylight cycle phase.
    Day,
    /// Nightfall cycle phase.
    Night,
}

impl DayNightPhase {
    /// Toggles between [`Self::Day`] and [`Self::Night`].
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::Day => Self::Night,
            Self::Night => Self::Day,
        }
    }
}

impl fmt::Display for DayNightPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Day => f.write_str("Day"),
            Self::Night => f.write_str("Night"),
        }
    }
}

/// Dual-phase boon whose active bonus rotates with the day/night cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldenBloodBoon {
    /// Stable boon identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Bonus text applied during [`DayNightPhase::Day`].
    pub day_bonus: String,
    /// Bonus text applied during [`DayNightPhase::Night`].
    pub night_bonus: String,
    /// Phase currently active on this boon.
    pub active_phase: DayNightPhase,
}

impl GoldenBloodBoon {
    /// Flips this boon to the opposite cycle phase and returns the new phase.
    pub fn advance_cycle(&mut self) -> DayNightPhase {
        self.active_phase = self.active_phase.toggle();
        self.active_phase
    }

    /// Returns the bonus description corresponding to `active_phase`.
    #[must_use]
    pub fn active_bonus(&self) -> &str {
        match self.active_phase {
            DayNightPhase::Day => &self.day_bonus,
            DayNightPhase::Night => &self.night_bonus,
        }
    }
}

/// Derived difficulty adjustments for a [`ThresholdProtocol`] level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolModifiers {
    /// Enemy HP multiplier in basis points (`10_000` = `100%`).
    pub enemy_hp_bps: u32,
    /// Flat bonus added to enemy toughness bars.
    pub enemy_toughness_bonus: u32,
    /// Number of negative curios forced onto the expedition at run start.
    pub forced_negative_curios: usize,
    /// Adjustment applied to starting gold (zero or negative at higher levels).
    pub starting_gold_delta: i32,
}

/// Validated Threshold Protocol difficulty tier in `0..=8`.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct ThresholdProtocol(u8);

impl ThresholdProtocol {
    /// Validates and constructs a Threshold Protocol level in `0..=8`.
    pub fn new(level: u8) -> Result<Self, RoguelikeError> {
        if level <= MAX_THRESHOLD_PROTOCOL {
            Ok(Self(level))
        } else {
            Err(RoguelikeError::InvalidThresholdProtocol(level))
        }
    }

    /// Returns the raw protocol level (`0..=8`).
    #[must_use]
    pub const fn level(self) -> u8 {
        self.0
    }

    /// Computes deterministic difficulty modifiers for this protocol level.
    #[must_use]
    pub const fn modifiers(self) -> ProtocolModifiers {
        let lvl = self.0 as u32;
        ProtocolModifiers {
            enemy_hp_bps: 10_000 + lvl * 1_500,
            enemy_toughness_bonus: lvl * 15,
            forced_negative_curios: (self.0 / 3) as usize,
            starting_gold_delta: -((lvl as i32) * 5),
        }
    }
}

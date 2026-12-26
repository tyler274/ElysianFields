//! Blessings, 3-tier expandable Equations (`2/1`, `4/2`, `6/3`), and resonance evaluation.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::paths::{PathId, PathResonanceStatus, ResonanceStage, SpoilerTier};

/// Strongly typed identifier for a Blessing.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BlessingId(pub String);

impl BlessingId {
    /// Creates a new [`BlessingId`] from an owned or borrowed string.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Returns the underlying string identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BlessingId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Strongly typed identifier for a Divergent Equation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EquationId(pub String);

impl EquationId {
    /// Creates a new [`EquationId`] from an owned or borrowed string.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Returns the underlying string identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EquationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Rarity classification for a Divergent Universe blessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BlessingRarity {
    /// Common 1-star blessing.
    OneStar,
    /// Uncommon 2-star blessing.
    TwoStar,
    /// Rare 3-star blessing.
    ThreeStar,
}

/// Upgrade state determining how strongly a blessing counts toward Path thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BlessingEnhancement {
    /// Standard blessing contributing `1` weighted path point.
    Base,
    /// Enhanced blessing contributing `2` weighted path points.
    Enhanced,
}

impl BlessingEnhancement {
    /// Weighted contribution toward equation thresholds and Path resonance stages.
    #[must_use]
    pub const fn weight(self) -> u32 {
        match self {
            Self::Base => 1,
            Self::Enhanced => 2,
        }
    }
}

/// A single blessing acquired into the player's run deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blessing {
    /// Stable catalog identifier.
    pub id: BlessingId,
    /// Display title.
    pub name: String,
    /// Path resonance this blessing strengthens.
    pub path: PathId,
    /// Rarity tier.
    pub rarity: BlessingRarity,
    /// Base or enhanced state.
    pub enhancement: BlessingEnhancement,
    /// Concise rules summary.
    pub summary: String,
}

impl Blessing {
    /// Constructs a new unenhanced blessing.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        path: PathId,
        rarity: BlessingRarity,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            id: BlessingId::new(id),
            name: name.into(),
            path,
            rarity,
            enhancement: BlessingEnhancement::Base,
            summary: summary.into(),
        }
    }

    /// Returns this blessing's weighted path contribution (`1` or `2`).
    #[must_use]
    pub const fn weight(&self) -> u32 {
        self.enhancement.weight()
    }
}

/// Three canonical activation tiers for expandable Divergent Equations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EquationTier {
    /// Entry-tier equation with canonical `2/1` primary/secondary requirement.
    Tier1,
    /// Mid-tier equation with canonical `4/2` primary/secondary requirement.
    Tier2,
    /// Apex-tier equation with canonical `6/3` primary/secondary requirement.
    Tier3,
}

impl EquationTier {
    /// Canonical `(primary_required, secondary_required)` threshold pair.
    #[must_use]
    pub const fn default_thresholds(self) -> (u32, u32) {
        match self {
            Self::Tier1 => (2, 1),
            Self::Tier2 => (4, 2),
            Self::Tier3 => (6, 3),
        }
    }

    /// Canonical `(primary_extra, secondary_extra)` margin needed to expand.
    #[must_use]
    pub const fn expansion_margin(self) -> (u32, u32) {
        match self {
            Self::Tier1 => (1, 1),
            Self::Tier2 => (1, 1),
            Self::Tier3 => (1, 1),
        }
    }
}

/// Live activation state of a [`DivergentEquation`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EquationActivation {
    /// Threshold requirements are not yet satisfied.
    Dormant {
        /// Current weighted count on the primary path.
        primary_have: u32,
        /// Required weighted count on the primary path.
        primary_need: u32,
        /// Current weighted count on the secondary path.
        secondary_have: u32,
        /// Required weighted count on the secondary path.
        secondary_need: u32,
    },
    /// Minimum primary and secondary requirements are met.
    Active {
        /// Damage or synergy bonus in basis points granted while active.
        bonus_bps: u32,
    },
    /// Threshold requirements are exceeded on both paths, unlocking expanded output.
    Expanded {
        /// Total bonus in basis points granted while expanded.
        bonus_bps: u32,
        /// Excess stacks above the expansion baseline.
        extra_stacks: u32,
    },
}

impl EquationActivation {
    /// Returns whether the equation is currently active or expanded.
    #[must_use]
    pub const fn is_active(self) -> bool {
        match self {
            Self::Dormant { .. } => false,
            Self::Active { .. } | Self::Expanded { .. } => true,
        }
    }

    /// Returns the bonus in basis points contributed by this activation state.
    #[must_use]
    pub const fn bonus_bps(self) -> u32 {
        match self {
            Self::Dormant { .. } => 0,
            Self::Active { bonus_bps } | Self::Expanded { bonus_bps, .. } => bonus_bps,
        }
    }
}

/// Dual-path expandable Equation formula evaluated against weighted path counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergentEquation {
    /// Stable equation identifier.
    pub id: EquationId,
    /// Display title.
    pub name: String,
    /// Activation tier (`2/1`, `4/2`, or `6/3`).
    pub tier: EquationTier,
    /// Primary path contributing to activation.
    pub primary_path: PathId,
    /// Minimum weighted count required on `primary_path`.
    pub primary_required: u32,
    /// Secondary path contributing to activation.
    pub secondary_path: PathId,
    /// Minimum weighted count required on `secondary_path`.
    pub secondary_required: u32,
    /// Bonus granted in basis points once active.
    pub base_bonus_bps: u32,
    /// Total bonus granted in basis points once expanded.
    pub expanded_bonus_bps: u32,
    /// Concise effect description.
    pub effect_summary: String,
}

/// Typed bonus pair for an equation's active and expanded states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquationBonus {
    /// Bonus granted in basis points once active.
    pub base_bps: u32,
    /// Total bonus granted in basis points once expanded.
    pub expanded_bps: u32,
}

impl EquationBonus {
    /// Constructs a bonus pair, ensuring `expanded_bps >= base_bps`.
    #[must_use]
    pub const fn new(base_bps: u32, expanded_bps: u32) -> Self {
        let expanded = if expanded_bps < base_bps {
            base_bps
        } else {
            expanded_bps
        };
        Self {
            base_bps,
            expanded_bps: expanded,
        }
    }
}

impl DivergentEquation {
    /// Creates an equation using the canonical threshold pair for `tier`.
    #[must_use]
    pub fn from_tier(
        id: impl Into<String>,
        name: impl Into<String>,
        tier: EquationTier,
        primary_path: PathId,
        secondary_path: PathId,
        bonus: EquationBonus,
        effect_summary: impl Into<String>,
    ) -> Self {
        let (primary_required, secondary_required) = tier.default_thresholds();
        Self {
            id: EquationId::new(id),
            name: name.into(),
            tier,
            primary_path,
            primary_required,
            secondary_path,
            secondary_required,
            base_bonus_bps: bonus.base_bps,
            expanded_bonus_bps: bonus.expanded_bps.max(bonus.base_bps),
            effect_summary: effect_summary.into(),
        }
    }
}

/// Result of evaluating a single equation against current path counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluatedEquation {
    /// Equation identifier.
    pub id: EquationId,
    /// Display title.
    pub name: String,
    /// Equation tier.
    pub tier: EquationTier,
    /// Computed activation state.
    pub activation: EquationActivation,
}

/// Computes weighted path counts across `blessings`, optionally adding weighted curio bonuses.
#[must_use]
pub fn compute_path_counts(
    blessings: &[Blessing],
    curio_path_bonuses: &BTreeMap<PathId, u32>,
) -> BTreeMap<PathId, u32> {
    let mut counts: BTreeMap<PathId, u32> = BTreeMap::new();
    for blessing in blessings {
        let entry = counts.entry(blessing.path).or_insert(0);
        *entry = entry.saturating_add(blessing.weight());
    }
    for (path, bonus) in curio_path_bonuses {
        if *bonus > 0 {
            let entry = counts.entry(*path).or_insert(0);
            *entry = entry.saturating_add(*bonus);
        }
    }
    counts
}

/// Single-owner evaluator computing activation state for one [`DivergentEquation`].
#[must_use]
pub fn evaluate_equation(
    eq: &DivergentEquation,
    counts: &BTreeMap<PathId, u32>,
) -> EquationActivation {
    let (primary_margin, secondary_margin) = eq.tier.expansion_margin();

    if eq.primary_path == eq.secondary_path {
        let total = counts.get(&eq.primary_path).copied().unwrap_or(0);
        let required = eq.primary_required.saturating_add(eq.secondary_required);
        if total < required {
            return EquationActivation::Dormant {
                primary_have: total,
                primary_need: required,
                secondary_have: total,
                secondary_need: required,
            };
        }
        let expand_required = required
            .saturating_add(primary_margin)
            .saturating_add(secondary_margin);
        if total >= expand_required {
            let extra_stacks = total.saturating_sub(expand_required);
            return EquationActivation::Expanded {
                bonus_bps: eq.expanded_bonus_bps,
                extra_stacks,
            };
        }
        return EquationActivation::Active {
            bonus_bps: eq.base_bonus_bps,
        };
    }

    let primary_have = counts.get(&eq.primary_path).copied().unwrap_or(0);
    let secondary_have = counts.get(&eq.secondary_path).copied().unwrap_or(0);
    if primary_have < eq.primary_required || secondary_have < eq.secondary_required {
        return EquationActivation::Dormant {
            primary_have,
            primary_need: eq.primary_required,
            secondary_have,
            secondary_need: eq.secondary_required,
        };
    }

    let primary_expand = eq.primary_required.saturating_add(primary_margin);
    let secondary_expand = eq.secondary_required.saturating_add(secondary_margin);
    if primary_have >= primary_expand && secondary_have >= secondary_expand {
        let primary_extra = primary_have.saturating_sub(primary_expand);
        let secondary_extra = secondary_have.saturating_sub(secondary_expand);
        return EquationActivation::Expanded {
            bonus_bps: eq.expanded_bonus_bps,
            extra_stacks: primary_extra.min(secondary_extra),
        };
    }

    EquationActivation::Active {
        bonus_bps: eq.base_bonus_bps,
    }
}

/// Evaluates every equation in `catalog` against `counts`.
#[must_use]
pub fn evaluate_all_equations(
    catalog: &[DivergentEquation],
    counts: &BTreeMap<PathId, u32>,
) -> Vec<EvaluatedEquation> {
    catalog
        .iter()
        .map(|eq| EvaluatedEquation {
            id: eq.id.clone(),
            name: eq.name.clone(),
            tier: eq.tier,
            activation: evaluate_equation(eq, counts),
        })
        .collect()
}

/// Evaluates Path resonance stages for all twelve canonical paths in deterministic order.
#[must_use]
pub fn evaluate_path_resonances(
    counts: &BTreeMap<PathId, u32>,
    spoiler_tier: SpoilerTier,
) -> Vec<PathResonanceStatus> {
    PathId::ALL
        .into_iter()
        .map(|path| {
            let weight = counts.get(&path).copied().unwrap_or(0);
            let stage = ResonanceStage::from_weight(weight);
            PathResonanceStatus {
                path,
                label: path.display_name(spoiler_tier).to_owned(),
                weight,
                stage,
                bonus_bps: stage.bonus_bps(),
            }
        })
        .collect()
}

/// Starter catalog of twelve Equations spanning all twelve Paths and all three tiers.
#[must_use]
pub fn starter_equation_catalog() -> Vec<DivergentEquation> {
    vec![
        DivergentEquation::from_tier(
            "eq-amber-bastion",
            "Amber Bastion Corollary",
            EquationTier::Tier1,
            PathId::Preservation,
            PathId::Abundance,
            EquationBonus::new(800, 1_400),
            "Fortifies shields and converts surplus healing into quake charge.",
        ),
        DivergentEquation::from_tier(
            "eq-frost-archive",
            "Frost Archive Lemma",
            EquationTier::Tier1,
            PathId::Remembrance,
            PathId::Nihility,
            EquationBonus::new(850, 1_500),
            "Freezes amplify attrition stacks and shatter into memory bursts.",
        ),
        DivergentEquation::from_tier(
            "eq-starfall-vector",
            "Starfall Vector Theorem",
            EquationTier::Tier1,
            PathId::Hunt,
            PathId::Destruction,
            EquationBonus::new(900, 1_600),
            "Action advances convert directly into focused strike damage.",
        ),
        DivergentEquation::from_tier(
            "eq-jester-pendulum",
            "Jester Pendulum Matrix",
            EquationTier::Tier1,
            PathId::Elation,
            PathId::Erudition,
            EquationBonus::new(850, 1_500),
            "Follow-up chains refund energy toward rapid ultimate cycles.",
        ),
        DivergentEquation::from_tier(
            "eq-spore-cadence",
            "Spore Cadence Proof",
            EquationTier::Tier2,
            PathId::Propagation,
            PathId::Harmony,
            EquationBonus::new(1_400, 2_300),
            "Basic strikes seed synchronized break pressure across enemies.",
        ),
        DivergentEquation::from_tier(
            "eq-compass-drift",
            "Compass Drift Meridian",
            EquationTier::Tier2,
            PathId::Trailblaze,
            PathId::Hunt,
            EquationBonus::new(1_450, 2_400),
            "Route momentum grants turn-one initiative and extra damage.",
        ),
        DivergentEquation::from_tier(
            "eq-maw-calculus",
            "Hunger Calculus Axiom",
            EquationTier::Tier2,
            PathId::Voracity,
            PathId::Destruction,
            EquationBonus::new(1_500, 2_600),
            "Consumed reserves escalate burst damage steeply under pressure.",
        ),
        DivergentEquation::from_tier(
            "eq-glass-choir",
            "Glass Choir Congruence",
            EquationTier::Tier2,
            PathId::Harmony,
            PathId::Remembrance,
            EquationBonus::new(1_350, 2_200),
            "Squad cadence triggers harmonic echoes on frozen foes.",
        ),
        DivergentEquation::from_tier(
            "eq-obsidian-horizon",
            "Obsidian Horizon Boundary",
            EquationTier::Tier3,
            PathId::Nihility,
            PathId::Voracity,
            EquationBonus::new(2_400, 3_600),
            "Apex attrition feeds runaway consumption scaling across waves.",
        ),
        DivergentEquation::from_tier(
            "eq-citadel-engine",
            "Citadel Engine Limit",
            EquationTier::Tier3,
            PathId::Preservation,
            PathId::Erudition,
            EquationBonus::new(2_300, 3_400),
            "Every ultimate cycle reinforces shields and triggers quake waves.",
        ),
        DivergentEquation::from_tier(
            "eq-verdant-swarm",
            "Verdant Swarm Integral",
            EquationTier::Tier3,
            PathId::Propagation,
            PathId::Abundance,
            EquationBonus::new(2_350, 3_500),
            "Healing overflows burst into cascading spore detonations.",
        ),
        DivergentEquation::from_tier(
            "eq-rail-paradox",
            "Astral Rail Paradox",
            EquationTier::Tier3,
            PathId::Trailblaze,
            PathId::Elation,
            EquationBonus::new(2_500, 3_800),
            "Expedition pivots trigger bonus follow-ups across every plane.",
        ),
    ]
}

/// Starter catalog containing one blessing per canonical Path.
#[must_use]
pub fn starter_blessing_catalog() -> Vec<Blessing> {
    vec![
        Blessing::new(
            "bl-pres-bulwark",
            "Macrosegregation Bulwark",
            PathId::Preservation,
            BlessingRarity::OneStar,
            "Begin encounters with a fortified barrier.",
        ),
        Blessing::new(
            "bl-pres-retaliation",
            "Quake Return Lattice",
            PathId::Preservation,
            BlessingRarity::TwoStar,
            "Reflect barrier absorption as counter damage.",
        ),
        Blessing::new(
            "bl-rem-frostglass",
            "Frostglass Memory",
            PathId::Remembrance,
            BlessingRarity::OneStar,
            "Inflict chill on opening strikes.",
        ),
        Blessing::new(
            "bl-nih-entropy",
            "Entropy Whisper",
            PathId::Nihility,
            BlessingRarity::TwoStar,
            "Amplify damage-over-time detonation potency.",
        ),
        Blessing::new(
            "bl-abu-dewdrop",
            "Dewdrop Vessel",
            PathId::Abundance,
            BlessingRarity::OneStar,
            "Store overflow healing for the next strike.",
        ),
        Blessing::new(
            "bl-hunt-bowstring",
            "Bowstring Equilibrium",
            PathId::Hunt,
            BlessingRarity::TwoStar,
            "Advance turn order after breaking an enemy.",
        ),
        Blessing::new(
            "bl-dest-scars",
            "Scorched Scar Drive",
            PathId::Destruction,
            BlessingRarity::TwoStar,
            "Gain surging damage as health dips lower.",
        ),
        Blessing::new(
            "bl-ela-chuckle",
            "Polychrome Encore",
            PathId::Elation,
            BlessingRarity::OneStar,
            "Follow-up strikes deal bonus blast damage.",
        ),
        Blessing::new(
            "bl-prop-mycelium",
            "Mycelium Relay",
            PathId::Propagation,
            BlessingRarity::OneStar,
            "Basic strikes replenish tactical focus.",
        ),
        Blessing::new(
            "bl-eru-cognition",
            "Brain-in-a-Vat Spark",
            PathId::Erudition,
            BlessingRarity::ThreeStar,
            "Refill ultimate energy after defeating foes.",
        ),
        Blessing::new(
            "bl-harm-metronome",
            "Metronome Accord",
            PathId::Harmony,
            BlessingRarity::TwoStar,
            "Increase break efficiency for synchronized allies.",
        ),
        Blessing::new(
            "bl-trail-ticket",
            "Star-Compass Ticket",
            PathId::Trailblaze,
            BlessingRarity::TwoStar,
            "Grants momentum across plane transitions.",
        ),
        Blessing::new(
            "bl-vor-gullet",
            "Hollow Gullet Echo",
            PathId::Voracity,
            BlessingRarity::ThreeStar,
            "Consume spare fragments to surge strike power.",
        ),
    ]
}

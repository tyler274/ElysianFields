//! HSR Path Blessings, automatic Path Resonance (3/6 thresholds), and Dual-Path Divergent Equations.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The eight canonical Honkai: Star Rail Paths available in Divergent Universe runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HsrPath {
    /// Shielding, durability, and counter-attack defense.
    Preservation,
    /// Risk-reward damage scaling and resilience at low HP.
    Destruction,
    /// High-velocity single-target precision and extra turns.
    Hunt,
    /// Ultimate scaling, card draw, and multi-target bursts.
    Erudition,
    /// Party buffs, mana acceleration, and break synergy.
    Harmony,
    /// Attrition, debuffs, and damage-over-time amplification.
    Nihility,
    /// Healing, maximum HP growth, and restorative sustain.
    Abundance,
    /// Follow-up chaos, reroll luck, and wildcard bursts.
    Elation,
}

impl HsrPath {
    /// All eight Paths in canonical deterministic order.
    pub const ALL: [Self; 8] = [
        Self::Preservation,
        Self::Destruction,
        Self::Hunt,
        Self::Erudition,
        Self::Harmony,
        Self::Nihility,
        Self::Abundance,
        Self::Elation,
    ];

    /// Display name for UI, logs, and showcase output.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Preservation => "Preservation",
            Self::Destruction => "Destruction",
            Self::Hunt => "Hunt",
            Self::Erudition => "Erudition",
            Self::Harmony => "Harmony",
            Self::Nihility => "Nihility",
            Self::Abundance => "Abundance",
            Self::Elation => "Elation",
        }
    }
}

/// Rarity tier of a Path Blessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlessingRarity {
    /// Foundational 1-star blessing.
    OneStar,
    /// Enhanced 2-star blessing.
    TwoStar,
    /// Signature 3-star blessing.
    ThreeStar,
}

/// Aggregated integer-only combat and economy modifiers applied to node duels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuelModifier {
    /// Flat bonus damage power applied during combat resolution.
    pub damage_bonus: i32,
    /// Flat shielding / damage reduction against incoming encounter damage.
    pub shield_bonus: i32,
    /// Extra card-draw advantage score.
    pub draw_bonus: i32,
    /// Bonus HP restored after clearing a combat node.
    pub heal_bonus: i32,
    /// Percentage modifier applied to Cosmic Fragment rewards (positive boosts, negative taxes).
    pub fragment_bonus_pct: i32,
    /// Percentage reduction applied to enemy/boss effective HP (capped safely in resolver).
    pub enemy_hp_reduction_pct: i32,
}

impl DuelModifier {
    /// Adds two modifier bundles with saturating integer arithmetic.
    #[must_use]
    pub const fn combine(self, other: Self) -> Self {
        Self {
            damage_bonus: self.damage_bonus.saturating_add(other.damage_bonus),
            shield_bonus: self.shield_bonus.saturating_add(other.shield_bonus),
            draw_bonus: self.draw_bonus.saturating_add(other.draw_bonus),
            heal_bonus: self.heal_bonus.saturating_add(other.heal_bonus),
            fragment_bonus_pct: self
                .fragment_bonus_pct
                .saturating_add(other.fragment_bonus_pct),
            enemy_hp_reduction_pct: self
                .enemy_hp_reduction_pct
                .saturating_add(other.enemy_hp_reduction_pct),
        }
    }
}

/// Static definition of a Path Blessing granted via 3-pick drafts or events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlessingDef {
    /// Stable catalog identifier.
    pub id: String,
    /// Display title.
    pub name: String,
    /// Governing Path.
    pub path: HsrPath,
    /// Rarity tier.
    pub rarity: BlessingRarity,
    /// Short gameplay summary.
    pub summary: String,
    /// Passive combat/economy modifier.
    pub modifier: DuelModifier,
}

/// Automatic Resonance tier unlocked when collecting blessings of a single Path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathResonanceTier {
    /// Fewer than 3 blessings collected.
    None,
    /// 3-5 blessings of the Path collected (base Resonance unlocked).
    Tier1,
    /// 6 or more blessings of the Path collected (augmented Resonance Formation).
    Tier2,
}

/// Unlocked Path Resonance bonus computed from a player's blessing collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathResonance {
    /// Path that reached a Resonance threshold.
    pub path: HsrPath,
    /// Current count of blessings belonging to `path`.
    pub count: usize,
    /// Unlocked threshold tier (`Tier1` at 3, `Tier2` at 6).
    pub tier: PathResonanceTier,
    /// Resonance name.
    pub name: String,
    /// Summary of passive effect.
    pub summary: String,
    /// Active duel modifier granted by this Resonance.
    pub modifier: DuelModifier,
}

/// Dual-Path Divergent Equation activated when meeting primary + secondary Path thresholds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergentEquation {
    /// Stable equation identifier.
    pub id: String,
    /// Display title.
    pub name: String,
    /// Primary required Path and minimum blessing count.
    pub primary: (HsrPath, usize),
    /// Secondary required Path and minimum blessing count.
    pub secondary: (HsrPath, usize),
    /// Gameplay summary.
    pub summary: String,
    /// Passive duel modifier activated once both thresholds are met.
    pub modifier: DuelModifier,
}

/// A 3-pick Blessing draft offer presented after combat or events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlessingDraftOffer {
    /// Monotonic offer ID within the run.
    pub offer_id: u64,
    /// Three selectable Blessing options.
    pub options: Vec<BlessingDef>,
    /// Cost in Cosmic Fragments to reroll this draft.
    pub reroll_cost: u64,
    /// Number of rerolls already spent on this offer.
    pub rerolls_used: u32,
}

/// Returns the built-in catalog of 48 Path Blessings (6 per Path across all 8 Paths).
#[must_use]
pub fn blessing_catalog() -> Vec<BlessingDef> {
    let mut out = Vec::with_capacity(48);
    for path in HsrPath::ALL {
        let slug = path.display_name().to_lowercase();
        let (title_a, title_b, title_c, title_d, title_e, title_f) = match path {
            HsrPath::Preservation => (
                "Macrosegregation",
                "Construct: Patch",
                "Interstellar Construct: Safe Load",
                "Divine Construct: Resonance Transfer",
                "Amber Barrier",
                "Crystal Bastion",
            ),
            HsrPath::Destruction => (
                "Indicative Depth of Field",
                "Disciplinary Flicker",
                "Orbital Redshift",
                "Catastrophic Resonance",
                "Universal Heat Death",
                "Scorched Vanguard",
            ),
            HsrPath::Hunt => (
                "Imperial Reign",
                "Celestial Annihilation",
                "Bows of the Rainbow",
                "Auspicia Star",
                "Fleet-Footed Gale",
                "Arrow of Reckoning",
            ),
            HsrPath::Erudition => (
                "Brain in a Vat",
                "BCP: Analysis",
                "VCD: Hypothesis",
                "Smoldering Deduction",
                "Turing Cascade",
                "Axial Theorem",
            ),
            HsrPath::Harmony => (
                "Chorus of Dawns",
                "Overture of Concord",
                "Cadence of Resolve",
                "Polychrome Fugue",
                "Symmetric Anthem",
                "Golden Tempo",
            ),
            HsrPath::Nihility => (
                "Suspicion Web",
                "Call of the Wilderness",
                "Night Beyond Pyre",
                "Twilight of Existence",
                "Hollow Echo",
                "Ashen Entropy",
            ),
            HsrPath::Abundance => (
                "Dewdrop of Renewal",
                "Prosperity, Longevity",
                "Clear Lucidity",
                "Rain of Verdance",
                "Sanctuary Pulse",
                "Immortal Spring",
            ),
            HsrPath::Elation => (
                "Cat's Cradle",
                "Champion's Dinner",
                "Mostly Harmful",
                "Just Keep Crying",
                "Clockwork Jest",
                "Confetti Gambit",
            ),
        };
        let specs = [
            (
                "1a",
                title_a,
                BlessingRarity::OneStar,
                modifier_for(path, 1, 0),
            ),
            (
                "1b",
                title_b,
                BlessingRarity::OneStar,
                modifier_for(path, 1, 1),
            ),
            (
                "2a",
                title_c,
                BlessingRarity::TwoStar,
                modifier_for(path, 2, 0),
            ),
            (
                "2b",
                title_d,
                BlessingRarity::TwoStar,
                modifier_for(path, 2, 1),
            ),
            (
                "3a",
                title_e,
                BlessingRarity::ThreeStar,
                modifier_for(path, 3, 0),
            ),
            (
                "3b",
                title_f,
                BlessingRarity::ThreeStar,
                modifier_for(path, 3, 1),
            ),
        ];
        for (suffix, name, rarity, modifier) in specs {
            out.push(BlessingDef {
                id: format!("blessing_{slug}_{suffix}"),
                name: name.to_owned(),
                path,
                rarity,
                summary: format!("{} ({:?}) path synergy bonus.", path.display_name(), rarity),
                modifier,
            });
        }
    }
    out
}

const fn modifier_for(path: HsrPath, tier: i32, variant: i32) -> DuelModifier {
    match path {
        HsrPath::Preservation => DuelModifier {
            damage_bonus: variant * tier,
            shield_bonus: 3 * tier,
            draw_bonus: 0,
            heal_bonus: tier,
            fragment_bonus_pct: 0,
            enemy_hp_reduction_pct: 0,
        },
        HsrPath::Destruction => DuelModifier {
            damage_bonus: 4 * tier,
            shield_bonus: variant * tier,
            draw_bonus: 0,
            heal_bonus: 0,
            fragment_bonus_pct: 2 * tier,
            enemy_hp_reduction_pct: 2 * tier,
        },
        HsrPath::Hunt => DuelModifier {
            damage_bonus: 3 * tier,
            shield_bonus: 0,
            draw_bonus: tier,
            heal_bonus: 0,
            fragment_bonus_pct: variant * 3 * tier,
            enemy_hp_reduction_pct: 2 * tier,
        },
        HsrPath::Erudition => DuelModifier {
            damage_bonus: 2 * tier,
            shield_bonus: 0,
            draw_bonus: 2 * tier,
            heal_bonus: 0,
            fragment_bonus_pct: 2 * tier,
            enemy_hp_reduction_pct: variant * tier,
        },
        HsrPath::Harmony => DuelModifier {
            damage_bonus: 2 * tier,
            shield_bonus: 2 * tier,
            draw_bonus: tier,
            heal_bonus: tier,
            fragment_bonus_pct: 2 * tier,
            enemy_hp_reduction_pct: 0,
        },
        HsrPath::Nihility => DuelModifier {
            damage_bonus: 2 * tier,
            shield_bonus: 0,
            draw_bonus: variant * tier,
            heal_bonus: 0,
            fragment_bonus_pct: 0,
            enemy_hp_reduction_pct: 4 * tier,
        },
        HsrPath::Abundance => DuelModifier {
            damage_bonus: variant * tier,
            shield_bonus: 2 * tier,
            draw_bonus: 0,
            heal_bonus: 4 * tier,
            fragment_bonus_pct: 0,
            enemy_hp_reduction_pct: 0,
        },
        HsrPath::Elation => DuelModifier {
            damage_bonus: 3 * tier,
            shield_bonus: 0,
            draw_bonus: tier,
            heal_bonus: 0,
            fragment_bonus_pct: 5 * tier,
            enemy_hp_reduction_pct: variant * 2 * tier,
        },
    }
}

/// Returns the built-in catalog of 8 Dual-Path Divergent Equations.
#[must_use]
pub fn equation_catalog() -> Vec<DivergentEquation> {
    vec![
        DivergentEquation {
            id: "eq_molten_knights_bastion".to_owned(),
            name: "Molten Knight's Bastion".to_owned(),
            primary: (HsrPath::Destruction, 3),
            secondary: (HsrPath::Preservation, 2),
            summary: "3 Destruction + 2 Preservation: Massive shield-converted blast damage."
                .to_owned(),
            modifier: DuelModifier {
                damage_bonus: 12,
                shield_bonus: 10,
                draw_bonus: 1,
                heal_bonus: 3,
                fragment_bonus_pct: 10,
                enemy_hp_reduction_pct: 8,
            },
        },
        DivergentEquation {
            id: "eq_starlight_executioner".to_owned(),
            name: "Starlight Executioner".to_owned(),
            primary: (HsrPath::Hunt, 3),
            secondary: (HsrPath::Erudition, 2),
            summary: "3 Hunt + 2 Erudition: Calculated focus fire and bonus card velocity."
                .to_owned(),
            modifier: DuelModifier {
                damage_bonus: 14,
                shield_bonus: 2,
                draw_bonus: 5,
                heal_bonus: 0,
                fragment_bonus_pct: 10,
                enemy_hp_reduction_pct: 10,
            },
        },
        DivergentEquation {
            id: "eq_harmonious_dreamscape".to_owned(),
            name: "Harmonious Dreamscape".to_owned(),
            primary: (HsrPath::Harmony, 3),
            secondary: (HsrPath::Elation, 2),
            summary: "3 Harmony + 2 Elation: Encore turns and generous fragment windfalls."
                .to_owned(),
            modifier: DuelModifier {
                damage_bonus: 8,
                shield_bonus: 6,
                draw_bonus: 4,
                heal_bonus: 4,
                fragment_bonus_pct: 25,
                enemy_hp_reduction_pct: 4,
            },
        },
        DivergentEquation {
            id: "eq_blighted_oasis".to_owned(),
            name: "Blighted Oasis".to_owned(),
            primary: (HsrPath::Nihility, 3),
            secondary: (HsrPath::Abundance, 2),
            summary: "3 Nihility + 2 Abundance: Corrosive attrition paired with steady recovery."
                .to_owned(),
            modifier: DuelModifier {
                damage_bonus: 6,
                shield_bonus: 6,
                draw_bonus: 2,
                heal_bonus: 10,
                fragment_bonus_pct: 5,
                enemy_hp_reduction_pct: 14,
            },
        },
        DivergentEquation {
            id: "eq_sovereign_aegis".to_owned(),
            name: "Sovereign Aegis".to_owned(),
            primary: (HsrPath::Preservation, 3),
            secondary: (HsrPath::Abundance, 2),
            summary: "3 Preservation + 2 Abundance: Fortress sustain across prolonged boss fights."
                .to_owned(),
            modifier: DuelModifier {
                damage_bonus: 4,
                shield_bonus: 14,
                draw_bonus: 0,
                heal_bonus: 12,
                fragment_bonus_pct: 0,
                enemy_hp_reduction_pct: 4,
            },
        },
        DivergentEquation {
            id: "eq_voidburn_maestro".to_owned(),
            name: "Voidburn Maestro".to_owned(),
            primary: (HsrPath::Destruction, 3),
            secondary: (HsrPath::Nihility, 2),
            summary: "3 Destruction + 2 Nihility: Shatters enemy effective HP under entropy burn."
                .to_owned(),
            modifier: DuelModifier {
                damage_bonus: 15,
                shield_bonus: 0,
                draw_bonus: 2,
                heal_bonus: 0,
                fragment_bonus_pct: 8,
                enemy_hp_reduction_pct: 12,
            },
        },
        DivergentEquation {
            id: "eq_silverlane_tactician".to_owned(),
            name: "Silverlane Tactician".to_owned(),
            primary: (HsrPath::Erudition, 3),
            secondary: (HsrPath::Harmony, 2),
            summary: "3 Erudition + 2 Harmony: Relentless draw engine and coordinated tempo."
                .to_owned(),
            modifier: DuelModifier {
                damage_bonus: 9,
                shield_bonus: 5,
                draw_bonus: 7,
                heal_bonus: 2,
                fragment_bonus_pct: 12,
                enemy_hp_reduction_pct: 5,
            },
        },
        DivergentEquation {
            id: "eq_jesters_blitz".to_owned(),
            name: "Jester's Blitz".to_owned(),
            primary: (HsrPath::Elation, 3),
            secondary: (HsrPath::Hunt, 2),
            summary: "3 Elation + 2 Hunt: Explosive critical chains and treasure-heavy payouts."
                .to_owned(),
            modifier: DuelModifier {
                damage_bonus: 13,
                shield_bonus: 0,
                draw_bonus: 3,
                heal_bonus: 0,
                fragment_bonus_pct: 30,
                enemy_hp_reduction_pct: 6,
            },
        },
    ]
}

/// Counts how many blessings belong to each [`HsrPath`].
#[must_use]
pub fn count_blessings_by_path(blessings: &[BlessingDef]) -> BTreeMap<HsrPath, usize> {
    let mut counts = BTreeMap::new();
    for blessing in blessings {
        *counts.entry(blessing.path).or_insert(0) += 1;
    }
    counts
}

/// Evaluates all unlocked [`PathResonance`] tiers (`Tier1` at 3, `Tier2` at 6) from blessings.
#[must_use]
pub fn evaluate_path_resonances(blessings: &[BlessingDef]) -> Vec<PathResonance> {
    let counts = count_blessings_by_path(blessings);
    let mut out = Vec::new();
    for path in HsrPath::ALL {
        let count = counts.get(&path).copied().unwrap_or(0);
        let tier = if count >= 6 {
            PathResonanceTier::Tier2
        } else if count >= 3 {
            PathResonanceTier::Tier1
        } else {
            PathResonanceTier::None
        };
        if tier == PathResonanceTier::None {
            continue;
        }
        let mult = if tier == PathResonanceTier::Tier2 {
            2
        } else {
            1
        };
        let base = modifier_for(path, 2, 1);
        let modifier = DuelModifier {
            damage_bonus: base.damage_bonus.saturating_mul(mult),
            shield_bonus: base.shield_bonus.saturating_mul(mult),
            draw_bonus: base.draw_bonus.saturating_mul(mult),
            heal_bonus: base.heal_bonus.saturating_mul(mult),
            fragment_bonus_pct: base.fragment_bonus_pct.saturating_mul(mult),
            enemy_hp_reduction_pct: base.enemy_hp_reduction_pct.saturating_mul(mult),
        };
        let tier_label = if tier == PathResonanceTier::Tier2 {
            "Resonance Formation II"
        } else {
            "Path Resonance I"
        };
        out.push(PathResonance {
            path,
            count,
            tier,
            name: format!("{}: {tier_label}", path.display_name()),
            summary: format!(
                "{} active ({count} blessings of {}).",
                tier_label,
                path.display_name()
            ),
            modifier,
        });
    }
    out
}

/// Evaluates all activated [`DivergentEquation`]s whose dual-path thresholds are satisfied.
#[must_use]
pub fn evaluate_active_equations(blessings: &[BlessingDef]) -> Vec<DivergentEquation> {
    let counts = count_blessings_by_path(blessings);
    equation_catalog()
        .into_iter()
        .filter(|eq| {
            let p_count = counts.get(&eq.primary.0).copied().unwrap_or(0);
            let s_count = counts.get(&eq.secondary.0).copied().unwrap_or(0);
            p_count >= eq.primary.1 && s_count >= eq.secondary.1
        })
        .collect()
}

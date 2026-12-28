//! Curio risk/reward modifiers including standard, weighted, fragile, and negative relics.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::paths::PathId;
use crate::rng::SplitMix64;
use crate::rng::SplitMixExt;

/// Strongly typed identifier for a Curio relic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CurioId(pub String);

impl CurioId {
    /// Creates a new [`CurioId`].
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

impl fmt::Display for CurioId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Consequence triggered when a fragile curio breaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurioBreakPenalty {
    /// Shatters cleanly with no side penalty.
    None,
    /// Costs a fixed amount of cosmic fragments.
    LoseFragments(u32),
    /// Inflicts non-lethal damage to the squad.
    LoseHp(u32),
    /// Injects a specified negative curio into the run.
    ApplyNegativeCurio(CurioId),
}

/// Behavioral classification and numeric modifiers for a Curio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurioPolarity {
    /// Positive utility relic providing consistent run bonuses.
    Standard {
        /// Net damage modifier in basis points.
        damage_bonus_bps: i32,
        /// Fragment reward multiplier delta in basis points.
        fragment_bonus_bps: i32,
        /// Flat adjustment to squad max HP.
        max_hp_delta: i32,
    },
    /// Relic biasing future offerings and optionally boosting a path's weighted count.
    Weighted {
        /// Path boosted by this relic.
        target_path: PathId,
        /// Offer weighting bonus in basis points.
        offer_weight_bps: u32,
        /// Virtual path count added when evaluating equations and resonances.
        path_count_bonus: u32,
    },
    /// High-reward relic with finite charges and a deterministic breakage roll.
    Fragile {
        /// Remaining intact activations before guaranteed depletion.
        remaining_uses: u32,
        /// Damage bonus granted while intact, in basis points.
        damage_bonus_bps: i32,
        /// Per-use break chance in basis points (`0..=10_000`).
        break_chance_bps: u32,
        /// Penalty applied when the relic shatters.
        break_penalty: CurioBreakPenalty,
    },
    /// Detrimental relic imposing combat or vitality penalties.
    Negative {
        /// Damage penalty in basis points (typically negative or zero).
        damage_penalty_bps: i32,
        /// Extra HP granted to enemies in basis points.
        enemy_hp_bonus_bps: u32,
        /// Flat reduction to squad max HP (typically negative or zero).
        max_hp_delta: i32,
    },
}

/// Lifecycle state of a carried Curio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurioState {
    /// Intact and actively contributing its modifiers.
    Intact,
    /// Broken on the recorded floor; contributes no active bonuses.
    Broken {
        /// Floor number where the curio shattered.
        broken_on_floor: u32,
    },
}

impl CurioState {
    /// Returns whether the curio is still intact.
    #[must_use]
    pub const fn is_intact(self) -> bool {
        matches!(self, Self::Intact)
    }
}

/// A single relic carried across a Divergent Universe expedition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Curio {
    /// Stable catalog identifier.
    pub id: CurioId,
    /// Display name.
    pub name: String,
    /// Effect classification and parameters.
    pub polarity: CurioPolarity,
    /// Current intact or broken state.
    pub state: CurioState,
    /// Concise effect summary.
    pub summary: String,
}

impl Curio {
    /// Constructs a new intact curio.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        polarity: CurioPolarity,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            id: CurioId::new(id),
            name: name.into(),
            polarity,
            state: CurioState::Intact,
            summary: summary.into(),
        }
    }

    /// Returns whether this curio is classified as negative.
    #[must_use]
    pub const fn is_negative(&self) -> bool {
        matches!(self.polarity, CurioPolarity::Negative { .. })
    }

    /// Returns whether this curio is fragile and still intact.
    #[must_use]
    pub const fn is_intact_fragile(&self) -> bool {
        self.state.is_intact() && matches!(self.polarity, CurioPolarity::Fragile { .. })
    }

    /// Returns the boosted path when this curio is intact and weighted.
    #[must_use]
    pub const fn active_weighted_path(&self) -> Option<PathId> {
        if !self.state.is_intact() {
            return None;
        }
        match self.polarity {
            CurioPolarity::Weighted { target_path, .. } => Some(target_path),
            CurioPolarity::Standard { .. }
            | CurioPolarity::Fragile { .. }
            | CurioPolarity::Negative { .. } => None,
        }
    }
}

/// Outcome returned after triggering a single curio activation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurioUseOutcome {
    /// Curio remained intact and no fragile check failed.
    Survived {
        /// Remaining charges if fragile.
        remaining_uses: Option<u32>,
    },
    /// Fragile curio shattered during use or depletion.
    Broken {
        /// Floor on which breakage happened.
        floor: u32,
        /// Penalty triggered by breakage.
        penalty: CurioBreakPenalty,
    },
    /// Curio was already broken before this activation.
    AlreadyBroken,
}

/// Triggers a deterministic use of `curio`, decrementing fragile uses and rolling
/// breakage against `break_chance_bps + ascension_break_bonus_bps`.
pub fn trigger_curio_use(
    curio: &mut Curio,
    floor: u32,
    ascension_break_bonus_bps: u32,
    rng: &mut SplitMix64,
) -> CurioUseOutcome {
    if !curio.state.is_intact() {
        return CurioUseOutcome::AlreadyBroken;
    }

    match &mut curio.polarity {
        CurioPolarity::Fragile {
            remaining_uses,
            break_chance_bps,
            break_penalty,
            ..
        } => {
            *remaining_uses = remaining_uses.saturating_sub(1);
            let total_chance = break_chance_bps
                .saturating_add(ascension_break_bonus_bps)
                .min(10_000);
            let rolled_break = total_chance > 0 && rng.roll_bps() < total_chance;
            if *remaining_uses == 0 || rolled_break {
                curio.state = CurioState::Broken {
                    broken_on_floor: floor,
                };
                return CurioUseOutcome::Broken {
                    floor,
                    penalty: break_penalty.clone(),
                };
            }
            CurioUseOutcome::Survived {
                remaining_uses: Some(*remaining_uses),
            }
        }
        CurioPolarity::Standard { .. }
        | CurioPolarity::Weighted { .. }
        | CurioPolarity::Negative { .. } => CurioUseOutcome::Survived {
            remaining_uses: None,
        },
    }
}

/// Aggregated net modifiers across all carried curios.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurioAggregate {
    /// Net damage modifier in basis points.
    pub damage_bonus_bps: i32,
    /// Net fragment gain modifier in basis points.
    pub fragment_bonus_bps: i32,
    /// Net enemy HP bonus imposed by negative curios, in basis points.
    pub enemy_hp_bonus_bps: u32,
    /// Net flat max HP adjustment.
    pub max_hp_delta: i32,
    /// Virtual path count bonuses granted by intact weighted curios.
    pub path_count_bonuses: BTreeMap<PathId, u32>,
    /// Offer weighting bonuses by path in basis points.
    pub offer_weights_bps: BTreeMap<PathId, u32>,
    /// Number of intact curios.
    pub intact_count: usize,
    /// Number of broken curios.
    pub broken_count: usize,
}

/// Computes aggregated modifiers across `curios` (single owner).
#[must_use]
pub fn aggregate_curio_modifiers(curios: &[Curio]) -> CurioAggregate {
    let mut agg = CurioAggregate::default();

    for curio in curios {
        match curio.state {
            CurioState::Broken { .. } => {
                agg.broken_count = agg.broken_count.saturating_add(1);
                continue;
            }
            CurioState::Intact => {
                agg.intact_count = agg.intact_count.saturating_add(1);
            }
        }

        match &curio.polarity {
            CurioPolarity::Standard {
                damage_bonus_bps,
                fragment_bonus_bps,
                max_hp_delta,
            } => {
                agg.damage_bonus_bps = agg.damage_bonus_bps.saturating_add(*damage_bonus_bps);
                agg.fragment_bonus_bps = agg.fragment_bonus_bps.saturating_add(*fragment_bonus_bps);
                agg.max_hp_delta = agg.max_hp_delta.saturating_add(*max_hp_delta);
            }
            CurioPolarity::Weighted {
                target_path,
                offer_weight_bps,
                path_count_bonus,
            } => {
                let offer_entry = agg.offer_weights_bps.entry(*target_path).or_insert(0);
                *offer_entry = offer_entry.saturating_add(*offer_weight_bps);
                if *path_count_bonus > 0 {
                    let count_entry = agg.path_count_bonuses.entry(*target_path).or_insert(0);
                    *count_entry = count_entry.saturating_add(*path_count_bonus);
                }
            }
            CurioPolarity::Fragile {
                damage_bonus_bps, ..
            } => {
                agg.damage_bonus_bps = agg.damage_bonus_bps.saturating_add(*damage_bonus_bps);
            }
            CurioPolarity::Negative {
                damage_penalty_bps,
                enemy_hp_bonus_bps,
                max_hp_delta,
            } => {
                agg.damage_bonus_bps = agg.damage_bonus_bps.saturating_add(*damage_penalty_bps);
                agg.enemy_hp_bonus_bps = agg.enemy_hp_bonus_bps.saturating_add(*enemy_hp_bonus_bps);
                agg.max_hp_delta = agg.max_hp_delta.saturating_add(*max_hp_delta);
            }
        }
    }

    agg
}

/// Returns a deterministic baseline catalog of standard, weighted, fragile, and negative curios.
#[must_use]
pub fn starter_curio_catalog() -> Vec<Curio> {
    vec![
        Curio::new(
            "curio-amber-seal",
            "Amber Seal of Discipline",
            CurioPolarity::Standard {
                damage_bonus_bps: 400,
                fragment_bonus_bps: 500,
                max_hp_delta: 12,
            },
            "Grants balanced damage, fragment yield, and max HP.",
        ),
        Curio::new(
            "curio-astral-compass",
            "Astral Trail Compass",
            CurioPolarity::Weighted {
                target_path: PathId::Trailblaze,
                offer_weight_bps: 2_500,
                path_count_bonus: 1,
            },
            "Biases offers toward Trailblaze and counts as +1 Trailblaze blessing.",
        ),
        Curio::new(
            "curio-frost-prism",
            "Frostglass Memory Prism",
            CurioPolarity::Weighted {
                target_path: PathId::Remembrance,
                offer_weight_bps: 2_000,
                path_count_bonus: 1,
            },
            "Biases offers toward Remembrance and counts as +1 Remembrance blessing.",
        ),
        Curio::new(
            "curio-laurel-die",
            "Crackling Laurel Die",
            CurioPolarity::Fragile {
                remaining_uses: 2,
                damage_bonus_bps: 1_500,
                break_chance_bps: 3_500,
                break_penalty: CurioBreakPenalty::LoseFragments(25),
            },
            "High damage boost while intact; shatters on depletion or bad roll.",
        ),
        Curio::new(
            "curio-glass-crown",
            "Fractured Glass Crown",
            CurioPolarity::Fragile {
                remaining_uses: 3,
                damage_bonus_bps: 2_000,
                break_chance_bps: 5_000,
                break_penalty: CurioBreakPenalty::LoseHp(15),
            },
            "Volatile crown that deals non-lethal recoil damage when broken.",
        ),
        Curio::new(
            "curio-cuckoo-clock",
            "Strained Cuckoo Clock",
            CurioPolarity::Negative {
                damage_penalty_bps: -300,
                enemy_hp_bonus_bps: 500,
                max_hp_delta: -5,
            },
            "Reduces player output and bolsters enemy durability.",
        ),
        Curio::new(
            "curio-rusted-key",
            "Rusted Debt Key",
            CurioPolarity::Negative {
                damage_penalty_bps: -200,
                enemy_hp_bonus_bps: 400,
                max_hp_delta: -8,
            },
            "Imposes drag on squad vitality and enemy toughness.",
        ),
        Curio::new(
            "curio-leaden-mirror",
            "Leaden Mirror Shard",
            CurioPolarity::Negative {
                damage_penalty_bps: -400,
                enemy_hp_bonus_bps: 600,
                max_hp_delta: -6,
            },
            "Heavy curse forced onto high-Ascension expeditions.",
        ),
    ]
}

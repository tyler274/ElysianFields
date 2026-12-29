//! Deterministic mana auto-tapper respecting manual locks and source priority tiers.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{Color, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId, TapState};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Preference order used when automatically tapping mana sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourcePriority {
    /// Basic lands and single-purpose sources (tapped first).
    Basic,
    /// Multi-color or dual mana sources (tapped after basics).
    Dual,
    /// Utility sources with secondary abilities (tapped last).
    Utility,
}

/// Description of a single mana-producing permanent available to the auto-tapper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaSourceSpec {
    /// Unique object ID of the permanent.
    pub object_id: ObjectId,
    /// Colors of mana this source can produce (one mana per tap).
    pub produces: Vec<Color>,
    /// Whether this source can produce colorless mana (`C`).
    pub produces_colorless: bool,
    /// Auto-tapper preference tier.
    pub priority: SourcePriority,
    /// Current tapped or untapped state.
    pub tapped: TapState,
}

/// Resulting tap assignment and any leftover floating mana after paying the cost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TapPlan {
    /// Object IDs to tap in deterministic selection order.
    pub tapped_sources: Vec<ObjectId>,
    /// Any mana remaining in the pool after atomically paying the cost.
    pub leftover_pool: ManaPool,
}

/// Typed failure returned when the auto-tapper cannot pay a mana cost.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoTapError {
    /// Unlocked mana sources cannot satisfy the required mana cost.
    #[error("insufficient mana: missing {missing_generic} generic and {missing_colored:?}")]
    InsufficientMana {
        /// Unpaid generic, colorless, or hybrid mana units.
        missing_generic: u32,
        /// Unpaid colored mana broken down by color.
        missing_colored: BTreeMap<Color, u32>,
    },
    /// Every source is either already tapped or locked by the player.
    #[error("no unlocked untapped mana sources are available")]
    NoUnlockedSources,
}

#[derive(Default)]
struct ParsedCost {
    colored: BTreeMap<Color, u32>,
    colorless: u32,
    generic: u32,
    hybrids: Vec<(Color, Color)>,
}

impl ParsedCost {
    fn from_cost(cost: &ManaCost) -> Self {
        let mut parsed = Self::default();
        for &symbol in &cost.symbols {
            match symbol {
                ManaSymbol::Generic(n) => {
                    parsed.generic = parsed.generic.saturating_add(n);
                }
                ManaSymbol::Colorless => {
                    parsed.colorless = parsed.colorless.saturating_add(1);
                }
                ManaSymbol::Colored(color) | ManaSymbol::Phyrexian(color) => {
                    let entry = parsed.colored.entry(color).or_insert(0);
                    *entry = entry.saturating_add(1);
                }
                ManaSymbol::Hybrid(a, b) => {
                    parsed.hybrids.push((a, b));
                }
                ManaSymbol::VariableX => {}
            }
        }
        parsed
    }

    fn requires_any_mana(&self) -> bool {
        !self.colored.is_empty()
            || self.colorless > 0
            || self.generic > 0
            || !self.hybrids.is_empty()
    }
}

/// Computes a deterministic tap plan for `cost` using `sources`, never tapping `manual_locks`.
///
/// Sources are selected in priority order (`Basic` before `Dual` before `Utility`), breaking
/// ties by fewer produced colors, non-colorless specialty, and ascending [`ObjectId`].
/// Colored (and Phyrexian) pips are satisfied first (most-constrained colors first), followed
/// by strictly colorless pips, hybrid pips, and generic mana.
pub fn auto_tap_for_cost(
    sources: &[ManaSourceSpec],
    cost: &ManaCost,
    manual_locks: &[ObjectId],
) -> Result<TapPlan, AutoTapError> {
    let parsed = ParsedCost::from_cost(cost);
    if !parsed.requires_any_mana() {
        return Ok(TapPlan::default());
    }

    let locked: BTreeSet<ObjectId> = manual_locks.iter().copied().collect();
    let mut candidates: Vec<&ManaSourceSpec> = sources
        .iter()
        .filter(|src| src.tapped == TapState::Untapped && !locked.contains(&src.object_id))
        .collect();

    if candidates.is_empty() {
        return Err(AutoTapError::NoUnlockedSources);
    }

    candidates.sort_by_key(|src| {
        (
            src.priority,
            src.produces.len(),
            src.produces_colorless,
            src.object_id,
        )
    });

    let mut used = vec![false; candidates.len()];
    let mut tapped_sources = Vec::new();
    let mut produced_pool = ManaPool::new();
    let mut missing_colored: BTreeMap<Color, u32> = BTreeMap::new();
    let mut missing_generic = 0u32;

    // 1. Satisfy colored (and Phyrexian) pips, starting with the most constrained color.
    let mut remaining_colors = parsed.colored.clone();
    while !remaining_colors.is_empty() {
        let Some((&next_color, &amount)) = remaining_colors.iter().min_by_key(|&(color, _)| {
            let supply = candidates
                .iter()
                .enumerate()
                .filter(|&(idx, src)| !used[idx] && src.produces.contains(color))
                .count();
            (supply, *color)
        }) else {
            break;
        };
        let _ = remaining_colors.remove(&next_color);

        for paid in 0..amount {
            if let Some(idx) = candidates
                .iter()
                .enumerate()
                .position(|(i, src)| !used[i] && src.produces.contains(&next_color))
            {
                used[idx] = true;
                tapped_sources.push(candidates[idx].object_id);
                produced_pool.add(ManaUnit::Colored(next_color), 1);
            } else {
                let entry = missing_colored.entry(next_color).or_insert(0);
                *entry = entry.saturating_add(amount.saturating_sub(paid));
                break;
            }
        }
    }

    // 2. Satisfy strictly colorless pips.
    for paid in 0..parsed.colorless {
        if let Some(idx) = candidates
            .iter()
            .enumerate()
            .position(|(i, src)| !used[i] && src.produces_colorless)
        {
            used[idx] = true;
            tapped_sources.push(candidates[idx].object_id);
            produced_pool.add(ManaUnit::Colorless, 1);
        } else {
            missing_generic = missing_generic.saturating_add(parsed.colorless.saturating_sub(paid));
            break;
        }
    }

    // 3. Satisfy hybrid pips.
    for &(first, second) in &parsed.hybrids {
        if let Some((idx, chosen)) = candidates.iter().enumerate().find_map(|(i, src)| {
            if used[i] {
                return None;
            }
            if src.produces.contains(&first) {
                Some((i, first))
            } else if src.produces.contains(&second) {
                Some((i, second))
            } else {
                None
            }
        }) {
            used[idx] = true;
            tapped_sources.push(candidates[idx].object_id);
            produced_pool.add(ManaUnit::Colored(chosen), 1);
        } else {
            missing_generic = missing_generic.saturating_add(1);
        }
    }

    // 4. Satisfy generic pips with any remaining mana-producing source.
    for paid in 0..parsed.generic {
        if let Some((idx, unit)) = candidates.iter().enumerate().find_map(|(i, src)| {
            if used[i] {
                return None;
            }
            if src.produces_colorless {
                Some((i, ManaUnit::Colorless))
            } else {
                src.produces
                    .first()
                    .copied()
                    .map(|color| (i, ManaUnit::Colored(color)))
            }
        }) {
            used[idx] = true;
            tapped_sources.push(candidates[idx].object_id);
            produced_pool.add(unit, 1);
        } else {
            missing_generic = missing_generic.saturating_add(parsed.generic.saturating_sub(paid));
            break;
        }
    }

    if !missing_colored.is_empty() || missing_generic > 0 {
        return Err(AutoTapError::InsufficientMana {
            missing_generic,
            missing_colored,
        });
    }

    if produced_pool.spend_cost(cost).is_err() {
        return Err(AutoTapError::InsufficientMana {
            missing_generic,
            missing_colored,
        });
    }

    Ok(TapPlan {
        tapped_sources,
        leftover_pool: produced_pool,
    })
}

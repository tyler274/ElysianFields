//! Roguelike Ascension difficulty tiers (`A0`..`A20`) with cumulative modifiers
//! and monotonic unlock progression.

use serde::{Deserialize, Serialize};

use crate::MetaProgressionError;

/// Maximum Roguelike Ascension difficulty level (`A20`).
pub const MAX_ASCENSION: u8 = 20;

/// Cumulative difficulty modifiers active at a given Ascension tier (`A0..=A20`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AscensionModifiers {
    /// Ascension level represented by these modifiers (`0..=MAX_ASCENSION`).
    pub level: u8,
    /// Enemy and boss maximum HP percentage (`100` = baseline).
    pub enemy_hp_pct: u32,
    /// Elite encounter spawn frequency percentage (`100` = baseline).
    pub elite_frequency_pct: u32,
    /// Transaction / shop price multiplier percentage (`100` = baseline).
    pub shop_cost_pct: u32,
    /// Whether apex bosses gain an extra phase transition.
    pub extra_boss_phase: bool,
    /// Cumulative percent chance (`0..=100`) that risky events/curios carry a curse.
    pub curio_curse_risk: u8,
}

impl Default for AscensionModifiers {
    fn default() -> Self {
        Self::for_level(0)
    }
}

impl AscensionModifiers {
    /// Computes cumulative modifiers for `level`, clamping inputs above [`MAX_ASCENSION`].
    #[must_use]
    pub const fn for_level(level: u8) -> Self {
        let lvl = if level > MAX_ASCENSION {
            MAX_ASCENSION
        } else {
            level
        };

        let mut enemy_hp_pct = 100u32;
        let mut elite_frequency_pct = 100u32;
        let mut shop_cost_pct = 100u32;
        let mut extra_boss_phase = false;
        let mut curio_curse_risk = 0u8;

        let mut step = 1u8;
        while step <= lvl {
            match step {
                1 => elite_frequency_pct += 10,
                2 => enemy_hp_pct += 5,
                3 => shop_cost_pct += 5,
                4 => enemy_hp_pct += 5,
                5 => curio_curse_risk += 5,
                6 => elite_frequency_pct += 10,
                7 => enemy_hp_pct += 8,
                8 => shop_cost_pct += 5,
                9 => enemy_hp_pct += 7,
                10 => curio_curse_risk += 10,
                11 => shop_cost_pct += 5,
                12 => elite_frequency_pct += 10,
                13 => enemy_hp_pct += 8,
                14 => curio_curse_risk += 10,
                15 => extra_boss_phase = true,
                16 => shop_cost_pct += 10,
                17 => enemy_hp_pct += 10,
                18 => elite_frequency_pct += 15,
                19 => shop_cost_pct += 10,
                20 => {
                    enemy_hp_pct += 12;
                    curio_curse_risk += 15;
                }
                _ => {}
            }
            step += 1;
        }

        Self {
            level: lvl,
            enemy_hp_pct,
            elite_frequency_pct,
            shop_cost_pct,
            extra_boss_phase,
            curio_curse_risk,
        }
    }

    /// Validated constructor that rejects Ascension levels above [`MAX_ASCENSION`].
    pub fn try_for_level(level: u8) -> Result<Self, MetaProgressionError> {
        if level > MAX_ASCENSION {
            return Err(MetaProgressionError::InvalidAscensionLevel {
                level,
                max: MAX_ASCENSION,
            });
        }
        Ok(Self::for_level(level))
    }

    /// Returns `true` when any curse risk has been unlocked at this Ascension level.
    #[must_use]
    pub const fn has_curio_curse_risk(&self) -> bool {
        self.curio_curse_risk > 0
    }

    /// Returns concise player-facing labels describing cumulative unlocked modifiers.
    #[must_use]
    pub fn unlocked_labels(&self) -> Vec<&'static str> {
        let mut labels = Vec::new();
        if self.enemy_hp_pct > 100 {
            labels.push("Fortified Enemies");
        }
        if self.elite_frequency_pct > 100 {
            labels.push("Denser Elites");
        }
        if self.shop_cost_pct > 100 {
            labels.push("Inflationary Outposts");
        }
        if self.curio_curse_risk > 0 {
            labels.push("Cursed Curio Risk");
        }
        if self.extra_boss_phase {
            labels.push("Apex Extra Boss Phase");
        }
        labels
    }
}

/// Computes the next maximum unlocked Ascension level after clearing `cleared_level`.
///
/// Clearing the current highest unlocked tier (or higher) advances the maximum by
/// exactly one step, clamped to [`MAX_ASCENSION`]. Clearing a lower tier leaves
/// `current_max` unchanged.
#[must_use]
pub const fn unlock_next_ascension(current_max: u8, cleared_level: u8) -> u8 {
    let clamped_max = if current_max > MAX_ASCENSION {
        MAX_ASCENSION
    } else {
        current_max
    };
    if cleared_level >= clamped_max && clamped_max < MAX_ASCENSION {
        clamped_max + 1
    } else {
        clamped_max
    }
}

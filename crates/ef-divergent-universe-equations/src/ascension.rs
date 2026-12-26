//! Validated Ascension `A0`–`A20` difficulty scaling modifiers.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::DivergentError;

/// Lowest supported Ascension tier.
pub const MIN_ASCENSION: u8 = 0;
/// Highest supported Ascension tier.
pub const MAX_ASCENSION: u8 = 20;
/// Maximum Threshold Protocol level used by the core roguelike engine (`0..=8`).
pub const MAX_THRESHOLD_PROTOCOL_EQUIV: u8 = 8;

/// Boss encounter escalation tier unlocked across higher Ascension levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BossPhaseMode {
    /// Baseline boss encounter rules (`A0`–`A9`).
    Standard,
    /// Augmented phase mechanics and faster cycle pressure (`A10`–`A19`).
    Empowered,
    /// Apex multi-phase encounter rules (`A20`).
    Overdriven,
}

/// Derived numerical and rule modifiers for an [`AscensionLevel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AscensionModifiers {
    /// Raw ascension tier (`0..=20`).
    pub level: u8,
    /// Enemy HP multiplier in basis points (`10_000` = `100%`).
    pub enemy_hp_bps: u32,
    /// Enemy attack multiplier in basis points (`10_000` = `100%`).
    pub enemy_atk_bps: u32,
    /// Flat bonus added to enemy toughness bars.
    pub enemy_toughness_bonus: u32,
    /// Additional basis-point chance for normal nodes to escalate into elites.
    pub elite_spawn_bonus_bps: u32,
    /// Shop price multiplier in basis points (`10_000` = `100%`).
    pub shop_price_bps: u32,
    /// Adjustment applied to starting cosmic fragments (`<= 0`).
    pub starting_fragments_delta: i32,
    /// Number of negative curios forced onto the expedition at run start.
    pub forced_negative_curios: u32,
    /// Extra breakage chance in basis points applied to fragile curios.
    pub curio_break_chance_bonus_bps: u32,
    /// Boss encounter phase escalation mode.
    pub boss_phase_mode: BossPhaseMode,
    /// Equivalent core Threshold Protocol level clamped to `0..=8`.
    pub threshold_protocol_equiv: u8,
}

/// Validated Ascension difficulty level in `0..=20`.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct AscensionLevel(u8);

impl AscensionLevel {
    /// Baseline `A0` difficulty tier.
    pub const ZERO: Self = Self(0);
    /// Apex `A20` difficulty tier.
    pub const MAX: Self = Self(MAX_ASCENSION);

    /// Validates and constructs an Ascension level in `0..=20`.
    pub fn new(level: u8) -> Result<Self, DivergentError> {
        if level <= MAX_ASCENSION {
            Ok(Self(level))
        } else {
            Err(DivergentError::InvalidAscension(level))
        }
    }

    /// Returns the raw Ascension number (`0..=20`).
    #[must_use]
    pub const fn level(self) -> u8 {
        self.0
    }

    /// Computes monotonic difficulty modifiers for this Ascension level.
    ///
    /// Scaling follows deterministic integer arithmetic so host and `wasm32`
    /// builds produce identical difficulty budgets at every tier.
    #[must_use]
    pub const fn modifiers(self) -> AscensionModifiers {
        let lvl = self.0 as u32;
        let high_tier_bonus = if self.0 >= 10 { (self.0 - 9) as u32 } else { 0 };
        let apex_bonus = if self.0 >= 15 {
            (self.0 - 14) as u32
        } else {
            0
        };

        let enemy_hp_bps = 10_000 + lvl * 800 + high_tier_bonus * 400 + apex_bonus * 600;
        let enemy_atk_bps = 10_000 + lvl * 350 + high_tier_bonus * 250;
        let enemy_toughness_bonus = lvl * 8 + high_tier_bonus * 4;
        let elite_spawn_bonus_bps = lvl * 150;
        let shop_price_bps = 10_000 + lvl * 200 + apex_bonus * 250;
        let starting_fragments_delta = -((lvl as i32) * 8);

        let forced_negative_curios = if self.0 >= 20 {
            3
        } else if self.0 >= 15 {
            2
        } else if self.0 >= 10 {
            1
        } else {
            0
        };

        let curio_break_chance_bonus_bps = lvl * 100 + apex_bonus * 150;

        let boss_phase_mode = if self.0 >= 20 {
            BossPhaseMode::Overdriven
        } else if self.0 >= 10 {
            BossPhaseMode::Empowered
        } else {
            BossPhaseMode::Standard
        };

        let mapped_protocol = (self.0 * MAX_THRESHOLD_PROTOCOL_EQUIV) / MAX_ASCENSION;

        AscensionModifiers {
            level: self.0,
            enemy_hp_bps,
            enemy_atk_bps,
            enemy_toughness_bonus,
            elite_spawn_bonus_bps,
            shop_price_bps,
            starting_fragments_delta,
            forced_negative_curios,
            curio_break_chance_bonus_bps,
            boss_phase_mode,
            threshold_protocol_equiv: mapped_protocol,
        }
    }
}

impl fmt::Display for AscensionLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "A{}", self.0)
    }
}

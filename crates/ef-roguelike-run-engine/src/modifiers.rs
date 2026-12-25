//! Aeon Equations, Curios, ascension scaling, and `ef-match-controller` integration.

use std::collections::BTreeMap;

use ef_match_controller::MatchFormatConfig;
use ef_mtg_deckbuilder::DeckFormat;
use ef_mtg_rules::PlayerId;
use ef_roguelike_core::{
    Curio, CurioKind, DivergentEquation, EquationStatus, EquationTier, HsrPath,
    MAX_THRESHOLD_PROTOCOL, ThresholdProtocol, evaluate_equations_from_counts,
};
use serde::{Deserialize, Serialize};

use crate::map::RunNodeKind;

/// Aggregated combat modifiers derived from active Curios, Divergent Equations,
/// and the current ascension tier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunModifierBundle {
    /// Active curio relics carried by the expedition.
    pub active_curios: Vec<Curio>,
    /// Active Aeon / Divergent Equations unlocked during the run.
    pub active_equations: Vec<DivergentEquation>,
    /// Flat bonus added to the player's starting life total.
    pub starting_life_bonus: i32,
    /// Additional mana granted during turn 1 of each encounter.
    pub bonus_mana_turn1: u8,
    /// Enemy starting life scaling percentage (`100` = unmodified baseline).
    pub enemy_life_scale_pct: u32,
}

impl Default for RunModifierBundle {
    fn default() -> Self {
        Self {
            active_curios: Vec::new(),
            active_equations: Vec::new(),
            starting_life_bonus: 0,
            bonus_mana_turn1: 0,
            enemy_life_scale_pct: 100,
        }
    }
}

impl RunModifierBundle {
    /// Computes a deterministic modifier bundle from ascension, active curios,
    /// and unlocked equations, reusing `ef_roguelike_core::ThresholdProtocol`.
    #[must_use]
    pub fn from_progression(
        ascension: u8,
        active_curios: Vec<Curio>,
        active_equations: Vec<DivergentEquation>,
    ) -> Self {
        let clamped = ascension.min(MAX_THRESHOLD_PROTOCOL);
        let protocol = ThresholdProtocol::new(clamped).unwrap_or_default();
        let base_mods = protocol.modifiers();
        // Convert basis points (10_000 = 100%) to integer percentage and continue scaling above tier 8.
        let extra_ascension = u32::from(ascension.saturating_sub(MAX_THRESHOLD_PROTOCOL));
        let mut enemy_life_scale_pct =
            (base_mods.enemy_hp_bps / 100).saturating_add(extra_ascension.saturating_mul(10));

        let mut starting_life_bonus: i32 = 0;
        let mut bonus_mana_turn1: u8 = 0;

        for curio in &active_curios {
            match curio.kind {
                CurioKind::Standard => {
                    starting_life_bonus = starting_life_bonus.saturating_add(3);
                }
                CurioKind::Weighted { .. } => {
                    starting_life_bonus = starting_life_bonus.saturating_add(2);
                }
                CurioKind::Negative => {
                    starting_life_bonus = starting_life_bonus.saturating_sub(2);
                    enemy_life_scale_pct = enemy_life_scale_pct.saturating_add(5);
                }
            }
        }

        for eq in &active_equations {
            match eq.tier {
                EquationTier::OneStar => {
                    starting_life_bonus = starting_life_bonus.saturating_add(2);
                }
                EquationTier::TwoStar => {
                    starting_life_bonus = starting_life_bonus.saturating_add(4);
                    bonus_mana_turn1 = bonus_mana_turn1.saturating_add(1);
                }
                EquationTier::ThreeStar => {
                    starting_life_bonus = starting_life_bonus.saturating_add(6);
                    bonus_mana_turn1 = bonus_mana_turn1.saturating_add(1);
                }
                EquationTier::Boundary => {
                    starting_life_bonus = starting_life_bonus.saturating_add(8);
                    bonus_mana_turn1 = bonus_mana_turn1.saturating_add(2);
                }
            }
        }

        Self {
            active_curios,
            active_equations,
            starting_life_bonus,
            bonus_mana_turn1: bonus_mana_turn1.min(4),
            enemy_life_scale_pct: enemy_life_scale_pct.max(50),
        }
    }

    /// Computes effective player starting life (floored at `1`).
    #[must_use]
    pub fn effective_player_starting_life(&self, base_life: i32) -> i32 {
        base_life.saturating_add(self.starting_life_bonus).max(1)
    }

    /// Computes effective enemy starting life after percentage scaling (floored at `1`).
    #[must_use]
    pub fn effective_enemy_starting_life(&self, base_life: i32) -> i32 {
        let base = i64::from(base_life.max(1));
        let scaled = (base.saturating_mul(i64::from(self.enemy_life_scale_pct)) + 50) / 100;
        i32::try_from(scaled.max(1)).unwrap_or(i32::MAX)
    }

    /// Returns all path weights contributed by currently equipped weighted curios.
    #[must_use]
    pub fn weighted_paths(&self) -> Vec<HsrPath> {
        self.active_curios
            .iter()
            .filter_map(Curio::weighted_path)
            .collect()
    }

    /// Evaluates equation statuses from accumulated blessing path counts.
    #[must_use]
    pub fn equation_statuses(
        &self,
        path_counts: &BTreeMap<HsrPath, u32>,
    ) -> Vec<(String, EquationStatus)> {
        evaluate_equations_from_counts(path_counts, &self.active_equations)
    }
}

/// Encounter-specific summary derived from [`RunModifierBundle`] and [`RunNodeKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterScaling {
    /// Player starting life total for the node.
    pub player_starting_life: i32,
    /// Enemy starting life total for the node.
    pub enemy_starting_life: i32,
    /// Turn-1 bonus mana granted to the player.
    pub player_bonus_mana_turn1: u8,
}

/// Computes concrete encounter life and turn-1 mana values for `node_kind`.
#[must_use]
pub fn compute_encounter_scaling(
    modifiers: &RunModifierBundle,
    node_kind: RunNodeKind,
    base_player_life: i32,
    base_enemy_life: i32,
) -> EncounterScaling {
    let kind_mult = match node_kind {
        RunNodeKind::Elite => 130_u32,
        RunNodeKind::DomainBoss => 165_u32,
        RunNodeKind::FinalAeonBoss => 210_u32,
        RunNodeKind::Combat
        | RunNodeKind::Occurrence
        | RunNodeKind::CurioShop
        | RunNodeKind::BlessingAltar
        | RunNodeKind::RestForge => 100_u32,
    };
    let scaled_base = (i64::from(base_enemy_life.max(1)) * i64::from(kind_mult) + 50) / 100;
    let node_base_enemy = i32::try_from(scaled_base.max(1)).unwrap_or(i32::MAX);

    EncounterScaling {
        player_starting_life: modifiers.effective_player_starting_life(base_player_life),
        enemy_starting_life: modifiers.effective_enemy_starting_life(node_base_enemy),
        player_bonus_mana_turn1: modifiers.bonus_mana_turn1,
    }
}

/// Builds a deterministic [`MatchFormatConfig`] integrating a roguelike encounter
/// node with `ef_match_controller::MatchController`.
#[must_use]
pub fn build_node_match_config(
    player_id: PlayerId,
    ascension: u8,
    modifiers: &RunModifierBundle,
    seed: u64,
) -> MatchFormatConfig {
    let enemy_id = if player_id.0 == 0 {
        PlayerId(1)
    } else {
        PlayerId(0)
    };
    let mut config = MatchFormatConfig {
        format: DeckFormat::HsrStoryDuel,
        best_of: 1,
        free_first_mulligan: ascension < 5 && modifiers.enemy_life_scale_pct <= 190,
        seat_order: vec![player_id, enemy_id],
        human_seats: vec![player_id],
        budget_3d: Default::default(),
    };

    // Scale 3D showcase allowance slightly with active Aeon Equations while staying
    // deterministic and within conservative bounds.
    let equation_bonus = modifiers.active_equations.len().min(4);
    let seed_jitter = usize::try_from(seed & 1).unwrap_or(0);
    config.budget_3d.max_hero_3d_models = config
        .budget_3d
        .max_hero_3d_models
        .saturating_add(equation_bonus)
        .min(16);
    config.budget_3d.max_total_3d_entities = config
        .budget_3d
        .max_total_3d_entities
        .saturating_add(equation_bonus * 2 + seed_jitter)
        .min(40);
    config
}

/// Returns a deterministic baseline catalog of roguelike Curios.
#[must_use]
pub fn starter_curio_catalog() -> Vec<Curio> {
    vec![
        Curio {
            id: "curio-amber-talisman".to_owned(),
            name: "Amber Seal of Preservation".to_owned(),
            kind: CurioKind::Standard,
            summary: "+3 starting life at the beginning of each encounter.".to_owned(),
        },
        Curio {
            id: "curio-astral-compass".to_owned(),
            name: "Astral Trail Compass".to_owned(),
            kind: CurioKind::Weighted {
                target_path: HsrPath::Hunt,
            },
            summary: "Biases blessing offers toward Hunt and grants +2 starting life.".to_owned(),
        },
        Curio {
            id: "curio-shattered-die".to_owned(),
            name: "Shattered Laurel Die".to_owned(),
            kind: CurioKind::Weighted {
                target_path: HsrPath::Elation,
            },
            summary: "Biases blessing offers toward Elation and grants +2 starting life."
                .to_owned(),
        },
        Curio {
            id: "curio-memory-prism".to_owned(),
            name: "Frostglass Memory Prism".to_owned(),
            kind: CurioKind::Weighted {
                target_path: HsrPath::Remembrance,
            },
            summary: "Biases blessing offers toward Remembrance and grants +2 starting life."
                .to_owned(),
        },
        Curio {
            id: "curio-cuckoo-clock".to_owned(),
            name: "Strained Cuckoo Clock".to_owned(),
            kind: CurioKind::Negative,
            summary: "Enemies gain +5% starting life; player starts with -2 life.".to_owned(),
        },
    ]
}

/// Returns a deterministic baseline catalog of Aeon / Divergent Equations.
#[must_use]
pub fn starter_equation_catalog() -> Vec<DivergentEquation> {
    vec![
        DivergentEquation {
            id: "eq-silver-rampart".to_owned(),
            name: "Silver Rampart Theorem".to_owned(),
            tier: EquationTier::OneStar,
            primary_path: HsrPath::Preservation,
            primary_required: 2,
            secondary_path: HsrPath::Abundance,
            secondary_required: 1,
            effect_summary: "Fortifies starting vitality (+2 starting life).".to_owned(),
        },
        DivergentEquation {
            id: "eq-stellar-lance".to_owned(),
            name: "Stellar Lance Corollary".to_owned(),
            tier: EquationTier::TwoStar,
            primary_path: HsrPath::Hunt,
            primary_required: 3,
            secondary_path: HsrPath::Destruction,
            secondary_required: 2,
            effect_summary: "Grants +4 starting life and +1 mana on turn 1.".to_owned(),
        },
        DivergentEquation {
            id: "eq-grand-chorus".to_owned(),
            name: "Harmonic Choir Matrix".to_owned(),
            tier: EquationTier::ThreeStar,
            primary_path: HsrPath::Harmony,
            primary_required: 4,
            secondary_path: HsrPath::Erudition,
            secondary_required: 3,
            effect_summary: "Grants +6 starting life and +1 mana on turn 1.".to_owned(),
        },
        DivergentEquation {
            id: "eq-horizon-vector".to_owned(),
            name: "Horizon Vector Boundary".to_owned(),
            tier: EquationTier::Boundary,
            primary_path: HsrPath::Propagation,
            primary_required: 5,
            secondary_path: HsrPath::Nihility,
            secondary_required: 4,
            effect_summary: "Grants +8 starting life and +2 mana on turn 1.".to_owned(),
        },
    ]
}

//! Difficulty tiers, deterministic seeds, blunder budgets, and threat-assessment weights.

use ef_mtg_bot_ai::DeckArchetype;
use serde::{Deserialize, Serialize};

use crate::error::{AiDirectorError, Result};

/// Supported tactical AI difficulty tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DifficultyTier {
    /// Approachable opponent with shallow lookahead and generous blunder budget.
    Novice,
    /// Balanced everyday opponent with modest lookahead and occasional slips.
    Standard,
    /// Sharp competitive pilot with zero blunder budget and strong tempo focus.
    Spike,
    /// Maximum precision opponent with deep bounded search and lethal priority.
    Mythic,
    /// 4-player Commander specialist emphasizing threat politics and goad leverage.
    CommanderPolitician,
}

impl DifficultyTier {
    /// All 5 supported difficulty tiers in canonical order.
    pub const ALL: [Self; 5] = [
        Self::Novice,
        Self::Standard,
        Self::Spike,
        Self::Mythic,
        Self::CommanderPolitician,
    ];

    /// Stable serialization/CLI slug for this tier.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Novice => "novice",
            Self::Standard => "standard",
            Self::Spike => "spike",
            Self::Mythic => "mythic",
            Self::CommanderPolitician => "commander_politician",
        }
    }

    /// Human-readable display label for this tier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Novice => "Novice",
            Self::Standard => "Standard",
            Self::Spike => "Spike",
            Self::Mythic => "Mythic",
            Self::CommanderPolitician => "Commander Politician",
        }
    }

    /// Builds the default deterministic [`AiProfile`] for this tier and seed.
    #[must_use]
    pub const fn default_profile(self, seed: u64) -> AiProfile {
        match self {
            Self::Novice => AiProfile {
                tier: self,
                seed,
                search_depth: 1,
                beam_width: 2,
                max_nodes: 24,
                ucb1_exploration: 1.80,
                blunder_budget: 0.45,
                blunder_score_window: 35.0,
                political_sensitivity: 0.20,
                preferred_archetype: DeckArchetype::VoltronCommanderDamage,
                weights: ThreatWeights {
                    mana_efficiency: 0.80,
                    card_advantage: 0.90,
                    life_pressure: 1.10,
                    lethality: 1.00,
                    commander_tax: 0.60,
                    political_threat: 0.25,
                    interaction_hold: 0.50,
                },
            },
            Self::Standard => AiProfile {
                tier: self,
                seed,
                search_depth: 2,
                beam_width: 4,
                max_nodes: 64,
                ucb1_exploration: 1.414,
                blunder_budget: 0.18,
                blunder_score_window: 14.0,
                political_sensitivity: 0.45,
                preferred_archetype: DeckArchetype::AristocratsTokens,
                weights: ThreatWeights {
                    mana_efficiency: 1.25,
                    card_advantage: 1.40,
                    life_pressure: 1.35,
                    lethality: 1.75,
                    commander_tax: 1.10,
                    political_threat: 0.65,
                    interaction_hold: 1.20,
                },
            },
            Self::Spike => AiProfile {
                tier: self,
                seed,
                search_depth: 3,
                beam_width: 6,
                max_nodes: 140,
                ucb1_exploration: 1.15,
                blunder_budget: 0.0,
                blunder_score_window: 0.0,
                political_sensitivity: 0.55,
                preferred_archetype: DeckArchetype::CedhMidrangeValue,
                weights: ThreatWeights {
                    mana_efficiency: 1.80,
                    card_advantage: 2.00,
                    life_pressure: 1.65,
                    lethality: 2.40,
                    commander_tax: 1.50,
                    political_threat: 0.85,
                    interaction_hold: 1.90,
                },
            },
            Self::Mythic => AiProfile {
                tier: self,
                seed,
                search_depth: 4,
                beam_width: 8,
                max_nodes: 256,
                ucb1_exploration: 0.95,
                blunder_budget: 0.0,
                blunder_score_window: 0.0,
                political_sensitivity: 0.70,
                preferred_archetype: DeckArchetype::CedhTurboAdNaus,
                weights: ThreatWeights {
                    mana_efficiency: 2.10,
                    card_advantage: 2.25,
                    life_pressure: 1.90,
                    lethality: 3.00,
                    commander_tax: 1.75,
                    political_threat: 1.10,
                    interaction_hold: 2.25,
                },
            },
            Self::CommanderPolitician => AiProfile {
                tier: self,
                seed,
                search_depth: 3,
                beam_width: 6,
                max_nodes: 160,
                ucb1_exploration: 1.25,
                blunder_budget: 0.04,
                blunder_score_window: 6.0,
                political_sensitivity: 1.00,
                preferred_archetype: DeckArchetype::GroupHugPolitics,
                weights: ThreatWeights {
                    mana_efficiency: 1.35,
                    card_advantage: 1.65,
                    life_pressure: 1.20,
                    lethality: 2.20,
                    commander_tax: 1.35,
                    political_threat: 2.60,
                    interaction_hold: 1.85,
                },
            },
        }
    }
}

/// Non-negative heuristic weights used by fast board evaluation and lookahead.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThreatWeights {
    /// Weight for spending available mana cleanly on curve.
    pub mana_efficiency: f64,
    /// Weight for net card advantage gain/loss.
    pub card_advantage: f64,
    /// Weight for opponent life pressure and self life preservation.
    pub life_pressure: f64,
    /// Weight multiplier for decisive lethal lines (life or 21 commander damage).
    pub lethality: f64,
    /// Weight for CR 903.8 commander tax overhead on repeated casts.
    pub commander_tax: f64,
    /// Weight for 4-player table politics, threat targeting, and retaliation risk.
    pub political_threat: f64,
    /// Weight for holding instant-speed interaction against active combo boards.
    pub interaction_hold: f64,
}

impl ThreatWeights {
    /// Validates that every weight is finite and non-negative.
    pub fn validate(&self, tier_slug: &str) -> Result<()> {
        let fields = [
            ("mana_efficiency", self.mana_efficiency),
            ("card_advantage", self.card_advantage),
            ("life_pressure", self.life_pressure),
            ("lethality", self.lethality),
            ("commander_tax", self.commander_tax),
            ("political_threat", self.political_threat),
            ("interaction_hold", self.interaction_hold),
        ];
        for (name, value) in fields {
            if !value.is_finite() || value < 0.0 {
                return Err(AiDirectorError::InvalidProfile {
                    tier: tier_slug.to_owned(),
                    reason: format!("weight `{name}` must be finite and >= 0.0, got {value}"),
                });
            }
        }
        Ok(())
    }
}

/// Complete deterministic configuration controlling AI search and personality.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiProfile {
    /// Difficulty tier descriptor.
    pub tier: DifficultyTier,
    /// Deterministic PRNG seed for rollouts, tie-breaking, and blunder sampling.
    pub seed: u64,
    /// Bounded lookahead depth for deterministic rollout evaluation (`>= 1`).
    pub search_depth: u8,
    /// Maximum candidate lines retained after root heuristic pruning (`>= 1`).
    pub beam_width: usize,
    /// Hard cap on total node expansions performed during search (`>= 1`).
    pub max_nodes: usize,
    /// Exploration constant `c` used in UCB1 selection (`>= 0.0`, finite).
    pub ucb1_exploration: f64,
    /// Probability budget in `[0.0, 1.0]` for selecting a bounded suboptimal line.
    pub blunder_budget: f64,
    /// Maximum score deficit permitted when spending the blunder budget (`>= 0.0`).
    pub blunder_score_window: f64,
    /// Sensitivity in `[0.0, 1.0]` to 4-player political retaliation and deal value.
    pub political_sensitivity: f64,
    /// Deck archetype bridging `ef-mtg-bot-ai` threat assessment and policy.
    pub preferred_archetype: DeckArchetype,
    /// Heuristic evaluation weights.
    pub weights: ThreatWeights,
}

impl AiProfile {
    /// Returns a copy of this profile using a new deterministic seed.
    #[must_use]
    pub const fn with_seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// Returns a copy of this profile using a different `ef-mtg-bot-ai` archetype.
    #[must_use]
    pub const fn with_archetype(mut self, archetype: DeckArchetype) -> Self {
        self.preferred_archetype = archetype;
        self
    }

    /// Returns a copy of this profile with an updated hard node budget.
    pub fn with_max_nodes(mut self, max_nodes: usize) -> Result<Self> {
        self.max_nodes = max_nodes;
        self.validate()?;
        Ok(self)
    }

    /// Validates search budgets, exploration constants, blunder bounds, and weights.
    pub fn validate(&self) -> Result<()> {
        let slug = self.tier.slug();
        if self.search_depth == 0 || self.beam_width == 0 || self.max_nodes == 0 {
            return Err(AiDirectorError::ZeroSearchBudget {
                depth: self.search_depth,
                width: self.beam_width,
                max_nodes: self.max_nodes,
            });
        }
        if !self.ucb1_exploration.is_finite() || self.ucb1_exploration < 0.0 {
            return Err(AiDirectorError::InvalidProfile {
                tier: slug.to_owned(),
                reason: format!(
                    "ucb1_exploration must be finite and >= 0.0, got {}",
                    self.ucb1_exploration
                ),
            });
        }
        if !self.blunder_budget.is_finite() || !(0.0..=1.0).contains(&self.blunder_budget) {
            return Err(AiDirectorError::InvalidProfile {
                tier: slug.to_owned(),
                reason: format!(
                    "blunder_budget must be in [0.0, 1.0], got {}",
                    self.blunder_budget
                ),
            });
        }
        if !self.blunder_score_window.is_finite() || self.blunder_score_window < 0.0 {
            return Err(AiDirectorError::InvalidProfile {
                tier: slug.to_owned(),
                reason: format!(
                    "blunder_score_window must be finite and >= 0.0, got {}",
                    self.blunder_score_window
                ),
            });
        }
        if !self.political_sensitivity.is_finite()
            || !(0.0..=1.0).contains(&self.political_sensitivity)
        {
            return Err(AiDirectorError::InvalidProfile {
                tier: slug.to_owned(),
                reason: format!(
                    "political_sensitivity must be in [0.0, 1.0], got {}",
                    self.political_sensitivity
                ),
            });
        }
        self.weights.validate(slug)?;
        Ok(())
    }
}

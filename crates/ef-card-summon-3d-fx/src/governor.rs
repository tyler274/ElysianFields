//! Combo & token-swarm board-clarity governor (`ClarityThrottlePolicy`).

use serde::{Deserialize, Serialize};

use crate::types::{CardArchetype, FxMode, PowerToughness, SummonFxError, SummonRequest};

/// Governor policy capping simultaneous cinematic summons, emitters, and frame cost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClarityThrottlePolicy {
    pub max_full_3d_summons_per_turn: u16,
    pub max_active_particle_emitters: u16,
    pub max_frame_cost_us: u32,
    pub max_concurrent_timelines: u16,
    pub micro_flash_threshold_turn_events: u16,
    pub batched_banner_threshold_turn_events: u16,
    pub min_storm_batch_count: u16,
    pub cluster_identical_tokens: bool,
}

impl Default for ClarityThrottlePolicy {
    fn default() -> Self {
        Self {
            max_full_3d_summons_per_turn: 3,
            max_active_particle_emitters: 256,
            max_frame_cost_us: 2000,
            max_concurrent_timelines: 12,
            micro_flash_threshold_turn_events: 6,
            batched_banner_threshold_turn_events: 14,
            min_storm_batch_count: 4,
            cluster_identical_tokens: true,
        }
    }
}

impl ClarityThrottlePolicy {
    pub fn validate(&self) -> Result<(), SummonFxError> {
        if self.max_frame_cost_us == 0 {
            return Err(SummonFxError::InvalidFrameBudget(self.max_frame_cost_us));
        }
        if self.max_active_particle_emitters == 0 {
            return Err(SummonFxError::InvalidEmitterBudget(
                self.max_active_particle_emitters,
            ));
        }
        if self.max_concurrent_timelines == 0 {
            return Err(SummonFxError::InvalidConcurrentTimelineBudget(
                self.max_concurrent_timelines,
            ));
        }
        Ok(())
    }

    /// Choose the initial `FxMode` for an incoming summon/spell request given current turn load.
    #[must_use]
    pub fn select_summon_mode(
        &self,
        archetype: CardArchetype,
        turn_event_index: u16,
        full_3d_used_this_turn: u16,
        active_cost_us: u32,
        active_emitters: u16,
    ) -> FxMode {
        let desired = match archetype {
            CardArchetype::Commander | CardArchetype::Planeswalker => {
                if full_3d_used_this_turn < self.max_full_3d_summons_per_turn {
                    FxMode::FullCinematic
                } else {
                    FxMode::StandardHologram
                }
            }
            CardArchetype::Creature | CardArchetype::ArtifactCurio => {
                if full_3d_used_this_turn < self.max_full_3d_summons_per_turn
                    && turn_event_index < self.micro_flash_threshold_turn_events
                {
                    FxMode::FullCinematic
                } else {
                    FxMode::StandardHologram
                }
            }
            CardArchetype::Instant | CardArchetype::Sorcery => FxMode::StandardHologram,
            CardArchetype::TokenCreature => FxMode::MicroFlash,
        };

        let mut mode = if turn_event_index >= self.batched_banner_threshold_turn_events {
            FxMode::BatchedBanner
        } else if turn_event_index >= self.micro_flash_threshold_turn_events {
            desired.min(FxMode::MicroFlash)
        } else {
            desired
        };

        // Ensure projected cost and emitter usage fit inside remaining budget.
        while mode != FxMode::BatchedBanner
            && (active_cost_us.saturating_add(mode.frame_cost_us()) > self.max_frame_cost_us
                || active_emitters.saturating_add(mode.emitter_cap())
                    > self.max_active_particle_emitters)
        {
            mode = mode.demote();
        }
        mode
    }
}

/// Canonical grouping key for clustering identical token creatures into a monolith badge.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TokenClusterKey {
    pub owner_seat: u8,
    pub card_name: String,
    pub stats: Option<PowerToughness>,
    pub keywords_signature: String,
}

impl TokenClusterKey {
    #[must_use]
    pub fn from_request(req: &SummonRequest) -> Self {
        let mut sorted = req.keywords.clone();
        sorted.sort();
        Self {
            owner_seat: req.owner_seat,
            card_name: req.card_name.clone(),
            stats: req.stats,
            keywords_signature: sorted.join(","),
        }
    }
}

/// Representative monolith state for a cluster of identical tokens on the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCluster {
    pub key: TokenClusterKey,
    pub representative_timeline_id: u64,
    pub count: u32,
    pub badge_label: String,
    pub visual_scale_permille: u16,
}

impl TokenCluster {
    #[must_use]
    pub fn new(key: TokenClusterKey, representative_timeline_id: u64, count: u32) -> Self {
        let visual_scale_permille = monolith_scale_for_count(count);
        Self {
            key,
            representative_timeline_id,
            count,
            badge_label: format!("x{count}"),
            visual_scale_permille,
        }
    }

    pub fn add_tokens(&mut self, delta: u32, representative_timeline_id: u64) {
        self.count = self.count.saturating_add(delta);
        self.representative_timeline_id = representative_timeline_id;
        self.badge_label = format!("x{}", self.count);
        self.visual_scale_permille = monolith_scale_for_count(self.count);
    }
}

/// Capped logarithmic monolith scale in permille so `x500` reads larger than `x1` without clutter.
#[must_use]
pub fn monolith_scale_for_count(count: u32) -> u16 {
    if count <= 1 {
        return 1000;
    }
    let bonus = ((count.ilog2() as u16) * 45).min(360);
    1000 + bonus
}

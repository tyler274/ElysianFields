//! CR 727 recursive subgame session stack (*Shahrazad* and nested subgames).
//!
//! Snapshots the parent [`GameState`] via deterministic JSON serialization before
//! entering each subgame, enforces a caller-configured `max_depth` guard, applies
//! CR 727.4 life loss on resolution, and returns parent library cards cleanly.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{GameState, ObjectId, PlayerId, TurnOrderError, ZoneContents, ZoneId, ZoneKind};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Life-loss penalty applied to each non-winning player when a subgame ends (CR 727.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubgameLossPenalty {
    /// Player loses half their current life total, rounded up (`(life + 1) / 2` for positive life).
    HalveLifeRoundedUp,
    /// Player loses a fixed non-negative amount of life.
    FixedLifeLoss(i32),
    /// No life penalty is applied.
    None,
}

/// Configuration used when starting a new nested subgame (CR 727.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameConfig {
    /// Maximum allowed nesting depth (fail-closed when reached).
    pub max_depth: usize,
    /// Starting life total for every player participating in the subgame.
    pub starting_life: i32,
    /// Life-loss penalty applied to losers when returning to the parent game.
    pub penalty: SubgameLossPenalty,
    /// Display name of the spell or effect that created this subgame.
    pub source_spell_name: String,
}

/// Suspended parent snapshot and active state for a single subgame layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameFrame {
    /// One-based nesting depth (`1` for the first subgame inside the main game).
    pub depth: usize,
    /// Name of the spell or effect that spawned this subgame frame.
    pub source_spell_name: String,
    /// Deterministic JSON snapshot of the suspended parent game state.
    pub parent_snapshot_json: String,
    /// Parent library card IDs temporarily moved into this subgame per player.
    pub parent_library_card_ids: BTreeMap<PlayerId, Vec<ObjectId>>,
    /// Live state of the currently executing subgame.
    pub active_subgame_state: GameState,
    /// Penalty applied to non-winners when this frame unwinds.
    pub penalty: SubgameLossPenalty,
}

/// Audit report emitted when a subgame finishes and unwinds back to its parent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameResolutionReport {
    /// Nesting depth of the subgame frame that resolved.
    pub resolved_depth: usize,
    /// Deduplicated losers in deterministic [`PlayerId`] order.
    pub losers: Vec<PlayerId>,
    /// Signed life delta applied to each loser in the restored parent game.
    pub life_deltas: BTreeMap<PlayerId, i32>,
    /// Total count of parent library cards restored across all players.
    pub returned_library_cards: usize,
}

/// Errors produced when entering or resolving a recursive subgame.
#[derive(Debug, Error)]
pub enum SubgameError {
    /// Entering another subgame would exceed the configured `max_depth`.
    #[error("subgame max depth exceeded: current depth {current_depth}, max depth {max_depth}")]
    MaxDepthExceeded {
        /// Current number of active nested subgames.
        current_depth: usize,
        /// Configured ceiling from [`SubgameConfig::max_depth`].
        max_depth: usize,
    },
    /// Attempted to resolve a subgame while no subgame frame is active.
    #[error("no active subgame to resolve")]
    NoActiveSubgame,
    /// Failed to serialize or deserialize a parent game snapshot.
    #[error("subgame snapshot serialization error: {0}")]
    Snapshot(#[from] serde_json::Error),
    /// Failed to initialize the subgame turn order.
    #[error("failed to initialize subgame state: {0}")]
    SubgameInit(#[from] TurnOrderError),
}

/// Stack of nested CR 727 subgame frames supporting full JSON snapshot round-trips.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SubgameSession {
    frames: Vec<SubgameFrame>,
}

impl SubgameSession {
    /// Creates an empty session with no active subgames.
    #[must_use]
    pub const fn new() -> Self {
        Self { frames: Vec::new() }
    }

    /// Returns the current nesting depth (`0` when in the main game).
    #[must_use]
    pub fn current_depth(&self) -> usize {
        self.frames.len()
    }

    /// Returns a shared reference to the active subgame state, if any.
    #[must_use]
    pub fn active_state(&self) -> Option<&GameState> {
        self.frames.last().map(|frame| &frame.active_subgame_state)
    }

    /// Returns a mutable reference to the active subgame state, if any.
    pub fn active_state_mut(&mut self) -> Option<&mut GameState> {
        self.frames
            .last_mut()
            .map(|frame| &mut frame.active_subgame_state)
    }

    /// Returns all currently suspended and active frames in bottom-to-top order.
    #[must_use]
    pub fn frames(&self) -> &[SubgameFrame] {
        &self.frames
    }

    /// Suspends `current_state` and pushes a fresh nested subgame frame.
    ///
    /// Fails closed with [`SubgameError::MaxDepthExceeded`] when `current_depth >= config.max_depth`.
    pub fn enter_subgame(
        &mut self,
        config: SubgameConfig,
        current_state: &GameState,
        player_libraries: BTreeMap<PlayerId, Vec<ObjectId>>,
    ) -> Result<(), SubgameError> {
        let current_depth = self.frames.len();
        if current_depth >= config.max_depth {
            return Err(SubgameError::MaxDepthExceeded {
                current_depth,
                max_depth: config.max_depth,
            });
        }

        let parent_snapshot_json = current_state.to_snapshot_json()?;
        let participants = subgame_participants(current_state);
        let mut active_subgame_state = GameState::new_game(current_state.format, participants)?;
        for player in active_subgame_state.players.values_mut() {
            player.life = config.starting_life;
        }

        let frame = SubgameFrame {
            depth: current_depth.saturating_add(1),
            source_spell_name: config.source_spell_name,
            parent_snapshot_json,
            parent_library_card_ids: player_libraries,
            active_subgame_state,
            penalty: config.penalty,
        };
        self.frames.push(frame);
        Ok(())
    }

    /// Pops the innermost subgame, restores its parent snapshot, applies CR 727.4
    /// penalties to `losers`, and returns parent library cards.
    pub fn resolve_current_subgame(
        &mut self,
        losers: &[PlayerId],
    ) -> Result<(GameState, SubgameResolutionReport), SubgameError> {
        let frame = self.frames.pop().ok_or(SubgameError::NoActiveSubgame)?;
        let mut parent = GameState::from_snapshot_json(&frame.parent_snapshot_json)?;

        let unique_losers: BTreeSet<PlayerId> = losers.iter().copied().collect();
        let mut life_deltas = BTreeMap::new();
        for &player_id in &unique_losers {
            if let Some(player) = parent.players.get_mut(&player_id) {
                let loss = compute_life_loss(player.life, frame.penalty);
                let new_life = player.life.saturating_sub(loss);
                let delta = new_life.saturating_sub(player.life);
                player.life = new_life;
                let _ = life_deltas.insert(player_id, delta);
            }
        }

        let returned_library_cards = restore_libraries(&mut parent, &frame.parent_library_card_ids);
        let report = SubgameResolutionReport {
            resolved_depth: frame.depth,
            losers: unique_losers.into_iter().collect(),
            life_deltas,
            returned_library_cards,
        };
        Ok((parent, report))
    }

    /// Serializes the entire nested subgame session to deterministic JSON.
    pub fn to_snapshot_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Restores a nested subgame session from JSON produced by [`Self::to_snapshot_json`].
    pub fn from_snapshot_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// Computes non-negative life lost under the configured CR 727.4 penalty.
#[must_use]
pub const fn compute_life_loss(current_life: i32, penalty: SubgameLossPenalty) -> i32 {
    match penalty {
        SubgameLossPenalty::HalveLifeRoundedUp => {
            if current_life > 0 {
                let wide = (current_life as i64).saturating_add(1) / 2;
                wide as i32
            } else {
                0
            }
        }
        SubgameLossPenalty::FixedLifeLoss(amount) => {
            if amount > 0 {
                amount
            } else {
                0
            }
        }
        SubgameLossPenalty::None => 0,
    }
}

fn subgame_participants(parent: &GameState) -> Vec<PlayerId> {
    let seats = parent.turn_order.seat_order();
    let active: Vec<PlayerId> = seats
        .iter()
        .copied()
        .filter(|&pid| !parent.turn_order.is_eliminated(pid))
        .collect();
    if active.is_empty() {
        seats.to_vec()
    } else {
        active
    }
}

fn restore_libraries(
    parent: &mut GameState,
    libraries: &BTreeMap<PlayerId, Vec<ObjectId>>,
) -> usize {
    let mut returned = 0usize;
    let mut next_zone_id = parent
        .zones
        .keys()
        .next_back()
        .map_or(1, |zone_id| zone_id.0.saturating_add(1));

    for (&player_id, cards) in libraries {
        let existing_zone_id = parent
            .zones
            .iter()
            .find(|(_, zone)| zone.kind() == ZoneKind::Library && zone.owner() == Some(player_id))
            .map(|(&zone_id, _)| zone_id);

        let zone_id = match existing_zone_id {
            Some(id) => id,
            None => {
                let id = ZoneId(next_zone_id);
                next_zone_id = next_zone_id.saturating_add(1);
                let _ = parent.zones.insert(
                    id,
                    ZoneContents::new(id, ZoneKind::Library, Some(player_id)),
                );
                id
            }
        };

        if let Some(zone) = parent.zones.get_mut(&zone_id) {
            for &card_id in cards {
                if !zone.contains(card_id) {
                    zone.push_top(card_id);
                }
                returned = returned.saturating_add(1);
            }
        }
    }

    returned
}

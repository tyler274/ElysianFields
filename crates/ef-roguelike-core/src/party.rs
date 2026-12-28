//! Solo and co-op expedition party state, shared squad HP, map voting, and
//! pooled blessing path counts.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::divergent::{Blessing, HsrPath, add_blessing_counts};
use crate::map::NodeId;
use crate::run::RoguelikeError;

/// Minimum seat count for a co-op expedition.
pub const MIN_COOP_SEATS: usize = 2;

/// Maximum seat count for a co-op expedition.
pub const MAX_COOP_SEATS: usize = 4;

/// Expedition participation mode (solo or 2-4 player co-op).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpeditionMode {
    /// Single-player run.
    Solo {
        /// The sole expedition player.
        player: PlayerId,
    },
    /// Shared co-op run with 2-4 seated players and one designated leader.
    CoOp {
        /// Ordered list of participating seats (`2..=4` unique players).
        seats: Vec<PlayerId>,
        /// Tie-breaking expedition leader (must be present in `seats`).
        leader: PlayerId,
    },
}

impl ExpeditionMode {
    /// Constructs a solo expedition mode.
    #[must_use]
    pub const fn solo(player: PlayerId) -> Self {
        Self::Solo { player }
    }

    /// Validates and constructs a co-op expedition mode (`2..=4` unique seats).
    pub fn co_op(seats: Vec<PlayerId>, leader: PlayerId) -> Result<Self, RoguelikeError> {
        if !(MIN_COOP_SEATS..=MAX_COOP_SEATS).contains(&seats.len()) {
            return Err(RoguelikeError::InvalidCoOpSeats(seats.len()));
        }
        let mut seen = BTreeSet::new();
        for &seat in &seats {
            if !seen.insert(seat) {
                return Err(RoguelikeError::DuplicateSeat(seat));
            }
        }
        if !seen.contains(&leader) {
            return Err(RoguelikeError::LeaderNotSeated(leader));
        }
        Ok(Self::CoOp { seats, leader })
    }

    /// Returns all seated player IDs.
    #[must_use]
    pub fn seats(&self) -> &[PlayerId] {
        match self {
            Self::Solo { player } => std::slice::from_ref(player),
            Self::CoOp { seats, .. } => seats.as_slice(),
        }
    }

    /// Returns the expedition leader (or the sole player in solo mode).
    #[must_use]
    pub const fn leader(&self) -> PlayerId {
        match self {
            Self::Solo { player } => *player,
            Self::CoOp { leader, .. } => *leader,
        }
    }

    /// Returns whether `player` is seated in this expedition.
    #[must_use]
    pub fn contains(&self, player: PlayerId) -> bool {
        self.seats().contains(&player)
    }
}

/// Shared expedition health pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquadHp {
    /// Remaining squad HP.
    pub current: u32,
    /// Maximum squad HP.
    pub max: u32,
}

impl SquadHp {
    /// Creates a full squad HP pool with positive `max`.
    pub fn new(max: u32) -> Result<Self, RoguelikeError> {
        if max == 0 {
            return Err(RoguelikeError::InvalidSquadHp(max));
        }
        Ok(Self { current: max, max })
    }

    /// Subtracts `amount` without underflowing below zero.
    pub fn apply_damage(&mut self, amount: u32) {
        self.current = self.current.saturating_sub(amount);
    }

    /// Restores `amount` up to `self.max`.
    pub fn heal(&mut self, amount: u32) {
        self.current = self.current.saturating_add(amount).min(self.max);
    }

    /// Returns whether the expedition has run out of HP.
    #[must_use]
    pub const fn is_defeated(&self) -> bool {
        self.current == 0
    }
}

/// Deterministic co-op map node vote tally.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapVoteTally {
    votes: BTreeMap<PlayerId, NodeId>,
}

impl MapVoteTally {
    /// Creates an empty vote tally.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            votes: BTreeMap::new(),
        }
    }

    /// Records or updates `player`'s vote for `node`.
    pub fn cast_vote(&mut self, player: PlayerId, node: NodeId) {
        self.votes.insert(player, node);
    }

    /// Validates that `player` is seated in `mode` before recording their vote.
    pub fn cast_vote_for_mode(
        &mut self,
        mode: &ExpeditionMode,
        player: PlayerId,
        node: NodeId,
    ) -> Result<(), RoguelikeError> {
        if !mode.contains(player) {
            return Err(RoguelikeError::PlayerNotInExpedition(player));
        }
        self.cast_vote(player, node);
        Ok(())
    }

    /// Returns the recorded votes map.
    #[must_use]
    pub const fn votes(&self) -> &BTreeMap<PlayerId, NodeId> {
        &self.votes
    }

    /// Clears all recorded votes.
    pub fn clear(&mut self) {
        self.votes.clear();
    }

    /// Resolves the winning node deterministically:
    ///
    /// 1. If a candidate has a strict majority (`count * 2 > total_votes`), it wins.
    /// 2. Otherwise, if a single candidate holds the highest vote count, it wins.
    /// 3. On a tie for highest vote count, the `leader`'s vote breaks the tie when
    ///    it is among the tied leaders.
    /// 4. If the leader did not vote for a tied leader, the lowest [`NodeId`] wins.
    #[must_use]
    pub fn resolve(&self, leader: PlayerId) -> Option<NodeId> {
        let total = self.votes.len();
        if total == 0 {
            return None;
        }

        let mut counts: BTreeMap<NodeId, usize> = BTreeMap::new();
        for &node in self.votes.values() {
            let entry = counts.entry(node).or_insert(0);
            *entry = entry.saturating_add(1);
        }

        if let Some((&majority_node, _)) = counts
            .iter()
            .find(|&(_, &count)| count.saturating_mul(2) > total)
        {
            return Some(majority_node);
        }

        let max_votes = counts.values().copied().max()?;
        let tied: Vec<NodeId> = counts
            .into_iter()
            .filter_map(|(node, count)| (count == max_votes).then_some(node))
            .collect();

        if tied.len() == 1 {
            return Some(tied[0]);
        }

        if let Some(&leader_vote) = self.votes.get(&leader)
            && tied.contains(&leader_vote)
        {
            return Some(leader_vote);
        }

        tied.first().copied()
    }

    /// Resolves the winning node using `mode`'s designated leader for tie-breaks.
    #[must_use]
    pub fn resolve_in_mode(&self, mode: &ExpeditionMode) -> Option<NodeId> {
        self.resolve(mode.leader())
    }
}

/// Pools weighted path blessing counts across every seated player so co-op
/// expeditions share equation activation through the same evaluator.
#[must_use]
pub fn pooled_path_counts(
    per_player: &BTreeMap<PlayerId, Vec<Blessing>>,
) -> BTreeMap<HsrPath, u32> {
    let mut pooled = BTreeMap::new();
    for blessings in per_player.values() {
        add_blessing_counts(&mut pooled, blessings);
    }
    pooled
}

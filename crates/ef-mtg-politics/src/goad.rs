//! CR 701.15 Goad tracking and combat attack-target filtering.

use std::collections::BTreeSet;

use ef_mtg_rules::{ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

/// Single active goad effect applied to a creature by a player (CR 701.15a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GoadEntry {
    /// Creature affected by the goad effect.
    pub target_creature: ObjectId,
    /// Player who goaded the creature.
    pub goaded_by: PlayerId,
    /// Player whose upcoming turn causes this goad entry to expire.
    pub expires_before_turn_of: PlayerId,
}

/// Tracks active goad designations across multiplayer combat rounds.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GoadTracker {
    entries: Vec<GoadEntry>,
}

impl GoadTracker {
    /// Creates an empty goad tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Goads `target_creature` on behalf of `goaded_by` until `expires_before_turn_of`'s next turn.
    ///
    /// Duplicate identical entries are ignored so repeated tracking remains idempotent.
    pub fn goad_creature(
        &mut self,
        target_creature: ObjectId,
        goaded_by: PlayerId,
        expires_before_turn_of: PlayerId,
    ) {
        let entry = GoadEntry {
            target_creature,
            goaded_by,
            expires_before_turn_of,
        };
        if !self.entries.contains(&entry) {
            self.entries.push(entry);
        }
    }

    /// Returns all currently active goad entries in insertion order.
    #[must_use]
    pub fn entries(&self) -> &[GoadEntry] {
        &self.entries
    }

    /// Returns all active goad entries targeting `creature`.
    #[must_use]
    pub fn entries_for(&self, creature: ObjectId) -> Vec<GoadEntry> {
        self.entries
            .iter()
            .copied()
            .filter(|entry| entry.target_creature == creature)
            .collect()
    }

    /// Returns the deterministic set of players who have currently goaded `creature`.
    #[must_use]
    pub fn goaders_of(&self, creature: ObjectId) -> BTreeSet<PlayerId> {
        self.entries
            .iter()
            .filter(|entry| entry.target_creature == creature)
            .map(|entry| entry.goaded_by)
            .collect()
    }

    /// Returns `true` when `creature` is goaded by at least one player other than `controller`.
    ///
    /// Per CR 701.15b, a goaded creature attacks each combat if able.
    #[must_use]
    pub fn must_attack(&self, creature: ObjectId, controller: PlayerId) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.target_creature == creature && entry.goaded_by != controller)
    }

    /// Computes valid defending-player attack targets for `creature` (CR 701.15b).
    ///
    /// Excludes all players who goaded `creature` whenever at least one active
    /// non-goader opponent remains. If every remaining active opponent has goaded
    /// the creature, falls back to allowing those goader(s).
    #[must_use]
    pub fn valid_attack_targets(
        &self,
        creature: ObjectId,
        attacker_controller: PlayerId,
        active_opponents: &[PlayerId],
    ) -> Vec<PlayerId> {
        let mut eligible = Vec::new();
        let mut seen = BTreeSet::new();
        for &opponent in active_opponents {
            if opponent != attacker_controller && seen.insert(opponent) {
                eligible.push(opponent);
            }
        }

        let active_goaders: BTreeSet<PlayerId> = self
            .entries
            .iter()
            .filter(|entry| {
                entry.target_creature == creature && entry.goaded_by != attacker_controller
            })
            .map(|entry| entry.goaded_by)
            .collect();

        if active_goaders.is_empty() {
            return eligible;
        }

        let non_goaders: Vec<PlayerId> = eligible
            .iter()
            .copied()
            .filter(|opponent| !active_goaders.contains(opponent))
            .collect();

        if non_goaders.is_empty() {
            eligible
        } else {
            non_goaders
        }
    }

    /// Expires all goad entries whose duration ends before `player`'s turn begins.
    pub fn expire_for_turn(&mut self, player: PlayerId) {
        self.entries
            .retain(|entry| entry.expires_before_turn_of != player);
    }
}

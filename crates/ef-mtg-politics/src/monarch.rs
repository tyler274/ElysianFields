//! CR 724 Monarch and CR 725 Initiative / Undercity state tracking.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Tracks the player who currently holds the Monarch designation (CR 724).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MonarchState {
    /// Current monarch, if any player has claimed the crown.
    pub holder: Option<PlayerId>,
}

impl MonarchState {
    /// Creates an unclaimed Monarch state.
    #[must_use]
    pub const fn new() -> Self {
        Self { holder: None }
    }

    /// Assigns the Monarch designation to `player` (CR 724.1).
    pub fn claim(&mut self, player: PlayerId) {
        self.holder = Some(player);
    }

    /// Clears the Monarch designation.
    pub fn clear(&mut self) {
        self.holder = None;
    }

    /// Transfers the crown when `attacker` deals combat damage to `defender` (CR 724.2).
    ///
    /// Returns `true` if the Monarch designation changed hands.
    pub fn steal_on_combat_damage(&mut self, attacker: PlayerId, defender: PlayerId) -> bool {
        if self.holder == Some(defender) && attacker != defender {
            self.holder = Some(attacker);
            true
        } else {
            false
        }
    }

    /// Returns `true` when `player` triggers the Monarch end-step card draw (CR 724.2).
    #[must_use]
    pub fn draws_on_end_step(&self, player: PlayerId) -> bool {
        self.holder == Some(player)
    }
}

/// Rooms in the Undercity dungeon introduced by the Initiative (CR 725).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UndercityRoom {
    /// Entry room: search library for a basic land, reveal, put into hand, shuffle.
    SecretEntrance,
    /// Tier 2 left: put two +1/+1 counters on target creature.
    Forge,
    /// Tier 2 right: scry 2.
    LostWell,
    /// Tier 3 left: target player loses 5 life.
    Trap,
    /// Tier 3 center: goad target creature.
    Arena,
    /// Tier 3 right: create a Treasure token.
    Stash,
    /// Tier 4 left: draw a card.
    Archives,
    /// Tier 4 right: create a 4/1 Skeleton token with menace.
    Catacombs,
    /// Final room: reveal top ten cards, put a creature onto the battlefield with counters.
    ThroneOfTheDeadThree,
}

impl UndercityRoom {
    /// Returns the legal outgoing rooms from `self` in the Undercity graph.
    #[must_use]
    pub const fn next_rooms(self) -> &'static [Self] {
        match self {
            Self::SecretEntrance => &[Self::Forge, Self::LostWell],
            Self::Forge => &[Self::Trap, Self::Arena],
            Self::LostWell => &[Self::Arena, Self::Stash],
            Self::Trap => &[Self::Archives],
            Self::Arena => &[Self::Archives, Self::Catacombs],
            Self::Stash => &[Self::Catacombs],
            Self::Archives | Self::Catacombs => &[Self::ThroneOfTheDeadThree],
            Self::ThroneOfTheDeadThree => &[],
        }
    }

    /// Returns the canonical default next room when progressing without an explicit branch choice.
    #[must_use]
    pub const fn default_next(self) -> Option<Self> {
        match self.next_rooms() {
            [first, ..] => Some(*first),
            [] => None,
        }
    }

    /// Returns `true` if `self` is the final room of the Undercity.
    #[must_use]
    pub const fn is_final(self) -> bool {
        matches!(self, Self::ThroneOfTheDeadThree)
    }
}

/// Errors produced when manually choosing an Undercity room transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InitiativeError {
    /// Requested destination room is not adjacent to the player's current room.
    #[error("cannot advance in the Undercity from {from:?} to {to:?}")]
    InvalidTransition {
        /// Player's current room (or `SecretEntrance` when restarting).
        from: UndercityRoom,
        /// Requested destination room.
        to: UndercityRoom,
    },
    /// Player starting or restarting the Undercity must enter `SecretEntrance`.
    #[error("entering the Undercity must start at SecretEntrance, got {requested:?}")]
    MustStartAtEntrance {
        /// Invalid starting room requested.
        requested: UndercityRoom,
    },
}

/// Tracks the Initiative holder and each player's current Undercity room (CR 725).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct InitiativeState {
    /// Player who currently has the Initiative, if any.
    pub holder: Option<PlayerId>,
    /// Per-player room position inside the Undercity dungeon.
    pub undercity_room: BTreeMap<PlayerId, UndercityRoom>,
}

impl InitiativeState {
    /// Creates an unclaimed Initiative state with no dungeon progress.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            holder: None,
            undercity_room: BTreeMap::new(),
        }
    }

    /// Grants the Initiative to `player` and immediately ventures into the Undercity (CR 725.2).
    pub fn take_initiative(&mut self, player: PlayerId) -> UndercityRoom {
        self.holder = Some(player);
        self.venture_into_undercity(player)
    }

    /// Transfers the Initiative when `attacker` deals combat damage to `defender` (CR 725.2).
    ///
    /// When ownership changes, `attacker` immediately ventures into the Undercity and the
    /// newly entered room is returned.
    pub fn steal_on_combat_damage(
        &mut self,
        attacker: PlayerId,
        defender: PlayerId,
    ) -> Option<UndercityRoom> {
        if self.holder == Some(defender) && attacker != defender {
            Some(self.take_initiative(attacker))
        } else {
            None
        }
    }

    /// Advances `player` one room deeper into the Undercity using the canonical branch.
    ///
    /// Players not yet in the dungeon - or who already reached `ThroneOfTheDeadThree` - enter
    /// `SecretEntrance`.
    pub fn venture_into_undercity(&mut self, player: PlayerId) -> UndercityRoom {
        let next = match self.undercity_room.get(&player).copied() {
            Some(current) => current
                .default_next()
                .unwrap_or(UndercityRoom::SecretEntrance),
            None => UndercityRoom::SecretEntrance,
        };
        let _ = self.undercity_room.insert(player, next);
        next
    }

    /// Advances `player` to an explicitly chosen adjacent room in the Undercity.
    pub fn venture_to(
        &mut self,
        player: PlayerId,
        target: UndercityRoom,
    ) -> Result<UndercityRoom, InitiativeError> {
        match self.undercity_room.get(&player).copied() {
            None | Some(UndercityRoom::ThroneOfTheDeadThree) => {
                if target != UndercityRoom::SecretEntrance {
                    return Err(InitiativeError::MustStartAtEntrance { requested: target });
                }
            }
            Some(current) => {
                if !current.next_rooms().contains(&target) {
                    return Err(InitiativeError::InvalidTransition {
                        from: current,
                        to: target,
                    });
                }
            }
        }
        let _ = self.undercity_room.insert(player, target);
        Ok(target)
    }

    /// Returns `player`'s current Undercity room, if they have entered the dungeon.
    #[must_use]
    pub fn current_room(&self, player: PlayerId) -> Option<UndercityRoom> {
        self.undercity_room.get(&player).copied()
    }
}

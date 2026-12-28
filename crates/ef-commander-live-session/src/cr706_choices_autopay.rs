//! Live-session hooks exposing CR 706 die-roll overrides, choice-amount queues,
//! mana auto-payment policy, CR 730 day/night state, and read-only state queries
//! directly over [`CommanderLiveSession`]'s authoritative [`ef_mtg_rules::state::GameState`].

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::mana::ManaAutoPaymentPolicy;
use ef_mtg_rules::random_and_choices::DayNightState;
use serde::{Deserialize, Serialize};

use crate::session::CommanderLiveSession;

/// Serializable parity snapshot of CR 706 queues, mana policy, and read-only
/// state queries captured from a live [`CommanderLiveSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cr706SessionSnapshot {
    /// Active mana auto-payment policy (`Auto` or `Manual`).
    pub mana_auto_payment: ManaAutoPaymentPolicy,
    /// Number of queued die-roll overrides remaining.
    pub die_rolls_queued: usize,
    /// Total die rolls / coin flips executed so far.
    pub die_rolls_made: u64,
    /// Number of queued numeric choice amounts remaining.
    pub choice_amounts_queued: usize,
    /// Total numeric choice amounts consumed so far.
    pub choice_amounts_consumed: u64,
    /// Global CR 730 day/night state.
    pub day_night: DayNightState,
    /// Object IDs in the queried slice currently marked attacking.
    pub attacking_objects: BTreeSet<ObjectId>,
    /// Player IDs in the queried slice recorded as winning (CR 104.2).
    pub won_players: BTreeSet<PlayerId>,
    /// Command-zone emblem counts per queried player (CR 114).
    pub emblem_counts: BTreeMap<PlayerId, usize>,
    /// Current Undercity dungeon room per queried player (CR 725).
    pub dungeon_rooms: BTreeMap<PlayerId, RulesUndercityRoom>,
}

impl CommanderLiveSession {
    /// Enqueues a single CR 706.2 die-roll or coin-flip override on the live game.
    pub fn set_die_roll_override(&mut self, value: u32) -> bool {
        self.engine_mut()
            .state
            .game
            .die_rolls
            .set_die_roll_result(value)
    }

    /// Rolls a six-sided die (`1..=6`) using queued overrides or seeded fallback.
    pub fn roll_d6(&mut self) -> u32 {
        self.engine_mut().state.game.die_rolls.roll_d6()
    }

    /// Rolls a twenty-sided die (`1..=20`) using queued overrides or seeded fallback.
    pub fn roll_d20(&mut self) -> u32 {
        self.engine_mut().state.game.die_rolls.roll_d20()
    }

    /// Flips a coin (CR 705) using queued overrides or seeded fallback.
    pub fn flip_coin(&mut self) -> bool {
        self.engine_mut().state.game.die_rolls.flip_coin()
    }

    /// Enqueues a numeric choice amount (X-costs, distributed damage/counters, etc.).
    pub fn queue_choice_amount(&mut self, amount: u32) -> bool {
        self.engine_mut()
            .state
            .game
            .choice_amounts
            .set_choice_amount(amount)
    }

    /// Consumes and returns the next queued numeric choice amount, if any.
    pub fn take_choice_amount(&mut self) -> Option<u32> {
        self.engine_mut()
            .state
            .game
            .choice_amounts
            .take_choice_amount()
    }

    /// Switches the session's mana spending policy to `Manual`.
    pub fn disable_mana_auto_payment(&mut self) {
        self.engine_mut().state.game.disable_mana_auto_payment();
    }

    /// Switches the session's mana spending policy back to `Auto`.
    pub fn enable_mana_auto_payment(&mut self) {
        self.engine_mut().state.game.enable_mana_auto_payment();
    }

    /// Returns the currently active mana auto-payment policy.
    #[must_use]
    pub fn mana_auto_payment_policy(&self) -> ManaAutoPaymentPolicy {
        self.engine().state.game.mana_auto_payment_policy()
    }

    /// Returns `true` if `object_id` is currently declared as attacking.
    #[must_use]
    pub fn is_object_attacking(&self, object_id: ObjectId) -> bool {
        self.engine().state.game.is_attacking(object_id)
    }

    /// Returns `true` if `player` has been recorded as winning the game (CR 104.2).
    #[must_use]
    pub fn has_player_won(&self, player: PlayerId) -> bool {
        self.engine().state.game.has_won_game(player)
    }

    /// Returns the number of command-zone emblems controlled by `player` (CR 114).
    #[must_use]
    pub fn player_emblem_count(&self, player: PlayerId) -> usize {
        self.engine().state.game.emblem_count(player)
    }

    /// Returns the current global CR 730 day/night designation.
    #[must_use]
    pub fn day_night_state(&self) -> DayNightState {
        self.engine().state.game.day_night_state()
    }

    /// Updates the global CR 730 day/night designation.
    pub fn set_day_night_state(&mut self, state: DayNightState) {
        self.engine_mut().state.game.set_day_night_state(state);
    }

    /// Returns the current Undercity dungeon room occupied by `player`, if any (CR 725).
    #[must_use]
    pub fn player_dungeon_room(&self, player: PlayerId) -> Option<RulesUndercityRoom> {
        self.engine().state.game.current_dungeon_room(player)
    }

    /// Captures a deterministic snapshot of CR 706 queues, mana policy, and read-only queries.
    #[must_use]
    pub fn cr706_session_snapshot(
        &self,
        players: &[PlayerId],
        objects: &[ObjectId],
    ) -> Cr706SessionSnapshot {
        let game = &self.engine().state.game;
        let attacking_objects = objects
            .iter()
            .copied()
            .filter(|&oid| game.is_attacking(oid))
            .collect();
        let won_players = players
            .iter()
            .copied()
            .filter(|&pid| game.has_won_game(pid))
            .collect();
        let mut emblem_counts = BTreeMap::new();
        let mut dungeon_rooms = BTreeMap::new();
        for &pid in players {
            let count = game.emblem_count(pid);
            if count > 0 {
                let _ = emblem_counts.insert(pid, count);
            }
            if let Some(room) = game.current_dungeon_room(pid) {
                let _ = dungeon_rooms.insert(pid, room);
            }
        }
        Cr706SessionSnapshot {
            mana_auto_payment: game.mana_auto_payment_policy(),
            die_rolls_queued: game.die_rolls.queued_len(),
            die_rolls_made: game.die_rolls.rolls_made(),
            choice_amounts_queued: game.choice_amounts.queued_len(),
            choice_amounts_consumed: game.choice_amounts.choices_consumed(),
            day_night: game.day_night_state(),
            attacking_objects,
            won_players,
            emblem_counts,
            dungeon_rooms,
        }
    }
}

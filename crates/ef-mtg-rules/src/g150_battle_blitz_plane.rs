//! Clean-room rules extensions for Wave G150.3:
//! - Battles / Sieges (CR 310): protector assignment, combat/spell defense loss,
//!   defeat-at-0 exile, and transformed backside cast readiness.
//! - Blitz (CR 702.152): haste marker, delayed end-step sacrifice triggers, and
//!   dies-draw-a-card triggers (including removal before end step).
//! - Max Speed / Start Your Engines (CR 702.179): speed `1..=4`, once-per-turn
//!   opponent-life-loss increment, and Max Speed unlock checks.
//! - Planechase planar deck & chaos die (CR 901): planar deck rotation,
//!   Planeswalk / Chaos / Blank die faces, scripted overrides, and static/chaos hooks.
//! - Ordered library harness & batched rollback scopes: deterministic top/bottom
//!   library assertions with explicit mismatch diagnostics and nested atomic rewind.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::extended_mechanics::BlitzedMarker;
use crate::ids::{CardDefId, ObjectId, PlayerId};
use crate::planeswalker::{BattleDamageOutcome, BattleError, BattleState};

/// Minimum speed value after Start Your Engines activates.
pub const MIN_SPEED: u8 = 1;
/// Maximum speed value unlocking Max Speed abilities.
pub const MAX_SPEED: u8 = 4;

// ---------------------------------------------------------------------------
// 1. Battles / Sieges (CR 310)
// ---------------------------------------------------------------------------

/// Typed lifecycle errors for Siege Battles (CR 310).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BattleLifecycleError {
    /// Core CR 310.11a protector invariant violation.
    #[error(transparent)]
    Core(#[from] BattleError),
    /// Referenced Battle object is not registered.
    #[error("unknown battle object {0}")]
    UnknownBattle(ObjectId),
    /// Battle object was already registered.
    #[error("duplicate battle object {0}")]
    DuplicateBattle(ObjectId),
    /// A Battle's own protector may not attack it (CR 310.8a).
    #[error("protector {protector} cannot attack battle {object_id}")]
    ProtectorCannotAttack {
        object_id: ObjectId,
        protector: PlayerId,
    },
    /// Attempted to damage or modify a Battle that has already been exiled on defeat.
    #[error("battle {0} already exiled upon defeat")]
    AlreadyExiled(ObjectId),
    /// Attempted to cast the transformed backside before the Battle was defeated.
    #[error("battle {object_id} is not defeated (remaining defense: {remaining_defense})")]
    NotDefeated {
        object_id: ObjectId,
        remaining_defense: u32,
    },
    /// Attempted to cast a defeated Battle's transformed backside more than once.
    #[error("battle {0} transformed backside already cast")]
    BackFaceAlreadyCast(ObjectId),
}

/// Complete tracked entry for a Siege Battle permanent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiegeBattleEntry {
    /// Core CR 310 state (object ID, controller, protector, defense, flip flag).
    pub state: BattleState,
    /// Front face card name.
    pub front_face_name: String,
    /// Transformed back face card name cast on defeat.
    pub back_face_name: String,
    /// True after defeat-at-0 exiles the Battle from the battlefield.
    pub exiled_on_defeat: bool,
    /// True after the transformed backside has been cast from exile.
    pub back_face_cast: bool,
    /// Cumulative combat damage dealt to this Battle.
    pub combat_damage_taken: u32,
    /// Cumulative non-combat (spell/ability) damage dealt to this Battle.
    pub noncombat_damage_taken: u32,
}

/// Outcome emitted when casting a defeated Battle's transformed backside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleFlipCastOutcome {
    pub object_id: ObjectId,
    pub controller: PlayerId,
    pub back_face_name: String,
    pub exiled_from_battlefield: bool,
}

/// Registry tracking active and defeated Siege Battles with full CR 310 lifecycle checks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleRegistry {
    battles: BTreeMap<ObjectId, SiegeBattleEntry>,
}

impl BattleRegistry {
    /// Creates an empty Battle registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a Siege Battle (CR 310.11a), rejecting duplicate IDs or `protector == controller`.
    pub fn register_siege(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        protector: PlayerId,
        starting_defense: u32,
        front_face_name: impl Into<String>,
        back_face_name: impl Into<String>,
    ) -> Result<&SiegeBattleEntry, BattleLifecycleError> {
        if self.battles.contains_key(&object_id) {
            return Err(BattleLifecycleError::DuplicateBattle(object_id));
        }
        let state = BattleState::new_siege(object_id, controller, protector, starting_defense)?;
        let exiled_on_defeat = state.defeated();
        let entry = SiegeBattleEntry {
            state,
            front_face_name: front_face_name.into(),
            back_face_name: back_face_name.into(),
            exiled_on_defeat,
            back_face_cast: false,
            combat_damage_taken: 0,
            noncombat_damage_taken: 0,
        };
        let _ = self.battles.insert(object_id, entry);
        self.battles
            .get(&object_id)
            .ok_or(BattleLifecycleError::UnknownBattle(object_id))
    }

    /// Looks up a registered Siege Battle by object ID.
    #[must_use]
    pub fn get(&self, object_id: ObjectId) -> Option<&SiegeBattleEntry> {
        self.battles.get(&object_id)
    }

    /// Number of registered Battles (active and defeated).
    #[must_use]
    pub fn len(&self) -> usize {
        self.battles.len()
    }

    /// Returns true if no Battles are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.battles.is_empty()
    }

    /// Validates and reassigns the Siege protector (CR 310.11a).
    pub fn change_protector(
        &mut self,
        object_id: ObjectId,
        new_protector: PlayerId,
    ) -> Result<(), BattleLifecycleError> {
        let entry = self
            .battles
            .get_mut(&object_id)
            .ok_or(BattleLifecycleError::UnknownBattle(object_id))?;
        if entry.exiled_on_defeat {
            return Err(BattleLifecycleError::AlreadyExiled(object_id));
        }
        entry.state.change_protector(new_protector)?;
        Ok(())
    }

    /// Deals combat damage from `attacker_controller` to a Siege Battle (CR 310.8a & CR 310.6).
    /// Defeating the Battle at 0 defense marks it exiled and ready to cast transformed.
    pub fn apply_combat_damage(
        &mut self,
        object_id: ObjectId,
        attacker_controller: PlayerId,
        damage: u32,
    ) -> Result<BattleDamageOutcome, BattleLifecycleError> {
        let entry = self
            .battles
            .get_mut(&object_id)
            .ok_or(BattleLifecycleError::UnknownBattle(object_id))?;
        if entry.exiled_on_defeat {
            return Err(BattleLifecycleError::AlreadyExiled(object_id));
        }
        if attacker_controller == entry.state.protector {
            return Err(BattleLifecycleError::ProtectorCannotAttack {
                object_id,
                protector: attacker_controller,
            });
        }
        entry.combat_damage_taken = entry.combat_damage_taken.saturating_add(damage);
        let outcome = entry.state.apply_damage(damage);
        if outcome.triggered_flip_cast {
            entry.exiled_on_defeat = true;
        }
        Ok(outcome)
    }

    /// Deals non-combat (spell/ability) damage to a Siege Battle (CR 310.6).
    /// Defeating the Battle at 0 defense marks it exiled and ready to cast transformed.
    pub fn apply_noncombat_damage(
        &mut self,
        object_id: ObjectId,
        damage: u32,
    ) -> Result<BattleDamageOutcome, BattleLifecycleError> {
        let entry = self
            .battles
            .get_mut(&object_id)
            .ok_or(BattleLifecycleError::UnknownBattle(object_id))?;
        if entry.exiled_on_defeat {
            return Err(BattleLifecycleError::AlreadyExiled(object_id));
        }
        entry.noncombat_damage_taken = entry.noncombat_damage_taken.saturating_add(damage);
        let outcome = entry.state.apply_damage(damage);
        if outcome.triggered_flip_cast {
            entry.exiled_on_defeat = true;
        }
        Ok(outcome)
    }

    /// Casts the defeated Battle's transformed backside from exile (CR 310.11b).
    pub fn cast_transformed_backside(
        &mut self,
        object_id: ObjectId,
    ) -> Result<BattleFlipCastOutcome, BattleLifecycleError> {
        let entry = self
            .battles
            .get_mut(&object_id)
            .ok_or(BattleLifecycleError::UnknownBattle(object_id))?;
        if entry.back_face_cast {
            return Err(BattleLifecycleError::BackFaceAlreadyCast(object_id));
        }
        if !entry.state.defeated() {
            return Err(BattleLifecycleError::NotDefeated {
                object_id,
                remaining_defense: entry.state.defense_counters,
            });
        }
        entry.exiled_on_defeat = true;
        entry.back_face_cast = true;
        entry.state.back_face_ready_to_cast = false;
        Ok(BattleFlipCastOutcome {
            object_id,
            controller: entry.state.controller,
            back_face_name: entry.back_face_name.clone(),
            exiled_from_battlefield: true,
        })
    }
}

// ---------------------------------------------------------------------------
// 2. Blitz (CR 702.152)
// ---------------------------------------------------------------------------

/// Typed errors emitted by Blitz tracking.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BlitzError {
    /// Permanent is already tracked as blitzed.
    #[error("permanent {0} is already registered as blitzed")]
    DuplicateBlitzedPermanent(ObjectId),
    /// Permanent is not registered as blitzed.
    #[error("permanent {0} is not registered as blitzed")]
    UnknownBlitzedPermanent(ObjectId),
}

/// Active blitzed permanent state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlitzedEntry {
    pub object_id: ObjectId,
    pub marker: BlitzedMarker,
    pub haste_granted: bool,
    pub turn_cast: u32,
    pub resolved_off_battlefield: bool,
    pub draw_triggered: bool,
}

/// Outcome returned when processing delayed end-step Blitz sacrifices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlitzEndStepOutcome {
    pub active_player: PlayerId,
    pub turn: u32,
    pub sacrificed_ids: Vec<ObjectId>,
    pub draw_triggers: Vec<PlayerId>,
}

/// Outcome returned when a blitzed permanent dies (combat, removal, or end-step sacrifice).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlitzDeathOutcome {
    pub object_id: ObjectId,
    pub controller: PlayerId,
    pub draw_card_triggered: bool,
}

/// Tracks CR 702.152 Blitz permanents, haste grants, end-step sacrifices, and death draws.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlitzTracker {
    entries: BTreeMap<ObjectId, BlitzedEntry>,
}

impl BlitzTracker {
    /// Creates an empty Blitz tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a permanent cast via its Blitz cost (grants haste, end-step sac, death draw).
    pub fn register_blitzed(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        turn_cast: u32,
    ) -> Result<&BlitzedEntry, BlitzError> {
        if self.entries.contains_key(&object_id) {
            return Err(BlitzError::DuplicateBlitzedPermanent(object_id));
        }
        let entry = BlitzedEntry {
            object_id,
            marker: BlitzedMarker::new(controller),
            haste_granted: true,
            turn_cast,
            resolved_off_battlefield: false,
            draw_triggered: false,
        };
        let _ = self.entries.insert(object_id, entry);
        self.entries
            .get(&object_id)
            .ok_or(BlitzError::UnknownBlitzedPermanent(object_id))
    }

    /// Returns whether `object_id` currently has haste granted by Blitz.
    #[must_use]
    pub fn has_haste(&self, object_id: ObjectId) -> bool {
        self.entries
            .get(&object_id)
            .is_some_and(|e| e.haste_granted && !e.resolved_off_battlefield)
    }

    /// Looks up a tracked blitzed entry.
    #[must_use]
    pub fn get(&self, object_id: ObjectId) -> Option<&BlitzedEntry> {
        self.entries.get(&object_id)
    }

    /// Count of blitzed permanents still on the battlefield awaiting sacrifice or death.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.entries
            .values()
            .filter(|e| !e.resolved_off_battlefield)
            .count()
    }

    /// Fires delayed end-step sacrifices for `active_player`'s living blitzed permanents.
    /// Each sacrificed permanent queues a draw-a-card trigger for its controller.
    pub fn resolve_end_step_sacrifices(
        &mut self,
        active_player: PlayerId,
        turn: u32,
    ) -> BlitzEndStepOutcome {
        let mut sacrificed_ids = Vec::new();
        let mut draw_triggers = Vec::new();

        for entry in self.entries.values_mut() {
            if entry.resolved_off_battlefield
                || entry.marker.controller != active_player
                || !entry.marker.sacrifice_at_end_step
            {
                continue;
            }
            entry.resolved_off_battlefield = true;
            entry.haste_granted = false;
            sacrificed_ids.push(entry.object_id);
            if entry.marker.draw_on_death && !entry.draw_triggered {
                entry.draw_triggered = true;
                draw_triggers.push(entry.marker.controller);
            }
        }

        BlitzEndStepOutcome {
            active_player,
            turn,
            sacrificed_ids,
            draw_triggers,
        }
    }

    /// Records a blitzed permanent dying before the end step, firing its dies-draw trigger once.
    pub fn record_permanent_dies(
        &mut self,
        object_id: ObjectId,
    ) -> Result<BlitzDeathOutcome, BlitzError> {
        let entry = self
            .entries
            .get_mut(&object_id)
            .ok_or(BlitzError::UnknownBlitzedPermanent(object_id))?;
        let draw_card_triggered =
            !entry.resolved_off_battlefield && entry.marker.draw_on_death && !entry.draw_triggered;
        entry.resolved_off_battlefield = true;
        entry.haste_granted = false;
        if draw_card_triggered {
            entry.draw_triggered = true;
        }
        Ok(BlitzDeathOutcome {
            object_id,
            controller: entry.marker.controller,
            draw_card_triggered,
        })
    }

    /// Records a blitzed permanent leaving the battlefield via exile/bounce (no dies-draw trigger).
    pub fn record_left_battlefield_non_death(
        &mut self,
        object_id: ObjectId,
    ) -> Result<(), BlitzError> {
        let entry = self
            .entries
            .get_mut(&object_id)
            .ok_or(BlitzError::UnknownBlitzedPermanent(object_id))?;
        entry.resolved_off_battlefield = true;
        entry.haste_granted = false;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 3. Max Speed / Start Your Engines! (CR 702.179)
// ---------------------------------------------------------------------------

/// Typed errors emitted by Speed tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SpeedError {
    /// Player has not started their engines yet (no speed value).
    #[error("player {0} has not started engines")]
    NotStarted(PlayerId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct PlayerSpeedState {
    speed: u8,
    last_increment_turn: Option<u32>,
}

/// Outcome returned when attempting to increment a player's speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedUpdateOutcome {
    pub player: PlayerId,
    pub previous: u8,
    pub current: u8,
    pub incremented: bool,
    pub reached_max_speed: bool,
    pub already_triggered_this_turn: bool,
}

/// Tracks CR 702.179 Start Your Engines / Max Speed (`1..=4`) with once-per-turn gating.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedTracker {
    players: BTreeMap<PlayerId, PlayerSpeedState>,
}

impl SpeedTracker {
    /// Creates an empty speed tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Initializes `player`'s speed to `MIN_SPEED` (`1`). Idempotent if already started.
    pub fn start_your_engines(&mut self, player: PlayerId) -> u8 {
        let entry = self.players.entry(player).or_insert(PlayerSpeedState {
            speed: MIN_SPEED,
            last_increment_turn: None,
        });
        entry.speed
    }

    /// Returns `player`'s current speed, or `None` if engines have not started.
    #[must_use]
    pub fn speed_of(&self, player: PlayerId) -> Option<u8> {
        self.players.get(&player).map(|s| s.speed)
    }

    /// Returns `true` when `player` has reached `MAX_SPEED` (`4`).
    #[must_use]
    pub fn has_max_speed(&self, player: PlayerId) -> bool {
        self.speed_of(player) == Some(MAX_SPEED)
    }

    /// Returns `true` when `player`'s current speed meets or exceeds `threshold`.
    #[must_use]
    pub fn meets_threshold(&self, player: PlayerId, threshold: u8) -> bool {
        self.speed_of(player).is_some_and(|s| s >= threshold)
    }

    /// Records opponent life loss on `turn` during `player`'s turn, increasing speed
    /// by `+1` at most once per turn up to `MAX_SPEED` (`4`).
    pub fn record_opponent_life_loss(
        &mut self,
        player: PlayerId,
        turn: u32,
        life_lost: u32,
    ) -> Result<SpeedUpdateOutcome, SpeedError> {
        let state = self
            .players
            .get_mut(&player)
            .ok_or(SpeedError::NotStarted(player))?;
        let previous = state.speed;

        if life_lost == 0 {
            return Ok(SpeedUpdateOutcome {
                player,
                previous,
                current: previous,
                incremented: false,
                reached_max_speed: previous == MAX_SPEED,
                already_triggered_this_turn: state.last_increment_turn == Some(turn),
            });
        }

        if state.last_increment_turn == Some(turn) {
            return Ok(SpeedUpdateOutcome {
                player,
                previous,
                current: previous,
                incremented: false,
                reached_max_speed: previous == MAX_SPEED,
                already_triggered_this_turn: true,
            });
        }

        if state.speed < MAX_SPEED {
            state.speed = state.speed.saturating_add(1).min(MAX_SPEED);
            state.last_increment_turn = Some(turn);
        }

        Ok(SpeedUpdateOutcome {
            player,
            previous,
            current: state.speed,
            incremented: state.speed > previous,
            reached_max_speed: state.speed == MAX_SPEED,
            already_triggered_this_turn: false,
        })
    }

    /// Clears the per-turn trigger marker for `player` (e.g., manual turn-boundary hook).
    pub fn reset_turn_trigger(&mut self, player: PlayerId) {
        if let Some(state) = self.players.get_mut(&player) {
            state.last_increment_turn = None;
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Planechase Planar Deck & Chaos Die (CR 901)
// ---------------------------------------------------------------------------

/// Specification for a Planechase plane or phenomenon card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneCardSpec {
    pub name: String,
    pub static_effect_id: String,
    pub chaos_trigger_id: String,
    pub is_phenomenon: bool,
}

impl PlaneCardSpec {
    /// Creates a standard Plane card specification.
    #[must_use]
    pub fn new_plane(
        name: impl Into<String>,
        static_effect_id: impl Into<String>,
        chaos_trigger_id: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            static_effect_id: static_effect_id.into(),
            chaos_trigger_id: chaos_trigger_id.into(),
            is_phenomenon: false,
        }
    }

    /// Creates a Phenomenon card specification.
    #[must_use]
    pub fn new_phenomenon(name: impl Into<String>, effect_id: impl Into<String>) -> Self {
        let effect = effect_id.into();
        Self {
            name: name.into(),
            static_effect_id: effect.clone(),
            chaos_trigger_id: effect,
            is_phenomenon: true,
        }
    }
}

/// Three possible faces on the 6-sided Planechase planar die (CR 901.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlanarDieFace {
    Planeswalk,
    Chaos,
    Blank,
}

/// Outcome returned when planeswalking to the next plane card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarWalkOutcome {
    pub left_plane: Option<String>,
    pub entered_plane: String,
    pub static_effect_id: String,
    pub is_phenomenon: bool,
}

/// Outcome returned when rolling the planar die.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarRollOutcome {
    pub roller: PlayerId,
    pub face: PlanarDieFace,
    pub mana_cost_paid: u32,
    pub planeswalked: Option<PlanarWalkOutcome>,
    pub chaos_trigger_id: Option<String>,
}

/// Typed errors emitted by Planechase planar deck operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlanarError {
    /// Planar deck has no cards to reveal or walk to.
    #[error("planar deck is empty")]
    EmptyPlanarDeck,
    /// Attempted to roll Chaos or read active plane before entering any plane.
    #[error("no active plane is currently face up")]
    NoActivePlane,
}

/// Deterministic Planechase planar deck, active plane, and planar die controller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarDeckState {
    deck: VecDeque<PlaneCardSpec>,
    active_plane: Option<PlaneCardSpec>,
    rolls_this_turn: u32,
    rng_state: u64,
    scripted_rolls: VecDeque<PlanarDieFace>,
    chaos_history: Vec<(PlayerId, String)>,
    walk_count: u32,
}

impl PlanarDeckState {
    /// Builds a planar deck from top-to-bottom specs and sets a deterministic die seed.
    #[must_use]
    pub fn new(planes: Vec<PlaneCardSpec>, seed: u64) -> Self {
        Self {
            deck: VecDeque::from(planes),
            active_plane: None,
            rolls_this_turn: 0,
            rng_state: seed.wrapping_add(0x9e37_79b9_7f4a_7c15),
            scripted_rolls: VecDeque::new(),
            chaos_history: Vec::new(),
            walk_count: 0,
        }
    }

    /// Currently face-up active plane, if any.
    #[must_use]
    pub fn active_plane(&self) -> Option<&PlaneCardSpec> {
        self.active_plane.as_ref()
    }

    /// Number of planes waiting in the planar deck (excluding the active plane).
    #[must_use]
    pub fn deck_len(&self) -> usize {
        self.deck.len()
    }

    /// Total planeswalks performed so far.
    #[must_use]
    pub const fn walk_count(&self) -> u32 {
        self.walk_count
    }

    /// Ordered history of fired `(roller, chaos_trigger_id)` events.
    #[must_use]
    pub fn chaos_history(&self) -> &[(PlayerId, String)] {
        &self.chaos_history
    }

    /// Number of planar die rolls performed in the current turn.
    #[must_use]
    pub const fn rolls_this_turn(&self) -> u32 {
        self.rolls_this_turn
    }

    /// Queues a scripted planar die face for deterministic parity testing.
    pub fn queue_next_die_face(&mut self, face: PlanarDieFace) {
        self.scripted_rolls.push_back(face);
    }

    /// Resets the per-turn roll counter (1st roll of each turn costs 0 generic mana).
    pub fn begin_new_turn(&mut self) {
        self.rolls_this_turn = 0;
    }

    /// Planeswalks to the top card of the planar deck, placing the previous active plane on bottom.
    pub fn planeswalk(&mut self) -> Result<PlanarWalkOutcome, PlanarError> {
        let next = self.deck.pop_front().ok_or(PlanarError::EmptyPlanarDeck)?;
        let left_plane = self.active_plane.take().map(|prev| {
            let name = prev.name.clone();
            self.deck.push_back(prev);
            name
        });
        let outcome = PlanarWalkOutcome {
            left_plane,
            entered_plane: next.name.clone(),
            static_effect_id: next.static_effect_id.clone(),
            is_phenomenon: next.is_phenomenon,
        };
        self.active_plane = Some(next);
        self.walk_count = self.walk_count.saturating_add(1);
        Ok(outcome)
    }

    /// Rolls the planar die for `roller` (1st roll free, then 1, 2, 3... generic mana per CR 901.9).
    pub fn roll_planar_die(&mut self, roller: PlayerId) -> Result<PlanarRollOutcome, PlanarError> {
        if self.active_plane.is_none() {
            return Err(PlanarError::NoActivePlane);
        }
        let prev_rng = self.rng_state;
        let prev_rolls = self.rolls_this_turn;
        let (face, from_scripted) = match self.scripted_rolls.pop_front() {
            Some(scripted) => (scripted, true),
            None => (self.next_random_die_face(), false),
        };
        if face == PlanarDieFace::Planeswalk && self.deck.is_empty() {
            if from_scripted {
                self.scripted_rolls.push_front(face);
            } else {
                self.rng_state = prev_rng;
            }
            self.rolls_this_turn = prev_rolls;
            return Err(PlanarError::EmptyPlanarDeck);
        }
        let mana_cost_paid = self.rolls_this_turn;
        self.rolls_this_turn = self.rolls_this_turn.saturating_add(1);

        let (planeswalked, chaos_trigger_id) = match face {
            PlanarDieFace::Planeswalk => (Some(self.planeswalk()?), None),
            PlanarDieFace::Chaos => {
                let trigger_id = self
                    .active_plane
                    .as_ref()
                    .ok_or(PlanarError::NoActivePlane)?
                    .chaos_trigger_id
                    .clone();
                self.chaos_history.push((roller, trigger_id.clone()));
                (None, Some(trigger_id))
            }
            PlanarDieFace::Blank => (None, None),
        };

        Ok(PlanarRollOutcome {
            roller,
            face,
            mana_cost_paid,
            planeswalked,
            chaos_trigger_id,
        })
    }

    fn next_random_die_face(&mut self) -> PlanarDieFace {
        match next_splitmix_u64(&mut self.rng_state) % 6 {
            0 => PlanarDieFace::Planeswalk,
            1 => PlanarDieFace::Chaos,
            _ => PlanarDieFace::Blank,
        }
    }
}

fn next_splitmix_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

// ---------------------------------------------------------------------------
// 5. Ordered Library Harness & Batched Rollback Scopes
// ---------------------------------------------------------------------------

/// Detailed mismatch diagnostic emitted when library order assertions fail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryOrderMismatch {
    pub player: PlayerId,
    pub edge: String,
    pub expected: Vec<String>,
    pub actual: Vec<String>,
    pub first_diff_index: Option<usize>,
}

impl fmt::Display for LibraryOrderMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "library order mismatch for {} ({}): expected {:?}, actual {:?}, first_diff={:?}",
            self.player, self.edge, self.expected, self.actual, self.first_diff_index
        )
    }
}

impl std::error::Error for LibraryOrderMismatch {}

/// Deterministic per-player ordered library harness (front = top, back = bottom).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderedLibraryHarness {
    libraries: BTreeMap<PlayerId, VecDeque<CardDefId>>,
}

impl OrderedLibraryHarness {
    /// Creates an empty ordered library harness.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Initializes `player`'s library in exact top-to-bottom order.
    pub fn init_top_to_bottom<I, S>(&mut self, player: PlayerId, cards: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let queue = cards.into_iter().map(CardDefId::new).collect();
        let _ = self.libraries.insert(player, queue);
    }

    /// Places `card` on top of `player`'s library.
    pub fn put_on_top(&mut self, player: PlayerId, card: impl Into<String>) {
        self.libraries
            .entry(player)
            .or_default()
            .push_front(CardDefId::new(card));
    }

    /// Places `card` on the bottom of `player`'s library.
    pub fn put_on_bottom(&mut self, player: PlayerId, card: impl Into<String>) {
        self.libraries
            .entry(player)
            .or_default()
            .push_back(CardDefId::new(card));
    }

    /// Draws the top card from `player`'s library.
    pub fn draw_top(&mut self, player: PlayerId) -> Option<CardDefId> {
        self.libraries.get_mut(&player)?.pop_front()
    }

    /// Moves the top card to the bottom of `player`'s library (e.g., scry to bottom).
    pub fn move_top_to_bottom(&mut self, player: PlayerId) -> Option<CardDefId> {
        let lib = self.libraries.get_mut(&player)?;
        let card = lib.pop_front()?;
        lib.push_back(card.clone());
        Some(card)
    }

    /// Returns library size for `player`.
    #[must_use]
    pub fn len(&self, player: PlayerId) -> usize {
        self.libraries.get(&player).map_or(0, VecDeque::len)
    }

    /// Returns `true` when `player`'s library is empty.
    #[must_use]
    pub fn is_empty(&self, player: PlayerId) -> bool {
        self.len(player) == 0
    }

    /// Returns the top `n` cards in top-to-bottom order.
    #[must_use]
    pub fn peek_top(&self, player: PlayerId, n: usize) -> Vec<String> {
        self.libraries
            .get(&player)
            .map(|lib| lib.iter().take(n).map(|c| c.as_str().to_owned()).collect())
            .unwrap_or_default()
    }

    /// Returns the bottom `n` cards in top-to-bottom order (ending at the very bottom card).
    #[must_use]
    pub fn peek_bottom(&self, player: PlayerId, n: usize) -> Vec<String> {
        self.libraries
            .get(&player)
            .map(|lib| {
                let skip = lib.len().saturating_sub(n);
                lib.iter()
                    .skip(skip)
                    .map(|c| c.as_str().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Asserts exact top-to-bottom prefix matching `expected`.
    pub fn assert_top_order(
        &self,
        player: PlayerId,
        expected: &[&str],
    ) -> Result<(), LibraryOrderMismatch> {
        let actual = self.peek_top(player, expected.len());
        let expected_vec: Vec<String> = expected.iter().map(|s| (*s).to_owned()).collect();
        if actual == expected_vec {
            return Ok(());
        }
        let first_diff_index = expected_vec
            .iter()
            .zip(actual.iter())
            .position(|(e, a)| e != a)
            .or(Some(expected_vec.len().min(actual.len())));
        Err(LibraryOrderMismatch {
            player,
            edge: "top".to_owned(),
            expected: expected_vec,
            actual,
            first_diff_index,
        })
    }

    /// Asserts exact bottom suffix (ordered top-to-bottom, ending with the bottommost card).
    pub fn assert_bottom_order(
        &self,
        player: PlayerId,
        expected: &[&str],
    ) -> Result<(), LibraryOrderMismatch> {
        let actual = self.peek_bottom(player, expected.len());
        let expected_vec: Vec<String> = expected.iter().map(|s| (*s).to_owned()).collect();
        if actual == expected_vec {
            return Ok(());
        }
        let first_diff_index = expected_vec
            .iter()
            .zip(actual.iter())
            .position(|(e, a)| e != a)
            .or(Some(expected_vec.len().min(actual.len())));
        Err(LibraryOrderMismatch {
            player,
            edge: "bottom".to_owned(),
            expected: expected_vec,
            actual,
            first_diff_index,
        })
    }

    /// Deterministically Fisher-Yates shuffles `player`'s library using SplitMix64.
    pub fn shuffle_deterministic(&mut self, player: PlayerId, seed: u64) {
        let Some(lib) = self.libraries.get_mut(&player) else {
            return;
        };
        let n = lib.len();
        if n <= 1 {
            return;
        }
        let mut items: Vec<CardDefId> = lib.drain(..).collect();
        let mut state = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        for i in (1..n).rev() {
            let j = (next_splitmix_u64(&mut state) as usize) % (i + 1);
            items.swap(i, j);
        }
        *lib = VecDeque::from(items);
    }
}

/// Typed errors emitted by batched rollback scopes.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RollbackError {
    /// Attempted to commit or rollback without an active scope.
    #[error("no active rollback scope")]
    NoActiveScope,
    /// Attempted to commit a mismatched scope label.
    #[error("expected rollback scope '{expected}', found '{found}'")]
    ScopeLabelMismatch { expected: String, found: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RollbackFrame<T> {
    label: String,
    snapshot: T,
    steps_recorded: usize,
}

/// Nested multi-action atomic checkpoint/rewind scope for deterministic scenario execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchedRollbackScope<T: Clone> {
    frames: Vec<RollbackFrame<T>>,
}

impl<T: Clone> Default for BatchedRollbackScope<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> BatchedRollbackScope<T> {
    /// Creates an empty rollback scope stack.
    #[must_use]
    pub const fn new() -> Self {
        Self { frames: Vec::new() }
    }

    /// Current nesting depth of open scopes.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// Steps recorded inside the innermost open scope, if any.
    #[must_use]
    pub fn current_scope_steps(&self) -> Option<usize> {
        self.frames.last().map(|f| f.steps_recorded)
    }

    /// Opens a new checkpoint scope capturing a full clone of `state`.
    pub fn begin_scope(&mut self, label: impl Into<String>, state: &T) {
        self.frames.push(RollbackFrame {
            label: label.into(),
            snapshot: state.clone(),
            steps_recorded: 0,
        });
    }

    /// Increments the recorded action count across all open enclosing scopes.
    pub fn record_step(&mut self) {
        for frame in &mut self.frames {
            frame.steps_recorded = frame.steps_recorded.saturating_add(1);
        }
    }

    /// Commits the innermost scope, discarding its snapshot while retaining state changes.
    pub fn commit_scope(&mut self, expected_label: &str) -> Result<usize, RollbackError> {
        let Some(top) = self.frames.last() else {
            return Err(RollbackError::NoActiveScope);
        };
        if top.label != expected_label {
            return Err(RollbackError::ScopeLabelMismatch {
                expected: expected_label.to_owned(),
                found: top.label.clone(),
            });
        }
        let frame = self.frames.pop().ok_or(RollbackError::NoActiveScope)?;
        Ok(frame.steps_recorded)
    }

    /// Rolls back `state` to the innermost scope snapshot and returns steps reverted.
    pub fn rollback_scope(&mut self, state: &mut T) -> Result<usize, RollbackError> {
        let frame = self.frames.pop().ok_or(RollbackError::NoActiveScope)?;
        *state = frame.snapshot;
        Ok(frame.steps_recorded)
    }

    /// Rewinds `state` all the way to the outermost open scope snapshot and clears all scopes.
    pub fn abort_all(&mut self, state: &mut T) -> Result<usize, RollbackError> {
        let Some(outer) = self.frames.first() else {
            return Err(RollbackError::NoActiveScope);
        };
        let steps = outer.steps_recorded;
        *state = outer.snapshot.clone();
        self.frames.clear();
        Ok(steps)
    }
}

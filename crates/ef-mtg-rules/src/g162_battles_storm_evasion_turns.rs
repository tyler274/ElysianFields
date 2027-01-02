//! Wave G162.3 clean-room rules parity module covering:
//! - Battles & Sieges (CR 310, CR 702.164): defense counters, Siege protector
//!   assignment/reassignment, combat damage, 0-defense exile-and-cast-transformed,
//!   and Battle SBA / permanent checks, reusing [`crate::g150_battle_blitz_plane`]
//!   and [`crate::planeswalker`].
//! - Storm, Cascade, Suspend, Rebound & Miracle (CR 702.40, 702.85, 702.62, 702.88,
//!   702.94), reusing [`crate::g150_blink_emblem_coin::ExiledCardCounterLedger`].
//! - Ninjutsu, Flanking, Shadow, Horsemanship & Bushido (CR 702.49, 702.25, 702.28,
//!   702.31, 702.45).
//! - Extra turns, turn skipping, Rule of Law spells-per-turn cap, and consumable
//!   damage prevention / redirection shields (CR 500.7, 614.10, 615), reusing
//!   [`crate::turn::ExtraTurnQueue`].

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{CardDefId, ObjectId, PlayerId};

// Re-export existing Battle, Suspend, and ExtraTurn primitives for single-module imports.
pub use crate::extended_mechanics::BattleCardState;
pub use crate::g150_battle_blitz_plane::{
    BattleFlipCastOutcome, BattleLifecycleError, BattleRegistry, SiegeBattleEntry,
};
pub use crate::g150_blink_emblem_coin::{
    ExiledCardCounterKind, ExiledCardCounterLedger, SuspendFreeCastTrigger, SuspendTickOutcome,
};
pub use crate::planeswalker::{BattleDamageOutcome, BattleError, BattleState, BattleSubtype};
pub use crate::turn::{ExtraTurnQueue, MAX_EXTRA_TURNS};

// ---------------------------------------------------------------------------
// 1. Battles & Sieges (CR 310, CR 702.164)
// ---------------------------------------------------------------------------

/// Result of checking CR 704.5v / CR 310.7 state-based actions for a Battle permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BattleSbaOutcome {
    /// Battle remains on the battlefield.
    StaysOnBattlefield,
    /// Battle reached 0 defense while defeated flag is armed: exile and cast transformed.
    ExileAndCastTransformed,
    /// Battle reached 0 defense without a valid protector (or none left): put into graveyard.
    PutIntoGraveyardNoProtector,
}

/// Outcome of reassigning a Siege Battle's protector when its current protector leaves (CR 310.10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtectorReassignOutcome {
    /// Protector did not leave the game; unchanged.
    Unchanged(PlayerId),
    /// Protector left and was replaced by an eligible opponent chosen by the controller.
    Reassigned {
        previous: PlayerId,
        new_protector: PlayerId,
    },
    /// No eligible opponent remained, so the Battle is put into its owner's graveyard (CR 310.10).
    NoEligibleOpponentPutIntoGraveyard,
}

/// Extended Siege Battle coordinator reusing [`BattleRegistry`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiegeCoordinator {
    /// Underlying Battle lifecycle registry (CR 310.11a).
    pub registry: BattleRegistry,
    /// Battles currently verified as permanents on the battlefield.
    pub battlefield_battles: BTreeSet<ObjectId>,
    /// Defeated Battles put into their owners' graveyards (e.g., no valid protector).
    pub graveyard_battles: BTreeSet<ObjectId>,
}

impl SiegeCoordinator {
    /// Creates an empty Siege Battle coordinator.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Enters a Siege Battle onto the battlefield with validated opponent protector (CR 310.11a).
    pub fn enter_siege(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        protector: PlayerId,
        starting_defense: u32,
        front_face_name: impl Into<String>,
        back_face_name: impl Into<String>,
    ) -> Result<&SiegeBattleEntry, BattleLifecycleError> {
        let _ = self.registry.register_siege(
            object_id,
            controller,
            protector,
            starting_defense,
            front_face_name,
            back_face_name,
        )?;
        if starting_defense > 0 {
            let _ = self.battlefield_battles.insert(object_id);
        }
        self.registry
            .get(object_id)
            .ok_or(BattleLifecycleError::UnknownBattle(object_id))
    }

    /// Returns `true` if `object_id` is currently a Battle permanent on the battlefield.
    #[must_use]
    pub fn is_battle_permanent(&self, object_id: ObjectId) -> bool {
        self.battlefield_battles.contains(&object_id)
            && !self.graveyard_battles.contains(&object_id)
    }

    /// Checks whether a player may attack the given Battle (CR 310.8a: protector may not).
    #[must_use]
    pub fn can_attack_battle(&self, object_id: ObjectId, attacker: PlayerId) -> bool {
        let Some(entry) = self.registry.get(object_id) else {
            return false;
        };
        self.is_battle_permanent(object_id) && entry.state.protector != attacker
    }

    /// Applies combat damage from `attacker` to `object_id`, removing defense counters.
    ///
    /// Rejects attacks from the Battle's own protector (CR 310.8a).
    pub fn deal_combat_damage(
        &mut self,
        object_id: ObjectId,
        attacker: PlayerId,
        amount: u32,
    ) -> Result<(BattleDamageOutcome, BattleSbaOutcome), BattleLifecycleError> {
        let Some(entry) = self.registry.get(object_id) else {
            return Err(BattleLifecycleError::UnknownBattle(object_id));
        };
        if entry.state.protector == attacker {
            return Err(BattleLifecycleError::ProtectorCannotAttack {
                object_id,
                protector: attacker,
            });
        }
        let outcome = self
            .registry
            .apply_combat_damage(object_id, attacker, amount)?;
        let sba = self.evaluate_sba(object_id, true);
        Ok((outcome, sba))
    }

    /// Evaluates CR 704.5v zero-defense SBA for a registered Battle.
    pub fn evaluate_sba(
        &mut self,
        object_id: ObjectId,
        has_valid_protector: bool,
    ) -> BattleSbaOutcome {
        let Some(entry) = self.registry.get(object_id) else {
            return BattleSbaOutcome::PutIntoGraveyardNoProtector;
        };
        if entry.state.defense_counters > 0 && has_valid_protector {
            return BattleSbaOutcome::StaysOnBattlefield;
        }
        let _ = self.battlefield_battles.remove(&object_id);
        if entry.state.defense_counters == 0 && entry.state.back_face_ready_to_cast {
            if !has_valid_protector {
                let _ = self.graveyard_battles.insert(object_id);
                BattleSbaOutcome::PutIntoGraveyardNoProtector
            } else {
                BattleSbaOutcome::ExileAndCastTransformed
            }
        } else {
            let _ = self.graveyard_battles.insert(object_id);
            BattleSbaOutcome::PutIntoGraveyardNoProtector
        }
    }

    /// Reassigns a Battle's protector when `leaving_player` exits the game (CR 310.10).
    pub fn handle_player_left(
        &mut self,
        object_id: ObjectId,
        leaving_player: PlayerId,
        active_opponents: &[PlayerId],
    ) -> Result<ProtectorReassignOutcome, BattleLifecycleError> {
        let (controller, current_protector) = match self.registry.get(object_id) {
            Some(entry) => (entry.state.controller, entry.state.protector),
            None => return Err(BattleLifecycleError::UnknownBattle(object_id)),
        };
        if current_protector != leaving_player {
            return Ok(ProtectorReassignOutcome::Unchanged(current_protector));
        }
        let next = active_opponents
            .iter()
            .copied()
            .find(|&p| p != controller && p != leaving_player);
        match next {
            Some(new_protector) => {
                self.registry.change_protector(object_id, new_protector)?;
                Ok(ProtectorReassignOutcome::Reassigned {
                    previous: leaving_player,
                    new_protector,
                })
            }
            None => {
                let _ = self.battlefield_battles.remove(&object_id);
                let _ = self.graveyard_battles.insert(object_id);
                Ok(ProtectorReassignOutcome::NoEligibleOpponentPutIntoGraveyard)
            }
        }
    }

    /// Casts a defeated Battle's transformed back face from exile (CR 310.11b).
    pub fn cast_transformed(
        &mut self,
        object_id: ObjectId,
    ) -> Result<BattleFlipCastOutcome, BattleLifecycleError> {
        let _ = self.battlefield_battles.remove(&object_id);
        self.registry.cast_transformed_backside(object_id)
    }
}

/// Checks a Battle permanent assertion (CR 310) with explicit diagnostic error on mismatch.
pub fn check_battle_permanent_assertion(
    coordinator: &SiegeCoordinator,
    object_id: ObjectId,
    expected_present: bool,
) -> Result<(), String> {
    let actual = coordinator.is_battle_permanent(object_id);
    if actual == expected_present {
        Ok(())
    } else {
        Err(format!(
            "BATTLE_ASSERT_MISMATCH[{object_id}]: expected={expected_present} actual={actual}"
        ))
    }
}

// ---------------------------------------------------------------------------
// 2. Storm, Cascade, Suspend, Rebound & Miracle (CR 702.40/85/62/88/94)
// ---------------------------------------------------------------------------

/// Tracks spells cast during the current turn for Storm (CR 702.40a).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnSpellCastTracker {
    /// Total spells cast by all players this turn.
    pub total_spells_this_turn: u32,
    /// Per-player breakdown of spells cast this turn.
    pub per_player: BTreeMap<PlayerId, u32>,
}

/// Result of resolving a Storm cast trigger (CR 702.40a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StormOutcome {
    /// Source spell object ID that had Storm.
    pub source_spell: ObjectId,
    /// Number of prior spells cast this turn (exact copy count).
    pub copies_created: u32,
    /// Deterministic object IDs assigned to each Storm copy on the stack.
    pub copy_ids: Vec<ObjectId>,
}

impl TurnSpellCastTracker {
    /// Creates an empty turn spell tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a spell cast by `player`, returning the prior cast count (Storm count before this spell).
    pub fn record_spell_cast(&mut self, player: PlayerId) -> u32 {
        let prior = self.total_spells_this_turn;
        self.total_spells_this_turn = self.total_spells_this_turn.saturating_add(1);
        let entry = self.per_player.entry(player).or_insert(0);
        *entry = entry.saturating_add(1);
        prior
    }

    /// Resolves Storm for `source_spell` using `prior_spells` cast before it this turn.
    #[must_use]
    pub fn resolve_storm(
        &self,
        source_spell: ObjectId,
        prior_spells: u32,
        next_copy_id_base: u64,
    ) -> StormOutcome {
        let copy_ids: Vec<ObjectId> = (0..u64::from(prior_spells))
            .map(|offset| ObjectId(next_copy_id_base.saturating_add(offset)))
            .collect();
        StormOutcome {
            source_spell,
            copies_created: prior_spells,
            copy_ids,
        }
    }

    /// Resets counters for the start of a new turn.
    pub fn reset_turn(&mut self) {
        self.total_spells_this_turn = 0;
        self.per_player.clear();
    }
}

/// Minimal card descriptor for Cascade library resolution (CR 702.85a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CascadeCard {
    pub object_id: ObjectId,
    pub mana_value: u32,
    pub is_land: bool,
    pub name: String,
}

/// Outcome of resolving a Cascade trigger (CR 702.85a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CascadeOutcome {
    /// Cards exiled during Cascade (in reveal order).
    pub exiled_in_order: Vec<ObjectId>,
    /// Nonland card with `mana_value < source_mv`, if any was found.
    pub hit_card: Option<ObjectId>,
    /// Whether the caster may cast `hit_card` without paying its mana cost.
    pub may_cast_free: bool,
    /// Remaining exiled cards put on the bottom of the library (deterministic order).
    pub bottom_cards: Vec<ObjectId>,
    /// Remaining untouched library cards (top to bottom).
    pub remaining_library: Vec<ObjectId>,
}

/// Resolves Cascade for a spell of mana value `source_mv` over `library_top_to_bottom` (CR 702.85a).
#[must_use]
pub fn resolve_cascade(
    source_mv: u32,
    library_top_to_bottom: &[CascadeCard],
    deterministic_seed: u64,
) -> CascadeOutcome {
    let mut exiled_in_order = Vec::new();
    let mut hit_card = None;
    let mut non_hit_exiled = Vec::new();
    let mut split_idx = library_top_to_bottom.len();

    for (idx, card) in library_top_to_bottom.iter().enumerate() {
        exiled_in_order.push(card.object_id);
        if !card.is_land && card.mana_value < source_mv {
            hit_card = Some(card.object_id);
            split_idx = idx + 1;
            break;
        }
        non_hit_exiled.push(card.object_id);
    }

    // Deterministic rotation simulating "put on the bottom in a random order".
    let len = non_hit_exiled.len();
    let mut bottom_cards = non_hit_exiled;
    if len > 1 {
        let rot = (deterministic_seed as usize) % len;
        bottom_cards.rotate_left(rot);
    }

    let remaining_library = library_top_to_bottom[split_idx..]
        .iter()
        .map(|c| c.object_id)
        .collect();

    CascadeOutcome {
        exiled_in_order,
        hit_card,
        may_cast_free: hit_card.is_some(),
        bottom_cards,
        remaining_library,
    }
}

/// Upkeep result for Suspend with haste grant annotation (CR 702.62a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuspendHasteOutcome {
    /// Core Suspend tick result from [`ExiledCardCounterLedger`].
    pub tick: SuspendTickOutcome,
    /// Exiled creature IDs granted haste when cast off the last time counter.
    pub haste_grants: Vec<ObjectId>,
}

/// Ticks Suspend upkeep for `player` reusing [`ExiledCardCounterLedger`] (CR 702.62a).
pub fn tick_suspend_with_haste(
    ledger: &mut ExiledCardCounterLedger,
    player: PlayerId,
    creature_ids: &BTreeSet<ObjectId>,
) -> SuspendHasteOutcome {
    let tick = ledger.tick_suspend_upkeep(player);
    let haste_grants = tick
        .free_cast_triggers
        .iter()
        .filter(|t| creature_ids.contains(&t.object_id))
        .map(|t| t.object_id)
        .collect();
    SuspendHasteOutcome { tick, haste_grants }
}

/// Entry awaiting free Rebound cast at the beginning of its owner's next upkeep (CR 702.88a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReboundEntry {
    pub object_id: ObjectId,
    pub controller: PlayerId,
    pub card_def_id: CardDefId,
}

/// Tracks spells exiled by Rebound (CR 702.88a).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReboundTracker {
    pending: Vec<ReboundEntry>,
}

impl ReboundTracker {
    /// Creates an empty Rebound tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolves a Rebound spell: exiles it for next upkeep ONLY if cast from hand (CR 702.88a).
    ///
    /// Returns `true` if exiled into Rebound, or `false` if sent to the graveyard instead.
    pub fn resolve_rebound_spell(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        card_def_id: CardDefId,
        cast_from_hand: bool,
    ) -> bool {
        if !cast_from_hand {
            return false;
        }
        self.pending.push(ReboundEntry {
            object_id,
            controller,
            card_def_id,
        });
        true
    }

    /// Claims all Rebound spells ready to be cast without paying mana costs on `player`'s upkeep.
    pub fn claim_upkeep_rebounds(&mut self, player: PlayerId) -> Vec<ReboundEntry> {
        let mut ready = Vec::new();
        let mut keep = Vec::new();
        for entry in self.pending.drain(..) {
            if entry.controller == player {
                ready.push(entry);
            } else {
                keep.push(entry);
            }
        }
        self.pending = keep;
        ready
    }

    /// Number of pending Rebound spells awaiting upkeep.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}

/// Tracks first-card-drawn-each-turn Miracle triggers (CR 702.94a).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MiracleTracker {
    drawn_this_turn: BTreeMap<PlayerId, u32>,
    revealed_miracles: BTreeSet<ObjectId>,
}

/// Outcome of drawing a card with optional Miracle cost (CR 702.94a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MiracleDrawOutcome {
    /// Not a Miracle card, or not the first card drawn this turn.
    NormalDraw,
    /// First card drawn this turn and has Miracle: may be revealed and cast for its Miracle cost.
    MiracleTriggered { object_id: ObjectId },
}

impl MiracleTracker {
    /// Creates an empty Miracle tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records drawing `object_id` for `player` and checks CR 702.94a first-draw trigger.
    pub fn record_draw(
        &mut self,
        player: PlayerId,
        object_id: ObjectId,
        has_miracle: bool,
    ) -> MiracleDrawOutcome {
        let count = self.drawn_this_turn.entry(player).or_insert(0);
        *count = count.saturating_add(1);
        if *count == 1 && has_miracle {
            let _ = self.revealed_miracles.insert(object_id);
            MiracleDrawOutcome::MiracleTriggered { object_id }
        } else {
            MiracleDrawOutcome::NormalDraw
        }
    }

    /// Returns `true` if `object_id` is currently revealed and eligible for its Miracle cost.
    #[must_use]
    pub fn can_cast_for_miracle(&self, object_id: ObjectId) -> bool {
        self.revealed_miracles.contains(&object_id)
    }

    /// Consumes the Miracle reveal when cast (or declined).
    pub fn consume_miracle(&mut self, object_id: ObjectId) -> bool {
        self.revealed_miracles.remove(&object_id)
    }

    /// Clears per-turn draw tracking for the next turn.
    pub fn reset_turn(&mut self) {
        self.drawn_this_turn.clear();
        self.revealed_miracles.clear();
    }
}

// ---------------------------------------------------------------------------
// 3. Ninjutsu, Flanking, Shadow, Horsemanship & Bushido (CR 702.49/25/28/31/45)
// ---------------------------------------------------------------------------

/// Creature profile for Wave J combat keyword mechanics.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveJCombatCreature {
    pub object_id: ObjectId,
    pub controller: PlayerId,
    pub power: i32,
    pub toughness: i32,
    pub shadow: bool,
    pub horsemanship: bool,
    /// Number of Flanking instances (each triggers `-1/-1` against non-Flanking blockers).
    pub flanking_count: u8,
    /// Total Bushido value (`+N/+N` when blocking or blocked).
    pub bushido_value: u8,
    pub tapped: bool,
    pub attacking: bool,
    pub blocked: bool,
}

impl WaveJCombatCreature {
    /// Creates a baseline vanilla combat creature profile.
    #[must_use]
    pub const fn new(
        object_id: ObjectId,
        controller: PlayerId,
        power: i32,
        toughness: i32,
    ) -> Self {
        Self {
            object_id,
            controller,
            power,
            toughness,
            shadow: false,
            horsemanship: false,
            flanking_count: 0,
            bushido_value: 0,
            tapped: false,
            attacking: false,
            blocked: false,
        }
    }
}

/// Errors returned when activating Ninjutsu (CR 702.49a).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NinjutsuError {
    /// Target creature is not attacking.
    #[error("creature {0} is not attacking")]
    NotAttacking(ObjectId),
    /// Target creature is blocked (Ninjutsu requires an unblocked attacker).
    #[error("attacker {0} is blocked and cannot be swapped for Ninjutsu")]
    AttackerIsBlocked(ObjectId),
    /// Attacker is controlled by a different player.
    #[error("player {actor} does not control attacker {attacker}")]
    WrongController { actor: PlayerId, attacker: ObjectId },
}

/// Outcome of a successful Ninjutsu swap (CR 702.49a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NinjutsuSwapOutcome {
    pub bounced_attacker: ObjectId,
    pub entering_ninja: ObjectId,
    pub defender: PlayerId,
    pub enters_tapped_and_attacking: bool,
}

/// Executes a Ninjutsu swap: returns an unblocked attacker to hand and puts `ninja` onto
/// the battlefield tapped and attacking `defender` (CR 702.49a).
pub fn activate_ninjutsu(
    actor: PlayerId,
    attacker: &mut WaveJCombatCreature,
    ninja: &mut WaveJCombatCreature,
    defender: PlayerId,
) -> Result<NinjutsuSwapOutcome, NinjutsuError> {
    if attacker.controller != actor {
        return Err(NinjutsuError::WrongController {
            actor,
            attacker: attacker.object_id,
        });
    }
    if !attacker.attacking {
        return Err(NinjutsuError::NotAttacking(attacker.object_id));
    }
    if attacker.blocked {
        return Err(NinjutsuError::AttackerIsBlocked(attacker.object_id));
    }
    attacker.attacking = false;
    attacker.tapped = false;
    ninja.controller = actor;
    ninja.tapped = true;
    ninja.attacking = true;
    ninja.blocked = false;
    Ok(NinjutsuSwapOutcome {
        bounced_attacker: attacker.object_id,
        entering_ninja: ninja.object_id,
        defender,
        enters_tapped_and_attacking: true,
    })
}

/// Evaluates whether `blocker` may legally block `attacker` under Shadow (CR 702.28a)
/// and Horsemanship (CR 702.31a) blocking matrices.
#[must_use]
pub const fn can_block_wave_j_evasion(
    attacker: &WaveJCombatCreature,
    blocker: &WaveJCombatCreature,
) -> bool {
    // Shadow: a creature with Shadow can only be blocked by a creature with Shadow,
    // and can only block a creature with Shadow (CR 702.28a).
    if attacker.shadow != blocker.shadow {
        return false;
    }
    // Horsemanship: a creature with Horsemanship can only be blocked by a creature
    // with Horsemanship (CR 702.31a). Non-Horsemanship attackers may still be blocked
    // by creatures with Horsemanship.
    if attacker.horsemanship && !blocker.horsemanship {
        return false;
    }
    true
}

/// Modifier produced by Flanking (CR 702.25a) when a non-Flanking creature blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlankingPenalty {
    pub blocker_id: ObjectId,
    pub delta_power: i32,
    pub delta_toughness: i32,
}

/// Evaluates CR 702.25a Flanking penalties applied to each blocker without Flanking.
#[must_use]
pub fn evaluate_flanking_triggers(
    attacker: &WaveJCombatCreature,
    blockers: &[WaveJCombatCreature],
) -> Vec<FlankingPenalty> {
    if attacker.flanking_count == 0 {
        return Vec::new();
    }
    let delta = -i32::from(attacker.flanking_count);
    blockers
        .iter()
        .filter(|b| b.flanking_count == 0)
        .map(|b| FlankingPenalty {
            blocker_id: b.object_id,
            delta_power: delta,
            delta_toughness: delta,
        })
        .collect()
}

/// Evaluates CR 702.45a Bushido bonus (`+N/+N` until EOT when blocking or blocked).
#[must_use]
pub const fn evaluate_bushido_bonus(
    creature: &WaveJCombatCreature,
    engaged_in_block: bool,
) -> (i32, i32) {
    if engaged_in_block && creature.bushido_value > 0 {
        let n = creature.bushido_value as i32;
        (n, n)
    } else {
        (0, 0)
    }
}

// ---------------------------------------------------------------------------
// 4. Extra Turns, Turn Skipping, Rule of Law & Damage Prevention Shields
// ---------------------------------------------------------------------------

/// Coordinates LIFO extra turns (CR 500.7) with turn-skipping replacements (CR 614.10),
/// reusing [`ExtraTurnQueue`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraTurnScheduler {
    queue: ExtraTurnQueue,
    skipped_turns: BTreeMap<PlayerId, u32>,
}

/// Result of advancing to the next turn considering extra turns and turn skips.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextTurnResolution {
    /// Player who actually takes the next turn.
    pub next_player: PlayerId,
    /// True if the turn came from the LIFO extra-turn stack.
    pub was_extra_turn: bool,
    /// Players whose turns were skipped via CR 614.10 replacement.
    pub skipped_players: Vec<PlayerId>,
}

impl ExtraTurnScheduler {
    /// Creates an empty scheduler.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Schedules an extra turn for `player` on top of the LIFO stack (CR 500.7).
    pub fn schedule_extra_turn(&mut self, player: PlayerId) -> bool {
        self.queue.schedule_extra_turn(player)
    }

    /// Pending extra-turn count.
    #[must_use]
    pub fn pending_extra_turns(&self) -> usize {
        self.queue.pending_count()
    }

    /// Marks that `player` will skip their next `count` turn(s) (CR 614.10).
    pub fn skip_next_turns(&mut self, player: PlayerId, count: u32) {
        let entry = self.skipped_turns.entry(player).or_insert(0);
        *entry = entry.saturating_add(count);
    }

    /// Removes queued extra turns and skips for an eliminated player.
    pub fn remove_player(&mut self, player: PlayerId) {
        self.queue.remove_player(player);
        let _ = self.skipped_turns.remove(&player);
    }

    /// Resolves the next non-skipped turn given `turn_order` starting after `normal_index`.
    pub fn advance_turn(
        &mut self,
        turn_order: &[PlayerId],
        normal_index: usize,
    ) -> NextTurnResolution {
        if turn_order.is_empty() {
            let mut skipped_players = Vec::new();
            for _ in 0..64 {
                if self.queue.pending_count() == 0 {
                    break;
                }
                let candidate = self.queue.next_turn_player(PlayerId(0));
                if let Some(skips) = self.skipped_turns.get_mut(&candidate)
                    && *skips > 0
                {
                    *skips -= 1;
                    if *skips == 0 {
                        let _ = self.skipped_turns.remove(&candidate);
                    }
                    skipped_players.push(candidate);
                    continue;
                }
                return NextTurnResolution {
                    next_player: candidate,
                    was_extra_turn: true,
                    skipped_players,
                };
            }
            return NextTurnResolution {
                next_player: PlayerId(0),
                was_extra_turn: false,
                skipped_players,
            };
        }
        let mut skipped_players = Vec::new();
        let mut idx = normal_index % turn_order.len();
        for _ in 0..64 {
            let had_extra = self.queue.pending_count() > 0;
            let candidate = if had_extra {
                self.queue.next_turn_player(turn_order[idx])
            } else {
                let p = turn_order[idx];
                idx = (idx + 1) % turn_order.len();
                p
            };
            if let Some(skips) = self.skipped_turns.get_mut(&candidate)
                && *skips > 0
            {
                *skips -= 1;
                if *skips == 0 {
                    let _ = self.skipped_turns.remove(&candidate);
                }
                skipped_players.push(candidate);
                continue;
            }
            return NextTurnResolution {
                next_player: candidate,
                was_extra_turn: had_extra,
                skipped_players,
            };
        }
        NextTurnResolution {
            next_player: turn_order[0],
            was_extra_turn: false,
            skipped_players,
        }
    }
}

/// Errors produced by Rule of Law / Arcane Laboratory spell caps.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RuleOfLawError {
    #[error("player {player} already cast {cast}/{limit} allowed spell(s) this turn")]
    SpellCapReached {
        player: PlayerId,
        cast: u32,
        limit: u32,
    },
}

/// Enforces per-turn spell casting caps such as Rule of Law / Arcane Laboratory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleOfLawTracker {
    /// Active per-player spell cap (`None` = unlimited).
    pub max_spells_per_player_per_turn: Option<u32>,
    spells_cast: BTreeMap<PlayerId, u32>,
}

impl Default for RuleOfLawTracker {
    fn default() -> Self {
        Self::new(Some(1))
    }
}

impl RuleOfLawTracker {
    /// Creates a tracker with the given optional spell limit per player per turn.
    #[must_use]
    pub fn new(max_spells_per_player_per_turn: Option<u32>) -> Self {
        Self {
            max_spells_per_player_per_turn,
            spells_cast: BTreeMap::new(),
        }
    }

    /// Checks whether `player` may legally cast another spell this turn.
    pub fn can_cast_spell(&self, player: PlayerId) -> Result<(), RuleOfLawError> {
        let Some(limit) = self.max_spells_per_player_per_turn else {
            return Ok(());
        };
        let cast = self.spells_cast.get(&player).copied().unwrap_or(0);
        if cast >= limit {
            Err(RuleOfLawError::SpellCapReached {
                player,
                cast,
                limit,
            })
        } else {
            Ok(())
        }
    }

    /// Records a cast spell if permitted by the cap.
    pub fn record_spell_cast(&mut self, player: PlayerId) -> Result<u32, RuleOfLawError> {
        self.can_cast_spell(player)?;
        let entry = self.spells_cast.entry(player).or_insert(0);
        *entry = entry.saturating_add(1);
        Ok(*entry)
    }

    /// Resets per-player cast counts at turn end.
    pub fn reset_turn(&mut self) {
        self.spells_cast.clear();
    }
}

/// Target key for damage prevention and redirection shields (CR 615).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ShieldTarget {
    Player(PlayerId),
    Permanent(ObjectId),
}

/// Single consumable damage prevention or redirection shield (CR 615).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamagePreventionShield {
    pub shield_id: u64,
    pub target: ShieldTarget,
    pub remaining: u32,
    pub redirect_to: Option<ShieldTarget>,
    pub expires_at_eot: bool,
}

/// Outcome of applying damage through active prevention/redirection shields (CR 615).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamagePreventionOutcome {
    pub original_damage: u32,
    pub prevented_damage: u32,
    pub final_damage: u32,
    pub redirected: Vec<(ShieldTarget, u32)>,
    pub consumed_shields: Vec<u64>,
}

/// Ordered ledger of consumable damage prevention and redirection shields (CR 615).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreventionShieldLedger {
    shields: Vec<DamagePreventionShield>,
    next_id: u64,
}

impl PreventionShieldLedger {
    /// Creates an empty prevention shield ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a prevention shield blocking up to `amount` damage to `target`.
    pub fn add_prevention_shield(
        &mut self,
        target: ShieldTarget,
        amount: u32,
        expires_at_eot: bool,
    ) -> u64 {
        self.next_id = self.next_id.saturating_add(1);
        let id = self.next_id;
        self.shields.push(DamagePreventionShield {
            shield_id: id,
            target,
            remaining: amount,
            redirect_to: None,
            expires_at_eot,
        });
        id
    }

    /// Registers a redirection shield diverting up to `amount` damage from `target` to `redirect_to`.
    pub fn add_redirection_shield(
        &mut self,
        target: ShieldTarget,
        amount: u32,
        redirect_to: ShieldTarget,
        expires_at_eot: bool,
    ) -> u64 {
        self.next_id = self.next_id.saturating_add(1);
        let id = self.next_id;
        self.shields.push(DamagePreventionShield {
            shield_id: id,
            target,
            remaining: amount,
            redirect_to: Some(redirect_to),
            expires_at_eot,
        });
        id
    }

    /// Applies `damage` to `target`, consuming matching shields in FIFO order (CR 615.7).
    pub fn apply_damage(&mut self, target: ShieldTarget, damage: u32) -> DamagePreventionOutcome {
        let mut remaining_damage = damage;
        let mut prevented_damage = 0_u32;
        let mut redirected = Vec::new();
        let mut consumed_shields = Vec::new();

        for shield in &mut self.shields {
            if remaining_damage == 0 {
                break;
            }
            if shield.target != target || shield.remaining == 0 {
                continue;
            }
            let absorbed = remaining_damage.min(shield.remaining);
            shield.remaining -= absorbed;
            remaining_damage -= absorbed;
            if let Some(dest) = shield.redirect_to {
                redirected.push((dest, absorbed));
            } else {
                prevented_damage = prevented_damage.saturating_add(absorbed);
            }
            if shield.remaining == 0 {
                consumed_shields.push(shield.shield_id);
            }
        }
        self.shields.retain(|s| s.remaining > 0);

        DamagePreventionOutcome {
            original_damage: damage,
            prevented_damage,
            final_damage: remaining_damage,
            redirected,
            consumed_shields,
        }
    }

    /// Removes all shields flagged to expire at end of turn.
    pub fn clear_eot_shields(&mut self) {
        self.shields.retain(|s| !s.expires_at_eot);
    }

    /// Number of active shields with remaining capacity.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.shields.len()
    }
}

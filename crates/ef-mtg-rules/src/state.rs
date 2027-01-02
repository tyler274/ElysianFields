//! Authoritative headless game state, state-based actions, and JSON snapshots.
//!
//! Implements rule invariants referencing:
//! - Turn phases and steps: CR 500-514
//! - State-based actions (life, poison, empty library, toughness, lethal damage): CR 704.5
//! - Commander setup and starting life: CR 903.3, CR 903.7
//! - Commander tax escalation: CR 903.8
//! - Lethal commander combat damage: CR 903.10a

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::commander::{
    CommanderTracker, LETHAL_COMMANDER_DAMAGE, RulesInitiativeState, RulesUndercityRoom,
};
use crate::extended_mechanics::{BattleCardState, BlinkOutcome, BlitzedMarker, ExiledCounterMap};
use crate::ids::{CardDefId, ObjectId, PlayerId, ZoneId};
use crate::mana::{ManaAutoPaymentPolicy, ManaCost, ManaError, ManaPool, ManaSpendFilter};
use crate::planeswalker::{BattleDamageOutcome, EmblemRegistry};
use crate::random_and_choices::{ChoiceAmountQueue, DayNightState, DieRollQueue};
use crate::stack::Stack;
use crate::turn::{BeginningStep, Phase, PriorityState, TurnOrder, TurnOrderError};
use crate::zones::{AttachmentRegistry, ZoneContents, ZoneKind};

/// Poison counter threshold causing a player to lose (CR 704.5c).
pub const LETHAL_POISON_COUNTERS: u32 = 10;

/// Supported game formats and their starting parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatRules {
    /// Four-player (or multiplayer) Commander format (40 life, commander rules enabled).
    Commander,
    /// Standard constructed format (20 life, no commander rules).
    Standard,
    /// Story duel format using Commander starting life and commander rules.
    HsrStoryDuel,
}

impl FormatRules {
    /// Starting life total for players in this format (CR 103.3, CR 903.7).
    #[must_use]
    pub const fn starting_life(self) -> i32 {
        match self {
            Self::Commander | Self::HsrStoryDuel => 40,
            Self::Standard => 20,
        }
    }

    /// Returns `true` when Commander rules (command zone, tax, 21 damage) apply.
    #[must_use]
    pub const fn uses_commander_rules(self) -> bool {
        matches!(self, Self::Commander | Self::HsrStoryDuel)
    }
}

/// Reason why a player lost the game (CR 704.5a-c, CR 903.10a, CR 104.3a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LossReason {
    /// Player's life total reached 0 or less (CR 704.5a).
    ZeroOrLessLife,
    /// Single commander dealt 21 or more combat damage (CR 903.10a).
    LethalCommanderDamage(ObjectId),
    /// Player accumulated 10 or more poison counters (CR 704.5c).
    LethalPoison,
    /// Player attempted to draw from an empty library (CR 704.5b).
    EmptyLibraryDraw,
    /// Player conceded the game (CR 104.3a).
    Conceded,
}

/// Active or eliminated status of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerStatus {
    /// Player is still in the game.
    Active,
    /// Player has lost for the specified reason.
    Lost(LossReason),
}

/// Tapped/untapped orientation of a permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TapState {
    /// Untapped (upright).
    #[default]
    Untapped,
    /// Tapped (rotated).
    Tapped,
}

/// Typed counter categories placed on permanents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterKind {
    /// `+1/+1` counter.
    PlusOnePlusOne,
    /// `-1/-1` counter.
    MinusOneMinusOne,
    /// Planeswalker loyalty counter.
    Loyalty,
    /// Generic charge counter.
    Charge,
    /// Saga lore counter.
    Lore,
    /// Stun counter.
    Stun,
    /// Poison counter.
    Poison,
}

/// Reason a permanent is destroyed by state-based actions (CR 704.5f, CR 704.5g).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestroyReason {
    /// Effective toughness dropped to 0 or less (CR 704.5f).
    ZeroOrLessToughness,
    /// Marked damage equals or exceeds positive effective toughness (CR 704.5g).
    LethalDamage,
}

/// Discrete state-based action discovered by [`GameState::check_state_based_actions`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SbaAction {
    /// Eliminates a player from the game.
    PlayerLoses {
        /// Player who loses.
        player: PlayerId,
        /// Rule-backed loss reason.
        reason: LossReason,
    },
    /// Moves a permanent off the battlefield due to toughness or lethal damage.
    DestroyPermanent {
        /// Permanent to remove from the battlefield.
        object_id: ObjectId,
        /// Rule-backed destruction reason.
        reason: DestroyReason,
    },
}

/// Result of evaluating CR 704.5d (tokens in non-battlefield zones cease to exist).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TokenCeaseSba {
    /// Token object ceasing to exist.
    pub object_id: ObjectId,
    /// Non-battlefield zone currently containing the token.
    pub zone_id: ZoneId,
    /// Classification of the non-battlefield zone.
    pub zone_kind: ZoneKind,
}

/// Metadata describing a battlefield permanent for CR 704.5j legend-rule evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LegendEntry {
    /// Object ID of the permanent.
    pub object_id: ObjectId,
    /// Caller-supplied controller (overridden by [`GameState::permanents`] when present).
    pub controller: PlayerId,
    /// Permanent name compared for legend-rule collisions.
    pub name: String,
    /// Whether this permanent currently has the Legendary supertype.
    pub is_legendary: bool,
}

/// CR 704.5j legend-rule conflict for one controller owning two or more identically named legends.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LegendRuleSba {
    /// Controller who must choose one permanent to keep.
    pub controller: PlayerId,
    /// Duplicated legendary permanent name.
    pub name: String,
    /// Colliding legendary permanent IDs in deterministic [`ObjectId`] order.
    pub permanents: Vec<ObjectId>,
}

/// Per-player authoritative state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    /// Player identifier.
    pub id: PlayerId,
    /// Current life total.
    pub life: i32,
    /// Current poison counter total.
    pub poison_counters: u32,
    /// Active or lost status.
    pub status: PlayerStatus,
    /// Player's mana pool.
    pub mana_pool: ManaPool,
    /// Library draw failure state awaiting SBA check (CR 704.5b).
    pub library_draw_state: LibraryDrawState,
}

/// Tracks whether a player failed to draw from an empty library since the last SBA check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LibraryDrawState {
    /// Normal state; no failed empty-library draw pending.
    #[default]
    Normal,
    /// Player attempted to draw from an empty library (CR 704.5b).
    DrewFromEmpty,
}

impl PlayerState {
    /// Creates a new active player starting with the format's default life total.
    #[must_use]
    pub const fn new(id: PlayerId, starting_life: i32) -> Self {
        Self {
            id,
            life: starting_life,
            poison_counters: 0,
            status: PlayerStatus::Active,
            mana_pool: ManaPool::new(),
            library_draw_state: LibraryDrawState::Normal,
        }
    }
}

const fn default_is_creature() -> bool {
    true
}

/// Authoritative state of a permanent currently on the battlefield.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermanentState {
    /// Unique object ID of the permanent.
    pub object_id: ObjectId,
    /// Backing card definition ID.
    pub card_def_id: CardDefId,
    /// Current controller.
    pub controller: PlayerId,
    /// Original owner.
    pub owner: PlayerId,
    /// Untapped or tapped state.
    pub tapped_state: TapState,
    /// Typed counters currently on this permanent.
    pub counters: BTreeMap<CounterKind, u32>,
    /// Base power.
    pub power: i32,
    /// Base toughness.
    pub toughness: i32,
    /// Damage marked on this permanent this turn.
    pub marked_damage: u32,
    /// Whether this permanent is currently a creature (gates CR 704.5f/704.5g SBAs).
    #[serde(default = "default_is_creature")]
    pub is_creature: bool,
}

impl PermanentState {
    /// Effective power after applying `+1/+1` and `-1/-1` counters.
    #[must_use]
    pub fn effective_power(&self) -> i32 {
        self.power.saturating_add(self.stat_counter_delta())
    }

    /// Effective toughness after applying `+1/+1` and `-1/-1` counters.
    #[must_use]
    pub fn effective_toughness(&self) -> i32 {
        self.toughness.saturating_add(self.stat_counter_delta())
    }

    fn stat_counter_delta(&self) -> i32 {
        let plus = self
            .counters
            .get(&CounterKind::PlusOnePlusOne)
            .copied()
            .unwrap_or(0);
        let minus = self
            .counters
            .get(&CounterKind::MinusOneMinusOne)
            .copied()
            .unwrap_or(0);
        let delta = i64::from(plus) - i64::from(minus);
        i32::try_from(delta.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
    }
}

/// Root deterministic snapshot of a running game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    /// Format rules governing starting life and Commander invariants.
    pub format: FormatRules,
    /// Player seating order, active turn, and eliminations.
    pub turn_order: TurnOrder,
    /// Current CR 500-514 step or phase.
    pub phase: Phase,
    /// Current priority holder and consecutive pass counter.
    pub priority: PriorityState,
    /// Per-player state indexed deterministically by [`PlayerId`].
    pub players: BTreeMap<PlayerId, PlayerState>,
    /// Zone containers indexed deterministically by [`ZoneId`].
    pub zones: BTreeMap<ZoneId, ZoneContents>,
    /// Battlefield permanents indexed deterministically by [`ObjectId`].
    pub permanents: BTreeMap<ObjectId, PermanentState>,
    /// Shared LIFO stack of spells and abilities.
    pub stack: Stack,
    /// Commander tax and lethal combat damage tracker.
    pub commander_tracker: CommanderTracker,
    /// Mana auto-payment policy controlling hybrid/generic auto-drain.
    #[serde(default)]
    pub mana_auto_payment: ManaAutoPaymentPolicy,
    /// Deterministic CR 706 die-roll and CR 705 coin-flip override queue.
    #[serde(default)]
    pub die_rolls: DieRollQueue,
    /// Deterministic FIFO queue of numeric choice amounts.
    #[serde(default)]
    pub choice_amounts: ChoiceAmountQueue,
    /// Active command-zone emblems (CR 114).
    #[serde(default)]
    pub emblems: EmblemRegistry,
    /// CR 725 Initiative and Undercity dungeon progression tracker.
    #[serde(default)]
    pub initiative: RulesInitiativeState,
    /// Global day/night designation state (CR 730).
    #[serde(default)]
    pub day_night: DayNightState,
    /// Object IDs currently declared as attacking creatures.
    #[serde(default)]
    pub attacking_objects: BTreeSet<ObjectId>,
    /// Players recorded as having won the game.
    #[serde(default)]
    pub won_players: BTreeSet<PlayerId>,
    /// Active CR 310 Battle permanents tracked by object ID.
    #[serde(default)]
    pub battles: BTreeMap<ObjectId, BattleCardState>,
    /// Active CR 702.152 Blitz markers keyed by permanent object ID.
    #[serde(default)]
    pub blitzed: BTreeMap<ObjectId, BlitzedMarker>,
    /// Counters tracked on exiled cards (CR 702.126).
    #[serde(default)]
    pub exiled_counters: ExiledCounterMap,
    /// Permanent attachment registry (CR 301.5 / CR 303.4).
    #[serde(default)]
    pub attachments: AttachmentRegistry,
}

impl GameState {
    /// Initializes a new game with starting life totals and an opening Untap step.
    pub fn new_game(format: FormatRules, players: Vec<PlayerId>) -> Result<Self, TurnOrderError> {
        let turn_order = TurnOrder::new(players.clone())?;
        let starting_life = format.starting_life();
        let mut player_map = BTreeMap::new();
        for player_id in players {
            let _ = player_map.insert(player_id, PlayerState::new(player_id, starting_life));
        }

        let mut priority = PriorityState::new();
        priority.grant_to_active(turn_order.active_player());

        Ok(Self {
            format,
            turn_order,
            phase: Phase::Beginning(BeginningStep::Untap),
            priority,
            players: player_map,
            zones: BTreeMap::new(),
            permanents: BTreeMap::new(),
            stack: Stack::new(),
            commander_tracker: CommanderTracker::new(),
            mana_auto_payment: ManaAutoPaymentPolicy::Auto,
            die_rolls: DieRollQueue::default(),
            choice_amounts: ChoiceAmountQueue::new(),
            emblems: EmblemRegistry::new(),
            initiative: RulesInitiativeState::new(),
            day_night: DayNightState::Neither,
            attacking_objects: BTreeSet::new(),
            won_players: BTreeSet::new(),
            battles: BTreeMap::new(),
            blitzed: BTreeMap::new(),
            exiled_counters: ExiledCounterMap::new(),
            attachments: AttachmentRegistry::new(),
        })
    }

    /// Disables automatic hybrid selection and colored-for-generic mana draining.
    pub fn disable_mana_auto_payment(&mut self) {
        self.mana_auto_payment = ManaAutoPaymentPolicy::Manual;
    }

    /// Re-enables automatic mana payment selection and generic draining.
    pub fn enable_mana_auto_payment(&mut self) {
        self.mana_auto_payment = ManaAutoPaymentPolicy::Auto;
    }

    /// Returns the currently active mana auto-payment policy.
    #[must_use]
    pub const fn mana_auto_payment_policy(&self) -> ManaAutoPaymentPolicy {
        self.mana_auto_payment
    }

    /// Pays `cost` from `player`'s mana pool honoring `self.mana_auto_payment` and `filter`.
    pub fn spend_player_mana(
        &mut self,
        player: PlayerId,
        cost: &ManaCost,
        filter: ManaSpendFilter,
    ) -> Result<(), ManaError> {
        let policy = self.mana_auto_payment;
        let Some(pstate) = self.players.get_mut(&player) else {
            return Err(ManaError::InsufficientGeneric {
                required: cost.mana_value(),
                available: 0,
            });
        };
        pstate
            .mana_pool
            .spend_cost_with_policy(cost, policy, filter)
    }

    /// Marks `attacker` as currently attacking in combat.
    pub fn mark_attacking(&mut self, attacker: ObjectId) {
        let _ = self.attacking_objects.insert(attacker);
    }

    /// Clears all currently marked attacking objects (for example, at end of combat).
    pub fn clear_attacking(&mut self) {
        self.attacking_objects.clear();
    }

    /// Records that `player` has won the game (CR 104.2).
    pub fn record_player_win(&mut self, player: PlayerId) {
        let _ = self.won_players.insert(player);
    }

    /// Updates the global day/night state (CR 730).
    pub fn set_day_night_state(&mut self, state: DayNightState) {
        self.day_night = state;
    }

    /// Returns `true` if `object_id` is currently declared as attacking.
    #[must_use]
    pub fn is_attacking(&self, object_id: ObjectId) -> bool {
        self.attacking_objects.contains(&object_id)
    }

    /// Returns `true` if `player` has been recorded as winning the game.
    #[must_use]
    pub fn has_won_game(&self, player: PlayerId) -> bool {
        self.won_players.contains(&player)
    }

    /// Returns the number of command-zone emblems controlled by `player` (CR 114).
    #[must_use]
    pub fn emblem_count(&self, player: PlayerId) -> usize {
        self.emblems.for_controller(player).len()
    }

    /// Returns the current global day/night designation (CR 730).
    #[must_use]
    pub const fn day_night_state(&self) -> DayNightState {
        self.day_night
    }

    /// Returns the current Undercity dungeon room occupied by `player`, if any (CR 725).
    #[must_use]
    pub fn current_dungeon_room(&self, player: PlayerId) -> Option<RulesUndercityRoom> {
        self.initiative.current_room(player)
    }

    /// Registers a CR 310 Battle permanent state.
    pub fn register_battle(&mut self, state: BattleCardState) {
        let _ = self.battles.insert(state.object_id(), state);
    }

    /// Applies damage to a tracked CR 310 Battle, removing defense counters.
    pub fn damage_battle(
        &mut self,
        object_id: ObjectId,
        damage: u32,
    ) -> Option<BattleDamageOutcome> {
        let battle = self.battles.get_mut(&object_id)?;
        Some(battle.apply_damage(damage))
    }

    /// Returns remaining defense counters on Battle `object_id`, if tracked.
    #[must_use]
    pub fn battle_defense(&self, object_id: ObjectId) -> Option<u32> {
        self.battles.get(&object_id).map(BattleCardState::defense)
    }

    /// Returns the protector defending Battle `object_id`, if tracked.
    #[must_use]
    pub fn battle_protector(&self, object_id: ObjectId) -> Option<PlayerId> {
        self.battles.get(&object_id).map(BattleCardState::protector)
    }

    /// Exiles a defeated CR 310 Battle from the battlefield so its back face can be cast.
    pub fn exile_defeated_battle(&mut self, object_id: ObjectId) -> Option<BattleCardState> {
        if !self
            .battles
            .get(&object_id)
            .is_some_and(BattleCardState::defeated)
        {
            return None;
        }
        let owner = self.permanents.remove(&object_id).map(|perm| perm.owner);
        let _ = self.attacking_objects.remove(&object_id);
        let _ = self.blitzed.remove(&object_id);
        let mut removed_from_bf = false;
        for zone in self.zones.values_mut() {
            if zone.kind() == ZoneKind::Battlefield && zone.remove(object_id).is_some() {
                removed_from_bf = true;
            }
        }
        if owner.is_some() || removed_from_bf {
            let target_exile_id = owner
                .and_then(|owner_id| {
                    self.zones
                        .iter()
                        .find(|(_, z)| z.kind() == ZoneKind::Exile && z.owner() == Some(owner_id))
                        .map(|(&id, _)| id)
                })
                .or_else(|| {
                    self.zones
                        .iter()
                        .find(|(_, z)| z.kind() == ZoneKind::Exile && z.owner().is_none())
                        .map(|(&id, _)| id)
                });
            if let Some(exile_id) = target_exile_id
                && let Some(exile_zone) = self.zones.get_mut(&exile_id)
            {
                exile_zone.push_top(object_id);
            }
        }
        self.battles.remove(&object_id)
    }

    /// Marks permanent `object_id` as cast via CR 702.152 Blitz under `controller`.
    pub fn mark_blitzed(&mut self, object_id: ObjectId, controller: PlayerId) {
        let _ = self
            .blitzed
            .insert(object_id, BlitzedMarker::new(controller));
    }

    /// Clears the CR 702.152 Blitz marker from `object_id`.
    pub fn unmark_blitzed(&mut self, object_id: ObjectId) -> Option<BlitzedMarker> {
        self.blitzed.remove(&object_id)
    }

    /// Returns `true` if permanent `object_id` is currently marked as Blitzed (CR 702.152).
    #[must_use]
    pub fn is_blitzed(&self, object_id: ObjectId) -> bool {
        self.blitzed.contains_key(&object_id)
    }

    /// Lists all Blitzed permanents controlled by `controller` due for end-step sacrifice.
    #[must_use]
    pub fn blitzed_due_for_end_step_sacrifice(&self, controller: PlayerId) -> Vec<ObjectId> {
        self.blitzed
            .iter()
            .filter(|(_, m)| m.controller == controller && m.sacrifice_at_end_step)
            .map(|(&id, _)| id)
            .collect()
    }

    /// Adds `count` counters of `kind` to an exiled card (CR 702.126).
    pub fn add_counter_on_exiled_card(
        &mut self,
        object_id: ObjectId,
        kind: CounterKind,
        count: u32,
    ) -> u32 {
        self.exiled_counters.add_counter(object_id, kind, count)
    }

    /// Removes up to `count` counters of `kind` from an exiled card (CR 702.126).
    pub fn remove_counter_on_exiled_card(
        &mut self,
        object_id: ObjectId,
        kind: CounterKind,
        count: u32,
    ) -> u32 {
        self.exiled_counters.remove_counter(object_id, kind, count)
    }

    /// Returns the number of `kind` counters currently on exiled card `object_id`.
    #[must_use]
    pub fn counter_on_exiled_card_count(&self, object_id: ObjectId, kind: CounterKind) -> u32 {
        self.exiled_counters.count(object_id, kind)
    }

    /// Exiles permanent `object_id` and returns it under its owner's control with `fresh_id`
    /// (CR 701.15 / CR 400.7), resetting counters, marked damage, tapped state, Blitz marker,
    /// Battle tracking, attacking status, and all attachments.
    ///
    /// Returns `None` if `object_id` is not on the battlefield, `fresh_id == object_id`,
    /// or `fresh_id` is already occupied on the battlefield.
    pub fn blink_permanent(
        &mut self,
        object_id: ObjectId,
        fresh_id: ObjectId,
    ) -> Option<BlinkOutcome> {
        if fresh_id == object_id || self.permanents.contains_key(&fresh_id) {
            return None;
        }
        let old_perm = self.permanents.remove(&object_id)?;
        let _ = self.attacking_objects.remove(&object_id);
        let previous_blitzed = self.blitzed.remove(&object_id).is_some();
        let previous_battle = self.battles.remove(&object_id).is_some();

        let detached_attachments = self.attachments.attachments_on(object_id);
        for att_id in &detached_attachments {
            let _ = self.attachments.unattach(*att_id);
        }
        let _ = self.attachments.unattach(object_id);

        let returned = PermanentState {
            object_id: fresh_id,
            card_def_id: old_perm.card_def_id,
            controller: old_perm.owner,
            owner: old_perm.owner,
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: old_perm.power,
            toughness: old_perm.toughness,
            marked_damage: 0,
            is_creature: old_perm.is_creature,
        };
        let _ = self.permanents.insert(fresh_id, returned);
        let mut removed_from_bf_zone: Option<ZoneId> = None;
        for (&zone_id, zone) in &mut self.zones {
            if zone.kind() == ZoneKind::Battlefield && zone.remove(object_id).is_some() {
                removed_from_bf_zone = Some(zone_id);
            }
        }
        if let Some(src_zone_id) = removed_from_bf_zone {
            let target_bf_id = self
                .zones
                .iter()
                .find(|(_, z)| {
                    z.kind() == ZoneKind::Battlefield && z.owner() == Some(old_perm.owner)
                })
                .map(|(&id, _)| id)
                .unwrap_or(src_zone_id);
            if let Some(dest_zone) = self.zones.get_mut(&target_bf_id) {
                dest_zone.push_top(fresh_id);
            }
        }

        Some(BlinkOutcome {
            old_id: object_id,
            new_id: fresh_id,
            owner: old_perm.owner,
            previous_counters: old_perm.counters,
            detached_attachments,
            previous_blitzed,
            previous_battle,
        })
    }

    /// Initializes or replaces a `ZoneKind::Library` zone with `ordered_top_to_bottom`
    /// where index `0` is the top card of the library.
    pub fn init_library(
        &mut self,
        owner: PlayerId,
        zone_id: ZoneId,
        ordered_top_to_bottom: Vec<ObjectId>,
    ) {
        let mut zone = ZoneContents::new(zone_id, ZoneKind::Library, Some(owner));
        for object_id in ordered_top_to_bottom.into_iter().rev() {
            zone.push_top(object_id);
        }
        let _ = self.zones.insert(zone_id, zone);
    }

    /// Verifies that `zone_id` is a `ZoneKind::Library` whose top-to-bottom order matches
    /// `expected_top_to_bottom` exactly, returning a descriptive mismatch error otherwise.
    pub fn assert_library_order(
        &self,
        zone_id: ZoneId,
        expected_top_to_bottom: &[ObjectId],
    ) -> Result<(), String> {
        let Some(zone) = self.zones.get(&zone_id) else {
            return Err(format!("library zone {zone_id:?} not found"));
        };
        if zone.kind() != ZoneKind::Library {
            return Err(format!(
                "zone {zone_id:?} is {:?}, expected Library",
                zone.kind()
            ));
        }
        let actual: Vec<ObjectId> = zone.iter_top_down().collect();
        if actual != expected_top_to_bottom {
            return Err(format!(
                "library order mismatch in {zone_id:?}: expected {expected_top_to_bottom:?}, got {actual:?}"
            ));
        }
        Ok(())
    }

    /// Evaluates state-based actions without mutating the state (CR 704.5, CR 903.10a).
    #[must_use]
    pub fn check_state_based_actions(&self) -> Vec<SbaAction> {
        let mut actions = Vec::new();

        for (&player_id, player) in &self.players {
            if player.status != PlayerStatus::Active {
                continue;
            }
            if player.life <= 0 {
                actions.push(SbaAction::PlayerLoses {
                    player: player_id,
                    reason: LossReason::ZeroOrLessLife,
                });
                continue;
            }
            if player.library_draw_state == LibraryDrawState::DrewFromEmpty {
                actions.push(SbaAction::PlayerLoses {
                    player: player_id,
                    reason: LossReason::EmptyLibraryDraw,
                });
                continue;
            }
            if player.poison_counters >= LETHAL_POISON_COUNTERS {
                actions.push(SbaAction::PlayerLoses {
                    player: player_id,
                    reason: LossReason::LethalPoison,
                });
                continue;
            }
            if self.format.uses_commander_rules()
                && let Some((commander_id, _)) =
                    self.commander_tracker.lethal_commander_damage(player_id)
            {
                actions.push(SbaAction::PlayerLoses {
                    player: player_id,
                    reason: LossReason::LethalCommanderDamage(commander_id),
                });
            }
        }

        for (&object_id, perm) in &self.permanents {
            if !perm.is_creature {
                // CR 704.5f and CR 704.5g apply only to creatures.
                continue;
            }
            let eff_toughness = perm.effective_toughness();
            if eff_toughness <= 0 {
                actions.push(SbaAction::DestroyPermanent {
                    object_id,
                    reason: DestroyReason::ZeroOrLessToughness,
                });
                continue;
            }
            let lethal_threshold = u32::try_from(eff_toughness).unwrap_or(u32::MAX);
            if perm.marked_damage >= lethal_threshold {
                actions.push(SbaAction::DestroyPermanent {
                    object_id,
                    reason: DestroyReason::LethalDamage,
                });
            }
        }

        actions
    }

    /// Evaluates every applicable player-loss SBA without short-circuiting per seat
    /// (CR 704.5a-c, CR 903.10a).
    ///
    /// Unlike [`Self::check_state_based_actions`], which emits at most one primary
    /// [`SbaAction::PlayerLoses`] per active player to preserve existing single-entry caller
    /// contracts, this method emits all simultaneous loss reasons (including both
    /// `ZeroOrLessLife` and every lethal `LethalCommanderDamage`).
    #[must_use]
    pub fn check_all_player_loss_sbas(&self) -> Vec<SbaAction> {
        let mut actions = Vec::new();

        for (&player_id, player) in &self.players {
            if player.status != PlayerStatus::Active {
                continue;
            }
            if player.life <= 0 {
                actions.push(SbaAction::PlayerLoses {
                    player: player_id,
                    reason: LossReason::ZeroOrLessLife,
                });
            }
            if player.library_draw_state == LibraryDrawState::DrewFromEmpty {
                actions.push(SbaAction::PlayerLoses {
                    player: player_id,
                    reason: LossReason::EmptyLibraryDraw,
                });
            }
            if player.poison_counters >= LETHAL_POISON_COUNTERS {
                actions.push(SbaAction::PlayerLoses {
                    player: player_id,
                    reason: LossReason::LethalPoison,
                });
            }
            if self.format.uses_commander_rules() {
                for (&(target, commander_id), &damage) in &self.commander_tracker.combat_damage {
                    if target == player_id && damage >= LETHAL_COMMANDER_DAMAGE {
                        actions.push(SbaAction::PlayerLoses {
                            player: player_id,
                            reason: LossReason::LethalCommanderDamage(commander_id),
                        });
                    }
                }
            }
        }

        actions
    }

    /// Finds tokens currently residing in any zone other than the battlefield (CR 704.5d).
    #[must_use]
    pub fn check_token_cease_to_exist_sbas(
        &self,
        token_ids: &BTreeSet<ObjectId>,
    ) -> Vec<TokenCeaseSba> {
        let mut actions = Vec::new();
        if token_ids.is_empty() {
            return actions;
        }
        for (&zone_id, zone) in &self.zones {
            let zone_kind = zone.kind();
            if zone_kind == ZoneKind::Battlefield {
                continue;
            }
            for &object_id in zone.objects() {
                if token_ids.contains(&object_id) {
                    actions.push(TokenCeaseSba {
                        object_id,
                        zone_id,
                        zone_kind,
                    });
                }
            }
        }
        actions
    }

    /// Removes tokens flagged by [`Self::check_token_cease_to_exist_sbas`] from non-battlefield
    /// zones so they cease to exist (CR 704.5d).
    pub fn apply_token_cease_to_exist_sbas(&mut self, actions: &[TokenCeaseSba]) {
        for action in actions {
            if action.zone_kind == ZoneKind::Battlefield {
                continue;
            }
            if let Some(zone) = self.zones.get_mut(&action.zone_id)
                && zone.kind() != ZoneKind::Battlefield
            {
                let _ = zone.remove(action.object_id);
            }
        }
    }

    /// Detects CR 704.5j legend-rule conflicts per controller across battlefield permanents.
    ///
    /// Uses the authoritative controller from `self.permanents`, ignores non-legendary or
    /// off-battlefield entries, and deduplicates object IDs deterministically.
    #[must_use]
    pub fn check_legend_rule_sbas(&self, entries: &[LegendEntry]) -> Vec<LegendRuleSba> {
        let mut groups: BTreeMap<(PlayerId, &str), BTreeSet<ObjectId>> = BTreeMap::new();
        for entry in entries {
            if !entry.is_legendary {
                continue;
            }
            let Some(perm) = self.permanents.get(&entry.object_id) else {
                continue;
            };
            let _ = groups
                .entry((perm.controller, entry.name.as_str()))
                .or_default()
                .insert(entry.object_id);
        }

        groups
            .into_iter()
            .filter_map(|((controller, name), ids)| {
                if ids.len() >= 2 {
                    Some(LegendRuleSba {
                        controller,
                        name: name.to_owned(),
                        permanents: ids.into_iter().collect(),
                    })
                } else {
                    None
                }
            })
            .collect()
    }

    /// Resolves a CR 704.5j legend-rule conflict by keeping `keep` and putting the remaining
    /// colliding permanents into their owners' graveyards.
    ///
    /// Returns `None` without mutating state if `keep` is not in `conflict.permanents`.
    pub fn apply_legend_rule_sba(
        &mut self,
        conflict: &LegendRuleSba,
        keep: ObjectId,
    ) -> Option<Vec<ObjectId>> {
        if !conflict.permanents.contains(&keep) {
            return None;
        }
        let mut moved = Vec::new();
        for &object_id in &conflict.permanents {
            if object_id == keep {
                continue;
            }
            if self.permanents.contains_key(&object_id) {
                self.move_permanent_to_owner_graveyard(object_id);
                moved.push(object_id);
            }
        }
        Some(moved)
    }

    pub(crate) fn move_permanent_to_owner_graveyard(&mut self, object_id: ObjectId) {
        let owner = self.permanents.remove(&object_id).map(|perm| perm.owner);
        let _ = self.attacking_objects.remove(&object_id);
        let _ = self.blitzed.remove(&object_id);
        let _ = self.battles.remove(&object_id);
        for zone in self.zones.values_mut() {
            if zone.kind() == ZoneKind::Battlefield {
                let _ = zone.remove(object_id);
            }
        }
        if let Some(owner_id) = owner
            && let Some(graveyard) = self
                .zones
                .values_mut()
                .find(|z| z.kind() == ZoneKind::Graveyard && z.owner() == Some(owner_id))
        {
            graveyard.push_top(object_id);
        }
    }

    /// Applies previously collected state-based actions simultaneously.
    pub fn apply_sba(&mut self, actions: &[SbaAction]) {
        for &action in actions {
            match action {
                SbaAction::PlayerLoses { player, reason } => {
                    if let Some(state) = self.players.get_mut(&player)
                        && state.status == PlayerStatus::Active
                    {
                        state.status = PlayerStatus::Lost(reason);
                    }
                    self.turn_order.mark_eliminated(player);

                    // CR 800.4a: Objects owned by the eliminated player leave the game, and
                    // permanents they controlled but did not own return to their owners.
                    let mut owned_permanents = Vec::new();
                    let mut returned_permanents = Vec::new();
                    for (&obj_id, perm) in &self.permanents {
                        if perm.owner == player {
                            owned_permanents.push(obj_id);
                        } else if perm.controller == player {
                            returned_permanents.push((obj_id, perm.owner));
                        }
                    }
                    for obj_id in &owned_permanents {
                        let _ = self.permanents.remove(obj_id);
                        let _ = self.attacking_objects.remove(obj_id);
                        let _ = self.blitzed.remove(obj_id);
                        let _ = self.battles.remove(obj_id);
                    }
                    for zone in self.zones.values_mut() {
                        if zone.kind() == ZoneKind::Battlefield {
                            for &obj_id in &owned_permanents {
                                let _ = zone.remove(obj_id);
                            }
                        }
                    }
                    for (obj_id, owner) in returned_permanents {
                        if let Some(perm) = self.permanents.get_mut(&obj_id) {
                            perm.controller = owner;
                        }
                    }
                    let removed_stack = self.stack.remove_where(|item| item.controller() == player);
                    for item in &removed_stack {
                        if let crate::stack::StackItemKind::Spell { object_id, .. } = item.kind {
                            for zone in self.zones.values_mut() {
                                if zone.kind() == ZoneKind::Stack {
                                    let _ = zone.remove(object_id);
                                }
                            }
                        }
                    }
                }
                SbaAction::DestroyPermanent { object_id, .. } => {
                    self.move_permanent_to_owner_graveyard(object_id);
                }
            }
        }
    }

    /// Serializes the game state into a deterministic JSON snapshot.
    pub fn to_snapshot_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Restores a game state from a snapshot produced by [`Self::to_snapshot_json`].
    pub fn from_snapshot_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// Captures a CR 728 illegal-action rollback checkpoint including game state,
    /// deterministic RNG state, and next object ID counter.
    #[must_use]
    pub fn capture_rollback_checkpoint(
        &self,
        checkpoint_id: u64,
        rng_state: u64,
        next_object_id: u64,
    ) -> RollbackCheckpoint {
        let digest_u64 = compute_state_checkpoint_digest(self, rng_state, next_object_id);
        RollbackCheckpoint {
            checkpoint_id,
            state: self.clone(),
            rng_state,
            next_object_id,
            digest_u64,
        }
    }

    /// Restores this game state from a verified CR 728 rollback checkpoint.
    pub fn restore_rollback_checkpoint(
        &mut self,
        checkpoint: &RollbackCheckpoint,
    ) -> Result<(u64, u64), RollbackError> {
        let actual = compute_state_checkpoint_digest(
            &checkpoint.state,
            checkpoint.rng_state,
            checkpoint.next_object_id,
        );
        if actual != checkpoint.digest_u64 {
            return Err(RollbackError::DigestMismatch {
                checkpoint_id: checkpoint.checkpoint_id,
                expected: checkpoint.digest_u64,
                actual,
            });
        }
        *self = checkpoint.state.clone();
        Ok((checkpoint.rng_state, checkpoint.next_object_id))
    }
}

/// Hard ceiling on retained CR 608.2h Last Known Information records.
pub const MAX_LKI_ENTRIES: usize = 1_024;

/// CR 608.2h Last Known Information snapshot captured when an object leaves the battlefield.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastKnownInfo {
    /// Object ID of the departed permanent.
    pub object_id: ObjectId,
    /// Backing card definition ID.
    pub card_def_id: CardDefId,
    /// Controller immediately prior to departure.
    pub controller: PlayerId,
    /// Owner of the object.
    pub owner: PlayerId,
    /// Tapped state immediately prior to departure.
    pub tapped_state: TapState,
    /// Counters present immediately prior to departure.
    pub counters: BTreeMap<CounterKind, u32>,
    /// Effective power immediately prior to departure.
    pub effective_power: i32,
    /// Effective toughness immediately prior to departure.
    pub effective_toughness: i32,
    /// Marked damage immediately prior to departure.
    pub marked_damage: u32,
    /// Whether the permanent was a creature immediately prior to departure.
    pub is_creature: bool,
    /// Destination zone the object moved to when captured.
    pub destination_zone: ZoneKind,
    /// Turn number when departure occurred.
    pub turn_number: u32,
}

impl LastKnownInfo {
    /// Snapshots a live [`PermanentState`] at the instant it leaves the battlefield.
    #[must_use]
    pub fn from_permanent(
        perm: &PermanentState,
        destination_zone: ZoneKind,
        turn_number: u32,
    ) -> Self {
        Self {
            object_id: perm.object_id,
            card_def_id: perm.card_def_id.clone(),
            controller: perm.controller,
            owner: perm.owner,
            tapped_state: perm.tapped_state,
            counters: perm.counters.clone(),
            effective_power: perm.effective_power(),
            effective_toughness: perm.effective_toughness(),
            marked_damage: perm.marked_damage,
            is_creature: perm.is_creature,
            destination_zone,
            turn_number,
        }
    }
}

/// Bounded, deterministic CR 608.2h Last Known Information registry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LkiRegistry {
    entries: BTreeMap<ObjectId, LastKnownInfo>,
    insertion_order: Vec<ObjectId>,
}

impl LkiRegistry {
    /// Creates an empty LKI registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of cached LKI records.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no LKI records are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Clears all stored LKI records.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.insertion_order.clear();
    }

    /// Records LKI for a departing permanent, evicting the oldest entry if at capacity.
    pub fn capture_departure(
        &mut self,
        perm: &PermanentState,
        destination_zone: ZoneKind,
        turn_number: u32,
    ) -> LastKnownInfo {
        let info = LastKnownInfo::from_permanent(perm, destination_zone, turn_number);
        let id = info.object_id;
        if !self.entries.contains_key(&id) {
            if self.insertion_order.len() >= MAX_LKI_ENTRIES {
                let evicted = self.insertion_order.remove(0);
                let _ = self.entries.remove(&evicted);
            }
            self.insertion_order.push(id);
        }
        let _ = self.entries.insert(id, info.clone());
        info
    }

    /// Captures LKI directly from `state.permanents` if `object_id` is currently on battlefield.
    pub fn capture_from_game_state(
        &mut self,
        state: &GameState,
        object_id: ObjectId,
        destination_zone: ZoneKind,
    ) -> Option<LastKnownInfo> {
        let perm = state.permanents.get(&object_id)?;
        Some(self.capture_departure(perm, destination_zone, state.turn_order.turn_number()))
    }

    /// Looks up cached LKI for `object_id`.
    #[must_use]
    pub fn lookup(&self, object_id: ObjectId) -> Option<&LastKnownInfo> {
        self.entries.get(&object_id)
    }

    /// Returns live permanent characteristics if still on the battlefield, otherwise falls
    /// back to cached CR 608.2h Last Known Information.
    #[must_use]
    pub fn get_or_live(&self, state: &GameState, object_id: ObjectId) -> Option<LastKnownInfo> {
        if let Some(perm) = state.permanents.get(&object_id) {
            return Some(LastKnownInfo::from_permanent(
                perm,
                ZoneKind::Battlefield,
                state.turn_order.turn_number(),
            ));
        }
        self.entries.get(&object_id).cloned()
    }
}

/// Errors emitted when validating or restoring a CR 728 rollback checkpoint.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RollbackError {
    /// Stored checkpoint digest did not match the recomputed payload digest.
    #[error(
        "rollback checkpoint {checkpoint_id} digest mismatch: expected {expected:#x}, got {actual:#x}"
    )]
    DigestMismatch {
        checkpoint_id: u64,
        expected: u64,
        actual: u64,
    },
    /// No active rollback checkpoint is present in the journal.
    #[error("no rollback checkpoint available to restore")]
    EmptyJournal,
}

/// Immutable CR 728 snapshot captured prior to attempting a cast or cost payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackCheckpoint {
    /// Monotonic identifier assigned to this checkpoint.
    pub checkpoint_id: u64,
    /// Complete game state captured before tentative mutations.
    pub state: GameState,
    /// Deterministic PRNG seed/state cursor at capture time.
    pub rng_state: u64,
    /// Monotonic object ID allocator cursor at capture time.
    pub next_object_id: u64,
    /// Integrity digest over serialized state, RNG cursor, and object ID cursor.
    pub digest_u64: u64,
}

/// Bounded stack of CR 728 rollback checkpoints supporting nested tentative actions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackJournal {
    checkpoints: Vec<RollbackCheckpoint>,
    next_checkpoint_id: u64,
}

impl RollbackJournal {
    /// Maximum nested rollback checkpoints retained simultaneously.
    pub const MAX_DEPTH: usize = 32;

    /// Creates an empty rollback journal.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of active nested checkpoints.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.checkpoints.len()
    }

    /// Pushes a new checkpoint onto the journal stack, returning its ID.
    pub fn begin(&mut self, state: &GameState, rng_state: u64, next_object_id: u64) -> u64 {
        if self.checkpoints.len() >= Self::MAX_DEPTH {
            let _ = self.checkpoints.remove(0);
        }
        let id = self.next_checkpoint_id;
        self.next_checkpoint_id = self.next_checkpoint_id.saturating_add(1);
        let cp = state.capture_rollback_checkpoint(id, rng_state, next_object_id);
        self.checkpoints.push(cp);
        id
    }

    /// Commits the top checkpoint once an action succeeds legally.
    pub fn commit(&mut self) -> Option<u64> {
        self.checkpoints.pop().map(|cp| cp.checkpoint_id)
    }

    /// Rolls back `state` to the most recent checkpoint when an illegal action fails mid-flight.
    pub fn rollback_last(&mut self, state: &mut GameState) -> Result<(u64, u64), RollbackError> {
        let cp = self.checkpoints.pop().ok_or(RollbackError::EmptyJournal)?;
        state.restore_rollback_checkpoint(&cp)
    }
}

fn compute_state_checkpoint_digest(state: &GameState, rng_state: u64, next_object_id: u64) -> u64 {
    const INIT: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = INIT;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(PRIME);
        }
    };
    mix(&rng_state.to_le_bytes());
    mix(&next_object_id.to_le_bytes());
    let json = serde_json::to_vec(state).unwrap_or_default();
    mix(&json);
    hash
}

/// Typed validation errors for checked permanent counter mutations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum CounterMutationError {
    /// Adding `delta` counters would overflow `u32::MAX`.
    #[error("counter overflow for {kind:?}: {current} + {delta} exceeds u32::MAX")]
    Overflow {
        /// Counter category mutated.
        kind: CounterKind,
        /// Existing counter count prior to mutation.
        current: u32,
        /// Attempted additive delta.
        delta: u32,
    },
    /// Removing `delta` counters would drop below zero.
    #[error("counter underflow for {kind:?}: cannot remove {delta} from {current}")]
    Underflow {
        /// Counter category mutated.
        kind: CounterKind,
        /// Existing counter count prior to mutation.
        current: u32,
        /// Attempted removal count.
        delta: u32,
    },
}

impl PermanentState {
    /// Returns the number of `kind` counters currently on this permanent.
    #[must_use]
    pub fn counter_count_of_kind(&self, kind: CounterKind) -> u32 {
        self.counters.get(&kind).copied().unwrap_or(0)
    }

    /// Adds `amount` counters of `kind`, failing without mutation on `u32` overflow.
    pub fn add_counters_checked(
        &mut self,
        kind: CounterKind,
        amount: u32,
    ) -> Result<u32, CounterMutationError> {
        let current = self.counter_count_of_kind(kind);
        let next = current
            .checked_add(amount)
            .ok_or(CounterMutationError::Overflow {
                kind,
                current,
                delta: amount,
            })?;
        if next == 0 {
            let _ = self.counters.remove(&kind);
        } else {
            let _ = self.counters.insert(kind, next);
        }
        Ok(next)
    }

    /// Removes `amount` counters of `kind`, failing without mutation on underflow and
    /// pruning the counter key when the count reaches zero.
    pub fn remove_counters_checked(
        &mut self,
        kind: CounterKind,
        amount: u32,
    ) -> Result<u32, CounterMutationError> {
        let current = self.counter_count_of_kind(kind);
        let next = current
            .checked_sub(amount)
            .ok_or(CounterMutationError::Underflow {
                kind,
                current,
                delta: amount,
            })?;
        if next == 0 {
            let _ = self.counters.remove(&kind);
        } else {
            let _ = self.counters.insert(kind, next);
        }
        Ok(next)
    }

    /// Applies CR 704.5q `+1/+1` and `-1/-1` counter annihilation via
    /// [`crate::zones::apply_counter_annihilation`].
    pub fn annihilate_plus_minus_sba(&mut self) -> crate::zones::CounterAnnihilationOutcome {
        crate::zones::apply_counter_annihilation(&mut self.counters)
    }
}

/// Deterministic report produced by [`AbilitySnapshot::assert_ability`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbilityAssertionReport {
    /// Permanent object ID queried.
    pub object_id: ObjectId,
    /// Normalized ability/keyword name checked.
    pub ability: String,
    /// Whether the caller expected the ability to be present.
    pub expected_present: bool,
    /// Whether the ability is actually present.
    pub actual_present: bool,
    /// `true` iff `expected_present == actual_present`.
    pub matched: bool,
    /// Human-readable assertion or mismatch diagnostic.
    pub detail: String,
}

/// Deterministic view of a permanent's base and granted abilities supporting
/// keyword assertions and layer-6 ability stripping.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbilitySnapshot {
    /// Printed/base abilities normalized to trimmed lowercase ASCII.
    pub base_abilities: BTreeSet<String>,
    /// Granted abilities (e.g., from Auras, Equipment, or continuous effects).
    pub granted_abilities: BTreeSet<String>,
    /// Whether a layer-6 effect stripped all current abilities.
    pub removed_all: bool,
}

fn normalize_ability_name(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

impl AbilitySnapshot {
    /// Constructs a snapshot from printed/base ability labels.
    #[must_use]
    pub fn new(base: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let base_abilities = base
            .into_iter()
            .map(|s| normalize_ability_name(s.as_ref()))
            .filter(|s| !s.is_empty())
            .collect();
        Self {
            base_abilities,
            granted_abilities: BTreeSet::new(),
            removed_all: false,
        }
    }

    /// Grants an ability to this permanent (visible even after an earlier `remove_all`).
    pub fn grant(&mut self, ability: &str) {
        let norm = normalize_ability_name(ability);
        if !norm.is_empty() {
            let _ = self.granted_abilities.insert(norm);
        }
    }

    /// Strips all base and previously granted abilities (modeling CR 613.1f removal).
    pub fn remove_all_abilities(&mut self) {
        self.removed_all = true;
        self.granted_abilities.clear();
    }

    /// Returns `true` iff `ability` is currently active on this permanent.
    #[must_use]
    pub fn has_ability(&self, ability: &str) -> bool {
        let norm = normalize_ability_name(ability);
        if norm.is_empty() {
            return false;
        }
        self.granted_abilities.contains(&norm)
            || (!self.removed_all && self.base_abilities.contains(&norm))
    }

    /// Returns all currently active abilities in sorted deterministic order.
    #[must_use]
    pub fn effective_abilities(&self) -> Vec<String> {
        let mut all = BTreeSet::new();
        if !self.removed_all {
            all.extend(self.base_abilities.iter().cloned());
        }
        all.extend(self.granted_abilities.iter().cloned());
        all.into_iter().collect()
    }

    /// Evaluates an ability presence/absence assertion with deterministic mismatch detail.
    #[must_use]
    pub fn assert_ability(
        &self,
        object_id: ObjectId,
        ability: &str,
        expected_present: bool,
    ) -> AbilityAssertionReport {
        let norm = normalize_ability_name(ability);
        let actual_present = self.has_ability(&norm);
        let matched = expected_present == actual_present;
        let detail = if matched {
            format!(
                "object {object_id} ability '{norm}' assertion matched (present={actual_present})"
            )
        } else {
            format!(
                "object {object_id} ability '{norm}' mismatch: expected present={expected_present}, actual={actual_present}, effective={:?}",
                self.effective_abilities()
            )
        };
        AbilityAssertionReport {
            object_id,
            ability: norm,
            expected_present,
            actual_present,
            matched,
            detail,
        }
    }
}

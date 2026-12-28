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

use crate::commander::{CommanderTracker, LETHAL_COMMANDER_DAMAGE};
use crate::ids::{CardDefId, ObjectId, PlayerId, ZoneId};
use crate::mana::ManaPool;
use crate::stack::Stack;
use crate::turn::{BeginningStep, Phase, PriorityState, TurnOrder, TurnOrderError};
use crate::zones::{ZoneContents, ZoneKind};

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
        })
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
                    if let Some(state) = self.players.get_mut(&player) {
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
}

//! Deterministic bounded-depth alpha-beta minimax tactical search, snapshot/rollback
//! invariant checks, anti-loop transposition pruning, CR-aligned combat simulation,
//! and unified [`AiStepExecutor`] trait.
//!
//! Pure, clean-room, deterministic, `#![forbid(unsafe_code)]`, pure ASCII, and strictly
//! public-information only (zero hidden-zone peeking, zero network I/O).

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

/// Default bounded alpha-beta search depth.
pub const DEFAULT_MINIMAX_MAX_DEPTH: u8 = 4;

/// Hard ceiling on alpha-beta search depth to guarantee bounded latency.
pub const MAX_MINIMAX_DEPTH: u8 = 8;

/// Default maximum search nodes expanded per ply decision.
pub const DEFAULT_MINIMAX_MAX_NODES: usize = 4_096;

/// Hard ceiling on search nodes expanded per decision.
pub const MAX_MINIMAX_NODES: usize = 65_536;

/// Default maximum times an identical action signature may repeat on one turn.
pub const DEFAULT_MAX_ACTION_REPEAT: u8 = 1;

/// Sentinel evaluation score awarded to a winning/lethal board state.
pub const LETHAL_SCORE: i64 = 10_000_000;

/// Commander combat damage threshold treated as lethal.
pub const COMMANDER_LETHAL_DAMAGE: u32 = 21;

/// Poison counter threshold treated as lethal.
pub const POISON_LETHAL_COUNT: u32 = 10;

/// Compact bitflag representation of combat and static keywords.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct CreatureKeywords(pub u16);

impl CreatureKeywords {
    /// No keywords.
    pub const NONE: Self = Self(0);
    /// Evasion: only blockable by Flying or Reach.
    pub const FLYING: Self = Self(1 << 0);
    /// May block creatures with Flying.
    pub const REACH: Self = Self(1 << 1);
    /// Deals combat damage in the first-strike sub-step.
    pub const FIRST_STRIKE: Self = Self(1 << 2);
    /// Deals combat damage in both first-strike and regular sub-steps.
    pub const DOUBLE_STRIKE: Self = Self(1 << 3);
    /// Any nonzero damage is lethal to creatures.
    pub const DEATHTOUCH: Self = Self(1 << 4);
    /// Excess combat damage carries over to defending player.
    pub const TRAMPLE: Self = Self(1 << 5);
    /// Damage dealt causes controller to gain that much life.
    pub const LIFELINK: Self = Self(1 << 6);
    /// Must be blocked by at least two creatures or none.
    pub const MENACE: Self = Self(1 << 7);
    /// Survives lethal and deathtouch damage.
    pub const INDESTRUCTIBLE: Self = Self(1 << 8);
    /// Attacking does not cause this creature to tap.
    pub const VIGILANCE: Self = Self(1 << 9);
    /// Cannot be targeted by opponent spells or abilities.
    pub const HEXPROOF: Self = Self(1 << 10);
    /// Cannot attack.
    pub const DEFENDER: Self = Self(1 << 11);
    /// Ignores summoning sickness.
    pub const HASTE: Self = Self(1 << 12);
    /// Extra targeting protection surcharge.
    pub const WARD: Self = Self(1 << 13);
    /// Must attack if able.
    pub const MUST_ATTACK: Self = Self(1 << 14);
    /// Must block if able.
    pub const MUST_BLOCK: Self = Self(1 << 15);

    /// Returns `true` when all flags in `other` are set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Combines two keyword sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns `true` if the creature deals damage in the first-strike sub-step.
    #[must_use]
    pub const fn strikes_first(self) -> bool {
        self.contains(Self::FIRST_STRIKE) || self.contains(Self::DOUBLE_STRIKE)
    }

    /// Returns `true` if the creature deals damage in the regular combat damage step.
    #[must_use]
    pub const fn strikes_regular(self) -> bool {
        !self.contains(Self::FIRST_STRIKE) || self.contains(Self::DOUBLE_STRIKE)
    }

    /// Heuristic keyword bonus in evaluation points.
    #[must_use]
    pub const fn eval_bonus(self) -> i64 {
        let mut bonus: i64 = 0;
        if self.contains(Self::FLYING) {
            bonus += 180;
        }
        if self.contains(Self::REACH) {
            bonus += 60;
        }
        if self.contains(Self::FIRST_STRIKE) {
            bonus += 140;
        }
        if self.contains(Self::DOUBLE_STRIKE) {
            bonus += 320;
        }
        if self.contains(Self::DEATHTOUCH) {
            bonus += 190;
        }
        if self.contains(Self::TRAMPLE) {
            bonus += 130;
        }
        if self.contains(Self::LIFELINK) {
            bonus += 150;
        }
        if self.contains(Self::MENACE) {
            bonus += 120;
        }
        if self.contains(Self::INDESTRUCTIBLE) {
            bonus += 340;
        }
        if self.contains(Self::VIGILANCE) {
            bonus += 110;
        }
        if self.contains(Self::HEXPROOF) {
            bonus += 220;
        }
        if self.contains(Self::DEFENDER) {
            bonus -= 140;
        }
        if self.contains(Self::HASTE) {
            bonus += 80;
        }
        if self.contains(Self::WARD) {
            bonus += 100;
        }
        bonus
    }
}

/// Public permanent state tracked by the minimax tactical simulator.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticalPermanent {
    /// Unique object ID on the battlefield.
    pub id: u32,
    /// Current controller seat.
    pub controller: PlayerId,
    /// Original owner seat.
    pub owner: PlayerId,
    /// Pure-ASCII card or token label.
    pub name: String,
    /// Type flag: creature.
    pub is_creature: bool,
    /// Type flag: land.
    pub is_land: bool,
    /// Role flag: commander.
    pub is_commander: bool,
    /// Effective power.
    pub power: i32,
    /// Effective toughness.
    pub toughness: i32,
    /// Marked damage awaiting state-based action cleanup.
    pub damage_marked: i32,
    /// Planeswalker loyalty (0 for non-planeswalkers).
    pub loyalty: i32,
    /// Printed or effective mana value.
    pub mana_value: u32,
    /// Whether the permanent is currently tapped.
    pub tapped: bool,
    /// Whether summoning sickness prevents attacking/tap abilities.
    pub summoning_sick: bool,
    /// Whether the permanent is currently declared as an attacker.
    pub attacking: bool,
    /// Combat and static keyword flags.
    pub keywords: CreatureKeywords,
    /// `true` when this permanent is a copy/clone of another object.
    pub is_copy: bool,
    /// Set when controlled by a player other than its owner.
    pub gained_control_from: Option<PlayerId>,
    /// Expected value per turn from triggered abilities in basis points.
    pub triggered_ev_bps: i32,
    /// `true` when an effect forces this attacker to be blocked if able.
    pub must_be_blocked: bool,
}

impl TacticalPermanent {
    /// Constructs a straightforward creature permanent with sensible defaults.
    #[must_use]
    pub fn creature(
        id: u32,
        controller: PlayerId,
        name: impl Into<String>,
        power: i32,
        toughness: i32,
        keywords: CreatureKeywords,
    ) -> Self {
        Self {
            id,
            controller,
            owner: controller,
            name: name.into(),
            is_creature: true,
            is_land: false,
            is_commander: false,
            power,
            toughness,
            damage_marked: 0,
            loyalty: 0,
            mana_value: (power.max(0) + toughness.max(0)) as u32 / 2,
            tapped: false,
            summoning_sick: false,
            attacking: false,
            keywords,
            is_copy: false,
            gained_control_from: None,
            triggered_ev_bps: 0,
            must_be_blocked: false,
        }
    }
}

/// Public spell or ability currently on the stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticalStackItem {
    /// Unique stack object identifier.
    pub id: u32,
    /// Controller of the stack item.
    pub controller: PlayerId,
    /// Pure-ASCII label.
    pub spell_label: String,
    /// Mana value of the spell or ability.
    pub mana_value: u32,
    /// Estimated tactical value in basis points (positive benefits controller).
    pub value_bps: i32,
    /// Original owner when stolen/redirected.
    pub stolen_from: Option<PlayerId>,
    /// `true` when this stack item counters another spell.
    pub is_counterspell: bool,
    /// Target selection priority bonus in basis points.
    pub target_priority_bps: i32,
    /// Optional targeted permanent or stack object ID.
    pub target_id: Option<u32>,
}

/// Public per-player snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticalPlayerState {
    /// Player seat ID.
    pub id: PlayerId,
    /// Current life total.
    pub life: i32,
    /// Public hand card count (contents are never peeked).
    pub hand_size: u32,
    /// Remaining library card count (ordering is never peeked).
    pub library_size: u32,
    /// Graveyard card count.
    pub graveyard_size: u32,
    /// Mana currently available to spend.
    pub mana_available: u32,
    /// Mana efficiently spent this turn.
    pub mana_spent_this_turn: u32,
    /// Poison counters accumulated.
    pub poison_counters: u32,
    /// Commander combat damage taken per attacking commander seat.
    pub commander_damage_taken: BTreeMap<PlayerId, u32>,
    /// Whether this player has already lost the game.
    pub lost: bool,
}

impl TacticalPlayerState {
    /// Constructs a healthy starting player state.
    #[must_use]
    pub fn new(id: PlayerId, life: i32, mana_available: u32, hand_size: u32) -> Self {
        Self {
            id,
            life,
            hand_size,
            library_size: 40,
            graveyard_size: 0,
            mana_available,
            mana_spent_this_turn: 0,
            poison_counters: 0,
            commander_damage_taken: BTreeMap::new(),
            lost: false,
        }
    }
}

/// Target reference for tactical actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum TacticalTarget {
    /// Target a player seat.
    Player(PlayerId),
    /// Target a battlefield permanent.
    Permanent(u32),
    /// Target an item on the stack.
    StackItem(u32),
}

/// Tactical action modeled by the minimax simulator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action_kind", rename_all = "snake_case")]
pub enum TacticalAction {
    /// Pass priority with no state change.
    PassPriority,
    /// Cast a spell with optional alternate cost, reductions/taxes, targeting, and value deltas.
    CastSpell {
        /// Stable action identifier.
        action_id: String,
        /// Printed mana cost.
        mana_cost: u32,
        /// Optional alternate casting cost (e.g., flashback/free spell/overload).
        alternate_cost: Option<u32>,
        /// Total cost reduction applied.
        cost_reduction: u32,
        /// Total cost tax/increase applied.
        cost_increase: u32,
        /// Intrinsic spell board value in basis points.
        value_bps: i32,
        /// Chosen targets.
        targets: Vec<TacticalTarget>,
        /// Optional distributed target amounts.
        target_amounts: Vec<(TacticalTarget, u32)>,
        /// Cards drawn by the caster.
        draw_cards: u32,
        /// Life delta for caster.
        life_delta_self: i32,
        /// Life delta for primary opponent (negative deals loss).
        life_delta_opp: i32,
        /// Direct damage to primary opponent.
        damage_to_opp: i32,
        /// Permanent destroyed/exiled by this spell.
        remove_permanent_id: Option<u32>,
        /// Stack item countered by this spell.
        counter_stack_id: Option<u32>,
        /// Triggered ability expected value unlocked by casting.
        trigger_ev_bps: i32,
    },
    /// Choose one mode of a modal spell or ability.
    ChooseModal {
        /// Stable action identifier.
        action_id: String,
        /// Chosen mode index.
        mode_index: u8,
        /// Pure-ASCII mode summary.
        mode_label: String,
        /// Effective mana cost.
        mana_cost: u32,
        /// Mode expected value in basis points.
        value_bps: i32,
        /// Optional mode target.
        target: Option<TacticalTarget>,
    },
    /// Copy a spell on the stack or permanent on the battlefield.
    CopySpellOrPermanent {
        /// Stable action identifier.
        action_id: String,
        /// Object ID being copied.
        source_id: u32,
        /// `true` to copy a stack item, `false` to copy a permanent.
        is_stack_item: bool,
        /// Effective mana cost.
        mana_cost: u32,
        /// Expected value of the copy in basis points.
        copied_value_bps: i32,
    },
    /// Gain control of an opponent permanent.
    GainControl {
        /// Stable action identifier.
        action_id: String,
        /// Permanent ID to steal.
        target_id: u32,
        /// Effective mana cost.
        mana_cost: u32,
    },
    /// Activate a permanent or emblem ability.
    ActivateAbility {
        /// Stable action identifier.
        action_id: String,
        /// Source permanent ID.
        source_id: u32,
        /// Effective mana cost.
        mana_cost: u32,
        /// Value delta in basis points.
        value_bps: i32,
        /// Optional target.
        target: Option<TacticalTarget>,
        /// `true` when the ability can be activated repeatedly (watched by anti-loop).
        repeatable: bool,
    },
    /// Declare attackers against a defending seat.
    DeclareAttack {
        /// Attacking permanent IDs.
        attackers: Vec<u32>,
        /// Defending player seat.
        defender: PlayerId,
    },
    /// Declare blocker assignments `(blocker_id, attacker_id)`.
    DeclareBlocks {
        /// Supports multi-blockers on the same attacker.
        assignments: Vec<(u32, u32)>,
    },
    /// Steal and cast an opponent's spell from the stack with optional new target.
    StealAndCastSpell {
        /// Stable action identifier.
        action_id: String,
        /// Stack item ID being stolen.
        stack_item_id: u32,
        /// Effective mana cost paid to steal/recast.
        mana_cost: u32,
        /// Optional redirected target.
        new_target: Option<TacticalTarget>,
        /// Extra value bonus in basis points.
        value_bps: i32,
    },
}

impl TacticalAction {
    /// Returns a concise, deterministic pure-ASCII label for logs, anti-loop checks, and prompts.
    #[must_use]
    pub fn action_signature(&self) -> String {
        match self {
            Self::PassPriority => "pass_priority".to_owned(),
            Self::CastSpell { action_id, .. } => format!("cast:{action_id}"),
            Self::ChooseModal {
                action_id,
                mode_index,
                ..
            } => format!("modal:{action_id}:{mode_index}"),
            Self::CopySpellOrPermanent {
                action_id,
                source_id,
                ..
            } => format!("copy:{action_id}:{source_id}"),
            Self::GainControl {
                action_id,
                target_id,
                ..
            } => format!("gain_control:{action_id}:{target_id}"),
            Self::ActivateAbility {
                action_id,
                source_id,
                ..
            } => format!("activate:{action_id}:{source_id}"),
            Self::DeclareAttack {
                attackers,
                defender,
            } => format!("attack:{defender}:{attackers:?}"),
            Self::DeclareBlocks { assignments } => format!("block:{assignments:?}"),
            Self::StealAndCastSpell {
                action_id,
                stack_item_id,
                ..
            } => format!("steal:{action_id}:{stack_item_id}"),
        }
    }

    /// Returns the effective mana cost after alternate costs, reductions, and taxes.
    #[must_use]
    pub fn effective_mana(&self) -> u32 {
        match self {
            Self::PassPriority | Self::DeclareAttack { .. } | Self::DeclareBlocks { .. } => 0,
            Self::CastSpell {
                mana_cost,
                alternate_cost,
                cost_reduction,
                cost_increase,
                ..
            } => effective_mana_cost(*mana_cost, *alternate_cost, *cost_reduction, *cost_increase),
            Self::ChooseModal { mana_cost, .. }
            | Self::CopySpellOrPermanent { mana_cost, .. }
            | Self::GainControl { mana_cost, .. }
            | Self::ActivateAbility { mana_cost, .. }
            | Self::StealAndCastSpell { mana_cost, .. } => *mana_cost,
        }
    }
}

/// Computes effective mana cost using alternate cost (if chosen), tax increase, and reduction.
#[must_use]
pub const fn effective_mana_cost(
    base_cost: u32,
    alternate_cost: Option<u32>,
    cost_reduction: u32,
    cost_increase: u32,
) -> u32 {
    let base = match alternate_cost {
        Some(alt) => alt,
        None => base_cost,
    };
    base.saturating_add(cost_increase)
        .saturating_sub(cost_reduction)
}

/// Full public tactical board state used by minimax lookahead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacticalBoardState {
    /// Current turn number.
    pub turn_number: u32,
    /// Active turn player.
    pub active_player: PlayerId,
    /// Player currently holding priority.
    pub priority_player: PlayerId,
    /// Public per-player summaries.
    pub players: BTreeMap<PlayerId, TacticalPlayerState>,
    /// Battlefield permanents.
    pub permanents: Vec<TacticalPermanent>,
    /// LIFO stack items.
    pub stack: Vec<TacticalStackItem>,
    /// Action signatures already executed this turn (for anti-loop checks).
    pub action_history: Vec<String>,
    /// Forced block pairs `(blocker_id, attacker_id)` required if legal.
    pub pending_forced_blocks: Vec<(u32, u32)>,
    /// Per-player accumulated bonus score from resolved spells/modals/triggers during lookahead.
    pub accumulated_value_bps: BTreeMap<PlayerId, i64>,
}

impl TacticalBoardState {
    /// Builds a clean two-player board state.
    #[must_use]
    pub fn two_player(p1: PlayerId, p1_life: i32, p2: PlayerId, p2_life: i32, mana: u32) -> Self {
        let mut players = BTreeMap::new();
        players.insert(p1, TacticalPlayerState::new(p1, p1_life, mana, 4));
        players.insert(p2, TacticalPlayerState::new(p2, p2_life, mana, 4));
        Self {
            turn_number: 1,
            active_player: p1,
            priority_player: p1,
            players,
            permanents: Vec::new(),
            stack: Vec::new(),
            action_history: Vec::new(),
            pending_forced_blocks: Vec::new(),
            accumulated_value_bps: BTreeMap::new(),
        }
    }

    /// Computes a deterministic FNV-1a 64-bit hash over the public board state.
    #[must_use]
    pub fn canonical_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        mix_u32(&mut h, self.turn_number);
        mix_u32(&mut h, self.active_player.0);
        mix_u32(&mut h, self.priority_player.0);
        for (pid, val) in &self.accumulated_value_bps {
            mix_u32(&mut h, pid.0);
            mix_i64(&mut h, *val);
        }

        for (pid, ps) in &self.players {
            mix_u32(&mut h, pid.0);
            mix_i32(&mut h, ps.life);
            mix_u32(&mut h, ps.hand_size);
            mix_u32(&mut h, ps.library_size);
            mix_u32(&mut h, ps.graveyard_size);
            mix_u32(&mut h, ps.mana_available);
            mix_u32(&mut h, ps.mana_spent_this_turn);
            mix_u32(&mut h, ps.poison_counters);
            mix_u8(&mut h, u8::from(ps.lost));
            for (cmd_pid, dmg) in &ps.commander_damage_taken {
                mix_u32(&mut h, cmd_pid.0);
                mix_u32(&mut h, *dmg);
            }
        }

        let mut perms: Vec<&TacticalPermanent> = self.permanents.iter().collect();
        perms.sort_by_key(|p| p.id);
        for p in perms {
            mix_u32(&mut h, p.id);
            mix_u32(&mut h, p.controller.0);
            mix_u32(&mut h, p.owner.0);
            mix_i32(&mut h, p.power);
            mix_i32(&mut h, p.toughness);
            mix_i32(&mut h, p.damage_marked);
            mix_i32(&mut h, p.loyalty);
            mix_u8(&mut h, u8::from(p.is_creature));
            mix_u8(&mut h, u8::from(p.is_commander));
            mix_u8(&mut h, u8::from(p.tapped));
            mix_u8(&mut h, u8::from(p.attacking));
            mix_u8(&mut h, u8::from(p.is_copy));
            mix_u8(&mut h, u8::from(p.must_be_blocked));
            mix_u16(&mut h, p.keywords.0);
            mix_i32(&mut h, p.triggered_ev_bps);
        }

        for item in &self.stack {
            mix_u32(&mut h, item.id);
            mix_u32(&mut h, item.controller.0);
            mix_i32(&mut h, item.value_bps);
            mix_u8(&mut h, u8::from(item.is_counterspell));
            mix_u8(&mut h, u8::from(item.stolen_from.is_some()));
            mix_i32(&mut h, item.target_priority_bps);
            mix_u32(&mut h, item.target_id.unwrap_or(0));
        }

        for &(b, a) in &self.pending_forced_blocks {
            mix_u32(&mut h, b);
            mix_u32(&mut h, a);
        }
        h
    }

    /// Captures a deterministic snapshot for speculative search rollback.
    #[must_use]
    pub fn snapshot(&self) -> Self {
        self.clone()
    }

    /// Restores a snapshot and verifies exact state and canonical hash equality.
    pub fn restore_and_verify(&mut self, snap: &Self) -> bool {
        let expected_hash = snap.canonical_hash();
        *self = snap.clone();
        self.canonical_hash() == expected_hash && self == snap
    }

    /// Returns the primary opponent seat (lowest seat ID != `seat`).
    #[must_use]
    pub fn primary_opponent(&self, seat: PlayerId) -> Option<PlayerId> {
        self.players
            .keys()
            .copied()
            .find(|&pid| pid != seat && !self.players.get(&pid).is_some_and(|p| p.lost))
            .or_else(|| self.players.keys().copied().find(|&pid| pid != seat))
    }

    /// Returns the next permanent or stack ID safe for synthesized copies.
    #[must_use]
    pub fn next_synthetic_id(&self) -> u32 {
        let max_perm = self.permanents.iter().map(|p| p.id).max().unwrap_or(0);
        let max_stack = self.stack.iter().map(|s| s.id).max().unwrap_or(0);
        max_perm.max(max_stack).saturating_add(1)
    }
}

/// Evaluation weights for board-state scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardEvalWeights {
    /// Weight per point of life delta.
    pub life_weight: i64,
    /// Weight per point of creature power.
    pub power_weight: i64,
    /// Weight per point of creature toughness.
    pub toughness_weight: i64,
    /// Weight per non-creature permanent mana value.
    pub permanent_mv_weight: i64,
    /// Weight per card in hand.
    pub hand_card_weight: i64,
    /// Weight per mana efficiently spent this turn.
    pub mana_efficiency_weight: i64,
    /// Weight per point of commander combat damage dealt.
    pub commander_damage_weight: i64,
    /// Weight per 1 bps of triggered ability EV or accumulated spell value.
    pub value_bps_weight: i64,
    /// Bonus weight for stealing/controlling an opponent's permanent.
    pub stolen_control_bonus: i64,
    /// Bonus weight for copying an object.
    pub copy_bonus: i64,
}

impl Default for BoardEvalWeights {
    fn default() -> Self {
        Self {
            life_weight: 200,
            power_weight: 180,
            toughness_weight: 120,
            permanent_mv_weight: 140,
            hand_card_weight: 380,
            mana_efficiency_weight: 45,
            commander_damage_weight: 160,
            value_bps_weight: 1,
            stolen_control_bonus: 350,
            copy_bonus: 150,
        }
    }
}

/// Configuration for bounded alpha-beta minimax search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinimaxSearchConfig {
    /// Maximum search depth (clamped to `MAX_MINIMAX_DEPTH`).
    pub max_depth: u8,
    /// Maximum search nodes expanded (clamped to `MAX_MINIMAX_NODES`).
    pub max_nodes: usize,
    /// Maximum repeats of an identical action signature before anti-loop prunes it.
    pub max_action_repeat: u8,
    /// Enables state-hash / action-repeat anti-loop detection.
    pub allow_anti_loop: bool,
    /// Verifies snapshot/rollback hash equality after speculative branches.
    pub verify_rollback: bool,
    /// Heuristic board evaluation weights.
    pub weights: BoardEvalWeights,
}

impl Default for MinimaxSearchConfig {
    fn default() -> Self {
        Self {
            max_depth: DEFAULT_MINIMAX_MAX_DEPTH,
            max_nodes: DEFAULT_MINIMAX_MAX_NODES,
            max_action_repeat: DEFAULT_MAX_ACTION_REPEAT,
            allow_anti_loop: true,
            verify_rollback: true,
            weights: BoardEvalWeights::default(),
        }
    }
}

/// Result of a snapshot/rollback invariant check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackCheckResult {
    /// `true` iff restored state and canonical hash matched the pre-action snapshot.
    pub ok: bool,
    /// Hash before applying the speculative action.
    pub pre_hash: u64,
    /// Hash after applying the speculative action.
    pub post_hash: u64,
    /// Hash after rolling back.
    pub restored_hash: u64,
}

/// Verifies that applying `action` and rolling back leaves the board state bit-exact.
#[must_use]
pub fn verify_rollback_invariant(
    state: &TacticalBoardState,
    actor: PlayerId,
    action: &TacticalAction,
) -> RollbackCheckResult {
    let mut working = state.snapshot();
    let pre_hash = working.canonical_hash();
    let snap = working.snapshot();
    let _applied = apply_tactical_action(&mut working, actor, action);
    let post_hash = working.canonical_hash();
    let ok = working.restore_and_verify(&snap);
    let restored_hash = working.canonical_hash();
    RollbackCheckResult {
        ok,
        pre_hash,
        post_hash,
        restored_hash,
    }
}

/// Evaluates target desirability in basis points for targeting priority heuristics.
#[must_use]
pub fn score_target_choice(
    state: &TacticalBoardState,
    maximizing_player: PlayerId,
    target: TacticalTarget,
    amount: u32,
) -> i64 {
    let amt = i64::from(amount.max(1));
    match target {
        TacticalTarget::Player(pid) => {
            if pid == maximizing_player {
                -500 * amt
            } else {
                let opp_life = state.players.get(&pid).map_or(20, |p| p.life);
                let lethal_bonus = if i64::from(opp_life) <= amt {
                    LETHAL_SCORE / 2
                } else {
                    0
                };
                450 * amt + lethal_bonus
            }
        }
        TacticalTarget::Permanent(perm_id) => {
            let Some(p) = state.permanents.iter().find(|p| p.id == perm_id) else {
                return 0;
            };
            let threat = i64::from(p.power.max(0)) * 180
                + i64::from(p.toughness.max(0)) * 100
                + i64::from(p.mana_value) * 90
                + p.keywords.eval_bonus()
                + i64::from(p.triggered_ev_bps);
            let sign = if p.controller == maximizing_player {
                -1
            } else {
                1
            };
            sign * threat * amt
        }
        TacticalTarget::StackItem(stack_id) => {
            let Some(item) = state.stack.iter().find(|s| s.id == stack_id) else {
                return 0;
            };
            let sign = if item.controller == maximizing_player {
                -1
            } else {
                1
            };
            let val = i64::from(item.value_bps)
                + i64::from(item.target_priority_bps)
                + i64::from(item.mana_value) * 120
                + if item.is_counterspell { 350 } else { 0 };
            sign * val
        }
    }
}

/// Validates basic block legality (ownership, tapping, flying/reach, attacking state,
/// and no duplicate or multi-attacker assignments for a single blocker) plus forced-block
/// and Menace rules against a proposed `(blocker_id, attacker_id)` list.
#[must_use]
pub fn validate_forced_blocks(
    state: &TacticalBoardState,
    defending_player: PlayerId,
    assignments: &[(u32, u32)],
) -> bool {
    let mut seen_blockers: BTreeSet<u32> = BTreeSet::new();
    for &(blocker_id, attacker_id) in assignments {
        // Reject duplicate pairs and assigning one blocker to multiple attackers.
        if !seen_blockers.insert(blocker_id) {
            return false;
        }
        let Some(b) = state.permanents.iter().find(|p| p.id == blocker_id) else {
            return false;
        };
        let Some(a) = state.permanents.iter().find(|p| p.id == attacker_id) else {
            return false;
        };
        if b.controller != defending_player
            || !a.attacking
            || a.controller == defending_player
            || !can_block(b, a)
        {
            return false;
        }
    }

    let assigned_set: BTreeSet<(u32, u32)> = assignments.iter().copied().collect();
    let assigned_blockers = seen_blockers;

    // Check explicit pending forced block pairs.
    for &(blocker_id, attacker_id) in &state.pending_forced_blocks {
        let blocker_ok = state.permanents.iter().find(|p| p.id == blocker_id);
        let attacker_ok = state.permanents.iter().find(|p| p.id == attacker_id);
        if let (Some(b), Some(a)) = (blocker_ok, attacker_ok)
            && b.controller == defending_player
            && b.is_creature
            && !b.tapped
            && a.attacking
            && can_block(b, a)
            && !assigned_set.contains(&(blocker_id, attacker_id))
        {
            return false;
        }
    }

    // Check MUST_BLOCK creatures.
    let attackers: Vec<&TacticalPermanent> = state
        .permanents
        .iter()
        .filter(|p| p.is_creature && p.attacking && p.controller != defending_player)
        .collect();
    for b in state.permanents.iter().filter(|p| {
        p.controller == defending_player
            && p.is_creature
            && !p.tapped
            && p.keywords.contains(CreatureKeywords::MUST_BLOCK)
    }) {
        let has_legal_attacker = attackers.iter().any(|a| can_block(b, a));
        if has_legal_attacker && !assigned_blockers.contains(&b.id) {
            return false;
        }
    }

    // Check must_be_blocked attackers.
    for a in attackers.iter().filter(|a| a.must_be_blocked) {
        let count = assignments.iter().filter(|&&(_, aid)| aid == a.id).count();
        let any_legal_blocker = state.permanents.iter().any(|b| {
            b.controller == defending_player && b.is_creature && !b.tapped && can_block(b, a)
        });
        if any_legal_blocker && count == 0 {
            return false;
        }
    }

    // Check MENACE: an attacker with Menace cannot be blocked by exactly 1 creature.
    for a in attackers
        .iter()
        .filter(|a| a.keywords.contains(CreatureKeywords::MENACE))
    {
        let count = assignments.iter().filter(|&&(_, aid)| aid == a.id).count();
        if count == 1 {
            return false;
        }
    }

    true
}

/// Checks single blocker-to-attacker legality (flying/reach, tapped).
#[must_use]
pub const fn can_block(blocker: &TacticalPermanent, attacker: &TacticalPermanent) -> bool {
    if !blocker.is_creature || blocker.tapped || !attacker.is_creature {
        return false;
    }
    if attacker.keywords.contains(CreatureKeywords::FLYING)
        && !(blocker.keywords.contains(CreatureKeywords::FLYING)
            || blocker.keywords.contains(CreatureKeywords::REACH))
    {
        return false;
    }
    true
}

/// Deterministic heuristic board evaluation from `maximizing_player`'s perspective.
#[must_use]
pub fn evaluate_board(
    state: &TacticalBoardState,
    maximizing_player: PlayerId,
    weights: &BoardEvalWeights,
) -> i64 {
    let Some(self_player) = state.players.get(&maximizing_player) else {
        return -LETHAL_SCORE;
    };
    if self_player.lost
        || self_player.life <= 0
        || self_player.poison_counters >= POISON_LETHAL_COUNT
        || self_player
            .commander_damage_taken
            .values()
            .any(|&d| d >= COMMANDER_LETHAL_DAMAGE)
    {
        return -LETHAL_SCORE;
    }

    let mut total_opponents = 0_usize;
    let mut defeated_opponents = 0_usize;
    let mut score: i64 = 0;

    for (pid, p) in &state.players {
        let life_term = i64::from(p.life) * weights.life_weight;
        let hand_term = i64::from(p.hand_size) * weights.hand_card_weight;
        let mana_eff_term = i64::from(p.mana_spent_this_turn) * weights.mana_efficiency_weight;
        let poison_penalty = i64::from(p.poison_counters) * 280;

        if *pid == maximizing_player {
            score += life_term + hand_term + mana_eff_term - poison_penalty;
        } else {
            total_opponents += 1;
            let opp_lethal = p.lost
                || p.life <= 0
                || p.poison_counters >= POISON_LETHAL_COUNT
                || p.commander_damage_taken
                    .values()
                    .any(|&d| d >= COMMANDER_LETHAL_DAMAGE);
            if opp_lethal {
                defeated_opponents += 1;
            }
            let cmd_dmg = p
                .commander_damage_taken
                .get(&maximizing_player)
                .copied()
                .unwrap_or(0);
            let cmd_bonus = i64::from(cmd_dmg) * weights.commander_damage_weight;
            score -= life_term + hand_term + mana_eff_term - poison_penalty;
            score += cmd_bonus;
        }
    }

    if total_opponents > 0 && defeated_opponents == total_opponents {
        return LETHAL_SCORE;
    }

    for perm in &state.permanents {
        let mut p_val: i64 = if perm.is_creature {
            i64::from(perm.power.max(0)) * weights.power_weight
                + i64::from(perm.toughness.max(0)) * weights.toughness_weight
                + perm.keywords.eval_bonus()
                - i64::from(perm.damage_marked.max(0)) * 40
        } else {
            i64::from(perm.mana_value) * weights.permanent_mv_weight
                + i64::from(perm.loyalty.max(0)) * 120
        };
        p_val += i64::from(perm.triggered_ev_bps);
        if perm.is_copy {
            p_val += weights.copy_bonus;
        }
        if perm.gained_control_from.is_some() {
            p_val += weights.stolen_control_bonus;
        }
        if perm.controller == maximizing_player {
            score += p_val;
        } else {
            score -= p_val;
        }
    }

    for item in &state.stack {
        let s_val = i64::from(item.value_bps)
            + i64::from(item.target_priority_bps)
            + if item.stolen_from.is_some() {
                weights.stolen_control_bonus
            } else {
                0
            };
        if item.controller == maximizing_player {
            score += s_val;
        } else {
            score -= s_val;
        }
    }

    for (&pid, &val) in &state.accumulated_value_bps {
        if pid == maximizing_player {
            score += val * weights.value_bps_weight;
        } else {
            score -= val * weights.value_bps_weight;
        }
    }
    score
}

/// Applies a single [`TacticalAction`] to `state`, mutating it deterministically.
/// Returns `false` if the action is illegal (insufficient mana, forced block violation, etc.).
pub fn apply_tactical_action(
    state: &mut TacticalBoardState,
    actor: PlayerId,
    action: &TacticalAction,
) -> bool {
    let eff_mana = action.effective_mana();
    if eff_mana > 0 {
        let Some(p) = state.players.get_mut(&actor) else {
            return false;
        };
        if p.mana_available < eff_mana {
            return false;
        }
        p.mana_available -= eff_mana;
        p.mana_spent_this_turn = p.mana_spent_this_turn.saturating_add(eff_mana);
    }

    match action {
        TacticalAction::PassPriority => true,
        TacticalAction::CastSpell {
            value_bps,
            targets,
            target_amounts,
            draw_cards,
            life_delta_self,
            life_delta_opp,
            damage_to_opp,
            remove_permanent_id,
            counter_stack_id,
            trigger_ev_bps,
            ..
        } => {
            if let Some(p) = state.players.get_mut(&actor) {
                p.hand_size = p.hand_size.saturating_add(*draw_cards);
                p.library_size = p.library_size.saturating_sub(*draw_cards);
                p.life = p.life.saturating_add(*life_delta_self);
            }
            if let Some(opp_id) = state.primary_opponent(actor)
                && let Some(opp) = state.players.get_mut(&opp_id)
            {
                opp.life = opp.life.saturating_add(*life_delta_opp);
                opp.life = opp.life.saturating_sub(*damage_to_opp);
                if opp.life <= 0 {
                    opp.lost = true;
                }
            }
            if let Some(rem_id) = remove_permanent_id {
                state.permanents.retain(|p| p.id != *rem_id);
            }
            if let Some(ctr_id) = counter_stack_id {
                state.stack.retain(|s| s.id != *ctr_id);
            }
            let target_bonus: i64 = targets
                .iter()
                .map(|&t| score_target_choice(state, actor, t, 1))
                .chain(
                    target_amounts
                        .iter()
                        .map(|&(t, amt)| score_target_choice(state, actor, t, amt)),
                )
                .sum();
            let clamped_target_bonus = target_bonus.clamp(-5_000, 5_000);
            let delta = i64::from(*value_bps) + i64::from(*trigger_ev_bps) + clamped_target_bonus;
            *state.accumulated_value_bps.entry(actor).or_insert(0) += delta;
            state.action_history.push(action.action_signature());
            true
        }
        TacticalAction::ChooseModal {
            value_bps, target, ..
        } => {
            let t_bonus = target
                .map_or(0, |t| score_target_choice(state, actor, t, 1))
                .clamp(-5_000, 5_000);
            let delta = i64::from(*value_bps) + t_bonus;
            *state.accumulated_value_bps.entry(actor).or_insert(0) += delta;
            state.action_history.push(action.action_signature());
            true
        }
        TacticalAction::CopySpellOrPermanent {
            source_id,
            is_stack_item,
            copied_value_bps,
            ..
        } => {
            let next_id = state.next_synthetic_id();
            if *is_stack_item {
                if let Some(orig) = state.stack.iter().find(|s| s.id == *source_id).cloned() {
                    let mut copy = orig;
                    copy.id = next_id;
                    copy.controller = actor;
                    copy.value_bps = copy.value_bps.max(*copied_value_bps);
                    state.stack.push(copy);
                } else {
                    return false;
                }
            } else if let Some(orig) = state
                .permanents
                .iter()
                .find(|p| p.id == *source_id)
                .cloned()
            {
                let mut copy = orig;
                copy.id = next_id;
                copy.controller = actor;
                copy.owner = actor;
                copy.is_copy = true;
                copy.attacking = false;
                state.permanents.push(copy);
            } else {
                return false;
            }
            state.action_history.push(action.action_signature());
            true
        }
        TacticalAction::GainControl { target_id, .. } => {
            let Some(perm) = state.permanents.iter_mut().find(|p| p.id == *target_id) else {
                return false;
            };
            if perm.controller == actor {
                return false;
            }
            perm.gained_control_from = Some(perm.controller);
            perm.controller = actor;
            perm.summoning_sick = true;
            perm.attacking = false;
            state.action_history.push(action.action_signature());
            true
        }
        TacticalAction::ActivateAbility {
            source_id,
            value_bps,
            target,
            ..
        } => {
            if !state.permanents.iter().any(|p| p.id == *source_id) {
                return false;
            }
            let t_bonus = target
                .map_or(0, |t| score_target_choice(state, actor, t, 1))
                .clamp(-5_000, 5_000);
            let delta = i64::from(*value_bps) + t_bonus;
            *state.accumulated_value_bps.entry(actor).or_insert(0) += delta;
            state.action_history.push(action.action_signature());
            true
        }
        TacticalAction::DeclareAttack {
            attackers,
            defender,
        } => {
            let mut total_dmg: i32 = 0;
            let mut total_lifelink: i32 = 0;
            let mut cmd_dmg: u32 = 0;

            for &aid in attackers {
                let Some(att) = state.permanents.iter_mut().find(|p| p.id == aid) else {
                    continue;
                };
                if att.controller != actor
                    || !att.is_creature
                    || att.tapped
                    || att.keywords.contains(CreatureKeywords::DEFENDER)
                    || (att.summoning_sick && !att.keywords.contains(CreatureKeywords::HASTE))
                {
                    continue;
                }
                att.attacking = true;
                if !att.keywords.contains(CreatureKeywords::VIGILANCE) {
                    att.tapped = true;
                }
                let strikes = if att.keywords.contains(CreatureKeywords::DOUBLE_STRIKE) {
                    2
                } else {
                    1
                };
                let dmg = att.power.max(0) * strikes;
                total_dmg = total_dmg.saturating_add(dmg);
                if att.keywords.contains(CreatureKeywords::LIFELINK) {
                    total_lifelink = total_lifelink.saturating_add(dmg);
                }
                if att.is_commander {
                    cmd_dmg = cmd_dmg.saturating_add(dmg as u32);
                }
            }

            if let Some(def) = state.players.get_mut(defender) {
                def.life = def.life.saturating_sub(total_dmg);
                if cmd_dmg > 0 {
                    let entry = def.commander_damage_taken.entry(actor).or_insert(0);
                    *entry = entry.saturating_add(cmd_dmg);
                    if *entry >= COMMANDER_LETHAL_DAMAGE {
                        def.lost = true;
                    }
                }
                if def.life <= 0 {
                    def.lost = true;
                }
            }
            if total_lifelink > 0
                && let Some(att_p) = state.players.get_mut(&actor)
            {
                att_p.life = att_p.life.saturating_add(total_lifelink);
            }
            state.action_history.push(action.action_signature());
            true
        }
        TacticalAction::DeclareBlocks { assignments } => {
            if !validate_forced_blocks(state, actor, assignments) {
                return false;
            }
            simulate_multi_blocker_combat(state, actor, assignments);
            state.action_history.push(action.action_signature());
            true
        }
        TacticalAction::StealAndCastSpell {
            stack_item_id,
            new_target,
            value_bps,
            ..
        } => {
            let Some(item) = state.stack.iter_mut().find(|s| s.id == *stack_item_id) else {
                return false;
            };
            if item.controller == actor {
                return false;
            }
            item.stolen_from = Some(item.controller);
            item.controller = actor;
            if let Some(TacticalTarget::Permanent(pid) | TacticalTarget::StackItem(pid)) =
                new_target
            {
                item.target_id = Some(*pid);
            }
            item.value_bps = item.value_bps.saturating_add(*value_bps);
            state.action_history.push(action.action_signature());
            true
        }
    }
}

fn refresh_player_lost(p: &mut TacticalPlayerState) {
    p.lost = p.life <= 0
        || p.poison_counters >= POISON_LETHAL_COUNT
        || p.commander_damage_taken
            .values()
            .any(|&d| d >= COMMANDER_LETHAL_DAMAGE);
}

/// Resolves multi-blocker combat (first strike, double strike, deathtouch, trample,
/// indestructible, lifelink) and removes destroyed creatures cleanly.
fn simulate_multi_blocker_combat(
    state: &mut TacticalBoardState,
    defending_player: PlayerId,
    assignments: &[(u32, u32)],
) {
    let mut blockers_by_attacker: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(b_id, a_id) in assignments {
        blockers_by_attacker.entry(a_id).or_default().push(b_id);
    }

    let mut attacker_ids: Vec<u32> = state
        .permanents
        .iter()
        .filter(|p| p.is_creature && p.attacking && p.controller != defending_player)
        .map(|p| p.id)
        .collect();
    attacker_ids.sort_unstable();

    let mut destroyed: BTreeSet<u32> = BTreeSet::new();
    let mut att_life_gain: BTreeMap<PlayerId, i32> = BTreeMap::new();
    let mut def_life_gain: i32 = 0;
    let mut def_life_loss: i32 = 0;

    for a_id in attacker_ids {
        let Some(att_idx) = state.permanents.iter().position(|p| p.id == a_id) else {
            continue;
        };
        let att = state.permanents[att_idx].clone();
        let b_ids = blockers_by_attacker.remove(&a_id).unwrap_or_default();

        if b_ids.is_empty() {
            // Unblocked attacker already dealt damage during DeclareAttack.
            continue;
        }

        let mut att_trample_excess = 0_i32;

        // First-strike sub-step.
        let mut rem_att_power = if att.keywords.strikes_first() {
            att.power.max(0)
        } else {
            0
        };
        if rem_att_power > 0 {
            let mut trample_excess = 0_i32;
            for (b_pos, &b_id) in b_ids.iter().enumerate() {
                if rem_att_power <= 0 {
                    break;
                }
                let is_last = b_pos + 1 == b_ids.len();
                if let Some(b) = state.permanents.iter_mut().find(|p| p.id == b_id) {
                    let lethal = if att.keywords.contains(CreatureKeywords::DEATHTOUCH) {
                        1
                    } else {
                        (b.toughness - b.damage_marked).max(1)
                    };
                    // CR 510.1c: without trample, all remaining damage is assigned to the last blocker.
                    let dealt = if is_last && !att.keywords.contains(CreatureKeywords::TRAMPLE) {
                        rem_att_power
                    } else {
                        rem_att_power.min(lethal)
                    };
                    rem_att_power -= dealt;
                    b.damage_marked += dealt;
                    if att.keywords.contains(CreatureKeywords::LIFELINK) {
                        *att_life_gain.entry(att.controller).or_insert(0) += dealt;
                    }
                    let dies = (b.damage_marked >= b.toughness
                        || att.keywords.contains(CreatureKeywords::DEATHTOUCH))
                        && !b.keywords.contains(CreatureKeywords::INDESTRUCTIBLE);
                    if dies {
                        destroyed.insert(b.id);
                    }
                }
            }
            if rem_att_power > 0 && att.keywords.contains(CreatureKeywords::TRAMPLE) {
                trample_excess += rem_att_power;
            }
            if trample_excess > 0 {
                def_life_loss += trample_excess;
                att_trample_excess += trample_excess;
                if att.keywords.contains(CreatureKeywords::LIFELINK) {
                    *att_life_gain.entry(att.controller).or_insert(0) += trample_excess;
                }
            }
        }

        // Surviving first-strike blockers strike back.
        let mut att_total_damage_taken = 0_i32;
        let mut att_hit_by_deathtouch = false;
        for &b_id in &b_ids {
            if destroyed.contains(&b_id) {
                continue;
            }
            if let Some(b) = state.permanents.iter().find(|p| p.id == b_id)
                && b.keywords.strikes_first()
            {
                let dmg = b.power.max(0);
                att_total_damage_taken += dmg;
                if dmg > 0 && b.keywords.contains(CreatureKeywords::DEATHTOUCH) {
                    att_hit_by_deathtouch = true;
                }
                if b.keywords.contains(CreatureKeywords::LIFELINK) {
                    def_life_gain += dmg;
                }
            }
        }
        if (att_total_damage_taken >= att.toughness || att_hit_by_deathtouch)
            && !att.keywords.contains(CreatureKeywords::INDESTRUCTIBLE)
        {
            destroyed.insert(att.id);
        }

        // Regular combat damage step.
        if !destroyed.contains(&att.id) && att.keywords.strikes_regular() {
            let mut reg_power = att.power.max(0);
            for (b_pos, &b_id) in b_ids.iter().enumerate() {
                if reg_power <= 0 {
                    break;
                }
                if destroyed.contains(&b_id) {
                    continue;
                }
                let is_last = b_ids[b_pos + 1..]
                    .iter()
                    .all(|next_id| destroyed.contains(next_id));
                if let Some(b) = state.permanents.iter_mut().find(|p| p.id == b_id) {
                    let lethal = if att.keywords.contains(CreatureKeywords::DEATHTOUCH) {
                        1
                    } else {
                        (b.toughness - b.damage_marked).max(1)
                    };
                    // CR 510.1c: without trample, all remaining damage is assigned to the last surviving blocker.
                    let dealt = if is_last && !att.keywords.contains(CreatureKeywords::TRAMPLE) {
                        reg_power
                    } else {
                        reg_power.min(lethal)
                    };
                    reg_power -= dealt;
                    b.damage_marked += dealt;
                    if att.keywords.contains(CreatureKeywords::LIFELINK) {
                        *att_life_gain.entry(att.controller).or_insert(0) += dealt;
                    }
                    let dies = (b.damage_marked >= b.toughness
                        || att.keywords.contains(CreatureKeywords::DEATHTOUCH))
                        && !b.keywords.contains(CreatureKeywords::INDESTRUCTIBLE);
                    if dies {
                        destroyed.insert(b.id);
                    }
                }
            }
            if reg_power > 0 && att.keywords.contains(CreatureKeywords::TRAMPLE) {
                def_life_loss += reg_power;
                att_trample_excess += reg_power;
                if att.keywords.contains(CreatureKeywords::LIFELINK) {
                    *att_life_gain.entry(att.controller).or_insert(0) += reg_power;
                }
            }
        }

        // Surviving regular blockers strike back.
        for &b_id in &b_ids {
            if destroyed.contains(&b_id) {
                continue;
            }
            if let Some(b) = state.permanents.iter().find(|p| p.id == b_id)
                && b.keywords.strikes_regular()
            {
                let dmg = b.power.max(0);
                att_total_damage_taken += dmg;
                if dmg > 0 && b.keywords.contains(CreatureKeywords::DEATHTOUCH) {
                    att_hit_by_deathtouch = true;
                }
                if b.keywords.contains(CreatureKeywords::LIFELINK) {
                    def_life_gain += dmg;
                }
            }
        }
        if (att_total_damage_taken >= att.toughness || att_hit_by_deathtouch)
            && !att.keywords.contains(CreatureKeywords::INDESTRUCTIBLE)
        {
            destroyed.insert(att.id);
        }

        // Roll back pre-credited unblocked DeclareAttack damage, commander damage, and lifelink.
        let blocked_strikes = if att.keywords.contains(CreatureKeywords::DOUBLE_STRIKE) {
            2
        } else {
            1
        };
        let pre_dmg = att.power.max(0) * blocked_strikes;
        if let Some(def) = state.players.get_mut(&defending_player) {
            def.life = def.life.saturating_add(pre_dmg);
            if att.is_commander {
                let pre_cmd = pre_dmg as u32;
                let excess_cmd = att_trample_excess.max(0) as u32;
                if let Some(entry) = def.commander_damage_taken.get_mut(&att.controller) {
                    *entry = entry.saturating_sub(pre_cmd).saturating_add(excess_cmd);
                } else if excess_cmd > 0 {
                    def.commander_damage_taken
                        .insert(att.controller, excess_cmd);
                }
            }
            refresh_player_lost(def);
        }
        if att.keywords.contains(CreatureKeywords::LIFELINK)
            && let Some(att_p) = state.players.get_mut(&att.controller)
        {
            att_p.life = att_p.life.saturating_sub(pre_dmg);
        }
    }

    if let Some(def) = state.players.get_mut(&defending_player) {
        def.life = def
            .life
            .saturating_add(def_life_gain)
            .saturating_sub(def_life_loss);
        refresh_player_lost(def);
    }
    for (pid, gain) in att_life_gain {
        if let Some(p) = state.players.get_mut(&pid) {
            p.life = p.life.saturating_add(gain);
        }
    }

    state.permanents.retain(|p| !destroyed.contains(&p.id));
    for p in &mut state.permanents {
        p.attacking = false;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TranspositionFlag {
    Exact,
    LowerBound,
    UpperBound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TranspositionEntry {
    depth: u8,
    score: i64,
    flag: TranspositionFlag,
}

/// Telemetry emitted by a minimax search invocation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinimaxSearchStats {
    /// Total search nodes evaluated.
    pub nodes_visited: usize,
    /// Alpha-beta pruning cutoffs performed.
    pub cutoffs: usize,
    /// Transposition table cache hits.
    pub tt_hits: usize,
    /// Candidate actions skipped due to anti-loop detection.
    pub loop_pruned: usize,
    /// Deepest search ply reached.
    pub max_depth_reached: u8,
    /// `true` when every speculative branch verified snapshot/rollback equality.
    pub rollback_verified: bool,
    /// Elapsed wall-clock time in microseconds (0 in deterministic stubs).
    pub elapsed_us: u64,
}

/// Outcome returned by [`search_minimax`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinimaxDecision {
    /// Index into the supplied `candidates` slice.
    pub selected_index: usize,
    /// Selected action clone.
    pub selected_action: TacticalAction,
    /// Best minimax evaluation score.
    pub score: i64,
    /// Per-candidate scores sorted descending by score, then ascending by index.
    pub ranked_actions: Vec<(usize, i64)>,
    /// Bounded search telemetry.
    pub stats: MinimaxSearchStats,
}

/// Returns `true` when `action` would violate the configured anti-loop repeat cap.
#[must_use]
pub fn is_looping_action(
    state: &TacticalBoardState,
    action: &TacticalAction,
    max_repeat: u8,
) -> bool {
    let sig = action.action_signature();
    if sig == "pass_priority" {
        return false;
    }
    let repeats = state
        .action_history
        .iter()
        .filter(|s| s.as_str() == sig)
        .count();
    repeats >= usize::from(max_repeat)
}

/// Runs deterministic bounded alpha-beta minimax over `candidates` with optional
/// opponent reply ply (`opponent_responses`), transposition table memoization,
/// anti-loop deduplication, and snapshot/rollback verification.
#[must_use]
pub fn search_minimax(
    state: &TacticalBoardState,
    candidates: &[TacticalAction],
    opponent_responses: &[TacticalAction],
    config: &MinimaxSearchConfig,
) -> MinimaxDecision {
    if candidates.is_empty() {
        return MinimaxDecision {
            selected_index: 0,
            selected_action: TacticalAction::PassPriority,
            score: evaluate_board(state, state.priority_player, &config.weights),
            ranked_actions: Vec::new(),
            stats: MinimaxSearchStats {
                nodes_visited: 1,
                rollback_verified: true,
                ..MinimaxSearchStats::default()
            },
        };
    }

    let max_depth = config.max_depth.clamp(1, MAX_MINIMAX_DEPTH);
    let max_nodes = config.max_nodes.clamp(1, MAX_MINIMAX_NODES);
    let max_player = state.priority_player;
    let opp_player = state.primary_opponent(max_player);
    let mut stats = MinimaxSearchStats {
        rollback_verified: true,
        ..MinimaxSearchStats::default()
    };
    let mut tt: BTreeMap<(u64, u8), TranspositionEntry> = BTreeMap::new();
    let mut seen_root_hashes: BTreeSet<u64> = BTreeSet::new();
    let mut ranked: Vec<(usize, i64)> = Vec::with_capacity(candidates.len());
    let mut alpha = i64::MIN / 4;
    let beta = i64::MAX / 4;
    let base_hash = state.canonical_hash();

    for (idx, action) in candidates.iter().enumerate() {
        if stats.nodes_visited >= max_nodes {
            break;
        }
        if config.allow_anti_loop && is_looping_action(state, action, config.max_action_repeat) {
            stats.loop_pruned += 1;
            continue;
        }

        let mut working = state.snapshot();
        let snap = if config.verify_rollback {
            Some(working.snapshot())
        } else {
            None
        };

        if !apply_tactical_action(&mut working, max_player, action) {
            continue;
        }

        let post_hash = working.canonical_hash();
        if config.allow_anti_loop
            && !matches!(action, TacticalAction::PassPriority)
            && post_hash == base_hash
            && seen_root_hashes.contains(&post_hash)
        {
            stats.loop_pruned += 1;
            continue;
        }
        seen_root_hashes.insert(post_hash);

        stats.nodes_visited += 1;
        stats.max_depth_reached = stats.max_depth_reached.max(1);

        let score = if !opponent_responses.is_empty() && max_depth >= 2 {
            if let Some(opp) = opp_player {
                working.priority_player = opp;
                alpha_beta_reply(
                    &mut working,
                    max_player,
                    opp,
                    opponent_responses,
                    max_depth - 1,
                    alpha,
                    beta,
                    false,
                    max_nodes,
                    config,
                    &mut tt,
                    &mut stats,
                )
            } else {
                evaluate_board(&working, max_player, &config.weights)
            }
        } else {
            evaluate_board(&working, max_player, &config.weights)
        };

        if let Some(ref s) = snap
            && !working.restore_and_verify(s)
        {
            stats.rollback_verified = false;
        }

        if score > alpha {
            alpha = score;
        }
        ranked.push((idx, score));
    }

    if ranked.is_empty() {
        return MinimaxDecision {
            selected_index: 0,
            selected_action: candidates[0].clone(),
            score: evaluate_board(state, max_player, &config.weights),
            ranked_actions: vec![(0, evaluate_board(state, max_player, &config.weights))],
            stats,
        };
    }

    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let (selected_index, score) = ranked[0];
    MinimaxDecision {
        selected_index,
        selected_action: candidates[selected_index].clone(),
        score,
        ranked_actions: ranked,
        stats,
    }
}

/// Multi-ply alpha-beta search using a caller-supplied action generator.
#[must_use]
pub fn search_minimax_with_generator<F>(
    state: &TacticalBoardState,
    config: &MinimaxSearchConfig,
    generator: &F,
) -> MinimaxDecision
where
    F: Fn(&TacticalBoardState, PlayerId) -> Vec<TacticalAction>,
{
    let max_player = state.priority_player;
    let candidates = generator(state, max_player);
    let max_depth = config.max_depth.clamp(1, MAX_MINIMAX_DEPTH);
    let max_nodes = config.max_nodes.clamp(1, MAX_MINIMAX_NODES);
    let mut stats = MinimaxSearchStats {
        rollback_verified: true,
        ..MinimaxSearchStats::default()
    };
    let mut tt: BTreeMap<(u64, u8), TranspositionEntry> = BTreeMap::new();
    let mut ranked: Vec<(usize, i64)> = Vec::with_capacity(candidates.len());

    if candidates.is_empty() {
        return MinimaxDecision {
            selected_index: 0,
            selected_action: TacticalAction::PassPriority,
            score: evaluate_board(state, max_player, &config.weights),
            ranked_actions: Vec::new(),
            stats,
        };
    }

    let mut alpha = i64::MIN / 4;
    let beta = i64::MAX / 4;
    let opp = state.primary_opponent(max_player);

    for (idx, action) in candidates.iter().enumerate() {
        if stats.nodes_visited >= max_nodes {
            break;
        }
        if config.allow_anti_loop && is_looping_action(state, action, config.max_action_repeat) {
            stats.loop_pruned += 1;
            continue;
        }
        let mut working = state.snapshot();
        let snap = if config.verify_rollback {
            Some(working.snapshot())
        } else {
            None
        };
        if !apply_tactical_action(&mut working, max_player, action) {
            continue;
        }
        stats.nodes_visited += 1;
        let next_player = opp.unwrap_or(max_player);
        working.priority_player = next_player;
        let score = alpha_beta_gen(
            &mut working,
            max_player,
            next_player,
            max_depth - 1,
            alpha,
            beta,
            next_player == max_player,
            max_nodes,
            config,
            generator,
            &mut tt,
            &mut stats,
        );
        if let Some(ref s) = snap
            && !working.restore_and_verify(s)
        {
            stats.rollback_verified = false;
        }
        if score > alpha {
            alpha = score;
        }
        ranked.push((idx, score));
    }

    if ranked.is_empty() {
        let base_score = evaluate_board(state, max_player, &config.weights);
        return MinimaxDecision {
            selected_index: 0,
            selected_action: candidates[0].clone(),
            score: base_score,
            ranked_actions: vec![(0, base_score)],
            stats,
        };
    }

    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let (selected_index, score) = ranked[0];
    MinimaxDecision {
        selected_index,
        selected_action: candidates[selected_index].clone(),
        score,
        ranked_actions: ranked,
        stats,
    }
}

#[allow(clippy::too_many_arguments)]
fn alpha_beta_reply(
    state: &mut TacticalBoardState,
    max_player: PlayerId,
    actor: PlayerId,
    responses: &[TacticalAction],
    depth: u8,
    mut alpha: i64,
    mut beta: i64,
    maximizing: bool,
    max_nodes: usize,
    config: &MinimaxSearchConfig,
    tt: &mut BTreeMap<(u64, u8), TranspositionEntry>,
    stats: &mut MinimaxSearchStats,
) -> i64 {
    if depth == 0 || stats.nodes_visited >= max_nodes {
        return evaluate_board(state, max_player, &config.weights);
    }
    let key = (state.canonical_hash(), depth);
    if let Some(entry) = tt.get(&key)
        && entry.depth >= depth
    {
        stats.tt_hits += 1;
        match entry.flag {
            TranspositionFlag::Exact => return entry.score,
            TranspositionFlag::LowerBound if entry.score > alpha => alpha = entry.score,
            TranspositionFlag::UpperBound if entry.score < beta => beta = entry.score,
            _ => {}
        }
        if alpha >= beta {
            stats.cutoffs += 1;
            return entry.score;
        }
    }

    let orig_alpha = alpha;
    let orig_beta = beta;
    let mut best = if maximizing {
        i64::MIN / 4
    } else {
        i64::MAX / 4
    };
    let mut expanded = false;

    for action in responses {
        if stats.nodes_visited >= max_nodes {
            break;
        }
        let snap = state.snapshot();
        if !apply_tactical_action(state, actor, action) {
            continue;
        }
        expanded = true;
        stats.nodes_visited += 1;
        stats.max_depth_reached = stats
            .max_depth_reached
            .max(config.max_depth.saturating_sub(depth) + 1);
        let val = evaluate_board(state, max_player, &config.weights);
        if config.verify_rollback && !state.restore_and_verify(&snap) {
            stats.rollback_verified = false;
        } else if !config.verify_rollback {
            *state = snap;
        }

        if maximizing {
            if val > best {
                best = val;
            }
            if best > alpha {
                alpha = best;
            }
        } else {
            if val < best {
                best = val;
            }
            if best < beta {
                beta = best;
            }
        }
        if alpha >= beta {
            stats.cutoffs += 1;
            break;
        }
    }

    if !expanded {
        best = evaluate_board(state, max_player, &config.weights);
    }
    let flag = if best <= orig_alpha {
        TranspositionFlag::UpperBound
    } else if best >= orig_beta {
        TranspositionFlag::LowerBound
    } else {
        TranspositionFlag::Exact
    };
    tt.insert(
        key,
        TranspositionEntry {
            depth,
            score: best,
            flag,
        },
    );
    best
}

#[allow(clippy::too_many_arguments)]
fn alpha_beta_gen<F>(
    state: &mut TacticalBoardState,
    max_player: PlayerId,
    actor: PlayerId,
    depth: u8,
    mut alpha: i64,
    mut beta: i64,
    maximizing: bool,
    max_nodes: usize,
    config: &MinimaxSearchConfig,
    generator: &F,
    tt: &mut BTreeMap<(u64, u8), TranspositionEntry>,
    stats: &mut MinimaxSearchStats,
) -> i64
where
    F: Fn(&TacticalBoardState, PlayerId) -> Vec<TacticalAction>,
{
    let cur_eval = evaluate_board(state, max_player, &config.weights);
    if cur_eval >= LETHAL_SCORE {
        return cur_eval + i64::from(depth);
    }
    if cur_eval <= -LETHAL_SCORE {
        return cur_eval - i64::from(depth);
    }
    if depth == 0 || stats.nodes_visited >= max_nodes {
        return cur_eval;
    }

    let key = (state.canonical_hash(), depth);
    if let Some(entry) = tt.get(&key)
        && entry.depth >= depth
    {
        stats.tt_hits += 1;
        match entry.flag {
            TranspositionFlag::Exact => return entry.score,
            TranspositionFlag::LowerBound if entry.score > alpha => alpha = entry.score,
            TranspositionFlag::UpperBound if entry.score < beta => beta = entry.score,
            _ => {}
        }
        if alpha >= beta {
            stats.cutoffs += 1;
            return entry.score;
        }
    }

    let actions = generator(state, actor);
    if actions.is_empty() {
        return cur_eval;
    }
    let next_player = state.primary_opponent(actor).unwrap_or(max_player);
    let orig_alpha = alpha;
    let orig_beta = beta;
    let mut best = if maximizing {
        i64::MIN / 4
    } else {
        i64::MAX / 4
    };
    let mut expanded = false;

    for action in &actions {
        if stats.nodes_visited >= max_nodes {
            break;
        }
        if config.allow_anti_loop && is_looping_action(state, action, config.max_action_repeat) {
            stats.loop_pruned += 1;
            continue;
        }
        let snap = state.snapshot();
        if !apply_tactical_action(state, actor, action) {
            continue;
        }
        expanded = true;
        stats.nodes_visited += 1;
        let current_ply = config.max_depth.saturating_sub(depth) + 1;
        stats.max_depth_reached = stats.max_depth_reached.max(current_ply);
        state.priority_player = next_player;
        let val = alpha_beta_gen(
            state,
            max_player,
            next_player,
            depth - 1,
            alpha,
            beta,
            next_player == max_player,
            max_nodes,
            config,
            generator,
            tt,
            stats,
        );
        if config.verify_rollback && !state.restore_and_verify(&snap) {
            stats.rollback_verified = false;
        } else if !config.verify_rollback {
            *state = snap;
        }

        if maximizing {
            if val > best {
                best = val;
            }
            if best > alpha {
                alpha = best;
            }
        } else {
            if val < best {
                best = val;
            }
            if best < beta {
                beta = best;
            }
        }
        if alpha >= beta {
            stats.cutoffs += 1;
            break;
        }
    }

    if !expanded {
        best = cur_eval;
    }
    let flag = if best <= orig_alpha {
        TranspositionFlag::UpperBound
    } else if best >= orig_beta {
        TranspositionFlag::LowerBound
    } else {
        TranspositionFlag::Exact
    };
    tt.insert(
        key,
        TranspositionEntry {
            depth,
            score: best,
            flag,
        },
    );
    best
}

/// Source that produced an [`AiStepDecision`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiDecisionSource {
    /// Pure deterministic minimax alpha-beta search.
    Minimax,
    /// Local Qwen-4 tactical model reranked a legal candidate.
    Qwen4Ranked,
    /// Failed closed to deterministic minimax fallback.
    MinimaxFallback,
}

/// Unified input passed to any [`AiStepExecutor`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiStepRequest {
    /// Public tactical board snapshot.
    pub state: TacticalBoardState,
    /// Legal candidate actions available to `state.priority_player`.
    pub candidates: Vec<TacticalAction>,
    /// Optional known opponent response actions for reply-ply lookahead.
    pub opponent_responses: Vec<TacticalAction>,
    /// Optional pure-ASCII context hint for hybrid LLM rerankers.
    pub prompt_context: Option<String>,
}

/// Unified decision returned by any [`AiStepExecutor`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiStepDecision {
    /// Index into `request.candidates`.
    pub selected_index: usize,
    /// Chosen action.
    pub action: TacticalAction,
    /// Minimax baseline evaluation score of the chosen action.
    pub score: i64,
    /// Decision origin (`Minimax`, `Qwen4Ranked`, or `MinimaxFallback`).
    pub source: AiDecisionSource,
    /// Populated whenever a hybrid adapter fell back to deterministic minimax.
    pub fallback_reason: Option<String>,
    /// Search telemetry recorded during evaluation.
    pub stats: MinimaxSearchStats,
}

/// Clean execution trait ready for external runner and live-duel AI wiring.
pub trait AiStepExecutor {
    /// Evaluates `request` and selects a legal tactical action.
    fn choose_action(&mut self, request: &AiStepRequest) -> AiStepDecision;

    /// Stable pure-ASCII executor name for telemetry.
    fn bot_name(&self) -> &'static str;
}

/// Deterministic pure-minimax implementation of [`AiStepExecutor`].
#[derive(Debug, Clone, Default)]
pub struct MinimaxBot {
    /// Search bounds and evaluation weights.
    pub config: MinimaxSearchConfig,
}

impl MinimaxBot {
    /// Creates a new [`MinimaxBot`] with explicit search config.
    #[must_use]
    pub const fn new(config: MinimaxSearchConfig) -> Self {
        Self { config }
    }
}

impl AiStepExecutor for MinimaxBot {
    fn choose_action(&mut self, request: &AiStepRequest) -> AiStepDecision {
        let decision = search_minimax(
            &request.state,
            &request.candidates,
            &request.opponent_responses,
            &self.config,
        );
        AiStepDecision {
            selected_index: decision.selected_index,
            action: decision.selected_action,
            score: decision.score,
            source: AiDecisionSource::Minimax,
            fallback_reason: None,
            stats: decision.stats,
        }
    }

    fn bot_name(&self) -> &'static str {
        "minimax_alpha_beta"
    }
}

// FNV-1a mixing helpers (deterministic across platforms).
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn mix_u8(h: &mut u64, byte: u8) {
    *h ^= u64::from(byte);
    *h = h.wrapping_mul(FNV_PRIME);
}

fn mix_u16(h: &mut u64, val: u16) {
    for b in val.to_le_bytes() {
        mix_u8(h, b);
    }
}

fn mix_u32(h: &mut u64, val: u32) {
    for b in val.to_le_bytes() {
        mix_u8(h, b);
    }
}

fn mix_u64(h: &mut u64, val: u64) {
    for b in val.to_le_bytes() {
        mix_u8(h, b);
    }
}

fn mix_i32(h: &mut u64, val: i32) {
    mix_u32(h, val as u32);
}

fn mix_i64(h: &mut u64, val: i64) {
    mix_u64(h, val as u64);
}

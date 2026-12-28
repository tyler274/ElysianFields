//! Recursive CR 727 subgame stack (`depth 0..=4`) with exact parent suspension/restore,
//! per-depth isolated 4p Commander scopes, sideboard wish boundaries, and CR 727.4 return hooks.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::SubgameEngineError;
use crate::hash::SplitMix64;
use crate::hash::SplitMixShuffleExt;
use crate::types::{
    COMMANDER_STARTING_LIFE, CommanderScope, DepthScope, LifeDeltaRecord, MAX_SUBGAME_DEPTH,
    ObjectId, PlayerId, PlayerScopeState, SideboardCard, StackFrameEntry, StackItemKind,
    SubgameConfig, SubgameId, SubgameOutcome, SubgameUnwindReport, WishClaim, WishRejectionReason,
    ZoneKind, apply_life_penalty, compute_life_loss,
};

/// A suspended parent frame stored beneath an active child subgame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuspendedParentFrame {
    /// Depth of the suspended parent scope (`0..=3`).
    pub parent_depth: usize,
    /// Deterministic JSON snapshot of the complete parent [`DepthScope`] before entry.
    pub parent_snapshot_json: String,
    /// Bit-exact FNV-1a digest of the parent scope immediately before entry.
    pub parent_digest_before: u64,
    /// Parent commander tax digest captured for isolation verification on unwind.
    pub parent_tax_digest_before: u64,
    /// Parent commander combat damage digest captured for isolation verification on unwind.
    pub parent_damage_digest_before: u64,
    /// Parent stack digest captured for isolation verification on unwind.
    pub parent_stack_digest_before: u64,
    /// Parent library card IDs moved to seed the child subgame library per player.
    pub moved_library_cards: BTreeMap<PlayerId, Vec<ObjectId>>,
    /// Subgame config that created the active child scope above this parent.
    pub child_config: SubgameConfig,
}

/// Complete CR 727 recursive subgame engine managing depths `0..=4`.
///
/// Depth `0` is the main game. Entering a subgame suspends the current depth via
/// deterministic JSON snapshot plus FNV-1a digest verification, initializes a fresh
/// isolated child scope with independent 4-player Commander tax, combat damage ledger,
/// hand/library/graveyard/exile/battlefield/command zones, and LIFO stack frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecursiveSubgameEngine {
    /// Currently executing game scope (`depth == suspended_parents.len()`).
    active: DepthScope,
    /// Stack of suspended ancestor frames ordered from depth `0` up to `current_depth - 1`.
    suspended_parents: Vec<SuspendedParentFrame>,
    /// True outside-the-game sideboard registry keyed by owning [`PlayerId`].
    sideboard_pools: BTreeMap<PlayerId, BTreeMap<ObjectId, SideboardCard>>,
    /// Active sideboard wish claims currently occupying a live or suspended subgame.
    wish_claims: Vec<WishClaim>,
    /// Monotonic subgame ID allocator.
    next_subgame_id: u64,
    /// Audit history of every unwound subgame frame in chronological order.
    unwind_history: Vec<SubgameUnwindReport>,
}

impl RecursiveSubgameEngine {
    /// Initializes a root (`depth = 0`) game scope for the given participants and commanders.
    ///
    /// Requires at least `2` unique players.
    pub fn new_root(
        label: impl Into<String>,
        seat_order: Vec<PlayerId>,
        starting_life: i32,
        commanders: BTreeMap<PlayerId, Vec<ObjectId>>,
        libraries: BTreeMap<PlayerId, Vec<ObjectId>>,
    ) -> Result<Self, SubgameEngineError> {
        if seat_order.len() < 2 {
            return Err(SubgameEngineError::InsufficientPlayers {
                min_players: 2,
                actual: seat_order.len(),
            });
        }
        if starting_life <= 0 {
            return Err(SubgameEngineError::InvalidConfig {
                detail: format!("starting_life must be positive, got {starting_life}"),
            });
        }

        let mut seen = BTreeSet::new();
        let mut players = BTreeMap::new();
        for &pid in &seat_order {
            if !seen.insert(pid) {
                return Err(SubgameEngineError::DuplicatePlayer { player: pid });
            }
            let cmd_list = commanders.get(&pid).cloned().unwrap_or_default();
            let mut state = PlayerScopeState::new(pid, starting_life, cmd_list);
            if let Some(lib) = libraries.get(&pid) {
                state.zones.library = lib.clone();
            }
            let _ = players.insert(pid, state);
        }

        let active = DepthScope {
            subgame_id: SubgameId(1),
            depth: 0,
            origin_kind: None,
            label: label.into(),
            seat_order,
            players,
            commander_scope: CommanderScope::new(),
            stack_frames: Vec::new(),
            suspended: false,
            turn_number: 1,
        };

        Ok(Self {
            active,
            suspended_parents: Vec::new(),
            sideboard_pools: BTreeMap::new(),
            wish_claims: Vec::new(),
            next_subgame_id: 2,
            unwind_history: Vec::new(),
        })
    }

    /// Convenience constructor for a standard 4-player Commander pod at `depth = 0` (`40` life).
    pub fn new_commander_pod_4p(label: impl Into<String>) -> Result<Self, SubgameEngineError> {
        let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
        let mut commanders = BTreeMap::new();
        let mut libraries = BTreeMap::new();
        for (idx, &pid) in seats.iter().enumerate() {
            let base = ((idx as u64) + 1) * 1000;
            let _ = commanders.insert(pid, vec![ObjectId(base + 1)]);
            let deck: Vec<ObjectId> = (2..=12).map(|offset| ObjectId(base + offset)).collect();
            let _ = libraries.insert(pid, deck);
        }
        Self::new_root(label, seats, COMMANDER_STARTING_LIFE, commanders, libraries)
    }

    /// Returns the current recursion depth (`0` for main game, `1..=4` inside nested subgames).
    #[must_use]
    pub fn current_depth(&self) -> usize {
        self.active.depth
    }

    /// Returns the active game scope at the top of the recursion stack.
    #[must_use]
    pub const fn active_scope(&self) -> &DepthScope {
        &self.active
    }

    /// Returns the suspended ancestor frames in bottom-to-top order (`depth 0..current_depth`).
    #[must_use]
    pub fn suspended_parents(&self) -> &[SuspendedParentFrame] {
        &self.suspended_parents
    }

    /// Returns the chronological history of unwound subgames.
    #[must_use]
    pub fn unwind_history(&self) -> &[SubgameUnwindReport] {
        &self.unwind_history
    }

    /// Returns all currently active sideboard wish claims.
    #[must_use]
    pub fn wish_claims(&self) -> &[WishClaim] {
        &self.wish_claims
    }

    /// Computes the deterministic FNV-1a digest of the active scope.
    #[must_use]
    pub fn active_digest(&self) -> u64 {
        self.active.state_digest()
    }

    /// Computes a deterministic FNV-1a digest of the entire recursive stack state.
    #[must_use]
    pub fn full_stack_digest(&self) -> u64 {
        let mut h = crate::hash::Fnv1a64::new();
        h.write_len(self.suspended_parents.len());
        for frame in &self.suspended_parents {
            h.write_len(frame.parent_depth);
            h.write_u64(frame.parent_digest_before);
            h.write_str(&frame.parent_snapshot_json);
        }
        h.write_u64(self.active.state_digest());
        h.write_len(self.wish_claims.len());
        for claim in &self.wish_claims {
            h.write_len(claim.depth);
            h.write_u64(claim.subgame_id.0);
            h.write_u32(claim.player.0);
            h.write_u64(claim.card.0);
        }
        h.finish()
    }

    /// Registers a card in a player's true outside-the-game sideboard pool.
    pub fn register_sideboard_card(
        &mut self,
        card: SideboardCard,
    ) -> Result<(), SubgameEngineError> {
        let mut known_owner = self.active.players.contains_key(&card.owner);
        if !known_owner {
            for frame in &self.suspended_parents {
                let parent_scope: DepthScope = serde_json::from_str(&frame.parent_snapshot_json)?;
                if parent_scope.players.contains_key(&card.owner) {
                    known_owner = true;
                    break;
                }
            }
        }
        if !known_owner {
            return Err(SubgameEngineError::UnknownPlayer {
                player: card.owner,
                depth: self.active.depth,
            });
        }
        let pool = self.sideboard_pools.entry(card.owner).or_default();
        let _ = pool.insert(card.object_id, card);
        Ok(())
    }

    /// Checks whether `card` is legally accessible via an outside-the-game wish effect
    /// for `player` at the current depth.
    ///
    /// Enforces CR 727.5 / CR 400.11b: cards currently in any suspended parent game
    /// or inside the active subgame are **NOT** "outside the game".
    pub fn check_wish_boundary(
        &self,
        player: PlayerId,
        card: ObjectId,
    ) -> Result<(), SubgameEngineError> {
        if !self.active.players.contains_key(&player) {
            return Err(SubgameEngineError::UnknownPlayer {
                player,
                depth: self.active.depth,
            });
        }

        // 1. Cards inside the active subgame are never outside the game.
        if self.active.contains_object(card) {
            return Err(SubgameEngineError::SideboardBoundaryViolation {
                player,
                card,
                depth: self.active.depth,
                reason: WishRejectionReason::AlreadyInActiveSubgame,
            });
        }

        // 2. Cards inside any suspended parent game are STILL in the game (not wishable).
        for parent_frame in &self.suspended_parents {
            let parent_scope: DepthScope =
                serde_json::from_str(&parent_frame.parent_snapshot_json)?;
            if parent_scope.contains_object(card) {
                return Err(SubgameEngineError::SideboardBoundaryViolation {
                    player,
                    card,
                    depth: self.active.depth,
                    reason: WishRejectionReason::InSuspendedParentGame,
                });
            }
        }

        // 3. Reject cards owned by another player's sideboard pool.
        for (&owner, pool) in &self.sideboard_pools {
            if owner != player && pool.contains_key(&card) {
                return Err(SubgameEngineError::SideboardBoundaryViolation {
                    player,
                    card,
                    depth: self.active.depth,
                    reason: WishRejectionReason::NotOwnedByRequester,
                });
            }
        }

        // 4. Reject if already claimed by an active or suspended wish.
        if self.wish_claims.iter().any(|c| c.card == card) {
            return Err(SubgameEngineError::SideboardBoundaryViolation {
                player,
                card,
                depth: self.active.depth,
                reason: WishRejectionReason::AlreadyClaimed,
            });
        }

        // 5. Card must exist in requester's true sideboard pool.
        let in_pool = self
            .sideboard_pools
            .get(&player)
            .is_some_and(|pool| pool.contains_key(&card));
        if !in_pool {
            return Err(SubgameEngineError::SideboardBoundaryViolation {
                player,
                card,
                depth: self.active.depth,
                reason: WishRejectionReason::NotInSideboardPool,
            });
        }

        Ok(())
    }

    /// Pulls a validated sideboard card into `player`'s hand at the active depth.
    pub fn pull_wish_card(
        &mut self,
        player: PlayerId,
        card: ObjectId,
    ) -> Result<WishClaim, SubgameEngineError> {
        self.check_wish_boundary(player, card)?;
        let claim = WishClaim {
            depth: self.active.depth,
            subgame_id: self.active.subgame_id,
            player,
            card,
        };
        let p = self
            .active
            .players
            .get_mut(&player)
            .ok_or(SubgameEngineError::UnknownPlayer {
                player,
                depth: self.active.depth,
            })?;
        p.zones.hand.push(card);
        self.wish_claims.push(claim.clone());
        Ok(claim)
    }

    /// Suspends the active scope and enters a new nested CR 727 subgame at `depth + 1`.
    ///
    /// Fails closed with [`SubgameEngineError::DepthCapExceeded`] when trying to push beyond
    /// `config.max_depth` (hard-capped at [`MAX_SUBGAME_DEPTH`] `= 4`).
    pub fn enter_subgame(
        &mut self,
        config: SubgameConfig,
    ) -> Result<SubgameId, SubgameEngineError> {
        if config.max_depth > MAX_SUBGAME_DEPTH {
            return Err(SubgameEngineError::InvalidMaxDepthConfig {
                requested: config.max_depth,
                hard_limit: MAX_SUBGAME_DEPTH,
            });
        }
        if config.starting_life <= 0 {
            return Err(SubgameEngineError::InvalidConfig {
                detail: format!(
                    "starting_life must be positive, got {}",
                    config.starting_life
                ),
            });
        }
        if let crate::types::LossPenalty::FixedLifeLoss(amount) = config.penalty
            && amount < 0
        {
            return Err(SubgameEngineError::InvalidConfig {
                detail: format!("fixed life loss penalty must be non-negative, got {amount}"),
            });
        }

        let current_depth = self.active.depth;
        if current_depth >= config.max_depth || self.suspended_parents.len() >= MAX_SUBGAME_DEPTH {
            return Err(SubgameEngineError::DepthCapExceeded {
                current_depth,
                max_depth: config.max_depth.min(MAX_SUBGAME_DEPTH),
            });
        }

        let participants = self.active.active_players();
        if participants.len() < 2 {
            return Err(SubgameEngineError::InsufficientPlayers {
                min_players: 2,
                actual: participants.len(),
            });
        }

        // Capture exact pre-suspension parent state & digests BEFORE any mutation.
        let parent_digest_before = self.active.state_digest();
        let parent_tax_digest_before = self.active.commander_scope.tax_digest();
        let parent_damage_digest_before = self.active.commander_scope.damage_digest();
        let parent_stack_digest_before = self.active.stack_digest();
        let parent_snapshot_json = serde_json::to_string(&self.active)?;

        // Record parent library cards moved into the child subgame library per player.
        let mut moved_library_cards = BTreeMap::new();
        let mut child_players = BTreeMap::new();
        for &pid in &participants {
            let parent_player =
                self.active
                    .players
                    .get(&pid)
                    .ok_or(SubgameEngineError::UnknownPlayer {
                        player: pid,
                        depth: current_depth,
                    })?;
            let lib_cards = parent_player.zones.library.clone();
            let _ = moved_library_cards.insert(pid, lib_cards.clone());

            let mut child_state =
                PlayerScopeState::new(pid, config.starting_life, parent_player.commanders.clone());
            child_state.zones.library = lib_cards;
            let _ = child_players.insert(pid, child_state);
        }

        let new_id = SubgameId(self.next_subgame_id);
        self.next_subgame_id = self.next_subgame_id.saturating_add(1);

        let suspended_frame = SuspendedParentFrame {
            parent_depth: current_depth,
            parent_snapshot_json,
            parent_digest_before,
            parent_tax_digest_before,
            parent_damage_digest_before,
            parent_stack_digest_before,
            moved_library_cards,
            child_config: config.clone(),
        };

        let child_scope = DepthScope {
            subgame_id: new_id,
            depth: current_depth + 1,
            origin_kind: Some(config.origin_kind),
            label: config.source_spell_name,
            seat_order: participants,
            players: child_players,
            commander_scope: CommanderScope::new(),
            stack_frames: Vec::new(),
            suspended: false,
            turn_number: 1,
        };

        self.suspended_parents.push(suspended_frame);
        self.active = child_scope;
        Ok(new_id)
    }

    /// Resolves and unwinds the active subgame, verifying bit-exact parent state restoration
    /// BEFORE applying CR 727.4 return penalties.
    pub fn resolve_current_subgame(
        &mut self,
        outcome: SubgameOutcome,
    ) -> Result<SubgameUnwindReport, SubgameEngineError> {
        let suspended = self
            .suspended_parents
            .pop()
            .ok_or(SubgameEngineError::NoActiveSubgame)?;
        let finished = self.active.clone();

        // Deserialize suspended parent scope and verify bit-exact pre-penalty digest parity.
        let mut restored_parent: DepthScope =
            serde_json::from_str(&suspended.parent_snapshot_json)?;
        let restored_pre_penalty_digest = restored_parent.state_digest();
        if restored_pre_penalty_digest != suspended.parent_digest_before {
            let expected = suspended.parent_digest_before;
            // Re-push frame so engine state remains consistent on failure.
            self.suspended_parents.push(suspended);
            return Err(SubgameEngineError::ParentDigestMismatch {
                resolved_depth: finished.depth,
                expected,
                actual: restored_pre_penalty_digest,
            });
        }

        // Count returned library cards (ensuring every moved card is present in parent library).
        let mut returned_library_cards = 0usize;
        for (&pid, cards) in &suspended.moved_library_cards {
            if let Some(parent_player) = restored_parent.players.get_mut(&pid) {
                for &card in cards {
                    if !parent_player.zones.library.contains(&card) {
                        parent_player.zones.library.push(card);
                    }
                    returned_library_cards = returned_library_cards.saturating_add(1);
                }
            }
        }

        // Isolation checks: parent tax, damage, and stack digests match pre-entry snapshot.
        let parent_tax_isolated =
            restored_parent.commander_scope.tax_digest() == suspended.parent_tax_digest_before;
        let parent_damage_isolated = restored_parent.commander_scope.damage_digest()
            == suspended.parent_damage_digest_before;
        let parent_stack_isolated =
            restored_parent.stack_digest() == suspended.parent_stack_digest_before;

        // Release sideboard wish claims scoped strictly to the finished subgame.
        let before_claims = self.wish_claims.len();
        self.wish_claims
            .retain(|claim| claim.subgame_id != finished.subgame_id);
        let released_wish_claims = before_claims.saturating_sub(self.wish_claims.len());

        // Determine non-winners subject to CR 727.4 return penalty.
        let penalty_targets = determine_penalty_targets(
            &outcome,
            suspended.child_config.draw_penalizes_all,
            &finished.seat_order,
        );

        let mut life_changes = BTreeMap::new();
        for pid in penalty_targets {
            if let Some(parent_player) = restored_parent.players.get_mut(&pid) {
                let before = parent_player.life;
                let loss = compute_life_loss(before, suspended.child_config.penalty);
                let after = apply_life_penalty(before, suspended.child_config.penalty);
                let was_eliminated = parent_player.eliminated;
                parent_player.life = after;
                let eliminated_by_penalty = !was_eliminated && after <= 0;
                if eliminated_by_penalty {
                    parent_player.eliminated = true;
                }
                let _ = life_changes.insert(
                    pid,
                    LifeDeltaRecord {
                        before,
                        loss,
                        after,
                        eliminated_by_penalty,
                    },
                );
            }
        }

        // Optional deterministic shuffle on return (only when explicitly requested).
        if let Some(seed) = suspended.child_config.return_shuffle_seed {
            let mut rng = SplitMix64::new(seed ^ (finished.subgame_id.0 << 17));
            for player in restored_parent.players.values_mut() {
                rng.shuffle(&mut player.zones.library);
            }
        }

        let parent_digest_after_penalty = restored_parent.state_digest();

        let report = SubgameUnwindReport {
            subgame_id: finished.subgame_id,
            resolved_depth: finished.depth,
            origin_kind: suspended.child_config.origin_kind,
            source_spell_name: suspended.child_config.source_spell_name,
            outcome,
            parent_digest_before: suspended.parent_digest_before,
            parent_digest_restored_pre_penalty: restored_pre_penalty_digest,
            parent_digest_parity_ok: true,
            parent_digest_after_penalty,
            life_changes,
            returned_library_cards,
            released_wish_claims,
            discarded_subgame_commander_casts: finished.commander_scope.total_casts(),
            discarded_subgame_commander_damage: finished.commander_scope.total_damage(),
            discarded_subgame_stack_frames: finished.stack_frames.len(),
            parent_tax_isolated,
            parent_damage_isolated,
            parent_stack_isolated,
        };

        self.active = restored_parent;
        self.unwind_history.push(report.clone());
        Ok(report)
    }

    /// Records a commander cast from the command zone strictly at the active depth.
    pub fn record_commander_cast(
        &mut self,
        player: PlayerId,
        commander: ObjectId,
    ) -> Result<u32, SubgameEngineError> {
        let p = self
            .active
            .players
            .get(&player)
            .ok_or(SubgameEngineError::UnknownPlayer {
                player,
                depth: self.active.depth,
            })?;
        if p.eliminated {
            return Err(SubgameEngineError::PlayerEliminated {
                player,
                depth: self.active.depth,
            });
        }
        Ok(self.active.commander_scope.record_cast(commander))
    }

    /// Records commander combat damage strictly at the active depth.
    ///
    /// Returns `(new_cumulative_damage, is_lethal_21_plus)`.
    pub fn record_commander_damage(
        &mut self,
        target: PlayerId,
        commander: ObjectId,
        amount: u32,
    ) -> Result<(u32, bool), SubgameEngineError> {
        if !self.active.players.contains_key(&target) {
            return Err(SubgameEngineError::UnknownPlayer {
                player: target,
                depth: self.active.depth,
            });
        }
        Ok(self
            .active
            .commander_scope
            .record_combat_damage(target, commander, amount))
    }

    /// Pushes an item onto the LIFO stack strictly at the active depth.
    pub fn push_stack_frame(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        kind: StackItemKind,
        label: impl Into<String>,
        targets: Vec<PlayerId>,
    ) -> Result<(), SubgameEngineError> {
        if !self.active.players.contains_key(&controller) {
            return Err(SubgameEngineError::UnknownPlayer {
                player: controller,
                depth: self.active.depth,
            });
        }
        self.active.stack_frames.push(StackFrameEntry {
            object_id,
            controller,
            kind,
            label: label.into(),
            targets,
        });
        Ok(())
    }

    /// Pops the top item from the LIFO stack strictly at the active depth.
    pub fn pop_stack_frame(&mut self) -> Result<StackFrameEntry, SubgameEngineError> {
        self.active
            .stack_frames
            .pop()
            .ok_or(SubgameEngineError::EmptyStack {
                depth: self.active.depth,
            })
    }

    /// Moves a card between two zones of `player` strictly at the active depth.
    pub fn move_card_in_active(
        &mut self,
        player: PlayerId,
        card: ObjectId,
        from: ZoneKind,
        to: ZoneKind,
    ) -> Result<(), SubgameEngineError> {
        let depth = self.active.depth;
        let p = self
            .active
            .players
            .get_mut(&player)
            .ok_or(SubgameEngineError::UnknownPlayer { player, depth })?;
        let src = p.zones.zone_mut(from);
        let pos = src.iter().position(|&id| id == card).ok_or(
            SubgameEngineError::CardNotFoundInZone {
                card,
                player,
                zone: from,
                depth,
            },
        )?;
        let _ = src.remove(pos);
        p.zones.zone_mut(to).push(card);
        Ok(())
    }

    /// Draws the top card of `player`'s library into their hand strictly at the active depth.
    pub fn draw_card(&mut self, player: PlayerId) -> Result<Option<ObjectId>, SubgameEngineError> {
        let p = self
            .active
            .players
            .get_mut(&player)
            .ok_or(SubgameEngineError::UnknownPlayer {
                player,
                depth: self.active.depth,
            })?;
        let drawn = p.zones.library.pop();
        if let Some(card) = drawn {
            p.zones.hand.push(card);
        }
        Ok(drawn)
    }

    /// Sets `player`'s life total strictly at the active depth.
    pub fn set_player_life(
        &mut self,
        player: PlayerId,
        life: i32,
    ) -> Result<(), SubgameEngineError> {
        let p = self
            .active
            .players
            .get_mut(&player)
            .ok_or(SubgameEngineError::UnknownPlayer {
                player,
                depth: self.active.depth,
            })?;
        p.life = life;
        Ok(())
    }

    /// Marks `player` as conceded/eliminated strictly at the active depth.
    pub fn concede_player(&mut self, player: PlayerId) -> Result<(), SubgameEngineError> {
        let p = self
            .active
            .players
            .get_mut(&player)
            .ok_or(SubgameEngineError::UnknownPlayer {
                player,
                depth: self.active.depth,
            })?;
        p.eliminated = true;
        Ok(())
    }

    /// Serializes the entire nested stack engine state to deterministic JSON.
    pub fn to_snapshot_json(&self) -> Result<String, SubgameEngineError> {
        Ok(serde_json::to_string(self)?)
    }

    /// Deserializes a nested stack engine from deterministic JSON and verifies
    /// core depth-stack structural invariants.
    pub fn from_snapshot_json(json: &str) -> Result<Self, SubgameEngineError> {
        let engine: Self = serde_json::from_str(json)?;
        if engine.suspended_parents.len() > MAX_SUBGAME_DEPTH {
            return Err(SubgameEngineError::InvalidMaxDepthConfig {
                requested: engine.suspended_parents.len(),
                hard_limit: MAX_SUBGAME_DEPTH,
            });
        }
        if engine.active.depth != engine.suspended_parents.len() {
            return Err(SubgameEngineError::InvalidConfig {
                detail: format!(
                    "snapshot depth mismatch: active.depth={} != suspended_parents.len()={}",
                    engine.active.depth,
                    engine.suspended_parents.len()
                ),
            });
        }
        Ok(engine)
    }
}

fn determine_penalty_targets(
    outcome: &SubgameOutcome,
    draw_penalizes_all: bool,
    seat_order: &[PlayerId],
) -> BTreeSet<PlayerId> {
    let mut targets = BTreeSet::new();
    match outcome {
        SubgameOutcome::Winner { winner, losers } => {
            for &pid in losers {
                if pid != *winner {
                    let _ = targets.insert(pid);
                }
            }
        }
        SubgameOutcome::Draw { participants } => {
            if draw_penalizes_all {
                for &pid in participants {
                    let _ = targets.insert(pid);
                }
                if targets.is_empty() {
                    for &pid in seat_order {
                        let _ = targets.insert(pid);
                    }
                }
            }
        }
        SubgameOutcome::Concession {
            conceded,
            survivors,
        } => {
            let survivor_set: BTreeSet<PlayerId> = survivors.iter().copied().collect();
            for &pid in conceded {
                if !survivor_set.contains(&pid) {
                    let _ = targets.insert(pid);
                }
            }
        }
        SubgameOutcome::Partition { winners, losers } => {
            let winner_set: BTreeSet<PlayerId> = winners.iter().copied().collect();
            for &pid in losers {
                if !winner_set.contains(&pid) {
                    let _ = targets.insert(pid);
                }
            }
        }
    }
    targets
}

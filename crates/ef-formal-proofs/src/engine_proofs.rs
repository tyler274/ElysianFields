//! Bounded core game engine invariant models and formal verification harnesses.
//!
//! Models zone conservation, checked mana pool arithmetic, monotonic Commander
//! damage (CR 903.10a / CR 704.5), mandatory loop termination guards (CR 104.4b),
//! and subgame recursion depth limits (CR 727).

use ef_mtg_rules::{LETHAL_COMMANDER_DAMAGE, ZoneKind};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of canonical game zones tracked by [`ZoneLedger`] (CR 400.1, excluding Ante).
pub const CANONICAL_ZONE_COUNT: usize = 7;

/// Number of mana buckets tracked by [`CheckedManaPool`] (`W`, `U`, `B`, `R`, `G`, `C`).
pub const MANA_BUCKET_COUNT: usize = 6;

/// Canonical game zone classification aligned with [`ef_mtg_rules::ZoneKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofZone {
    /// Player's library.
    Library,
    /// Player's hand.
    Hand,
    /// Shared battlefield zone.
    Battlefield,
    /// Player's graveyard.
    Graveyard,
    /// Shared LIFO stack.
    Stack,
    /// Shared exile zone.
    Exile,
    /// Shared command zone.
    Command,
}

impl ProofZone {
    /// All canonical zones in deterministic order.
    pub const ALL: [Self; CANONICAL_ZONE_COUNT] = [
        Self::Library,
        Self::Hand,
        Self::Battlefield,
        Self::Graveyard,
        Self::Stack,
        Self::Exile,
        Self::Command,
    ];

    /// Maps this zone onto a stable `0..CANONICAL_ZONE_COUNT` index.
    #[must_use]
    pub const fn as_index(self) -> usize {
        match self {
            Self::Library => 0,
            Self::Hand => 1,
            Self::Battlefield => 2,
            Self::Graveyard => 3,
            Self::Stack => 4,
            Self::Exile => 5,
            Self::Command => 6,
        }
    }

    /// Converts a raw index into a [`ProofZone`], returning `None` if out of range.
    #[must_use]
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Library),
            1 => Some(Self::Hand),
            2 => Some(Self::Battlefield),
            3 => Some(Self::Graveyard),
            4 => Some(Self::Stack),
            5 => Some(Self::Exile),
            6 => Some(Self::Command),
            _ => None,
        }
    }

    /// Converts an [`ef_mtg_rules::ZoneKind`] into its matching [`ProofZone`].
    #[must_use]
    pub const fn from_zone_kind(kind: ZoneKind) -> Self {
        match kind {
            ZoneKind::Library => Self::Library,
            ZoneKind::Hand => Self::Hand,
            ZoneKind::Battlefield => Self::Battlefield,
            ZoneKind::Graveyard => Self::Graveyard,
            ZoneKind::Stack => Self::Stack,
            ZoneKind::Exile => Self::Exile,
            ZoneKind::Command => Self::Command,
        }
    }

    /// Converts this [`ProofZone`] back into [`ef_mtg_rules::ZoneKind`].
    #[must_use]
    pub const fn to_zone_kind(self) -> ZoneKind {
        match self {
            Self::Library => ZoneKind::Library,
            Self::Hand => ZoneKind::Hand,
            Self::Battlefield => ZoneKind::Battlefield,
            Self::Graveyard => ZoneKind::Graveyard,
            Self::Stack => ZoneKind::Stack,
            Self::Exile => ZoneKind::Exile,
            Self::Command => ZoneKind::Command,
        }
    }
}

/// Typed errors emitted by bounded engine invariant models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EngineProofError {
    /// Fixed-capacity zone ledger has no free slot left.
    #[error("zone ledger capacity {capacity} exceeded")]
    LedgerFull {
        /// Fixed slot count of the ledger.
        capacity: usize,
    },
    /// Attempted to insert an object identifier already tracked by the ledger.
    #[error("duplicate object id {object_id} rejected")]
    DuplicateObject {
        /// Conflicting object identifier.
        object_id: u64,
    },
    /// Referenced object identifier is not present in the zone ledger.
    #[error("object id {object_id} not found in zone ledger")]
    ObjectNotFound {
        /// Missing object identifier.
        object_id: u64,
    },
    /// Mana bucket index is outside `0..MANA_BUCKET_COUNT`.
    #[error("invalid mana bucket index {bucket}")]
    InvalidManaBucket {
        /// Out-of-range bucket index.
        bucket: usize,
    },
    /// Checked mana addition overflowed `u32::MAX`.
    #[error("mana pool arithmetic overflow")]
    PoolOverflow,
    /// Mana pool cannot satisfy the requested colored pips and generic cost.
    #[error("insufficient mana to pay cost")]
    InsufficientMana,
    /// Player or commander index is outside the ledger's fixed bounds.
    #[error("commander ledger index ({player}, {commander}) out of bounds")]
    IndexOutOfBounds {
        /// Requested player index.
        player: usize,
        /// Requested commander index.
        commander: usize,
    },
    /// Mandatory loop hit its configured bound and must end in a draw (CR 104.4b).
    #[error("loop bound {max_iterations} reached; draw declared")]
    LoopLimitReached {
        /// Configured iteration ceiling.
        max_iterations: u32,
    },
    /// Subgame nesting reached the maximum permitted recursion depth (CR 727).
    #[error("subgame depth limit {max_depth} reached")]
    SubgameDepthLimitReached {
        /// Configured maximum subgame depth.
        max_depth: u8,
    },
}

/// Fixed-capacity zone ownership ledger proving object conservation across transitions.
///
/// Each object occupies at most one slot containing `(object_id, zone)`. Zone
/// transitions update that slot in place, making duplication or disappearance
/// structurally impossible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneLedger<const N: usize> {
    slots: [Option<(u64, ProofZone)>; N],
}

impl<const N: usize> Default for ZoneLedger<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> ZoneLedger<N> {
    /// Creates an empty zone ledger with fixed capacity `N`.
    #[must_use]
    pub const fn new() -> Self {
        Self { slots: [None; N] }
    }

    /// Inserts a unique object into `zone`.
    ///
    /// Rejects duplicate IDs and returns [`EngineProofError::LedgerFull`] when full.
    pub fn insert(&mut self, object_id: u64, zone: ProofZone) -> Result<(), EngineProofError> {
        let mut free_slot: Option<usize> = None;
        let mut i = 0;
        while i < N {
            match self.slots[i] {
                Some((id, _)) if id == object_id => {
                    return Err(EngineProofError::DuplicateObject { object_id });
                }
                None if free_slot.is_none() => {
                    free_slot = Some(i);
                }
                _ => {}
            }
            i += 1;
        }
        let Some(slot_idx) = free_slot else {
            return Err(EngineProofError::LedgerFull { capacity: N });
        };
        self.slots[slot_idx] = Some((object_id, zone));
        Ok(())
    }

    /// Atomically transitions `object_id` to `target_zone`, returning its previous zone.
    pub fn move_object(
        &mut self,
        object_id: u64,
        target_zone: ProofZone,
    ) -> Result<ProofZone, EngineProofError> {
        let mut i = 0;
        while i < N {
            if let Some((id, zone)) = self.slots[i]
                && id == object_id
            {
                self.slots[i] = Some((id, target_zone));
                return Ok(zone);
            }
            i += 1;
        }
        Err(EngineProofError::ObjectNotFound { object_id })
    }

    /// Returns the current zone of `object_id`, if tracked.
    #[must_use]
    pub fn zone_of(&self, object_id: u64) -> Option<ProofZone> {
        let mut i = 0;
        while i < N {
            if let Some((id, zone)) = self.slots[i]
                && id == object_id
            {
                return Some(zone);
            }
            i += 1;
        }
        None
    }

    /// Counts tracked objects currently residing in `zone`.
    #[must_use]
    pub fn count_in_zone(&self, zone: ProofZone) -> usize {
        let mut count = 0;
        let mut i = 0;
        while i < N {
            if let Some((_, z)) = self.slots[i]
                && z == zone
            {
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// Returns the total number of occupied slots across all zones.
    #[must_use]
    pub fn total_objects(&self) -> usize {
        let mut count = 0;
        let mut i = 0;
        while i < N {
            if self.slots[i].is_some() {
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// Returns `true` iff every tracked ID is unique, the total equals `expected_total`,
    /// and the sum across all 7 canonical zones equals `expected_total`.
    #[must_use]
    pub fn is_conserved(&self, expected_total: usize) -> bool {
        let occupied = self.total_objects();
        if occupied != expected_total {
            return false;
        }

        let mut i = 0;
        while i < N {
            if let Some((id_a, _)) = self.slots[i] {
                let mut j = i + 1;
                while j < N {
                    if let Some((id_b, _)) = self.slots[j]
                        && id_a == id_b
                    {
                        return false;
                    }
                    j += 1;
                }
            }
            i += 1;
        }

        let mut zone_sum = 0usize;
        let mut z = 0;
        while z < CANONICAL_ZONE_COUNT {
            zone_sum += self.count_in_zone(ProofZone::ALL[z]);
            z += 1;
        }
        zone_sum == expected_total
    }
}

/// Checked 6-bucket mana pool (`[W, U, B, R, G, C]`) with atomic, overflow-free payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CheckedManaPool {
    buckets: [u32; MANA_BUCKET_COUNT],
}

impl CheckedManaPool {
    /// Creates an empty mana pool.
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            buckets: [0; MANA_BUCKET_COUNT],
        }
    }

    /// Creates a mana pool from raw bucket counts `[W, U, B, R, G, C]`.
    #[must_use]
    pub const fn from_amounts(buckets: [u32; MANA_BUCKET_COUNT]) -> Self {
        Self { buckets }
    }

    /// Returns the underlying bucket counts `[W, U, B, R, G, C]`.
    #[must_use]
    pub const fn buckets(&self) -> [u32; MANA_BUCKET_COUNT] {
        self.buckets
    }

    /// Computes the checked sum of all mana in the pool, returning `None` on overflow.
    #[must_use]
    pub fn total(&self) -> Option<u32> {
        let mut acc = 0u32;
        let mut i = 0;
        while i < MANA_BUCKET_COUNT {
            acc = acc.checked_add(self.buckets[i])?;
            i += 1;
        }
        Some(acc)
    }

    /// Adds `amount` to `bucket`, failing closed on invalid bucket index or overflow.
    pub fn add(&mut self, bucket: usize, amount: u32) -> Result<(), EngineProofError> {
        if bucket >= MANA_BUCKET_COUNT {
            return Err(EngineProofError::InvalidManaBucket { bucket });
        }
        let next = self.buckets[bucket]
            .checked_add(amount)
            .ok_or(EngineProofError::PoolOverflow)?;
        self.buckets[bucket] = next;
        Ok(())
    }

    /// Spends `amount` strictly from `bucket`, failing closed without mutating on underflow.
    pub fn spend_unit(&mut self, bucket: usize, amount: u32) -> Result<(), EngineProofError> {
        if bucket >= MANA_BUCKET_COUNT {
            return Err(EngineProofError::InvalidManaBucket { bucket });
        }
        let next = self.buckets[bucket]
            .checked_sub(amount)
            .ok_or(EngineProofError::InsufficientMana)?;
        self.buckets[bucket] = next;
        Ok(())
    }

    /// Atomically pays colored/colorless pips followed by generic mana.
    ///
    /// Colorless mana (`bucket 5`) is consumed before colored mana when paying
    /// the generic component so colored flexibility is preserved. On failure the
    /// pool is left completely unchanged.
    pub fn pay_cost(
        &mut self,
        pips: [u32; MANA_BUCKET_COUNT],
        generic: u32,
    ) -> Result<(), EngineProofError> {
        let mut candidate = self.buckets;
        let mut i = 0;
        while i < MANA_BUCKET_COUNT {
            candidate[i] = candidate[i]
                .checked_sub(pips[i])
                .ok_or(EngineProofError::InsufficientMana)?;
            i += 1;
        }

        let mut remaining_generic = generic;
        // Drain colorless first (index 5), then WUBRG (indices 0..5).
        let spend_order = [5usize, 0, 1, 2, 3, 4];
        let mut s = 0;
        while s < MANA_BUCKET_COUNT && remaining_generic > 0 {
            let idx = spend_order[s];
            let avail = candidate[idx];
            let take = if avail < remaining_generic {
                avail
            } else {
                remaining_generic
            };
            candidate[idx] = avail
                .checked_sub(take)
                .ok_or(EngineProofError::InsufficientMana)?;
            remaining_generic = remaining_generic
                .checked_sub(take)
                .ok_or(EngineProofError::InsufficientMana)?;
            s += 1;
        }

        if remaining_generic != 0 {
            return Err(EngineProofError::InsufficientMana);
        }

        self.buckets = candidate;
        Ok(())
    }
}

/// Bounded Commander combat damage ledger proving monotonicity and CR 704.5 lethal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommanderDamageLedger<const PLAYERS: usize, const COMMANDERS: usize> {
    damage: [[u32; COMMANDERS]; PLAYERS],
}

impl<const PLAYERS: usize, const COMMANDERS: usize> Default
    for CommanderDamageLedger<PLAYERS, COMMANDERS>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<const PLAYERS: usize, const COMMANDERS: usize> CommanderDamageLedger<PLAYERS, COMMANDERS> {
    /// Creates a zeroed Commander damage ledger.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            damage: [[0; COMMANDERS]; PLAYERS],
        }
    }

    /// Records non-negative combat damage from `commander` to `player` using saturating addition.
    ///
    /// Returns the updated cumulative total, which is always `>=` the prior value.
    pub fn deal_combat_damage(
        &mut self,
        player: usize,
        commander: usize,
        amount: u32,
    ) -> Result<u32, EngineProofError> {
        if player >= PLAYERS || commander >= COMMANDERS {
            return Err(EngineProofError::IndexOutOfBounds { player, commander });
        }
        let updated = self.damage[player][commander].saturating_add(amount);
        self.damage[player][commander] = updated;
        Ok(updated)
    }

    /// Reads the recorded combat damage dealt by `commander` to `player`.
    #[must_use]
    pub const fn damage(&self, player: usize, commander: usize) -> Option<u32> {
        if player >= PLAYERS || commander >= COMMANDERS {
            return None;
        }
        Some(self.damage[player][commander])
    }

    /// Returns `true` iff `commander` has dealt lethal combat damage (`>= 21`) to `player`.
    #[must_use]
    pub const fn is_lethal(&self, player: usize, commander: usize) -> bool {
        if player >= PLAYERS || commander >= COMMANDERS {
            return false;
        }
        self.damage[player][commander] >= LETHAL_COMMANDER_DAMAGE
    }

    /// Returns `true` iff any tracked commander has dealt lethal damage to `player`.
    #[must_use]
    pub fn has_any_lethal(&self, player: usize) -> bool {
        if player >= PLAYERS {
            return false;
        }
        let mut c = 0;
        while c < COMMANDERS {
            if self.damage[player][c] >= LETHAL_COMMANDER_DAMAGE {
                return true;
            }
            c += 1;
        }
        false
    }

    /// Returns `true` iff every entry in `self` is greater than or equal to `prev`.
    #[must_use]
    pub fn is_monotonically_at_least(&self, prev: &Self) -> bool {
        let mut p = 0;
        while p < PLAYERS {
            let mut c = 0;
            while c < COMMANDERS {
                if self.damage[p][c] < prev.damage[p][c] {
                    return false;
                }
                c += 1;
            }
            p += 1;
        }
        true
    }
}

/// Bounded mandatory loop termination guard modeling CR 104.4b.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopGuardModel {
    max_iterations: u32,
    iterations: u32,
    draw_declared: bool,
}

impl LoopGuardModel {
    /// Creates a loop guard bounded at `max_iterations`.
    #[must_use]
    pub const fn new(max_iterations: u32) -> Self {
        Self {
            max_iterations,
            iterations: 0,
            draw_declared: false,
        }
    }

    /// Advances the loop counter by one step, declaring a draw upon hitting the bound.
    pub fn step(&mut self) -> Result<u32, EngineProofError> {
        if self.iterations >= self.max_iterations {
            self.draw_declared = true;
            return Err(EngineProofError::LoopLimitReached {
                max_iterations: self.max_iterations,
            });
        }
        self.iterations += 1;
        Ok(self.iterations)
    }

    /// Returns the number of completed iterations (`<= max_iterations`).
    #[must_use]
    pub const fn iterations(&self) -> u32 {
        self.iterations
    }

    /// Returns the configured iteration ceiling.
    #[must_use]
    pub const fn max_iterations(&self) -> u32 {
        self.max_iterations
    }

    /// Returns `true` once the mandatory loop bound has triggered a draw.
    #[must_use]
    pub const fn draw_declared(&self) -> bool {
        self.draw_declared
    }

    /// Resets the loop guard when the board state exits the loop cycle.
    pub const fn reset(&mut self) {
        self.iterations = 0;
        self.draw_declared = false;
    }
}

/// Bounded subgame nesting guard modeling CR 727 recursion limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameDepthGuard {
    max_depth: u8,
    depth: u8,
}

impl SubgameDepthGuard {
    /// Creates a subgame depth guard bounded at `max_depth`.
    #[must_use]
    pub const fn new(max_depth: u8) -> Self {
        Self {
            max_depth,
            depth: 0,
        }
    }

    /// Enters a nested subgame if strictly below `max_depth`.
    pub fn enter_subgame(&mut self) -> Result<u8, EngineProofError> {
        if self.depth >= self.max_depth {
            return Err(EngineProofError::SubgameDepthLimitReached {
                max_depth: self.max_depth,
            });
        }
        self.depth += 1;
        Ok(self.depth)
    }

    /// Exits the innermost subgame, saturating cleanly at depth `0`.
    pub const fn exit_subgame(&mut self) -> u8 {
        self.depth = self.depth.saturating_sub(1);
        self.depth
    }

    /// Returns the current subgame nesting depth (`<= max_depth`).
    #[must_use]
    pub const fn depth(&self) -> u8 {
        self.depth
    }

    /// Returns the configured maximum nesting depth.
    #[must_use]
    pub const fn max_depth(&self) -> u8 {
        self.max_depth
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(9)]
    fn verify_zone_ledger_conservation() {
        let mut ledger: ZoneLedger<4> = ZoneLedger::new();
        assert!(ledger.insert(101, ProofZone::Library).is_ok());
        assert!(ledger.insert(202, ProofZone::Hand).is_ok());
        assert!(ledger.insert(303, ProofZone::Command).is_ok());
        // Duplicate insert must always fail without mutating total count.
        assert!(ledger.insert(101, ProofZone::Exile).is_err());
        assert!(ledger.is_conserved(3));

        let target_a: u8 = kani::any();
        let target_b: u8 = kani::any();
        if let Some(zone_a) = ProofZone::from_index((target_a % 7) as usize) {
            assert!(ledger.move_object(101, zone_a).is_ok());
            assert_eq!(ledger.zone_of(101), Some(zone_a));
        }
        if let Some(zone_b) = ProofZone::from_index((target_b % 7) as usize) {
            assert!(ledger.move_object(202, zone_b).is_ok());
            assert_eq!(ledger.zone_of(202), Some(zone_b));
        }
        // Moving an untracked ID must fail without mutating conservation.
        assert!(ledger.move_object(999, ProofZone::Graveyard).is_err());
        assert!(ledger.is_conserved(3));
    }

    #[kani::proof]
    #[kani::unwind(8)]
    fn verify_checked_mana_pool_no_overflow_or_underflow() {
        // Full-range u32 overflow / underflow safety on single-bucket add and spend_unit.
        let bucket_idx = (kani::any::<u8>() % MANA_BUCKET_COUNT as u8) as usize;
        let base: u32 = kani::any();
        let delta: u32 = kani::any();
        let mut edge_pool = CheckedManaPool::zero();
        assert!(edge_pool.add(bucket_idx, base).is_ok());
        let edge_snap = edge_pool;
        match edge_pool.add(bucket_idx, delta) {
            Ok(()) => assert_eq!(edge_pool.buckets()[bucket_idx], base + delta),
            Err(EngineProofError::PoolOverflow) => {
                assert!(base.checked_add(delta).is_none());
                let mut k = 0;
                while k < MANA_BUCKET_COUNT {
                    assert_eq!(edge_pool.buckets()[k], edge_snap.buckets()[k]);
                    k += 1;
                }
            }
            Err(_) => unreachable!(),
        }
        let spend_snap = edge_pool;
        match edge_pool.spend_unit(bucket_idx, delta) {
            Ok(()) => assert!(edge_pool.buckets()[bucket_idx] <= spend_snap.buckets()[bucket_idx]),
            Err(EngineProofError::InsufficientMana) => {
                assert!(spend_snap.buckets()[bucket_idx] < delta);
                let mut k = 0;
                while k < MANA_BUCKET_COUNT {
                    assert_eq!(edge_pool.buckets()[k], spend_snap.buckets()[k]);
                    k += 1;
                }
            }
            Err(_) => unreachable!(),
        }

        // Exact atomic conservation across all 6 buckets for pay_cost (all buckets + generic).
        let initial = [
            u32::from(kani::any::<u8>() & 0x0F),
            u32::from(kani::any::<u8>() & 0x0F),
            u32::from(kani::any::<u8>() & 0x0F),
            u32::from(kani::any::<u8>() & 0x0F),
            u32::from(kani::any::<u8>() & 0x0F),
            u32::from(kani::any::<u8>() & 0x0F),
        ];
        let mut pips = [0u32; MANA_BUCKET_COUNT];
        let pip_amt = u32::from(kani::any::<u8>() & 0x0F);
        pips[bucket_idx] = pip_amt;
        let generic = u32::from(kani::any::<u8>() & 0x0F);

        let original = CheckedManaPool::from_amounts(initial);
        let mut pool = original;
        if pool.pay_cost(pips, generic).is_ok() {
            let mut i = 0;
            let mut spent_total = 0u32;
            while i < MANA_BUCKET_COUNT {
                assert!(pool.buckets()[i] <= original.buckets()[i]);
                spent_total += original.buckets()[i] - pool.buckets()[i];
                i += 1;
            }
            assert_eq!(spent_total, pip_amt + generic);
        } else {
            let mut k = 0;
            while k < MANA_BUCKET_COUNT {
                assert_eq!(pool.buckets()[k], original.buckets()[k]);
                k += 1;
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn verify_commander_damage_monotonic_and_lethal() {
        let mut ledger: CommanderDamageLedger<2, 2> = CommanderDamageLedger::new();
        let d1: u32 = kani::any();
        let d2: u32 = kani::any();

        let after_first = ledger.deal_combat_damage(0, 1, d1);
        assert!(after_first.is_ok());
        let snap = ledger;
        let after_second = ledger.deal_combat_damage(0, 1, d2);
        assert!(after_second.is_ok());

        let total = ledger.damage(0, 1).unwrap_or(0);
        assert!(ledger.is_monotonically_at_least(&snap));
        assert_eq!(ledger.is_lethal(0, 1), total >= LETHAL_COMMANDER_DAMAGE);
        assert_eq!(ledger.damage(1, 0), Some(0));
        assert!(!ledger.is_lethal(1, 0));
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn verify_loop_guard_bounded_termination() {
        let raw_max: u8 = kani::any();
        let max_iters = u32::from(raw_max % 6);
        let mut guard = LoopGuardModel::new(max_iters);

        let mut step_idx = 0u32;
        while step_idx < 7 {
            let res = guard.step();
            assert!(guard.iterations() <= max_iters);
            if step_idx < max_iters {
                assert!(res.is_ok());
                assert!(!guard.draw_declared());
            } else {
                assert!(matches!(
                    res,
                    Err(EngineProofError::LoopLimitReached { .. })
                ));
                assert!(guard.draw_declared());
                assert_eq!(guard.iterations(), max_iters);
            }
            step_idx += 1;
        }
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn verify_subgame_depth_guard_bounded() {
        let raw_max: u8 = kani::any();
        let max_depth = raw_max % 5;
        let mut guard = SubgameDepthGuard::new(max_depth);

        let mut i = 0;
        while i < 6 {
            let enter: bool = kani::any();
            let prev = guard.depth();
            if enter {
                let res = guard.enter_subgame();
                if prev < max_depth {
                    assert_eq!(res, Ok(prev + 1));
                } else {
                    assert_eq!(
                        res,
                        Err(EngineProofError::SubgameDepthLimitReached { max_depth })
                    );
                    assert_eq!(guard.depth(), prev);
                }
            } else {
                let next = guard.exit_subgame();
                assert_eq!(next, prev.saturating_sub(1));
            }
            assert!(guard.depth() <= max_depth);
            i += 1;
        }
    }
}

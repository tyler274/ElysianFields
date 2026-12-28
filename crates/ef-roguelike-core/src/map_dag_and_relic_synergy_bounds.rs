#![forbid(unsafe_code)]
//! Roguelike DAG node reachability and acyclicity validation, boss-gate key
//! enforcement, relic stack/synergy caps, and overflow-safe HP conservation
//! (`0..=max_hp`).
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`HashSet`, zero wall-clock/RNG access, `wasm32`-clean, and
//! strictly pure ASCII.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Hard maximum nodes permitted inside one validated roguelike DAG map.
pub const MAX_DAG_NODES: usize = 64;

/// Maximum stacks permitted per distinct relic identifier.
pub const MAX_RELIC_STACKS_PER_TYPE: u8 = 5;

/// Maximum distinct relic slots carried simultaneously in one run.
pub const MAX_TOTAL_RELIC_SLOTS: usize = 16;

/// Hard ceiling on combined relic synergy bonus in basis points (`50.00%`).
pub const MAX_RELIC_SYNERGY_BONUS_BPS: u16 = 5_000;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const MAP_DAG_KANI_HARNESS_COUNT: usize = 2;

/// Pure boss-gate key check shared with Kani proofs.
#[must_use]
pub const fn can_enter_boss_gate_pure(required_keys: u8, held_keys: u8) -> bool {
    held_keys >= required_keys
}

/// Pure relic stack ceiling check shared with Kani proofs.
#[must_use]
pub const fn can_add_relic_stack_pure(current_stacks: u8, add_stacks: u8, max_stacks: u8) -> bool {
    (current_stacks as u16) + (add_stacks as u16) <= (max_stacks as u16)
}

/// Pure overflow-safe HP conservation kernel clamping unconditionally to `0..=max_hp`.
#[must_use]
pub const fn apply_hp_delta_pure(current_hp: u32, max_hp: u32, delta: i32) -> u32 {
    let clamped_cur = if current_hp > max_hp {
        max_hp
    } else {
        current_hp
    };
    let next = (clamped_cur as i64) + (delta as i64);
    if next <= 0 {
        0
    } else if next > (max_hp as i64) {
        max_hp
    } else {
        next as u32
    }
}

/// Node archetype inside a validated roguelike map DAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DagNodeKind {
    Start,
    Combat,
    Elite,
    Event,
    Rest,
    Boss,
}

/// Directed map node specification validated by [`validate_roguelike_map_dag`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DagNodeSpec {
    pub node_id: u16,
    pub kind: DagNodeKind,
    pub next_ids: Vec<u16>,
}

/// Verified reachability and acyclicity audit for a roguelike map DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DagAuditReport {
    pub node_count: usize,
    pub start_node_id: u16,
    pub boss_node_id: u16,
    pub reachable_node_ids: Vec<u16>,
    pub acyclic: bool,
    pub boss_reachable: bool,
}

/// Errors raised by DAG reachability, boss-gate, relic, and HP guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum MapDagBoundsError {
    #[error("roguelike map DAG must contain at least 1 node")]
    EmptyDag,
    #[error("roguelike map DAG node count {count} exceeds ceiling {max}")]
    TooManyNodes { count: usize, max: usize },
    #[error("duplicate DAG node id {node_id}")]
    DuplicateNodeId { node_id: u16 },
    #[error("unknown DAG node id {node_id}")]
    UnknownNodeId { node_id: u16 },
    #[error("cycle detected in roguelike map DAG at node {node_id}")]
    CycleDetected { node_id: u16 },
    #[error("boss node {boss_node_id} is unreachable from start node {start_node_id}")]
    UnreachableBoss {
        start_node_id: u16,
        boss_node_id: u16,
    },
    #[error("boss gate locked: held {held_keys} key(s) < required {required_keys}")]
    BossGateLocked { required_keys: u8, held_keys: u8 },
    #[error("relic {relic_id} stack count {next} exceeds cap {max}")]
    RelicStackCapExceeded { relic_id: u16, next: u16, max: u8 },
    #[error("relic inventory slot count exceeded ceiling {max}")]
    RelicSlotCapExceeded { max: usize },
    #[error("run max_hp must be >= 1")]
    InvalidMaxHp,
}

fn dfs_check_acyclic(
    node_id: u16,
    graph: &BTreeMap<u16, &[u16]>,
    state: &mut BTreeMap<u16, u8>,
    reachable: Option<&mut BTreeSet<u16>>,
) -> Result<(), MapDagBoundsError> {
    if let Some(&color) = state.get(&node_id) {
        if color == 1 {
            return Err(MapDagBoundsError::CycleDetected { node_id });
        }
        return Ok(());
    }
    state.insert(node_id, 1);
    let edges = graph
        .get(&node_id)
        .copied()
        .ok_or(MapDagBoundsError::UnknownNodeId { node_id })?;
    let mut reach_opt = reachable;
    if let Some(ref mut set) = reach_opt {
        set.insert(node_id);
    }
    for &next in edges {
        dfs_check_acyclic(next, graph, state, reach_opt.as_deref_mut())?;
    }
    state.insert(node_id, 2);
    Ok(())
}

/// Validates node uniqueness, edge integrity, full-graph acyclicity, and boss
/// reachability from `start_node_id`.
///
/// # Errors
///
/// Returns [`MapDagBoundsError`] on empty/oversized DAGs, duplicates, unknown
/// edges, cycles, or an unreachable boss node.
pub fn validate_roguelike_map_dag(
    nodes: &[DagNodeSpec],
    start_node_id: u16,
    boss_node_id: u16,
) -> Result<DagAuditReport, MapDagBoundsError> {
    if nodes.is_empty() {
        return Err(MapDagBoundsError::EmptyDag);
    }
    if nodes.len() > MAX_DAG_NODES {
        return Err(MapDagBoundsError::TooManyNodes {
            count: nodes.len(),
            max: MAX_DAG_NODES,
        });
    }

    let mut graph: BTreeMap<u16, &[u16]> = BTreeMap::new();
    for node in nodes {
        if graph
            .insert(node.node_id, node.next_ids.as_slice())
            .is_some()
        {
            return Err(MapDagBoundsError::DuplicateNodeId {
                node_id: node.node_id,
            });
        }
    }
    if !graph.contains_key(&start_node_id) {
        return Err(MapDagBoundsError::UnknownNodeId {
            node_id: start_node_id,
        });
    }
    if !graph.contains_key(&boss_node_id) {
        return Err(MapDagBoundsError::UnknownNodeId {
            node_id: boss_node_id,
        });
    }
    for &edges in graph.values() {
        for &target in edges {
            if !graph.contains_key(&target) {
                return Err(MapDagBoundsError::UnknownNodeId { node_id: target });
            }
        }
    }

    let mut state: BTreeMap<u16, u8> = BTreeMap::new();
    let mut reachable: BTreeSet<u16> = BTreeSet::new();
    dfs_check_acyclic(start_node_id, &graph, &mut state, Some(&mut reachable))?;

    // Check disconnected components for cycles as well.
    let all_ids: Vec<u16> = graph.keys().copied().collect();
    for id in all_ids {
        dfs_check_acyclic(id, &graph, &mut state, None)?;
    }

    if !reachable.contains(&boss_node_id) {
        return Err(MapDagBoundsError::UnreachableBoss {
            start_node_id,
            boss_node_id,
        });
    }

    Ok(DagAuditReport {
        node_count: nodes.len(),
        start_node_id,
        boss_node_id,
        reachable_node_ids: reachable.into_iter().collect(),
        acyclic: true,
        boss_reachable: true,
    })
}

/// Checks whether a player holds enough keys to enter the boss encounter.
///
/// # Errors
///
/// Returns [`MapDagBoundsError::BossGateLocked`] when `held_keys < required_keys`.
pub const fn check_boss_gate(required_keys: u8, held_keys: u8) -> Result<(), MapDagBoundsError> {
    if can_enter_boss_gate_pure(required_keys, held_keys) {
        Ok(())
    } else {
        Err(MapDagBoundsError::BossGateLocked {
            required_keys,
            held_keys,
        })
    }
}

/// Bounded roguelike relic inventory enforcing slot and per-relic stack caps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedRelicInventory {
    pub stacks: BTreeMap<u16, u8>,
}

impl BoundedRelicInventory {
    /// Creates an empty relic inventory.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            stacks: BTreeMap::new(),
        }
    }

    /// Adds `add` stacks of `relic_id`, enforcing slot and per-type stack ceilings.
    ///
    /// # Errors
    ///
    /// Returns [`MapDagBoundsError`] when slot or stack limits would be exceeded.
    pub fn add_relic_stack(&mut self, relic_id: u16, add: u8) -> Result<u8, MapDagBoundsError> {
        let current = self.stacks.get(&relic_id).copied().unwrap_or(0);
        if current == 0 && add > 0 && self.stacks.len() >= MAX_TOTAL_RELIC_SLOTS {
            return Err(MapDagBoundsError::RelicSlotCapExceeded {
                max: MAX_TOTAL_RELIC_SLOTS,
            });
        }
        if !can_add_relic_stack_pure(current, add, MAX_RELIC_STACKS_PER_TYPE) {
            return Err(MapDagBoundsError::RelicStackCapExceeded {
                relic_id,
                next: u16::from(current) + u16::from(add),
                max: MAX_RELIC_STACKS_PER_TYPE,
            });
        }
        let next = current + add;
        if next > 0 {
            self.stacks.insert(relic_id, next);
        }
        Ok(next)
    }

    /// Total relic stacks carried across all distinct slots.
    #[must_use]
    pub fn total_stacks(&self) -> u32 {
        self.stacks
            .values()
            .map(|&s| u32::from(s))
            .fold(0u32, u32::saturating_add)
    }

    /// Computes combined relic synergy bonus strictly bounded within `0..=5_000` bps.
    #[must_use]
    pub fn compute_synergy_bonus_bps(&self, bps_per_stack: u16) -> u16 {
        let raw = self.total_stacks().saturating_mul(u32::from(bps_per_stack));
        if raw > u32::from(MAX_RELIC_SYNERGY_BONUS_BPS) {
            MAX_RELIC_SYNERGY_BONUS_BPS
        } else {
            raw as u16
        }
    }
}

/// Conserved HP tracker strictly bounded inside `0..=max_hp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunHpState {
    pub current_hp: u32,
    pub max_hp: u32,
}

impl RunHpState {
    /// Initializes a full-HP run tracker.
    ///
    /// # Errors
    ///
    /// Returns [`MapDagBoundsError::InvalidMaxHp`] when `max_hp == 0`.
    pub const fn new(max_hp: u32) -> Result<Self, MapDagBoundsError> {
        if max_hp == 0 {
            return Err(MapDagBoundsError::InvalidMaxHp);
        }
        Ok(Self {
            current_hp: max_hp,
            max_hp,
        })
    }

    /// Applies damage clamped strictly at `0`.
    pub fn apply_damage(&mut self, amount: u32) -> u32 {
        let delta = -i32::try_from(amount).unwrap_or(i32::MAX);
        self.current_hp = apply_hp_delta_pure(self.current_hp, self.max_hp, delta);
        self.current_hp
    }

    /// Applies healing clamped strictly at `max_hp`.
    pub fn apply_heal(&mut self, amount: u32) -> u32 {
        let delta = i32::try_from(amount).unwrap_or(i32::MAX);
        self.current_hp = apply_hp_delta_pure(self.current_hp, self.max_hp, delta);
        self.current_hp
    }

    /// Returns `true` when `current_hp > 0`.
    #[must_use]
    pub const fn is_alive(&self) -> bool {
        self.current_hp > 0
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// HP conservation always clamps unconditionally to `0..=max_hp`.
    #[kani::proof]
    fn proof_hp_conservation_always_in_zero_to_max() {
        let current_hp: u32 = kani::any();
        let max_hp: u32 = kani::any();
        let delta: i32 = kani::any();
        let next = apply_hp_delta_pure(current_hp, max_hp, delta);
        assert!(next <= max_hp);
    }

    /// Unconditional proof (zero assumption escapes):
    /// boss gate and relic stack cap fail closed on insufficient keys or excess stacks.
    #[kani::proof]
    fn proof_boss_gate_and_relic_stack_cap_fail_closed() {
        let req_keys: u8 = kani::any();
        let held_keys: u8 = kani::any();
        assert!(can_enter_boss_gate_pure(req_keys, held_keys) == (held_keys >= req_keys));

        let current: u8 = kani::any();
        let add: u8 = kani::any();
        let ok = can_add_relic_stack_pure(current, add, MAX_RELIC_STACKS_PER_TYPE);
        assert!(
            ok == (u16::from(current) + u16::from(add) <= u16::from(MAX_RELIC_STACKS_PER_TYPE))
        );
    }
}

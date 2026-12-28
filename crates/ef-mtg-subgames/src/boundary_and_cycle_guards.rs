//! Subgame boundary isolation guards, bounded replacement-DAG cycle
//! detection, and insertion-order-independent deterministic tiebreaking.
//!
//! Pure-Rust, zero-`unsafe`, `wasm32`-clean, deterministic (`BTreeMap`/`BTreeSet`
//! only, zero `HashMap`, zero floats, zero new hash helpers).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default maximum topological-resolution steps allowed before aborting.
pub const DEFAULT_MAX_REPLACEMENT_STEPS: usize = 64;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const SUBGAME_GUARDS_KANI_HARNESS_COUNT: usize = 3;

/// Protected parent-game asset snapshot captured before entering a subgame.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameBoundarySnapshot {
    /// Soulbound starter deck card IDs owned in the parent game.
    pub parent_starter_cards: BTreeSet<u64>,
    /// Append-only permanently learned GemCAD/Intaglio design IDs.
    pub parent_learned_designs: BTreeSet<u64>,
    /// Ante escrow item IDs locked to the parent-game boundary.
    pub parent_ante_escrow_ids: BTreeSet<u64>,
    /// All authoritative ownership IDs present in the parent game.
    pub parent_ownership_ids: BTreeSet<u64>,
}

/// Proposed cross-boundary changes to audit when entering/exiting a subgame.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameBoundaryTransition {
    /// Ownership IDs entering the subgame frame.
    pub entering_ownership_ids: Vec<u64>,
    /// Ownership IDs returning to the parent game on subgame exit.
    pub exiting_ownership_ids: Vec<u64>,
    /// Any proposed removals targeting parent starter deck cards.
    pub proposed_starter_removals: Vec<u64>,
    /// Any proposed removals targeting parent permanently learned designs.
    pub proposed_design_removals: Vec<u64>,
    /// Any proposed cross-boundary Ante escrow transfers.
    pub proposed_ante_cross_transfers: Vec<u64>,
}

/// Fail-closed audit result confirming strict subgame boundary isolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameBoundaryAudit {
    /// Count of parent starter cards preserved untouched.
    pub parent_starters_preserved: usize,
    /// Count of parent permanently learned designs preserved untouched.
    pub parent_designs_preserved: usize,
    /// Count of parent Ante escrow entries preserved isolated.
    pub parent_ante_escrow_preserved: usize,
    /// Total distinct ownership IDs verified across the boundary.
    pub unique_ownership_count: usize,
    /// Always `true` when validation succeeds.
    pub boundary_isolated: bool,
}

/// Errors raised when a subgame transition violates boundary isolation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SubgameBoundaryError {
    /// Subgame attempted to mutate or remove parent starter deck cards.
    #[error("subgame blocked starter deck mutation for ids: {card_ids:?}")]
    StarterDeckMutationBlocked {
        /// Starter card IDs that were protected from mutation.
        card_ids: Vec<u64>,
    },
    /// Subgame attempted to remove parent permanently learned designs.
    #[error("subgame blocked learned design mutation for ids: {design_ids:?}")]
    LearnedDesignMutationBlocked {
        /// Learned design IDs that were protected from mutation.
        design_ids: Vec<u64>,
    },
    /// Subgame attempted to transfer or leak parent Ante escrow entries.
    #[error("subgame blocked cross-boundary ante escrow transfer for ids: {escrow_ids:?}")]
    AnteEscrowLeakageBlocked {
        /// Ante escrow IDs isolated to the parent game.
        escrow_ids: Vec<u64>,
    },
    /// Duplicate ownership ID detected in entering or exiting boundary sets.
    #[error("duplicate ownership ids across subgame boundary: {duplicate_ids:?}")]
    DuplicateOwnershipId {
        /// Duplicate ownership IDs sorted ascending.
        duplicate_ids: Vec<u64>,
    },
    /// Exiting subgame returned ownership IDs not authorized by parent or entry set.
    #[error("cross-boundary card leakage detected for ids: {leaked_ids:?}")]
    CrossBoundaryCardLeakage {
        /// Unauthorized ownership IDs sorted ascending.
        leaked_ids: Vec<u64>,
    },
}

/// Audits entering/exiting a subgame to enforce starter-deck, learned-design,
/// Ante-escrow, and ownership uniqueness isolation.
pub fn validate_subgame_boundary(
    parent: &SubgameBoundarySnapshot,
    transition: &SubgameBoundaryTransition,
) -> Result<SubgameBoundaryAudit, SubgameBoundaryError> {
    let blocked_starters: BTreeSet<u64> = transition
        .proposed_starter_removals
        .iter()
        .copied()
        .filter(|id| parent.parent_starter_cards.contains(id))
        .collect();
    if !blocked_starters.is_empty() {
        return Err(SubgameBoundaryError::StarterDeckMutationBlocked {
            card_ids: blocked_starters.into_iter().collect(),
        });
    }

    let blocked_designs: BTreeSet<u64> = transition
        .proposed_design_removals
        .iter()
        .copied()
        .filter(|id| parent.parent_learned_designs.contains(id))
        .collect();
    if !blocked_designs.is_empty() {
        return Err(SubgameBoundaryError::LearnedDesignMutationBlocked {
            design_ids: blocked_designs.into_iter().collect(),
        });
    }

    let blocked_ante: BTreeSet<u64> = transition
        .proposed_ante_cross_transfers
        .iter()
        .copied()
        .filter(|id| parent.parent_ante_escrow_ids.contains(id))
        .collect();
    if !blocked_ante.is_empty() {
        return Err(SubgameBoundaryError::AnteEscrowLeakageBlocked {
            escrow_ids: blocked_ante.into_iter().collect(),
        });
    }

    let mut duplicate_ids = BTreeSet::new();
    let mut entering_set = BTreeSet::new();
    for &id in &transition.entering_ownership_ids {
        if !entering_set.insert(id) {
            duplicate_ids.insert(id);
        }
    }
    let mut exiting_set = BTreeSet::new();
    for &id in &transition.exiting_ownership_ids {
        if !exiting_set.insert(id) {
            duplicate_ids.insert(id);
        }
    }
    if !duplicate_ids.is_empty() {
        return Err(SubgameBoundaryError::DuplicateOwnershipId {
            duplicate_ids: duplicate_ids.into_iter().collect(),
        });
    }

    let leaked_ids: BTreeSet<u64> = exiting_set
        .iter()
        .copied()
        .filter(|id| !entering_set.contains(id) && !parent.parent_ownership_ids.contains(id))
        .collect();
    if !leaked_ids.is_empty() {
        return Err(SubgameBoundaryError::CrossBoundaryCardLeakage {
            leaked_ids: leaked_ids.into_iter().collect(),
        });
    }

    let mut all_unique = parent.parent_ownership_ids.clone();
    all_unique.extend(entering_set);
    all_unique.extend(exiting_set);

    Ok(SubgameBoundaryAudit {
        parent_starters_preserved: parent.parent_starter_cards.len(),
        parent_designs_preserved: parent.parent_learned_designs.len(),
        parent_ante_escrow_preserved: parent.parent_ante_escrow_ids.len(),
        unique_ownership_count: all_unique.len(),
        boundary_isolated: true,
    })
}

/// Dependency node in a replacement-effect or layer DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementDagNode {
    /// Unique canonical node identifier (secondary tiebreak ascending).
    pub node_id: u64,
    /// Priority tier rank (primary tiebreak ascending; lower resolves first).
    pub priority_rank: u16,
    /// Upstream dependency node IDs that must resolve before this node.
    pub depends_on: Vec<u64>,
}

/// Deterministic topological resolution result for a replacement-effect DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementDagResolution {
    /// Resolved node IDs in stable canonical dependency order.
    pub ordered_nodes: Vec<u64>,
    /// Total resolution steps executed (`<= max_steps`).
    pub steps_taken: usize,
}

/// Errors raised during bounded replacement-effect DAG resolution.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReplacementDagError {
    /// Duplicate `node_id` provided in the DAG node list.
    #[error("duplicate replacement DAG node id: {node_id}")]
    DuplicateNodeId {
        /// Repeated node identifier.
        node_id: u64,
    },
    /// A node declared a dependency on an unknown node ID.
    #[error("node {node_id} depends on unknown node {missing_dep_id}")]
    UnknownDependency {
        /// Node containing the invalid edge.
        node_id: u64,
        /// Missing dependency identifier.
        missing_dep_id: u64,
    },
    /// Cycle prevented complete topological ordering.
    #[error("replacement DAG cycle detected after {step_count} steps: {remaining_nodes:?}")]
    CycleDetected {
        /// Steps completed before stalling.
        step_count: usize,
        /// Sorted IDs of unresolved nodes trapped in or downstream of a cycle.
        remaining_nodes: Vec<u64>,
    },
    /// Resolution exceeded the configured step budget ceiling.
    #[error("replacement DAG exceeded step budget: {step_count} > {max_steps}")]
    StepBudgetExceeded {
        /// Steps attempted when budget ran out.
        step_count: usize,
        /// Configured maximum allowed steps.
        max_steps: usize,
    },
}

/// Total, antisymmetric, insertion-order-independent tiebreak comparator.
#[must_use]
pub const fn canonical_tiebreak_cmp_pure(
    a_rank: u16,
    a_id: u64,
    b_rank: u16,
    b_id: u64,
) -> Ordering {
    if a_rank < b_rank {
        Ordering::Less
    } else if a_rank > b_rank {
        Ordering::Greater
    } else if a_id < b_id {
        Ordering::Less
    } else if a_id > b_id {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// Pure bounded-step advance returning `Some(steps_taken + 1)` while within
/// `max_steps`, or `None` once the budget is exhausted.
#[must_use]
pub const fn advance_bounded_step_pure(steps_taken: u32, max_steps: u32) -> Option<u32> {
    if steps_taken < max_steps {
        Some(steps_taken + 1)
    } else {
        None
    }
}

/// Resolves a replacement-effect dependency DAG with deterministic
/// `(priority_rank ASC, node_id ASC)` tiebreaking, explicit cycle detection,
/// and a strict `max_steps` termination bound.
pub fn resolve_replacement_dag_bounded(
    nodes: &[ReplacementDagNode],
    max_steps: usize,
) -> Result<ReplacementDagResolution, ReplacementDagError> {
    let mut rank_by_id: BTreeMap<u64, u16> = BTreeMap::new();
    for node in nodes {
        if rank_by_id
            .insert(node.node_id, node.priority_rank)
            .is_some()
        {
            return Err(ReplacementDagError::DuplicateNodeId {
                node_id: node.node_id,
            });
        }
    }

    let mut indegree: BTreeMap<u64, usize> = rank_by_id.keys().map(|&id| (id, 0usize)).collect();
    let mut dependents: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();

    for node in nodes {
        let mut unique_deps = BTreeSet::new();
        for &dep in &node.depends_on {
            if !rank_by_id.contains_key(&dep) {
                return Err(ReplacementDagError::UnknownDependency {
                    node_id: node.node_id,
                    missing_dep_id: dep,
                });
            }
            if unique_deps.insert(dep) {
                let inserted = dependents.entry(dep).or_default().insert(node.node_id);
                if inserted && let Some(deg) = indegree.get_mut(&node.node_id) {
                    *deg = deg.saturating_add(1);
                }
            }
        }
    }

    let mut ready: BTreeSet<(u16, u64)> = BTreeSet::new();
    for (&id, &deg) in &indegree {
        if deg == 0 {
            let rank = rank_by_id.get(&id).copied().unwrap_or(u16::MAX);
            ready.insert((rank, id));
        }
    }

    let mut ordered_nodes = Vec::with_capacity(nodes.len());
    let mut steps_taken = 0usize;

    while let Some((_rank, node_id)) = ready.pop_first() {
        if steps_taken >= max_steps {
            return Err(ReplacementDagError::StepBudgetExceeded {
                step_count: steps_taken,
                max_steps,
            });
        }
        steps_taken = steps_taken.saturating_add(1);
        ordered_nodes.push(node_id);

        if let Some(children) = dependents.get(&node_id) {
            for &child_id in children {
                if let Some(deg) = indegree.get_mut(&child_id) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        let child_rank = rank_by_id.get(&child_id).copied().unwrap_or(u16::MAX);
                        ready.insert((child_rank, child_id));
                    }
                }
            }
        }
    }

    if ordered_nodes.len() != nodes.len() {
        let resolved: BTreeSet<u64> = ordered_nodes.iter().copied().collect();
        let remaining_nodes: Vec<u64> = rank_by_id
            .keys()
            .copied()
            .filter(|id| !resolved.contains(id))
            .collect();
        return Err(ReplacementDagError::CycleDetected {
            step_count: steps_taken,
            remaining_nodes,
        });
    }

    Ok(ReplacementDagResolution {
        ordered_nodes,
        steps_taken,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// bounded step advance never exceeds `max_steps`.
    #[kani::proof]
    fn proof_bounded_step_guard_never_exceeds_budget() {
        let steps_taken: u32 = kani::any();
        let max_steps: u32 = kani::any();
        match advance_bounded_step_pure(steps_taken, max_steps) {
            Some(next) => {
                assert!(steps_taken < max_steps);
                assert!(next <= max_steps);
                assert!(next == steps_taken + 1);
            }
            None => {
                assert!(steps_taken >= max_steps);
            }
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// canonical tiebreak ordering is total, antisymmetric, and equal iff keys match.
    #[kani::proof]
    fn proof_canonical_tiebreak_is_total_and_antisymmetric() {
        let a_rank: u16 = kani::any();
        let a_id: u64 = kani::any();
        let b_rank: u16 = kani::any();
        let b_id: u64 = kani::any();

        let ab = canonical_tiebreak_cmp_pure(a_rank, a_id, b_rank, b_id);
        let ba = canonical_tiebreak_cmp_pure(b_rank, b_id, a_rank, a_id);
        assert!(ab == ba.reverse());
        assert!((ab == Ordering::Equal) == (a_rank == b_rank && a_id == b_id));
    }

    /// Unconditional proof (zero assumption escapes):
    /// `validate_subgame_boundary` directly rejects starter-card removal whenever
    /// `proposed_starter_removals` intersects `parent_starter_cards`.
    #[kani::proof]
    fn proof_validate_subgame_boundary_blocks_starter_removal() {
        let starter_id: u64 = kani::any();
        let candidate_id: u64 = kani::any();
        let parent = SubgameBoundarySnapshot {
            parent_starter_cards: BTreeSet::from([starter_id]),
            parent_learned_designs: BTreeSet::new(),
            parent_ante_escrow_ids: BTreeSet::new(),
            parent_ownership_ids: BTreeSet::from([starter_id]),
        };
        let transition = SubgameBoundaryTransition {
            entering_ownership_ids: Vec::new(),
            exiting_ownership_ids: Vec::new(),
            proposed_starter_removals: vec![candidate_id],
            proposed_design_removals: Vec::new(),
            proposed_ante_cross_transfers: Vec::new(),
        };
        let res = validate_subgame_boundary(&parent, &transition);
        if candidate_id == starter_id {
            assert!(matches!(
                res,
                Err(SubgameBoundaryError::StarterDeckMutationBlocked { card_ids })
                    if card_ids.len() == 1 && card_ids[0] == starter_id
            ));
        } else {
            assert!(matches!(
                res,
                Ok(SubgameBoundaryAudit {
                    parent_starters_preserved: 1,
                    boundary_isolated: true,
                    ..
                })
            ));
        }
    }
}

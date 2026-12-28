//! Max-node/edge DoS bounds, duplicate-edge rejection, pure-integer BPS
//! synergy scoring with saturation, and bounded cycle-detecting dependency
//! traversal for Commander synergy graphs.
//!
//! Pure integer, zero floats, zero `unsafe`, zero `HashMap`/`std::time`/`rand`,
//! and `wasm32-unknown-unknown`-clean.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::digest::fnv1a_64;
use crate::types::BPS_SCALE;

/// Hard maximum number of card nodes accepted in a bounded synergy graph.
pub const MAX_SYNERGY_NODES: usize = 256;

/// Hard maximum number of directed synergy edges accepted in a bounded graph.
pub const MAX_SYNERGY_EDGES: usize = 2_048;

/// Hard maximum step budget for dependency traversal.
pub const MAX_SYNERGY_TRAVERSAL_STEPS: u32 = 512;

/// Pure-integer basis-point ceiling matching [`BPS_SCALE`] (`10_000`).
pub const MAX_SYNERGY_BPS: u16 = BPS_SCALE as u16;

/// Directed weighted synergy dependency edge (`from_id -> to_id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BoundedSynergyEdge {
    /// Prerequisite or enabler card node ID.
    pub from_id: u32,
    /// Dependent or payoff card node ID.
    pub to_id: u32,
    /// Synergy strength in integer basis points (`0..=10_000`).
    pub weight_bps: u16,
}

/// Errors emitted by bounded synergy graph construction and cycle audits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum SynergyAuditError {
    #[error("node count limit exceeded (max {MAX_SYNERGY_NODES})")]
    NodeLimitExceeded,
    #[error("edge count limit exceeded (max {MAX_SYNERGY_EDGES})")]
    EdgeLimitExceeded,
    #[error("duplicate card node id {node_id}")]
    DuplicateNodeId { node_id: u32 },
    #[error("self-loop edge forbidden on node id {node_id}")]
    SelfLoopForbidden { node_id: u32 },
    #[error("duplicate edge ({from_id} -> {to_id}) rejected")]
    DuplicateEdge { from_id: u32, to_id: u32 },
    #[error("edge endpoint node id {node_id} not registered in graph")]
    UnknownEndpoint { node_id: u32 },
    #[error("synergy weight {weight_bps} bps exceeds {MAX_SYNERGY_BPS} bps")]
    WeightOutOfBounds { weight_bps: u16 },
    #[error("synergy dependency cycle detected ({remaining_nodes} node(s) unresolved)")]
    CycleDetected { remaining_nodes: usize },
    #[error("traversal step budget exceeded (max {max_steps} step(s))")]
    StepBudgetExceeded { max_steps: u32 },
}

/// Pure scalar check for graph node/edge DoS caps.
#[must_use]
pub const fn check_graph_limits_pure(node_count: usize, edge_count: usize) -> bool {
    node_count <= MAX_SYNERGY_NODES && edge_count <= MAX_SYNERGY_EDGES
}

/// Pure scalar check validating whether a traversal budget can satisfy `node_count`.
#[must_use]
pub const fn check_traversal_budget_pure(node_count: u32, max_steps: u32) -> bool {
    let effective_cap = if max_steps < MAX_SYNERGY_TRAVERSAL_STEPS {
        max_steps
    } else {
        MAX_SYNERGY_TRAVERSAL_STEPS
    };
    node_count <= effective_cap
}

/// Pure scalar weight validator (`0..=10_000` BPS).
#[must_use]
pub const fn is_valid_synergy_weight_bps(weight_bps: u16) -> bool {
    weight_bps <= MAX_SYNERGY_BPS
}

/// Clamps any raw BPS value into `0..=10_000`.
#[must_use]
pub const fn clamp_synergy_bps(raw: u16) -> u16 {
    if raw > MAX_SYNERGY_BPS {
        MAX_SYNERGY_BPS
    } else {
        raw
    }
}

/// Adds two synergy BPS scores, saturating strictly at `10_000` BPS.
#[must_use]
pub const fn add_combo_score_bps_pure(acc_bps: u16, delta_bps: u16) -> u16 {
    let clamped_acc = clamp_synergy_bps(acc_bps);
    let clamped_delta = clamp_synergy_bps(delta_bps);
    let sum = clamped_acc.saturating_add(clamped_delta);
    clamp_synergy_bps(sum)
}

/// Aggregates synergy edge weights into a bounded saturated combo score (`0..=10_000`).
#[must_use]
pub fn compute_combo_score_saturated_bps(weights: &[u16]) -> u16 {
    let mut acc: u16 = 0;
    for &w in weights {
        acc = add_combo_score_bps_pure(acc, w);
        if acc == MAX_SYNERGY_BPS {
            break;
        }
    }
    acc
}

/// Summary returned by [`BoundedSynergyGraph::traverse_dependencies_bounded`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynergyTraversalSummary {
    /// Deterministic topological node ordering (insertion-order-independent).
    pub ordered_nodes: Vec<u32>,
    /// Number of traversal steps executed.
    pub steps_executed: u32,
    /// Always `true` on `Ok` return.
    pub cycle_free: bool,
    /// Saturated combo score across all edges (`0..=10_000` BPS).
    pub max_combo_score_bps: u16,
    /// Canonical order-independent FNV-1a 64-bit digest.
    pub canonical_digest: u64,
}

mod serde_edge_weights {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S>(map: &BTreeMap<(u32, u32), u16>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<((u32, u32), u16)> = map.iter().map(|(&k, &v)| (k, v)).collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<BTreeMap<(u32, u32), u16>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries: Vec<((u32, u32), u16)> = Vec::deserialize(deserializer)?;
        Ok(entries.into_iter().collect())
    }
}

/// Deterministic, DoS-bounded Commander synergy dependency graph.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedSynergyGraph {
    nodes: BTreeSet<u32>,
    edges: BTreeSet<(u32, u32)>,
    #[serde(with = "serde_edge_weights")]
    edge_weights: BTreeMap<(u32, u32), u16>,
    adjacency: BTreeMap<u32, Vec<(u32, u16)>>,
    indegree: BTreeMap<u32, usize>,
}

impl BoundedSynergyGraph {
    /// Creates an empty bounded synergy graph.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            nodes: BTreeSet::new(),
            edges: BTreeSet::new(),
            edge_weights: BTreeMap::new(),
            adjacency: BTreeMap::new(),
            indegree: BTreeMap::new(),
        }
    }

    /// Number of registered card nodes.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Number of registered directed edges.
    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// Registers a unique card node ID subject to [`MAX_SYNERGY_NODES`].
    ///
    /// # Errors
    ///
    /// Returns [`SynergyAuditError::NodeLimitExceeded`] or
    /// [`SynergyAuditError::DuplicateNodeId`].
    pub fn insert_node(&mut self, node_id: u32) -> Result<(), SynergyAuditError> {
        if self.nodes.contains(&node_id) {
            return Err(SynergyAuditError::DuplicateNodeId { node_id });
        }
        if self.nodes.len() >= MAX_SYNERGY_NODES {
            return Err(SynergyAuditError::NodeLimitExceeded);
        }
        let _ = self.nodes.insert(node_id);
        let _ = self.adjacency.insert(node_id, Vec::new());
        let _ = self.indegree.insert(node_id, 0);
        Ok(())
    }

    /// Inserts a validated directed synergy edge.
    ///
    /// # Errors
    ///
    /// Rejects self-loops, unknown endpoints, out-of-bounds weights, duplicate
    /// edges, and edge counts exceeding [`MAX_SYNERGY_EDGES`].
    pub fn insert_edge(&mut self, edge: BoundedSynergyEdge) -> Result<(), SynergyAuditError> {
        if edge.from_id == edge.to_id {
            return Err(SynergyAuditError::SelfLoopForbidden {
                node_id: edge.from_id,
            });
        }
        if !self.nodes.contains(&edge.from_id) {
            return Err(SynergyAuditError::UnknownEndpoint {
                node_id: edge.from_id,
            });
        }
        if !self.nodes.contains(&edge.to_id) {
            return Err(SynergyAuditError::UnknownEndpoint {
                node_id: edge.to_id,
            });
        }
        if !is_valid_synergy_weight_bps(edge.weight_bps) {
            return Err(SynergyAuditError::WeightOutOfBounds {
                weight_bps: edge.weight_bps,
            });
        }
        if self.edges.contains(&(edge.from_id, edge.to_id)) {
            return Err(SynergyAuditError::DuplicateEdge {
                from_id: edge.from_id,
                to_id: edge.to_id,
            });
        }
        if self.edges.len() >= MAX_SYNERGY_EDGES {
            return Err(SynergyAuditError::EdgeLimitExceeded);
        }

        let _ = self.edges.insert((edge.from_id, edge.to_id));
        let _ = self
            .edge_weights
            .insert((edge.from_id, edge.to_id), edge.weight_bps);
        if let Some(neighbors) = self.adjacency.get_mut(&edge.from_id) {
            neighbors.push((edge.to_id, edge.weight_bps));
            neighbors.sort_unstable_by_key(|&(id, _)| id);
        }
        if let Some(deg) = self.indegree.get_mut(&edge.to_id) {
            *deg = deg.saturating_add(1);
        }
        Ok(())
    }

    /// Computes a canonical order-independent FNV-1a 64-bit digest reusing
    /// [`crate::digest::fnv1a_64`].
    #[must_use]
    pub fn canonical_digest(&self) -> u64 {
        let mut buf = Vec::with_capacity(
            8usize
                .saturating_add(self.nodes.len().saturating_mul(4))
                .saturating_add(self.edge_weights.len().saturating_mul(10)),
        );
        buf.extend_from_slice(
            &u32::try_from(self.nodes.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        buf.extend_from_slice(
            &u32::try_from(self.edge_weights.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        for &node_id in &self.nodes {
            buf.extend_from_slice(&node_id.to_le_bytes());
        }
        for (&(from_id, to_id), &weight_bps) in &self.edge_weights {
            buf.extend_from_slice(&from_id.to_le_bytes());
            buf.extend_from_slice(&to_id.to_le_bytes());
            buf.extend_from_slice(&weight_bps.to_le_bytes());
        }
        fnv1a_64(&buf)
    }

    /// Performs a deterministic, bounded-step Kahn topological traversal to
    /// detect synergy dependency cycles without risking unbounded recursion.
    ///
    /// # Errors
    ///
    /// Returns [`SynergyAuditError::StepBudgetExceeded`] when traversal hits
    /// `min(max_steps, MAX_SYNERGY_TRAVERSAL_STEPS)`, or
    /// [`SynergyAuditError::CycleDetected`] if unresolved nodes remain.
    pub fn traverse_dependencies_bounded(
        &self,
        max_steps: u32,
    ) -> Result<SynergyTraversalSummary, SynergyAuditError> {
        if self.nodes.len() > MAX_SYNERGY_NODES {
            return Err(SynergyAuditError::NodeLimitExceeded);
        }
        if self.edges.len() > MAX_SYNERGY_EDGES {
            return Err(SynergyAuditError::EdgeLimitExceeded);
        }

        // Rebuild indegree and adjacency from canonical nodes/edges so deserialized
        // graphs cannot smuggle desynced or phantom entries.
        let mut indeg: BTreeMap<u32, usize> = self.nodes.iter().map(|&id| (id, 0usize)).collect();
        let mut adj: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &(from_id, to_id) in &self.edges {
            if from_id == to_id {
                return Err(SynergyAuditError::SelfLoopForbidden { node_id: from_id });
            }
            if !self.nodes.contains(&from_id) {
                return Err(SynergyAuditError::UnknownEndpoint { node_id: from_id });
            }
            if !self.nodes.contains(&to_id) {
                return Err(SynergyAuditError::UnknownEndpoint { node_id: to_id });
            }
            adj.entry(from_id).or_default().push(to_id);
            if let Some(deg) = indeg.get_mut(&to_id) {
                *deg = deg.saturating_add(1);
            }
        }

        let effective_budget = max_steps.min(MAX_SYNERGY_TRAVERSAL_STEPS);
        let mut ready = BTreeSet::new();
        for (&node_id, &deg) in &indeg {
            if deg == 0 {
                let _ = ready.insert(node_id);
            }
        }

        let mut ordered_nodes = Vec::with_capacity(self.nodes.len());
        let mut steps_executed: u32 = 0;

        while let Some(&node_id) = ready.first() {
            if steps_executed >= effective_budget {
                return Err(SynergyAuditError::StepBudgetExceeded {
                    max_steps: effective_budget,
                });
            }
            let _ = ready.remove(&node_id);
            ordered_nodes.push(node_id);
            steps_executed = steps_executed.saturating_add(1);

            if let Some(neighbors) = adj.get(&node_id) {
                for &target in neighbors {
                    if let Some(deg) = indeg.get_mut(&target) {
                        *deg = deg.saturating_sub(1);
                        if *deg == 0 {
                            let _ = ready.insert(target);
                        }
                    }
                }
            }
        }

        if ordered_nodes.len() != self.nodes.len() {
            return Err(SynergyAuditError::CycleDetected {
                remaining_nodes: self.nodes.len().saturating_sub(ordered_nodes.len()),
            });
        }

        let weights: Vec<u16> = self.edge_weights.values().copied().collect();
        let max_combo_score_bps = compute_combo_score_saturated_bps(&weights);

        Ok(SynergyTraversalSummary {
            ordered_nodes,
            steps_executed,
            cycle_free: true,
            max_combo_score_bps,
            canonical_digest: self.canonical_digest(),
        })
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_synergy_bps_saturation_and_bounds() {
        let acc: u16 = kani::any();
        let delta: u16 = kani::any();
        let nodes: usize = kani::any();
        let edges: usize = kani::any();

        assert!(clamp_synergy_bps(delta) <= MAX_SYNERGY_BPS);
        assert!(add_combo_score_bps_pure(acc, delta) <= MAX_SYNERGY_BPS);
        assert_eq!(is_valid_synergy_weight_bps(delta), delta <= MAX_SYNERGY_BPS);
        assert_eq!(
            check_graph_limits_pure(nodes, edges),
            nodes <= MAX_SYNERGY_NODES && edges <= MAX_SYNERGY_EDGES
        );
    }

    #[kani::proof]
    fn kani_traversal_step_budget_never_exceeded() {
        let node_count: u32 = kani::any();
        let max_steps: u32 = kani::any();
        let ok = check_traversal_budget_pure(node_count, max_steps);
        if ok {
            assert!(node_count <= max_steps);
            assert!(node_count <= MAX_SYNERGY_TRAVERSAL_STEPS);
        } else {
            assert!(node_count > max_steps || node_count > MAX_SYNERGY_TRAVERSAL_STEPS);
        }
    }
}

//! Branching Slay-the-Spire-style run DAG generation and traversal.

use std::collections::{BTreeSet, VecDeque};
use std::fmt;

use ef_roguelike_core::RunRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum number of layers supported by [`generate_run_map`] so that layer 0,
/// a mid-point [`RunNodeKind::DomainBoss`], and a final [`RunNodeKind::FinalAeonBoss`]
/// are always present.
pub const MIN_RUN_LAYERS: usize = 3;

/// Maximum number of layers supported by [`generate_run_map`] to bound graph size
/// and prevent `u32` node identifier saturation or excessive allocation.
pub const MAX_RUN_LAYERS: usize = 64;

/// Default number of lanes generated for standard branching intermediate layers.
const BASE_LANE_WIDTH: usize = 3;

/// Maximum number of lanes generated for wide branching intermediate layers.
const MAX_LANE_WIDTH: usize = 4;

/// Salt mixed with the run seed and ascension so map topology is decoupled from
/// draft/curio RNG streams.
const MAP_SEED_SALT: u64 = 0x51a7_3d09_c2f1_8e4b;

/// Encounter category for a node inside a [`RunMap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunNodeKind {
    /// Standard tactical duel encounter.
    Combat,
    /// High-difficulty duel granting stronger drafts and bonus curios.
    Elite,
    /// Narrative branching event with risk/reward choices.
    Occurrence,
    /// Cosmic shard vendor for curios, upgrades, and card removal.
    CurioShop,
    /// Altar granting Path blessings and equation activation progress.
    BlessingAltar,
    /// Respite camp to heal or upgrade cards in the run deck.
    RestForge,
    /// Mid-run guardian encounter sealing the first half of the map.
    DomainBoss,
    /// Terminal Aeon encounter at the apex of the run graph.
    FinalAeonBoss,
}

impl fmt::Display for RunNodeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Combat => "Combat",
            Self::Elite => "Elite",
            Self::Occurrence => "Occurrence",
            Self::CurioShop => "CurioShop",
            Self::BlessingAltar => "BlessingAltar",
            Self::RestForge => "RestForge",
            Self::DomainBoss => "DomainBoss",
            Self::FinalAeonBoss => "FinalAeonBoss",
        };
        f.write_str(label)
    }
}

/// Errors returned during [`RunMap`] navigation and state updates.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RunMapError {
    /// Referenced node identifier does not exist in the run map.
    #[error("run node {0} does not exist")]
    NodeNotFound(u32),
    /// Requested destination is not reachable by an outgoing edge from the current node.
    #[error("illegal transition from node {from:?} to node {to}")]
    InvalidTransition {
        /// Current node identifier (`None` when entering layer 0).
        from: Option<u32>,
        /// Attempted destination node identifier.
        to: u32,
    },
    /// Attempted to mark or inspect the current node before entering the map.
    #[error("no current node is active in the run map")]
    NoCurrentNode,
}

/// Single vertex inside a branching [`RunMap`] DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunNode {
    /// Unique identifier within the owning [`RunMap`].
    pub node_id: u32,
    /// Zero-based depth layer from entry (`0`) to final boss (`layers - 1`).
    pub layer: usize,
    /// Zero-based horizontal lane index within `layer`.
    pub lane: usize,
    /// Encounter type assigned to this node.
    pub kind: RunNodeKind,
    /// Sorted, deduplicated outgoing node identifiers leading into `layer + 1`.
    pub edges_out: Vec<u32>,
    /// Whether the encounter at this node has been resolved.
    pub cleared: bool,
    /// Deterministic reward seed associated with this node.
    pub reward_seed: u64,
}

/// Branching directed acyclic graph representing an entire roguelike expedition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunMap {
    /// Root seed used to generate this map.
    pub seed: u64,
    /// Ascension tier applied during generation.
    pub ascension: u8,
    /// Total layer count (`>= MIN_RUN_LAYERS`).
    pub layers: usize,
    /// Flat list of all nodes ordered by `(layer, lane)`.
    pub nodes: Vec<RunNode>,
    /// Currently occupied node identifier, if the run has entered the graph.
    pub current_node_id: Option<u32>,
    /// Number of distinct layers cleared so far.
    pub completed_layers: usize,
}

impl RunMap {
    /// Looks up a node by identifier.
    #[must_use]
    pub fn node(&self, node_id: u32) -> Option<&RunNode> {
        self.nodes.iter().find(|n| n.node_id == node_id)
    }

    /// Looks up a mutable node by identifier.
    pub fn node_mut(&mut self, node_id: u32) -> Option<&mut RunNode> {
        self.nodes.iter_mut().find(|n| n.node_id == node_id)
    }

    /// Returns all nodes belonging to `layer` in lane order.
    #[must_use]
    pub fn nodes_in_layer(&self, layer: usize) -> Vec<&RunNode> {
        self.nodes.iter().filter(|n| n.layer == layer).collect()
    }

    /// Returns the identifier of the terminal [`RunNodeKind::FinalAeonBoss`] node.
    #[must_use]
    pub fn final_boss_id(&self) -> Option<u32> {
        self.nodes
            .iter()
            .find(|n| n.kind == RunNodeKind::FinalAeonBoss)
            .map(|n| n.node_id)
    }

    /// Returns `true` if the map contains at least one mid-point [`RunNodeKind::DomainBoss`].
    #[must_use]
    pub fn has_domain_boss(&self) -> bool {
        self.nodes.iter().any(|n| n.kind == RunNodeKind::DomainBoss)
    }

    /// Returns the legal next node identifiers from the current position.
    ///
    /// Before entering the map (`current_node_id == None`), all layer-0 nodes are legal.
    #[must_use]
    pub fn legal_next_nodes(&self) -> Vec<u32> {
        match self.current_node_id {
            None => self
                .nodes
                .iter()
                .filter(|n| n.layer == 0)
                .map(|n| n.node_id)
                .collect(),
            Some(current_id) => self
                .node(current_id)
                .map(|n| n.edges_out.clone())
                .unwrap_or_default(),
        }
    }

    /// Advances the expedition onto `node_id` if reachable by a legal edge.
    pub fn advance_to(&mut self, node_id: u32) -> Result<&RunNode, RunMapError> {
        if self.node(node_id).is_none() {
            return Err(RunMapError::NodeNotFound(node_id));
        }
        let legal = self.legal_next_nodes();
        if !legal.contains(&node_id) {
            return Err(RunMapError::InvalidTransition {
                from: self.current_node_id,
                to: node_id,
            });
        }
        self.current_node_id = Some(node_id);
        self.node(node_id).ok_or(RunMapError::NodeNotFound(node_id))
    }

    /// Marks the currently occupied node as cleared and increments `completed_layers`
    /// once per newly cleared node.
    pub fn mark_current_cleared(&mut self) -> Result<&RunNode, RunMapError> {
        let current_id = self.current_node_id.ok_or(RunMapError::NoCurrentNode)?;
        let node = self
            .node_mut(current_id)
            .ok_or(RunMapError::NodeNotFound(current_id))?;
        if !node.cleared {
            node.cleared = true;
            self.completed_layers = self.completed_layers.saturating_add(1);
        }
        self.node(current_id)
            .ok_or(RunMapError::NodeNotFound(current_id))
    }

    /// Verifies that the graph is strictly layered forward (acyclic), every node
    /// in layer `> 0` is reachable from layer `0`, and at least one
    /// [`RunNodeKind::FinalAeonBoss`] is reachable from layer `0`.
    #[must_use]
    pub fn is_valid_dag(&self) -> bool {
        let Some(final_id) = self.final_boss_id() else {
            return false;
        };
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        for node in self.nodes_in_layer(0) {
            visited.insert(node.node_id);
            queue.push_back(node.node_id);
        }
        while let Some(id) = queue.pop_front() {
            let Some(node) = self.node(id) else {
                return false;
            };
            for &next_id in &node.edges_out {
                let Some(next) = self.node(next_id) else {
                    return false;
                };
                if next.layer != node.layer + 1 {
                    return false;
                }
                if visited.insert(next_id) {
                    queue.push_back(next_id);
                }
            }
        }
        visited.contains(&final_id) && visited.len() == self.nodes.len()
    }
}

/// Generates a deterministic, branching Slay-the-Spire-style DAG run map using
/// SplitMix64 (`ef_roguelike_core::RunRng`).
///
/// Guarantees:
/// - `layers == layer_count.clamp(MIN_RUN_LAYERS, MAX_RUN_LAYERS)`
/// - Every path flows strictly forward from layer `0` to the final
///   [`RunNodeKind::FinalAeonBoss`] node
/// - Every node is reachable from layer `0` and has at least one path to the boss
/// - A single mid-point [`RunNodeKind::DomainBoss`] anchors `layers / 2`
/// - When `layers >= 5`, intermediate nodes include at least one each of
///   `CurioShop`, `RestForge`, `BlessingAltar`, `Occurrence`, and `Elite`
#[must_use]
pub fn generate_run_map(seed: u64, ascension: u8, layer_count: usize) -> RunMap {
    let layers = layer_count.clamp(MIN_RUN_LAYERS, MAX_RUN_LAYERS);
    let mid_layer = layers / 2;
    let final_layer = layers - 1;
    let pre_boss_layer = final_layer.saturating_sub(1);

    let derived_seed = seed ^ MAP_SEED_SALT ^ u64::from(ascension).rotate_left(49);
    let mut rng = RunRng::new(derived_seed);

    let layer_widths = build_layer_widths(layers, mid_layer, &mut rng);
    let mut layer_node_ids: Vec<Vec<u32>> = Vec::with_capacity(layers);
    let mut nodes: Vec<RunNode> = Vec::new();
    let mut next_id: u32 = 0;

    for (layer, &width) in layer_widths.iter().enumerate() {
        let mut ids = Vec::with_capacity(width);
        for lane in 0..width {
            let kind = if layer == 0 {
                RunNodeKind::Combat
            } else if layer == final_layer {
                RunNodeKind::FinalAeonBoss
            } else if layer == mid_layer {
                RunNodeKind::DomainBoss
            } else if layer == pre_boss_layer && pre_boss_layer != mid_layer {
                if width >= 3 && lane == width - 1 {
                    RunNodeKind::CurioShop
                } else {
                    RunNodeKind::RestForge
                }
            } else {
                roll_intermediate_kind(layer, mid_layer, ascension, &mut rng)
            };

            let node_id = next_id;
            next_id = next_id.saturating_add(1);
            let reward_seed = rng.next_u64();

            ids.push(node_id);
            nodes.push(RunNode {
                node_id,
                layer,
                lane,
                kind,
                edges_out: Vec::new(),
                cleared: false,
                reward_seed,
            });
        }
        layer_node_ids.push(ids);
    }

    ensure_variety_guarantees(&mut nodes, layers, mid_layer, final_layer, &mut rng);
    wire_dag_edges(&mut nodes, &layer_node_ids, &mut rng);

    RunMap {
        seed,
        ascension,
        layers,
        nodes,
        current_node_id: None,
        completed_layers: 0,
    }
}

fn build_layer_widths(layers: usize, mid_layer: usize, rng: &mut RunRng) -> Vec<usize> {
    let mut widths = Vec::with_capacity(layers);
    let final_layer = layers - 1;
    for layer in 0..layers {
        let width = if layer == final_layer || layer == mid_layer {
            1
        } else if layer == 0 {
            BASE_LANE_WIDTH
        } else {
            BASE_LANE_WIDTH + rng.gen_range((MAX_LANE_WIDTH - BASE_LANE_WIDTH) + 1)
        };
        widths.push(width);
    }
    widths
}

fn roll_intermediate_kind(
    layer: usize,
    mid_layer: usize,
    ascension: u8,
    rng: &mut RunRng,
) -> RunNodeKind {
    // Slightly elevate Elite frequency as ascension rises, while keeping rich variety.
    let elite_bonus = usize::from(ascension.min(10));
    let roll = rng.gen_range(100);
    let allow_elite = layer >= 2 || mid_layer <= 2;

    if allow_elite && roll < 14 + elite_bonus {
        RunNodeKind::Elite
    } else if roll < 44 + elite_bonus / 2 {
        RunNodeKind::Combat
    } else if roll < 62 {
        RunNodeKind::Occurrence
    } else if roll < 76 {
        RunNodeKind::BlessingAltar
    } else if roll < 88 {
        RunNodeKind::CurioShop
    } else {
        RunNodeKind::RestForge
    }
}

fn ensure_variety_guarantees(
    nodes: &mut [RunNode],
    layers: usize,
    mid_layer: usize,
    final_layer: usize,
    rng: &mut RunRng,
) {
    if layers < 5 {
        return;
    }

    let required = [
        RunNodeKind::CurioShop,
        RunNodeKind::RestForge,
        RunNodeKind::BlessingAltar,
        RunNodeKind::Occurrence,
        RunNodeKind::Elite,
    ];

    let mut mutable_indices: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.layer > 0 && n.layer != mid_layer && n.layer != final_layer)
        .map(|(idx, _)| idx)
        .collect();
    rng.shuffle(&mut mutable_indices);

    let mut protected = BTreeSet::new();
    for kind in required {
        if let Some(existing) = nodes.iter().position(|n| n.kind == kind) {
            protected.insert(existing);
            continue;
        }
        if let Some(&slot) = mutable_indices.iter().find(|idx| !protected.contains(idx)) {
            nodes[slot].kind = kind;
            protected.insert(slot);
        }
    }
}

fn wire_dag_edges(nodes: &mut [RunNode], layer_node_ids: &[Vec<u32>], rng: &mut RunRng) {
    for layer in 0..layer_node_ids.len().saturating_sub(1) {
        let current = &layer_node_ids[layer];
        let next = &layer_node_ids[layer + 1];
        let cur_len = current.len();
        let next_len = next.len();

        let mut outgoing: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); cur_len];
        let mut incoming_count: Vec<usize> = vec![0; next_len];

        // Primary proportional lane projection guarantees every node connects forward.
        for (lane, edges) in outgoing.iter_mut().enumerate() {
            let projected = if cur_len == 1 {
                0
            } else {
                (lane * (next_len.saturating_sub(1)) + (cur_len - 1) / 2) / (cur_len - 1)
            };
            let primary_idx = projected.min(next_len - 1);
            if edges.insert(next[primary_idx]) {
                incoming_count[primary_idx] += 1;
            }

            // Add a branching neighbor edge for Slay-the-Spire path choice.
            if next_len > 1 {
                let want_branch = cur_len == 1 || rng.gen_range(100) < 65;
                if want_branch {
                    let candidates: Vec<usize> = [
                        primary_idx.saturating_sub(1),
                        (primary_idx + 1).min(next_len - 1),
                    ]
                    .into_iter()
                    .filter(|&c| c != primary_idx)
                    .collect();
                    if !candidates.is_empty() {
                        let pick = candidates[rng.gen_range(candidates.len())];
                        if edges.insert(next[pick]) {
                            incoming_count[pick] += 1;
                        }
                    }
                }
            }
        }

        // Single-origin layers (like mid-point DomainBoss) fan out to every node in next layer.
        if cur_len == 1 {
            for (next_idx, &next_id) in next.iter().enumerate() {
                if outgoing[0].insert(next_id) {
                    incoming_count[next_idx] += 1;
                }
            }
        }

        // Guarantee zero orphan nodes in `next` by attaching any unlinked node to its closest lane.
        for (next_idx, &count) in incoming_count.iter().enumerate() {
            if count == 0 {
                let parent_lane = if next_len == 1 {
                    0
                } else {
                    (next_idx * (cur_len.saturating_sub(1)) + (next_len - 1) / 2) / (next_len - 1)
                }
                .min(cur_len - 1);
                outgoing[parent_lane].insert(next[next_idx]);
            }
        }

        for (lane, &node_id) in current.iter().enumerate() {
            if let Some(node) = nodes.iter_mut().find(|n| n.node_id == node_id) {
                node.edges_out = outgoing[lane].iter().copied().collect();
            }
        }
    }
}

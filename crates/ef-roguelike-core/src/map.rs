//! Three-plane directed acyclic domain map generation and traversal.

use std::collections::{BTreeSet, VecDeque};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::rng::RunRng;
use crate::run::RoguelikeError;

/// Total number of planes in a standard Divergent Universe expedition.
pub const PLANE_COUNT: u8 = 3;

/// Number of nodes generated in each row of a plane (entry through boss).
const PLANE_ROW_WIDTHS: [usize; 6] = [1, 3, 3, 3, 2, 1];

/// Encounter category assigned to a node on the plane map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DomainKind {
    /// Standard battle domain.
    Combat,
    /// High-difficulty battle domain with stronger rewards.
    Elite,
    /// Random narrative event domain.
    Occurrence,
    /// High-value blessing or curio reward domain.
    Reward,
    /// Shop and enhancement domain.
    Transaction,
    /// Rare jackpot or wildcard domain.
    Escapade,
    /// Healing and preparation domain before a boss.
    Respite,
    /// Plane guardian encounter.
    Boss,
}

/// Traversal lifecycle state for a single map node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisitState {
    /// Not yet entered by the expedition.
    Unvisited,
    /// Node currently occupied by the expedition.
    Current,
    /// Node previously entered and departed.
    Cleared,
}

/// Validated plane number in the inclusive range `1..=3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlaneIndex(u8);

impl PlaneIndex {
    /// Validates and wraps a plane number in `1..=3`.
    pub fn new(index: u8) -> Result<Self, RoguelikeError> {
        if (1..=PLANE_COUNT).contains(&index) {
            Ok(Self(index))
        } else {
            Err(RoguelikeError::InvalidPlaneIndex(index))
        }
    }

    /// Returns the 1-based plane number.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    /// Returns the zero-based slice index into [`PlaneMap::planes`].
    #[must_use]
    pub const fn as_zero_based(self) -> usize {
        self.0.saturating_sub(1) as usize
    }
}

impl fmt::Display for PlaneIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "plane-{}", self.0)
    }
}

/// Unique identifier for a domain node within a [`PlaneMap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeId(pub u32);

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "node#{}", self.0)
    }
}

/// A single domain node inside a plane DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainNode {
    /// Unique node identifier across the full 3-plane map.
    pub id: NodeId,
    /// Plane containing this node (`1..=3`).
    pub plane: PlaneIndex,
    /// Column position within the row (`0..row_width`).
    pub column: usize,
    /// Zero-based row depth within the plane.
    pub row: usize,
    /// Encounter domain type.
    pub kind: DomainKind,
    /// Legal outgoing node transitions (sorted and deduplicated).
    pub next: Vec<NodeId>,
    /// Current traversal state of the node.
    pub visited: VisitState,
}

/// Deterministic 3-plane DAG map spanning planes 1, 2, and 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneMap {
    /// Original run seed associated with this generated map.
    pub seed: u64,
    /// Nodes grouped by plane (`planes[0]` is plane 1, `planes[2]` is plane 3).
    pub planes: Vec<Vec<DomainNode>>,
}

impl PlaneMap {
    /// Generates a deterministic 3-plane DAG from `seed` and `rng`.
    ///
    /// Every plane starts with a single entry node in row 0, branches across
    /// multiple intermediate rows, and converges on a single [`DomainKind::Boss`]
    /// node in the final row. The boss of plane 1 links to plane 2's entry node
    /// and plane 2's boss links to plane 3's entry node.
    #[must_use]
    pub fn generate(seed: u64, rng: &mut RunRng) -> Self {
        let mut next_raw_id: u32 = 0;
        let mut planes: Vec<Vec<DomainNode>> = Vec::with_capacity(usize::from(PLANE_COUNT));

        for plane_num in 1..=PLANE_COUNT {
            let plane = PlaneIndex(plane_num);
            let mut row_ids: Vec<Vec<NodeId>> = Vec::with_capacity(PLANE_ROW_WIDTHS.len());
            let mut nodes: Vec<DomainNode> = Vec::new();

            for (row, &width) in PLANE_ROW_WIDTHS.iter().enumerate() {
                let mut ids_in_row = Vec::with_capacity(width);
                for column in 0..width {
                    let id = NodeId(next_raw_id);
                    next_raw_id = next_raw_id.checked_add(1).expect("node id overflow");
                    let kind = roll_domain_kind(row, column, plane_num, rng);
                    nodes.push(DomainNode {
                        id,
                        plane,
                        column,
                        row,
                        kind,
                        next: Vec::new(),
                        visited: VisitState::Unvisited,
                    });
                    ids_in_row.push(id);
                }
                row_ids.push(ids_in_row);
            }

            let base_id = nodes[0].id.0;
            for row in 0..(row_ids.len() - 1) {
                connect_rows(&mut nodes, base_id, &row_ids[row], &row_ids[row + 1], rng);
            }

            planes.push(nodes);
        }

        // Link each plane's boss node to the next plane's row-0 entry node.
        for plane_idx in 0..(planes.len() - 1) {
            let next_entry = planes[plane_idx + 1][0].id;
            if let Some(boss) = planes[plane_idx].last_mut() {
                boss.next.push(next_entry);
                boss.next.sort_unstable();
                boss.next.dedup();
            }
        }

        Self { seed, planes }
    }

    /// Returns all nodes belonging to `plane`.
    #[must_use]
    pub fn plane_nodes(&self, plane: PlaneIndex) -> &[DomainNode] {
        let Some(idx) = plane.get().checked_sub(1).map(usize::from) else {
            return &[];
        };
        self.planes.get(idx).map_or(&[], Vec::as_slice)
    }

    /// Looks up a node by its [`NodeId`].
    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&DomainNode> {
        self.planes
            .iter()
            .flat_map(|plane| plane.iter())
            .find(|node| node.id == id)
    }

    /// Looks up a mutable node by its [`NodeId`].
    #[must_use]
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut DomainNode> {
        self.planes
            .iter_mut()
            .flat_map(|plane| plane.iter_mut())
            .find(|node| node.id == id)
    }

    /// Returns the row-0 entry node of `plane`.
    #[must_use]
    pub fn entry_node(&self, plane: PlaneIndex) -> Option<&DomainNode> {
        let idx = usize::from(plane.get().checked_sub(1)?);
        self.planes.get(idx).and_then(|nodes| nodes.first())
    }

    /// Returns the final [`DomainKind::Boss`] node of `plane`.
    #[must_use]
    pub fn boss_node(&self, plane: PlaneIndex) -> Option<&DomainNode> {
        let idx = usize::from(plane.get().checked_sub(1)?);
        self.planes
            .get(idx)
            .and_then(|nodes| nodes.iter().find(|node| node.kind == DomainKind::Boss))
    }

    /// Verifies that every node in row 0 of `plane` can reach that plane's boss
    /// node along forward edges staying inside the plane.
    #[must_use]
    pub fn plane_reaches_boss(&self, plane: PlaneIndex) -> bool {
        let Some(boss) = self.boss_node(plane) else {
            return false;
        };
        let nodes = self.plane_nodes(plane);
        let row_zero: Vec<NodeId> = nodes
            .iter()
            .filter(|node| node.row == 0)
            .map(|node| node.id)
            .collect();
        if row_zero.is_empty() {
            return false;
        }

        row_zero
            .into_iter()
            .all(|start| can_reach_within_plane(nodes, start, boss.id))
    }
}

/// Validates and executes a forward transition from `current` to `target`.
pub fn select_next_node(
    map: &mut PlaneMap,
    current: NodeId,
    target: NodeId,
) -> Result<DomainNode, RoguelikeError> {
    let legal_next = map
        .node(current)
        .ok_or(RoguelikeError::UnknownNode(current))?
        .next
        .contains(&target);

    if map.node(target).is_none() {
        return Err(RoguelikeError::UnknownNode(target));
    }
    if !legal_next {
        return Err(RoguelikeError::IllegalNodeTransition {
            from: current,
            to: target,
        });
    }

    if let Some(prev) = map.node_mut(current) {
        prev.visited = VisitState::Cleared;
    }
    let destination = map
        .node_mut(target)
        .ok_or(RoguelikeError::UnknownNode(target))?;
    destination.visited = VisitState::Current;
    Ok(destination.clone())
}

fn roll_domain_kind(row: usize, column: usize, plane_num: u8, rng: &mut RunRng) -> DomainKind {
    let last_row = PLANE_ROW_WIDTHS.len() - 1;
    if row == 0 {
        return DomainKind::Combat;
    }
    if row == last_row {
        return DomainKind::Boss;
    }
    if row == last_row - 1 {
        return if column == 0 {
            DomainKind::Respite
        } else {
            match rng.gen_range(2) {
                0 => DomainKind::Transaction,
                _ => DomainKind::Escapade,
            }
        };
    }

    let roll = rng.gen_range(100);
    if row == 1 {
        match roll {
            0..=44 => DomainKind::Combat,
            45..=74 => DomainKind::Occurrence,
            75..=94 => DomainKind::Reward,
            _ => DomainKind::Transaction,
        }
    } else if plane_num == 1 {
        match roll {
            0..=29 => DomainKind::Combat,
            30..=49 => DomainKind::Elite,
            50..=69 => DomainKind::Occurrence,
            70..=82 => DomainKind::Reward,
            83..=94 => DomainKind::Transaction,
            _ => DomainKind::Escapade,
        }
    } else {
        match roll {
            0..=24 => DomainKind::Combat,
            25..=49 => DomainKind::Elite,
            50..=67 => DomainKind::Occurrence,
            68..=79 => DomainKind::Reward,
            80..=91 => DomainKind::Transaction,
            _ => DomainKind::Escapade,
        }
    }
}

fn connect_rows(
    nodes: &mut [DomainNode],
    base_id: u32,
    current_row: &[NodeId],
    next_row: &[NodeId],
    rng: &mut RunRng,
) {
    let mut edge_sets: Vec<BTreeSet<NodeId>> = vec![BTreeSet::new(); current_row.len()];
    let mut covered_next = vec![false; next_row.len()];

    // Step 1: guarantee every node in current_row has at least one forward edge.
    for (src_idx, edges) in edge_sets.iter_mut().enumerate() {
        let primary = if current_row.len() == 1 {
            0
        } else {
            (src_idx * next_row.len()) / current_row.len()
        };
        let target_idx = primary.min(next_row.len() - 1);
        edges.insert(next_row[target_idx]);
        covered_next[target_idx] = true;

        // Branch across neighboring columns to create meaningful routing choices.
        if next_row.len() > 1 {
            let alt_idx =
                if target_idx + 1 < next_row.len() && (target_idx == 0 || rng.gen_range(2) == 0) {
                    target_idx + 1
                } else {
                    target_idx.saturating_sub(1)
                };
            edges.insert(next_row[alt_idx]);
            covered_next[alt_idx] = true;
        }
    }

    // Step 2: guarantee every node in next_row is reachable from current_row.
    for (dst_idx, is_covered) in covered_next.iter().enumerate() {
        if !is_covered {
            let src_idx = if next_row.len() == 1 {
                0
            } else {
                (dst_idx * current_row.len()) / next_row.len()
            }
            .min(current_row.len() - 1);
            edge_sets[src_idx].insert(next_row[dst_idx]);
        }
    }

    // Step 3: fan out explicitly from a single-node entry row to every row-1 node.
    if current_row.len() == 1 {
        for &target in next_row {
            edge_sets[0].insert(target);
        }
    }

    for (src_idx, edges) in edge_sets.into_iter().enumerate() {
        let local_index = usize::try_from(current_row[src_idx].0 - base_id)
            .expect("node id offset fits in usize");
        nodes[local_index].next = edges.into_iter().collect();
    }
}

fn can_reach_within_plane(nodes: &[DomainNode], start: NodeId, goal: NodeId) -> bool {
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    visited.insert(start);
    queue.push_back(start);

    while let Some(current) = queue.pop_front() {
        if current == goal {
            return true;
        }
        let Some(node) = nodes.iter().find(|candidate| candidate.id == current) else {
            continue;
        };
        for &next_id in &node.next {
            let inside_plane = nodes.iter().any(|candidate| candidate.id == next_id);
            if inside_plane && visited.insert(next_id) {
                queue.push_back(next_id);
            }
        }
    }

    false
}

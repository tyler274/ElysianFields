//! Deterministic 3-Act Star-Map DAG generator with reachability and zero-dead-end guarantees.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::RunError;
use crate::occurrences::occurrence_catalog;
use crate::rng::{RunRng, derive_seed};

/// Number of Acts in a complete Divergent Universe roguelike run.
pub const ACT_COUNT: usize = 3;

/// Minimum regular encounter floors per Act (excluding Start and Boss floors).
pub const MIN_REGULAR_FLOORS: usize = 6;

/// Maximum regular encounter floors per Act (excluding Start and Boss floors).
pub const MAX_REGULAR_FLOORS: usize = 8;

/// Default regular floors per Act (7 regular + Start + Boss = 9 layers).
pub const DEFAULT_REGULAR_FLOORS: usize = 7;

/// Minimum lanes per intermediate floor.
const MIN_LANES: usize = 2;

/// Maximum lanes per intermediate floor.
const MAX_LANES: usize = 4;

/// Coordinates uniquely identifying a node inside the 3-act star-map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeId {
    /// 1-indexed Act number (`1..=3`).
    pub act: u8,
    /// 0-indexed floor (`0` = Start, `1..=regular_floors` = encounters, `regular_floors + 1` = ActBoss).
    pub floor: u8,
    /// Lane index within the floor (`0..lanes_on_floor`).
    pub lane: u8,
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "A{}-F{}-L{}", self.act, self.floor, self.lane)
    }
}

/// Encounter/domain archetype assigned to a star-map node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// Opening staging node for an Act.
    Start,
    /// Standard encounter duel awarding Cosmic Fragments and a 3-pick Blessing draft.
    Combat,
    /// Harder elite encounter duel awarding extra fragments, bonus Blessing, and higher Curio chance.
    Elite,
    /// Branching narrative risk/reward choice.
    Occurrence,
    /// Currency Wars Curio Shop for spending Cosmic Fragments.
    CurioShop,
    /// Safe Respite for healing, upgrading, removing cards, and co-op blessing/fragment trading.
    Respite,
    /// Treasure vault yielding fragments, a Blessing, or a Curio.
    RewardVault,
    /// Act boss encounter closing the Act (Act 3 boss ends the run in Victory).
    ActBoss,
}

/// A single directed node inside an [`ActMap`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarNode {
    /// Unique coordinate identifier.
    pub id: NodeId,
    /// Domain kind.
    pub kind: NodeKind,
    /// Display label.
    pub label: String,
    /// Outgoing edges to the next floor (empty only for `ActBoss`).
    pub next: Vec<NodeId>,
    /// Incoming edges from the previous floor (empty only for `Start`).
    pub prev: Vec<NodeId>,
    /// Whether the party has stepped onto this node.
    pub visited: bool,
    /// Whether the node's encounter/event has been completed.
    pub cleared: bool,
    /// Occurrence ID when `kind == NodeKind::Occurrence`.
    pub occurrence_id: Option<String>,
}

/// Layered directed acyclic graph representing one Act of the star-map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActMap {
    /// 1-indexed Act number.
    pub act: u8,
    /// Number of regular floors (in `6..=8`), excluding Start (0) and Boss (`regular_floors + 1`).
    pub regular_floors: usize,
    /// Start node at floor `0`.
    pub start: NodeId,
    /// Terminal Act Boss node at floor `regular_floors + 1`.
    pub boss: NodeId,
    /// All nodes indexed by coordinate.
    #[serde(with = "node_map_serde")]
    pub nodes: BTreeMap<NodeId, StarNode>,
}

mod node_map_serde {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{NodeId, StarNode};

    pub(super) fn serialize<S>(
        map: &BTreeMap<NodeId, StarNode>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<(&NodeId, &StarNode)> = map.iter().collect();
        entries.serialize(serializer)
    }

    pub(super) fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<NodeId, StarNode>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries: Vec<(NodeId, StarNode)> = Vec::deserialize(deserializer)?;
        Ok(entries.into_iter().collect())
    }
}

impl ActMap {
    /// Returns all nodes reachable from `start` via forward BFS.
    #[must_use]
    pub fn reachable_from_start(&self) -> BTreeSet<NodeId> {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::new();
        seen.insert(self.start);
        queue.push_back(self.start);
        while let Some(id) = queue.pop_front() {
            if let Some(node) = self.nodes.get(&id) {
                for &next in &node.next {
                    if seen.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
        }
        seen
    }

    /// Returns all nodes that can reach `boss` via backward BFS.
    #[must_use]
    pub fn can_reach_boss(&self) -> BTreeSet<NodeId> {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::new();
        seen.insert(self.boss);
        queue.push_back(self.boss);
        while let Some(id) = queue.pop_front() {
            if let Some(node) = self.nodes.get(&id) {
                for &prev in &node.prev {
                    if seen.insert(prev) {
                        queue.push_back(prev);
                    }
                }
            }
        }
        seen
    }

    /// Verifies structural DAG invariants: start->boss reachability, full coverage, zero dead ends.
    pub fn verify_invariants(&self) -> Result<(), RunError> {
        if !self.nodes.contains_key(&self.start) || !self.nodes.contains_key(&self.boss) {
            return Err(RunError::MapInvariantViolated {
                detail: format!("act {} missing start or boss node", self.act),
            });
        }
        let from_start = self.reachable_from_start();
        let to_boss = self.can_reach_boss();
        if !from_start.contains(&self.boss) {
            return Err(RunError::MapInvariantViolated {
                detail: format!("act {} boss unreachable from start", self.act),
            });
        }
        for (&id, node) in &self.nodes {
            if id.act != self.act {
                return Err(RunError::MapInvariantViolated {
                    detail: format!("node {id} act does not match map act {}", self.act),
                });
            }
            for &next in &node.next {
                if !self.nodes.contains_key(&next) {
                    return Err(RunError::MapInvariantViolated {
                        detail: format!("node {id} has dangling outgoing edge to {next}"),
                    });
                }
                if next.act != self.act || next.floor <= id.floor {
                    return Err(RunError::MapInvariantViolated {
                        detail: format!("node {id} has non-forward outgoing edge to {next}"),
                    });
                }
            }
            for &prev in &node.prev {
                if !self.nodes.contains_key(&prev) {
                    return Err(RunError::MapInvariantViolated {
                        detail: format!("node {id} has dangling incoming edge from {prev}"),
                    });
                }
                if prev.act != self.act || prev.floor >= id.floor {
                    return Err(RunError::MapInvariantViolated {
                        detail: format!("node {id} has non-backward incoming edge from {prev}"),
                    });
                }
            }
            if !from_start.contains(&id) {
                return Err(RunError::MapInvariantViolated {
                    detail: format!("node {id} unreachable from start"),
                });
            }
            if !to_boss.contains(&id) {
                return Err(RunError::MapInvariantViolated {
                    detail: format!("node {id} cannot reach boss (dead end path)"),
                });
            }
            if id != self.boss && node.next.is_empty() {
                return Err(RunError::MapInvariantViolated {
                    detail: format!("non-boss node {id} has zero outgoing edges"),
                });
            }
            if id != self.start && node.prev.is_empty() {
                return Err(RunError::MapInvariantViolated {
                    detail: format!("non-start node {id} has zero incoming edges"),
                });
            }
        }
        Ok(())
    }

    /// Returns a node by ID.
    #[must_use]
    pub fn get(&self, id: NodeId) -> Option<&StarNode> {
        self.nodes.get(&id)
    }

    /// Returns a mutable node by ID.
    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut StarNode> {
        self.nodes.get_mut(&id)
    }
}

/// Complete 3-Act procedural Star-Map for a Divergent Universe run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarMap {
    /// Seed used to generate this map.
    pub seed: u64,
    /// Ordered maps for Acts 1, 2, and 3.
    pub acts: [ActMap; ACT_COUNT],
}

impl StarMap {
    /// Returns the map for a 1-indexed Act (`1..=3`).
    #[must_use]
    pub fn act(&self, act: u8) -> Option<&ActMap> {
        self.acts.get(usize::from(act.checked_sub(1)?))
    }

    /// Returns a mutable map for a 1-indexed Act (`1..=3`).
    pub fn act_mut(&mut self, act: u8) -> Option<&mut ActMap> {
        self.acts.get_mut(usize::from(act.checked_sub(1)?))
    }

    /// Verifies invariants across all three Acts.
    pub fn verify_invariants(&self) -> Result<(), RunError> {
        for act in &self.acts {
            act.verify_invariants()?;
        }
        Ok(())
    }
}

/// Procedural deterministic generator for 3-Act Star-Map DAGs.
pub struct StarMapGenerator;

impl StarMapGenerator {
    /// Generates a deterministic 3-Act star-map with `regular_floors_per_act` in `6..=8`.
    pub fn generate(seed: u64, regular_floors_per_act: usize) -> Result<StarMap, RunError> {
        if !(MIN_REGULAR_FLOORS..=MAX_REGULAR_FLOORS).contains(&regular_floors_per_act) {
            return Err(RunError::InvalidFloorCount {
                floors: regular_floors_per_act,
            });
        }

        let act1 = generate_act(seed, 1, regular_floors_per_act)?;
        let act2 = generate_act(seed, 2, regular_floors_per_act)?;
        let act3 = generate_act(seed, 3, regular_floors_per_act)?;
        let map = StarMap {
            seed,
            acts: [act1, act2, act3],
        };
        map.verify_invariants()?;
        Ok(map)
    }
}

fn generate_act(seed: u64, act: u8, regular_floors: usize) -> Result<ActMap, RunError> {
    let mut rng = RunRng::new(derive_seed(seed, 0x57A8_3A90, u64::from(act)));
    let occurrences = occurrence_catalog();

    // Determine lane counts per floor: floor 0 = 1 (Start), 1..=regular_floors = 2..=4, last = 1 (Boss).
    let boss_floor = regular_floors + 1;
    let mut lane_counts = Vec::with_capacity(boss_floor + 1);
    lane_counts.push(1_usize);
    for floor in 1..=regular_floors {
        let lanes = if floor == regular_floors {
            2
        } else {
            MIN_LANES + rng.next_usize(MAX_LANES - MIN_LANES + 1)
        };
        lane_counts.push(lanes);
    }
    lane_counts.push(1_usize);

    let mut nodes = BTreeMap::new();
    let start = NodeId {
        act,
        floor: 0,
        lane: 0,
    };
    #[allow(clippy::cast_possible_truncation)]
    let boss = NodeId {
        act,
        floor: boss_floor as u8,
        lane: 0,
    };

    // Create Start node.
    nodes.insert(
        start,
        StarNode {
            id: start,
            kind: NodeKind::Start,
            label: format!("Act {act} Entry"),
            next: Vec::new(),
            prev: Vec::new(),
            visited: false,
            cleared: false,
            occurrence_id: None,
        },
    );

    // Guarantee rich node diversity across intermediate floors.
    let mut required_kinds = vec![
        NodeKind::Elite,
        NodeKind::Occurrence,
        NodeKind::CurioShop,
        NodeKind::RewardVault,
    ];
    rng.shuffle(&mut required_kinds);

    let mut placed_required = 0_usize;
    for (floor_idx, &lanes) in lane_counts
        .iter()
        .enumerate()
        .take(regular_floors + 1)
        .skip(1)
    {
        for lane_idx in 0..lanes {
            #[allow(clippy::cast_possible_truncation)]
            let id = NodeId {
                act,
                floor: floor_idx as u8,
                lane: lane_idx as u8,
            };
            let kind = if floor_idx == 1 {
                NodeKind::Combat
            } else if floor_idx == regular_floors {
                NodeKind::Respite
            } else if lane_idx == 0 && placed_required < required_kinds.len() {
                let k = required_kinds[placed_required];
                placed_required += 1;
                k
            } else {
                roll_node_kind(&mut rng, floor_idx)
            };

            let occurrence_id = if kind == NodeKind::Occurrence {
                let occ = &occurrences[rng.next_usize(occurrences.len())];
                Some(occ.id.clone())
            } else {
                None
            };
            let label = match kind {
                NodeKind::Combat => format!("Combat Zone {floor_idx}.{lane_idx}"),
                NodeKind::Elite => format!("Elite Threat {floor_idx}.{lane_idx}"),
                NodeKind::Occurrence => occurrence_id
                    .as_deref()
                    .and_then(|oid| occurrences.iter().find(|o| o.id == oid))
                    .map_or_else(|| "Occurrence".to_owned(), |o| o.title.clone()),
                NodeKind::CurioShop => "Currency Wars Shop".to_owned(),
                NodeKind::Respite => "Respite Sanctuary".to_owned(),
                NodeKind::RewardVault => "Astral Reward Vault".to_owned(),
                NodeKind::Start => format!("Act {act} Entry"),
                NodeKind::ActBoss => act_boss_name(act).to_owned(),
            };
            nodes.insert(
                id,
                StarNode {
                    id,
                    kind,
                    label,
                    next: Vec::new(),
                    prev: Vec::new(),
                    visited: false,
                    cleared: false,
                    occurrence_id,
                },
            );
        }
    }

    // Create Boss node.
    nodes.insert(
        boss,
        StarNode {
            id: boss,
            kind: NodeKind::ActBoss,
            label: act_boss_name(act).to_owned(),
            next: Vec::new(),
            prev: Vec::new(),
            visited: false,
            cleared: false,
            occurrence_id: None,
        },
    );

    // Wire forward edges floor-by-floor with full bidirectional coverage.
    for floor in 0..boss_floor {
        let cur_lanes = lane_counts[floor];
        let next_lanes = lane_counts[floor + 1];
        for lane in 0..cur_lanes {
            #[allow(clippy::cast_possible_truncation)]
            let from = NodeId {
                act,
                floor: floor as u8,
                lane: lane as u8,
            };
            if floor == 0 || next_lanes == 1 {
                for nlane in 0..next_lanes {
                    #[allow(clippy::cast_possible_truncation)]
                    let to = NodeId {
                        act,
                        floor: (floor + 1) as u8,
                        lane: nlane as u8,
                    };
                    connect_edge(&mut nodes, from, to);
                }
            } else {
                // Connect proportionally to keep lanes structured without crossing spaghetti.
                let anchor = (lane * (next_lanes - 1)) / cur_lanes.saturating_sub(1).max(1);
                #[allow(clippy::cast_possible_truncation)]
                let primary_to = NodeId {
                    act,
                    floor: (floor + 1) as u8,
                    lane: anchor as u8,
                };
                connect_edge(&mut nodes, from, primary_to);

                if next_lanes > 1 && rng.next_usize(100) < 60 {
                    let alt = if anchor + 1 < next_lanes && (anchor == 0 || rng.next_usize(2) == 0)
                    {
                        anchor + 1
                    } else {
                        anchor.saturating_sub(1)
                    };
                    #[allow(clippy::cast_possible_truncation)]
                    let alt_to = NodeId {
                        act,
                        floor: (floor + 1) as u8,
                        lane: alt as u8,
                    };
                    connect_edge(&mut nodes, from, alt_to);
                }
            }
        }

        // Guarantee every node on the next floor has at least one incoming edge.
        for nlane in 0..next_lanes {
            #[allow(clippy::cast_possible_truncation)]
            let to = NodeId {
                act,
                floor: (floor + 1) as u8,
                lane: nlane as u8,
            };
            let has_prev = nodes.get(&to).is_some_and(|n| !n.prev.is_empty());
            if !has_prev {
                let src_lane =
                    (nlane * cur_lanes.saturating_sub(1)) / next_lanes.saturating_sub(1).max(1);
                #[allow(clippy::cast_possible_truncation)]
                let from = NodeId {
                    act,
                    floor: floor as u8,
                    lane: src_lane as u8,
                };
                connect_edge(&mut nodes, from, to);
            }
        }
    }

    let map = ActMap {
        act,
        regular_floors,
        start,
        boss,
        nodes,
    };
    map.verify_invariants()?;
    Ok(map)
}

fn connect_edge(nodes: &mut BTreeMap<NodeId, StarNode>, from: NodeId, to: NodeId) {
    if let Some(src) = nodes.get_mut(&from)
        && !src.next.contains(&to)
    {
        src.next.push(to);
        src.next.sort();
    }
    if let Some(dst) = nodes.get_mut(&to)
        && !dst.prev.contains(&from)
    {
        dst.prev.push(from);
        dst.prev.sort();
    }
}

fn roll_node_kind(rng: &mut RunRng, floor: usize) -> NodeKind {
    let roll = rng.next_usize(100);
    if floor <= 2 {
        match roll {
            0..=44 => NodeKind::Combat,
            45..=69 => NodeKind::Occurrence,
            70..=82 => NodeKind::RewardVault,
            83..=91 => NodeKind::CurioShop,
            _ => NodeKind::Respite,
        }
    } else {
        match roll {
            0..=32 => NodeKind::Combat,
            33..=49 => NodeKind::Elite,
            50..=66 => NodeKind::Occurrence,
            67..=78 => NodeKind::CurioShop,
            79..=89 => NodeKind::Respite,
            _ => NodeKind::RewardVault,
        }
    }
}

const fn act_boss_name(act: u8) -> &'static str {
    match act {
        1 => "Doomsday Engine - Act I Boss",
        2 => "Phantylia Aspect - Act II Boss",
        _ => "Harmonious Septimus - Act III Final Boss",
    }
}

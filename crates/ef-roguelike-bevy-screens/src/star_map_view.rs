//! Star-Map node graph view-model, team status bar, and occurrence prompt view.

use std::collections::BTreeSet;

use ef_divergent_roguelike_session::{
    ActMap, DivergentRunSession, NodeId, NodeKind, RunPhase, WalletMode, occurrence_by_id,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

/// Visual highlight state for a node on the Star-Map DAG screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeHighlightState {
    /// Previously visited and cleared node.
    VisitedCleared,
    /// Node where the party currently stands.
    Current,
    /// Directly reachable next step from the current node.
    Reachable,
    /// Unvisited node on the current floor or past floor that cannot be clicked.
    Unreachable,
    /// Future floor node not yet adjacent to the party.
    LockedFuture,
}

/// Visual highlight state for a directed edge connecting two Star-Map nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeHighlightState {
    /// Edge originating from the party's current node toward a reachable next node.
    ActiveChoice,
    /// Edge connecting two already-visited nodes.
    Traversed,
    /// Edge that is not currently traversable.
    Inactive,
}

/// Single positioned node card rendered inside [`StarMapView`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarMapNodeView {
    /// Unique node coordinate.
    pub id: NodeId,
    /// Encounter archetype.
    pub kind: NodeKind,
    /// Human-readable label.
    pub label: String,
    /// Horizontal normalized coordinate in basis points (`0..=10_000`).
    pub x_bps: u16,
    /// Vertical normalized coordinate in basis points (`0..=10_000`, bottom=Start, top=Boss).
    pub y_bps: u16,
    /// Visual highlight state.
    pub highlight: NodeHighlightState,
    /// Whether clicking this node triggers travel.
    pub clickable: bool,
    /// Whether the party has visited this node.
    pub visited: bool,
    /// Whether this node's encounter has been cleared.
    pub cleared: bool,
    /// Optional occurrence ID when `kind == NodeKind::Occurrence`.
    pub occurrence_id: Option<String>,
}

/// Directed edge rendered between two nodes on [`StarMapView`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarMapEdgeView {
    /// Source node ID.
    pub from: NodeId,
    /// Destination node ID.
    pub to: NodeId,
    /// Source horizontal coordinate (`0..=10_000`).
    pub from_x_bps: u16,
    /// Source vertical coordinate (`0..=10_000`).
    pub from_y_bps: u16,
    /// Destination horizontal coordinate (`0..=10_000`).
    pub to_x_bps: u16,
    /// Destination vertical coordinate (`0..=10_000`).
    pub to_y_bps: u16,
    /// Visual highlight state.
    pub highlight: EdgeHighlightState,
}

/// Compact per-seat health and wallet summary displayed in the Star-Map header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatStatusView {
    /// Seat ID.
    pub seat: PlayerId,
    /// Display name.
    pub name: String,
    /// Current HP.
    pub hp: i32,
    /// Maximum HP.
    pub max_hp: i32,
    /// HP percentage (`0..=100`).
    pub hp_pct: u8,
    /// Spendable Cosmic Fragments accessible to this seat.
    pub fragments: u64,
    /// Deck size.
    pub deck_size: usize,
    /// Total collected Path Blessings.
    pub blessing_count: usize,
    /// Total carried Curios.
    pub curio_count: usize,
}

/// Top header status bar tracking party HP and Cosmic Fragments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamStatusBarView {
    /// Wallet sharing policy.
    pub wallet_mode: WalletMode,
    /// Shared pool balance (zero in `Individual` mode).
    pub shared_fragments: u64,
    /// Sum of all active wallet balances.
    pub total_fragments: u64,
    /// Cumulative fragments spent across shops/rerolls.
    pub total_spent: u64,
    /// Cumulative fragments taxed by chaotic curios/events.
    pub total_taxed: u64,
    /// Cumulative interest accrued.
    pub total_interest: u64,
    /// Per-seat status entries.
    pub seats: Vec<SeatStatusView>,
}

/// Complete view-model for the Star-Map DAG navigation screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarMapView {
    /// 1-indexed current Act (`1..=3`).
    pub act: u8,
    /// Descriptive header title for the current Act.
    pub act_title: String,
    /// Current node the party stands on, if any.
    pub current_node: Option<NodeId>,
    /// Directly reachable nodes that may be clicked for travel.
    pub reachable_nodes: Vec<NodeId>,
    /// Number of floors in this Act (including Start and Boss).
    pub floor_count: usize,
    /// Total nodes cleared so far in the run.
    pub nodes_cleared: usize,
    /// Total combat/elite/boss duels won so far.
    pub duels_won: usize,
    /// Whether map travel input is currently active.
    pub travel_enabled: bool,
    /// Team HP & Cosmic Fragment header bar.
    pub team_bar: TeamStatusBarView,
    /// Positioned nodes ordered by `(floor, lane)`.
    pub nodes: Vec<StarMapNodeView>,
    /// Directed edges connecting layered nodes.
    pub edges: Vec<StarMapEdgeView>,
}

/// Branching Occurrence prompt card when the party enters an `Occurrence` node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceChoiceView {
    /// Option index for click dispatch.
    pub index: usize,
    /// Stable choice ID.
    pub id: String,
    /// Button label.
    pub label: String,
    /// Outcome summary text.
    pub summary: String,
    /// Net fragment delta preview.
    pub fragment_delta: i64,
    /// HP delta preview.
    pub hp_delta: i32,
}

/// View-model for an active branching Occurrence modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceView {
    /// Active node ID.
    pub node: NodeId,
    /// Catalog occurrence ID.
    pub occurrence_id: String,
    /// Display title.
    pub title: String,
    /// Narrative flavor text.
    pub flavor: String,
    /// Selectable branching options.
    pub choices: Vec<OccurrenceChoiceView>,
}

impl StarMapView {
    /// Projects the current Act of `session` into a layered Star-Map view-model.
    #[must_use]
    pub fn from_session(session: &DivergentRunSession) -> Self {
        let act = session.current_act();
        let current_node = session.current_node().map(|n| n.id);
        let reachable_nodes = session.reachable_next_nodes();
        let reachable_set: BTreeSet<NodeId> = reachable_nodes.iter().copied().collect();
        let travel_enabled = matches!(session.phase(), RunPhase::MapSelection);

        let team_bar = build_team_bar(session);
        let (nodes, edges, floor_count) = match session.star_map().act(act) {
            Some(act_map) => project_act_map(act_map, current_node, &reachable_set, travel_enabled),
            None => (Vec::new(), Vec::new(), 0),
        };

        let act_title = match act {
            1 => "Act I: Belobog Frontier".to_owned(),
            2 => "Act II: Xianzhou Star-Skiff Lanes".to_owned(),
            3 => "Act III: Penacony Convergent Core".to_owned(),
            other => format!("Act {other}: Divergent Sector"),
        };

        Self {
            act,
            act_title,
            current_node,
            reachable_nodes,
            floor_count,
            nodes_cleared: session.nodes_cleared(),
            duels_won: session.duels_won(),
            travel_enabled,
            team_bar,
            nodes,
            edges,
        }
    }
}

impl OccurrenceView {
    /// Projects the active Occurrence modal if `session` is in [`RunPhase::OccurrenceChoice`].
    #[must_use]
    pub fn from_session(session: &DivergentRunSession) -> Option<Self> {
        let (node, occ_id) = match session.phase() {
            RunPhase::OccurrenceChoice {
                node,
                occurrence_id,
            } => (*node, occurrence_id.clone()),
            _ => return None,
        };
        let def = occurrence_by_id(&occ_id)?;
        let choices = def
            .choices
            .into_iter()
            .enumerate()
            .map(|(index, c)| OccurrenceChoiceView {
                index,
                id: c.id,
                label: c.label,
                summary: c.summary,
                fragment_delta: c.fragment_delta,
                hp_delta: c.hp_delta,
            })
            .collect();
        Some(Self {
            node,
            occurrence_id: def.id,
            title: def.title,
            flavor: def.flavor,
            choices,
        })
    }
}

fn build_team_bar(session: &DivergentRunSession) -> TeamStatusBarView {
    let ledger = session.ledger();
    let seats = session
        .players()
        .iter()
        .map(|p| {
            let hp_pct = if p.max_hp <= 0 {
                0
            } else {
                let raw = (i64::from(p.hp.max(0)).saturating_mul(100)) / i64::from(p.max_hp);
                u8::try_from(raw.clamp(0, 100)).unwrap_or(100)
            };
            SeatStatusView {
                seat: p.seat,
                name: p.name.clone(),
                hp: p.hp,
                max_hp: p.max_hp,
                hp_pct,
                fragments: ledger.balance_for(p.seat),
                deck_size: p.deck.len(),
                blessing_count: p.blessings.len(),
                curio_count: p.curios.len(),
            }
        })
        .collect();

    TeamStatusBarView {
        wallet_mode: ledger.mode,
        shared_fragments: ledger.shared_balance,
        total_fragments: ledger.total_wallet_balance(),
        total_spent: ledger.total_spent,
        total_taxed: ledger.total_taxed,
        total_interest: ledger.total_interest,
        seats,
    }
}

fn project_act_map(
    act_map: &ActMap,
    current_node: Option<NodeId>,
    reachable_set: &BTreeSet<NodeId>,
    travel_enabled: bool,
) -> (Vec<StarMapNodeView>, Vec<StarMapEdgeView>, usize) {
    let max_floor = act_map.nodes.keys().map(|id| id.floor).max().unwrap_or(0);
    let floor_count = usize::from(max_floor) + 1;
    let current_floor = current_node.map(|id| id.floor);

    let mut floor_counts: Vec<usize> = vec![0; floor_count];
    for id in act_map.nodes.keys() {
        if let Some(slot) = floor_counts.get_mut(usize::from(id.floor)) {
            *slot += 1;
        }
    }

    let mut coord_lookup = std::collections::BTreeMap::new();
    let mut nodes = Vec::with_capacity(act_map.nodes.len());

    for (&id, node) in &act_map.nodes {
        let lanes = floor_counts
            .get(usize::from(id.floor))
            .copied()
            .unwrap_or(1)
            .max(1);
        let x_bps = compute_x_bps(usize::from(id.lane), lanes);
        let y_bps = compute_y_bps(usize::from(id.floor), usize::from(max_floor));
        coord_lookup.insert(id, (x_bps, y_bps));

        let is_current = current_node == Some(id);
        let is_reachable = travel_enabled && reachable_set.contains(&id);
        let highlight = if is_current {
            NodeHighlightState::Current
        } else if is_reachable {
            NodeHighlightState::Reachable
        } else if node.visited {
            NodeHighlightState::VisitedCleared
        } else if current_floor.is_some_and(|cf| id.floor > cf) {
            NodeHighlightState::LockedFuture
        } else {
            NodeHighlightState::Unreachable
        };

        nodes.push(StarMapNodeView {
            id,
            kind: node.kind,
            label: node.label.clone(),
            x_bps,
            y_bps,
            highlight,
            clickable: is_reachable,
            visited: node.visited,
            cleared: node.cleared,
            occurrence_id: node.occurrence_id.clone(),
        });
    }

    let mut edges = Vec::new();
    for (&from_id, node) in &act_map.nodes {
        let (from_x_bps, from_y_bps) = coord_lookup.get(&from_id).copied().unwrap_or((5000, 5000));
        for &to_id in &node.next {
            let (to_x_bps, to_y_bps) = coord_lookup.get(&to_id).copied().unwrap_or((5000, 5000));
            let to_visited = act_map.get(to_id).is_some_and(|n| n.visited);
            let highlight = if current_node == Some(from_id) && reachable_set.contains(&to_id) {
                EdgeHighlightState::ActiveChoice
            } else if node.visited && to_visited {
                EdgeHighlightState::Traversed
            } else {
                EdgeHighlightState::Inactive
            };
            edges.push(StarMapEdgeView {
                from: from_id,
                to: to_id,
                from_x_bps,
                from_y_bps,
                to_x_bps,
                to_y_bps,
                highlight,
            });
        }
    }

    (nodes, edges, floor_count)
}

fn compute_x_bps(lane: usize, lanes_on_floor: usize) -> u16 {
    if lanes_on_floor <= 1 {
        return 5_000;
    }
    let min_x = 1_200_usize;
    let span = 7_600_usize;
    let raw = min_x + (lane.saturating_mul(span)) / (lanes_on_floor - 1);
    u16::try_from(raw.min(10_000)).unwrap_or(5_000)
}

fn compute_y_bps(floor: usize, max_floor: usize) -> u16 {
    if max_floor == 0 {
        return 5_000;
    }
    let top_margin = 600_usize;
    let span = 8_800_usize;
    let inverted = max_floor.saturating_sub(floor);
    let raw = top_margin + (inverted.saturating_mul(span)) / max_floor;
    u16::try_from(raw.min(10_000)).unwrap_or(5_000)
}

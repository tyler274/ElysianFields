//! G145 E2E QA suite for `ef-commander-synergy-graph` verifying bounded node/edge
//! caps, cycle rejection, order-independent canonical digests, and BPS saturation.

#![forbid(unsafe_code)]

use ef_commander_synergy_graph::{
    BoundedSynergyEdge, BoundedSynergyGraph, MAX_SYNERGY_BPS, MAX_SYNERGY_NODES, SynergyAuditError,
    check_graph_limits_pure, check_traversal_budget_pure, compute_combo_score_saturated_bps,
};

#[test]
fn bounded_synergy_graph_is_order_independent_and_enforces_caps() {
    let mut g1 = BoundedSynergyGraph::new();
    let mut g2 = BoundedSynergyGraph::new();
    for id in [10, 20, 30] {
        g1.insert_node(id).expect("node");
    }
    for id in [30, 10, 20] {
        g2.insert_node(id).expect("node");
    }
    g1.insert_edge(BoundedSynergyEdge {
        from_id: 10,
        to_id: 20,
        weight_bps: 4_500,
    })
    .expect("edge");
    g1.insert_edge(BoundedSynergyEdge {
        from_id: 20,
        to_id: 30,
        weight_bps: 4_000,
    })
    .expect("edge");

    g2.insert_edge(BoundedSynergyEdge {
        from_id: 20,
        to_id: 30,
        weight_bps: 4_000,
    })
    .expect("edge");
    g2.insert_edge(BoundedSynergyEdge {
        from_id: 10,
        to_id: 20,
        weight_bps: 4_500,
    })
    .expect("edge");

    assert_eq!(g1.canonical_digest(), g2.canonical_digest());
    let s1 = g1.traverse_dependencies_bounded(16).expect("dag traverses");
    let s2 = g2.traverse_dependencies_bounded(16).expect("dag traverses");
    assert_eq!(s1, s2);
    assert_eq!(s1.ordered_nodes, vec![10, 20, 30]);
    assert!(s1.cycle_free);
    assert!(s1.max_combo_score_bps <= MAX_SYNERGY_BPS);

    assert!(!check_graph_limits_pure(MAX_SYNERGY_NODES + 1, 0));
    assert!(!check_traversal_budget_pure(10, 5));
    assert_eq!(
        compute_combo_score_saturated_bps(&[u16::MAX, u16::MAX]),
        MAX_SYNERGY_BPS
    );
}

#[test]
fn deserialized_cycle_cannot_bypass_cycle_detection() {
    let mut g = BoundedSynergyGraph::new();
    g.insert_node(1).expect("n1");
    g.insert_node(2).expect("n2");
    g.insert_edge(BoundedSynergyEdge {
        from_id: 1,
        to_id: 2,
        weight_bps: 1_000,
    })
    .expect("e1");
    g.insert_edge(BoundedSynergyEdge {
        from_id: 2,
        to_id: 1,
        weight_bps: 1_000,
    })
    .expect("e2");
    let json = serde_json::to_string(&g).expect("serialize");
    let restored: BoundedSynergyGraph = serde_json::from_str(&json).expect("deserialize");
    assert!(matches!(
        restored.traverse_dependencies_bounded(10),
        Err(SynergyAuditError::CycleDetected { remaining_nodes: 2 })
    ));
}

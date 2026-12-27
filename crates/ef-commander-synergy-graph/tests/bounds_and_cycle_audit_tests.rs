//! Integration tests for bounded synergy graphs, BPS saturation, duplicate
//! edge rejection, and bounded cycle-detecting traversal.

use ef_commander_synergy_graph::{
    BoundedSynergyEdge, BoundedSynergyGraph, MAX_SYNERGY_BPS, MAX_SYNERGY_NODES, SynergyAuditError,
    add_combo_score_bps_pure, compute_combo_score_saturated_bps,
};

#[test]
fn graph_enforces_node_cap_duplicate_edges_self_loops_and_weight_bounds() {
    let mut g = BoundedSynergyGraph::new();
    for id in 0..3_u32 {
        g.insert_node(id).expect("insert node");
    }
    assert_eq!(
        g.insert_node(1),
        Err(SynergyAuditError::DuplicateNodeId { node_id: 1 })
    );
    assert_eq!(
        g.insert_edge(BoundedSynergyEdge {
            from_id: 0,
            to_id: 0,
            weight_bps: 500,
        }),
        Err(SynergyAuditError::SelfLoopForbidden { node_id: 0 })
    );
    assert_eq!(
        g.insert_edge(BoundedSynergyEdge {
            from_id: 0,
            to_id: 99,
            weight_bps: 500,
        }),
        Err(SynergyAuditError::UnknownEndpoint { node_id: 99 })
    );
    assert_eq!(
        g.insert_edge(BoundedSynergyEdge {
            from_id: 0,
            to_id: 1,
            weight_bps: MAX_SYNERGY_BPS + 1,
        }),
        Err(SynergyAuditError::WeightOutOfBounds {
            weight_bps: MAX_SYNERGY_BPS + 1
        })
    );

    let e01 = BoundedSynergyEdge {
        from_id: 0,
        to_id: 1,
        weight_bps: 4_500,
    };
    g.insert_edge(e01).expect("insert e01");
    assert_eq!(
        g.insert_edge(e01),
        Err(SynergyAuditError::DuplicateEdge {
            from_id: 0,
            to_id: 1,
        })
    );

    let mut full = BoundedSynergyGraph::new();
    for id in 0..(MAX_SYNERGY_NODES as u32) {
        full.insert_node(id).expect("within cap");
    }
    assert_eq!(
        full.insert_node(MAX_SYNERGY_NODES as u32),
        Err(SynergyAuditError::NodeLimitExceeded)
    );
}

#[test]
fn bps_scoring_saturates_cleanly_at_10000_without_floats() {
    assert_eq!(add_combo_score_bps_pure(7_000, 6_000), MAX_SYNERGY_BPS);
    assert_eq!(
        compute_combo_score_saturated_bps(&[3_000, 4_000, 5_000]),
        MAX_SYNERGY_BPS
    );
    assert_eq!(compute_combo_score_saturated_bps(&[2_000, 1_500]), 3_500);
    assert_eq!(compute_combo_score_saturated_bps(&[]), 0);
}

#[test]
fn bounded_traversal_is_order_independent_detects_cycles_and_enforces_step_cap() {
    let mut g_a = BoundedSynergyGraph::new();
    let mut g_b = BoundedSynergyGraph::new();

    for id in [10_u32, 20, 30] {
        g_a.insert_node(id).expect("node");
    }
    for id in [30_u32, 10, 20] {
        g_b.insert_node(id).expect("node");
    }
    let e1 = BoundedSynergyEdge {
        from_id: 10,
        to_id: 20,
        weight_bps: 3_000,
    };
    let e2 = BoundedSynergyEdge {
        from_id: 20,
        to_id: 30,
        weight_bps: 4_000,
    };
    g_a.insert_edge(e1).expect("e1");
    g_a.insert_edge(e2).expect("e2");
    g_b.insert_edge(e2).expect("e2");
    g_b.insert_edge(e1).expect("e1");

    let sa = g_a.traverse_dependencies_bounded(16).expect("acyclic");
    let sb = g_b.traverse_dependencies_bounded(16).expect("acyclic");
    assert_eq!(sa.ordered_nodes, vec![10, 20, 30]);
    assert_eq!(sa.ordered_nodes, sb.ordered_nodes);
    assert_eq!(sa.canonical_digest, sb.canonical_digest);
    assert_eq!(sa.max_combo_score_bps, 7_000);
    assert!(sa.cycle_free);

    // Step cap prevents running past explicit budget.
    assert_eq!(
        g_a.traverse_dependencies_bounded(2),
        Err(SynergyAuditError::StepBudgetExceeded { max_steps: 2 })
    );

    // Introduce a cycle 30 -> 10.
    g_a.insert_edge(BoundedSynergyEdge {
        from_id: 30,
        to_id: 10,
        weight_bps: 2_000,
    })
    .expect("cycle edge");
    assert_eq!(
        g_a.traverse_dependencies_bounded(16),
        Err(SynergyAuditError::CycleDetected { remaining_nodes: 3 })
    );
}

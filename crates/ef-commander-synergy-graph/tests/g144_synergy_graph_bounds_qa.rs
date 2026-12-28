#![forbid(unsafe_code)]

use ef_commander_synergy_graph::{
    BoundedSynergyEdge, BoundedSynergyGraph, MAX_SYNERGY_BPS, SynergyAuditError,
    compute_combo_score_saturated_bps, showcase_commander_synergy_graph,
};

#[test]
fn g144_synergy_graph_rejects_cycles_self_loops_duplicates_and_weight_overflow() {
    let mut g = BoundedSynergyGraph::new();
    g.insert_node(1).expect("node 1");
    g.insert_node(2).expect("node 2");

    assert_eq!(
        g.insert_edge(BoundedSynergyEdge {
            from_id: 1,
            to_id: 1,
            weight_bps: 100,
        }),
        Err(SynergyAuditError::SelfLoopForbidden { node_id: 1 })
    );
    assert_eq!(
        g.insert_edge(BoundedSynergyEdge {
            from_id: 1,
            to_id: 2,
            weight_bps: MAX_SYNERGY_BPS + 1,
        }),
        Err(SynergyAuditError::WeightOutOfBounds {
            weight_bps: MAX_SYNERGY_BPS + 1
        })
    );

    g.insert_edge(BoundedSynergyEdge {
        from_id: 1,
        to_id: 2,
        weight_bps: 4_000,
    })
    .expect("edge 1->2");
    assert_eq!(
        g.insert_edge(BoundedSynergyEdge {
            from_id: 1,
            to_id: 2,
            weight_bps: 100,
        }),
        Err(SynergyAuditError::DuplicateEdge {
            from_id: 1,
            to_id: 2
        })
    );

    // Step budget too small fails closed.
    assert_eq!(
        g.traverse_dependencies_bounded(1),
        Err(SynergyAuditError::StepBudgetExceeded { max_steps: 1 })
    );

    // Adding back edge creates cycle which fails closed.
    g.insert_edge(BoundedSynergyEdge {
        from_id: 2,
        to_id: 1,
        weight_bps: 3_000,
    })
    .expect("edge 2->1");
    assert!(matches!(
        g.traverse_dependencies_bounded(10),
        Err(SynergyAuditError::CycleDetected { .. })
    ));

    assert_eq!(
        compute_combo_score_saturated_bps(&[6_000, 6_000, u16::MAX]),
        MAX_SYNERGY_BPS
    );
}

#[test]
fn g144_synergy_showcase_is_deterministic() {
    let a = showcase_commander_synergy_graph();
    let b = showcase_commander_synergy_graph();
    assert_eq!(a, b);
}

//! E2E tests for `ef-commander-synergy-graph`: cycle detection, bounded traversal,
//! weight clamping/saturation, and deterministic showcase/digest verification.

#![forbid(unsafe_code)]

use ef_commander_synergy_graph::{
    BoundedSynergyEdge, BoundedSynergyGraph, MAX_SYNERGY_BPS, MAX_SYNERGY_TRAVERSAL_STEPS,
    SynergyAuditError, compute_combo_score_saturated_bps, showcase_commander_synergy_graph,
};

#[test]
fn bounded_synergy_graph_detects_cycles_saturates_weights_and_hashes_deterministically() {
    let mut graph = BoundedSynergyGraph::new();
    for id in [1_u32, 2, 3] {
        graph.insert_node(id).expect("insert node");
    }
    graph
        .insert_edge(BoundedSynergyEdge {
            from_id: 1,
            to_id: 2,
            weight_bps: 4_500,
        })
        .expect("edge 1->2");
    graph
        .insert_edge(BoundedSynergyEdge {
            from_id: 2,
            to_id: 3,
            weight_bps: 4_000,
        })
        .expect("edge 2->3");
    graph
        .insert_edge(BoundedSynergyEdge {
            from_id: 3,
            to_id: 1,
            weight_bps: 3_000,
        })
        .expect("cycle edge 3->1");

    // Reject out-of-range synergy weight > 10_000 bps fail-closed.
    assert!(matches!(
        graph.insert_edge(BoundedSynergyEdge {
            from_id: 1,
            to_id: 3,
            weight_bps: MAX_SYNERGY_BPS + 1,
        }),
        Err(SynergyAuditError::WeightOutOfBounds { .. })
    ));

    assert_eq!(
        graph.traverse_dependencies_bounded(MAX_SYNERGY_TRAVERSAL_STEPS),
        Err(SynergyAuditError::CycleDetected { remaining_nodes: 3 })
    );
    assert_eq!(graph.node_count(), 3);
    assert_eq!(graph.edge_count(), 3);

    // Saturated combo score never wraps past MAX_SYNERGY_BPS (10_000).
    assert_eq!(
        compute_combo_score_saturated_bps(&[6_000, 6_000, 6_000]),
        MAX_SYNERGY_BPS
    );

    let d1 = graph.canonical_digest();
    let d2 = graph.canonical_digest();
    assert_eq!(d1, d2);
    assert_ne!(d1, 0);

    let report = showcase_commander_synergy_graph().expect("showcase");
    assert!(report.digest_fnv1a64 != 0);
}

#![forbid(unsafe_code)]

use ef_commander_synergy_graph::{
    BoundedSynergyEdge, BoundedSynergyGraph, MAX_SYNERGY_BPS, MAX_SYNERGY_EDGES, MAX_SYNERGY_NODES,
    MAX_SYNERGY_TRAVERSAL_STEPS, SynergyAuditError, SynergyDiagnosticReport,
    SynergyTraversalSummary, add_combo_score_bps_pure, check_graph_limits_pure,
    check_traversal_budget_pure, clamp_synergy_bps, compute_combo_score_saturated_bps, fnv1a_64,
    is_valid_synergy_weight_bps, json_digest, showcase_commander_synergy_graph,
    showcase_commander_synergy_graph_json, verify_report_digest,
};

#[test]
fn edge_weight_bounds_graph_limits_and_traversal_budget_predicates() {
    assert!(check_graph_limits_pure(0, 0));
    assert!(check_graph_limits_pure(
        MAX_SYNERGY_NODES,
        MAX_SYNERGY_EDGES
    ));
    assert!(!check_graph_limits_pure(MAX_SYNERGY_NODES + 1, 0));
    assert!(!check_graph_limits_pure(0, MAX_SYNERGY_EDGES + 1));
    assert!(!check_graph_limits_pure(usize::MAX, usize::MAX));

    assert!(check_traversal_budget_pure(
        MAX_SYNERGY_TRAVERSAL_STEPS,
        u32::MAX
    ));
    assert!(!check_traversal_budget_pure(
        MAX_SYNERGY_TRAVERSAL_STEPS + 1,
        u32::MAX
    ));
    assert!(check_traversal_budget_pure(10, 10));
    assert!(!check_traversal_budget_pure(11, 10));

    assert!(is_valid_synergy_weight_bps(0));
    assert!(is_valid_synergy_weight_bps(MAX_SYNERGY_BPS));
    assert!(!is_valid_synergy_weight_bps(MAX_SYNERGY_BPS + 1));
    assert!(!is_valid_synergy_weight_bps(u16::MAX));

    assert_eq!(clamp_synergy_bps(0), 0);
    assert_eq!(clamp_synergy_bps(MAX_SYNERGY_BPS), MAX_SYNERGY_BPS);
    assert_eq!(clamp_synergy_bps(u16::MAX), MAX_SYNERGY_BPS);

    assert_eq!(
        add_combo_score_bps_pure(u16::MAX, u16::MAX),
        MAX_SYNERGY_BPS
    );
    assert_eq!(
        compute_combo_score_saturated_bps(&[u16::MAX, 1, 2]),
        MAX_SYNERGY_BPS
    );

    // Pure-ASCII error formatting.
    for err in [
        SynergyAuditError::NodeLimitExceeded,
        SynergyAuditError::EdgeLimitExceeded,
        SynergyAuditError::DuplicateNodeId { node_id: 1 },
        SynergyAuditError::SelfLoopForbidden { node_id: 2 },
        SynergyAuditError::DuplicateEdge {
            from_id: 1,
            to_id: 2,
        },
        SynergyAuditError::UnknownEndpoint { node_id: 9 },
        SynergyAuditError::WeightOutOfBounds {
            weight_bps: MAX_SYNERGY_BPS + 1,
        },
        SynergyAuditError::CycleDetected { remaining_nodes: 3 },
        SynergyAuditError::StepBudgetExceeded { max_steps: 4 },
    ] {
        assert!(err.to_string().is_ascii());
    }
}

#[test]
fn empty_graph_diamond_dag_partial_cycle_and_serde_roundtrip() {
    let empty = BoundedSynergyGraph::new();
    let empty_summary = empty.traverse_dependencies_bounded(10).unwrap();
    assert!(empty_summary.ordered_nodes.is_empty());
    assert_eq!(empty_summary.steps_executed, 0);
    assert!(empty_summary.cycle_free);
    assert_eq!(empty_summary.max_combo_score_bps, 0);

    // Diamond DAG (0 -> 1, 0 -> 2, 1 -> 3, 2 -> 3) plus isolated node 99.
    let mut dag = BoundedSynergyGraph::new();
    for id in [99_u32, 3, 1, 2, 0] {
        dag.insert_node(id).unwrap();
    }
    for (from_id, to_id, weight_bps) in [
        (0_u32, 1_u32, 1_500_u16),
        (0, 2, 2_000),
        (1, 3, 2_500),
        (2, 3, 1_000),
    ] {
        dag.insert_edge(BoundedSynergyEdge {
            from_id,
            to_id,
            weight_bps,
        })
        .unwrap();
    }
    let summary = dag
        .traverse_dependencies_bounded(MAX_SYNERGY_TRAVERSAL_STEPS)
        .unwrap();
    assert_eq!(summary.ordered_nodes, vec![0, 1, 2, 3, 99]);
    assert_eq!(summary.steps_executed, 5);
    assert_eq!(summary.max_combo_score_bps, 7_000);
    assert!(summary.cycle_free);

    // Both empty and non-empty graphs round-trip losslessly through serde_json.
    let empty_json = serde_json::to_string(&empty).unwrap();
    let empty_rt: BoundedSynergyGraph = serde_json::from_str(&empty_json).unwrap();
    assert_eq!(empty_rt, empty);

    let dag_json = serde_json::to_string(&dag).unwrap();
    assert!(dag_json.is_ascii());
    let dag_rt: BoundedSynergyGraph = serde_json::from_str(&dag_json).unwrap();
    assert_eq!(dag_rt, dag);
    assert_eq!(dag_rt.canonical_digest(), dag.canonical_digest());
    let rt_summary = dag_rt
        .traverse_dependencies_bounded(MAX_SYNERGY_TRAVERSAL_STEPS)
        .unwrap();
    assert_eq!(rt_summary, summary);

    let s_json = serde_json::to_string(&summary).unwrap();
    let s_rt: SynergyTraversalSummary = serde_json::from_str(&s_json).unwrap();
    assert_eq!(s_rt, summary);
    assert!(s_json.is_ascii());

    // Partial cycle: 10 -> 20 <-> 30 resolves node 10 then fails with remaining_nodes == 2.
    let mut partial = BoundedSynergyGraph::new();
    for id in [10_u32, 20, 30] {
        partial.insert_node(id).unwrap();
    }
    for (from_id, to_id) in [(10_u32, 20_u32), (20, 30), (30, 20)] {
        partial
            .insert_edge(BoundedSynergyEdge {
                from_id,
                to_id,
                weight_bps: 1_000,
            })
            .unwrap();
    }
    assert_eq!(
        partial.traverse_dependencies_bounded(32),
        Err(SynergyAuditError::CycleDetected { remaining_nodes: 2 })
    );
}

#[test]
fn edge_limit_exhaustion_fails_closed() {
    let mut g = BoundedSynergyGraph::new();
    for id in 0..128_u32 {
        g.insert_node(id).unwrap();
    }

    let mut inserted = 0usize;
    'outer: for from_id in 0..128_u32 {
        for to_id in 0..128_u32 {
            if from_id == to_id {
                continue;
            }
            if inserted == MAX_SYNERGY_EDGES {
                let err = g
                    .insert_edge(BoundedSynergyEdge {
                        from_id,
                        to_id,
                        weight_bps: 500,
                    })
                    .unwrap_err();
                assert_eq!(err, SynergyAuditError::EdgeLimitExceeded);
                break 'outer;
            }
            g.insert_edge(BoundedSynergyEdge {
                from_id,
                to_id,
                weight_bps: 500,
            })
            .unwrap();
            inserted += 1;
        }
    }
    assert_eq!(g.edge_count(), MAX_SYNERGY_EDGES);
}

#[test]
fn showcase_synergy_report_ranking_digest_and_tamper_rejection() {
    let r1 = showcase_commander_synergy_graph().unwrap();
    let r2 = showcase_commander_synergy_graph().unwrap();
    assert_eq!(r1, r2);
    assert!(verify_report_digest(&r1).unwrap());
    assert!(r1.average_edge_weight_bps <= MAX_SYNERGY_BPS as u32);
    assert!(r1.synergy_density_bps <= MAX_SYNERGY_BPS as u32);
    assert!(!r1.present_combos.is_empty());
    assert!(!r1.near_miss_combos.is_empty());

    // Tampering with combo list breaks digest verification.
    let mut tampered = r1.clone();
    tampered.present_combos.clear();
    assert!(!verify_report_digest(&tampered).unwrap());

    // Deterministic JSON serialization and round-trip.
    let j1 = showcase_commander_synergy_graph_json().unwrap();
    let j2 = showcase_commander_synergy_graph_json().unwrap();
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    let decoded: SynergyDiagnosticReport = serde_json::from_str(&j1).unwrap();
    assert_eq!(decoded, r1);
    assert_eq!(json_digest(&decoded).unwrap(), json_digest(&r1).unwrap());
    assert_eq!(fnv1a_64(j1.as_bytes()), fnv1a_64(j2.as_bytes()));
}

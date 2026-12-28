//! G143.7 QA suite for `ef-commander-synergy-graph`.
//!
//! Covers bounded synergy graph node/edge/weight limits, cycle detection,
//! traversal step budgets, saturated BPS scoring, and deterministic showcase
//! digest verification.

#![forbid(unsafe_code)]

use ef_commander_synergy_graph::{
    BoundedSynergyEdge, BoundedSynergyGraph, MAX_SYNERGY_BPS, MAX_SYNERGY_EDGES, MAX_SYNERGY_NODES,
    MAX_SYNERGY_TRAVERSAL_STEPS, SynergyAuditError, add_combo_score_bps_pure,
    check_graph_limits_pure, check_traversal_budget_pure, clamp_synergy_bps,
    compute_combo_score_saturated_bps, is_valid_synergy_weight_bps,
    showcase_commander_synergy_graph, verify_report_digest,
};

fn build_graph(
    nodes: &[u32],
    edges: &[BoundedSynergyEdge],
) -> Result<BoundedSynergyGraph, SynergyAuditError> {
    let mut g = BoundedSynergyGraph::new();
    for &id in nodes {
        g.insert_node(id)?;
    }
    for &edge in edges {
        g.insert_edge(edge)?;
    }
    Ok(g)
}

#[test]
fn graph_limits_saturated_bps_and_weight_validators() {
    assert!(check_graph_limits_pure(
        MAX_SYNERGY_NODES,
        MAX_SYNERGY_EDGES
    ));
    assert!(!check_graph_limits_pure(MAX_SYNERGY_NODES + 1, 0));
    assert!(!check_graph_limits_pure(0, MAX_SYNERGY_EDGES + 1));

    assert!(check_traversal_budget_pure(
        MAX_SYNERGY_TRAVERSAL_STEPS,
        u32::MAX
    ));
    assert!(!check_traversal_budget_pure(
        MAX_SYNERGY_TRAVERSAL_STEPS + 1,
        u32::MAX
    ));
    assert!(!check_traversal_budget_pure(10, 9));

    assert!(is_valid_synergy_weight_bps(0));
    assert!(is_valid_synergy_weight_bps(MAX_SYNERGY_BPS));
    assert!(!is_valid_synergy_weight_bps(MAX_SYNERGY_BPS + 1));
    assert_eq!(clamp_synergy_bps(u16::MAX), MAX_SYNERGY_BPS);

    assert_eq!(add_combo_score_bps_pure(7_000, 6_000), MAX_SYNERGY_BPS);
    assert_eq!(
        compute_combo_score_saturated_bps(&[4_000, 4_000, 4_000, 4_000]),
        MAX_SYNERGY_BPS
    );
    assert_eq!(compute_combo_score_saturated_bps(&[]), 0);
}

#[test]
fn bounded_graph_detects_cycles_duplicates_unknown_endpoints_and_step_caps() {
    // Cycle detection (1 -> 2 -> 3 -> 1).
    let cycle_edges = [
        BoundedSynergyEdge {
            from_id: 1,
            to_id: 2,
            weight_bps: 5_000,
        },
        BoundedSynergyEdge {
            from_id: 2,
            to_id: 3,
            weight_bps: 5_000,
        },
        BoundedSynergyEdge {
            from_id: 3,
            to_id: 1,
            weight_bps: 5_000,
        },
    ];
    let cyc = build_graph(&[1, 2, 3], &cycle_edges).expect("builds cycle graph");
    assert_eq!(
        cyc.traverse_dependencies_bounded(16),
        Err(SynergyAuditError::CycleDetected { remaining_nodes: 3 })
    );

    // Duplicate node, self-loop, duplicate edge, unknown endpoint, out-of-bounds weight.
    assert_eq!(
        build_graph(&[1, 1], &[]),
        Err(SynergyAuditError::DuplicateNodeId { node_id: 1 })
    );
    assert_eq!(
        build_graph(
            &[1],
            &[BoundedSynergyEdge {
                from_id: 1,
                to_id: 1,
                weight_bps: 100
            }]
        ),
        Err(SynergyAuditError::SelfLoopForbidden { node_id: 1 })
    );
    assert_eq!(
        build_graph(
            &[1, 2],
            &[
                BoundedSynergyEdge {
                    from_id: 1,
                    to_id: 2,
                    weight_bps: 100
                },
                BoundedSynergyEdge {
                    from_id: 1,
                    to_id: 2,
                    weight_bps: 200
                },
            ]
        ),
        Err(SynergyAuditError::DuplicateEdge {
            from_id: 1,
            to_id: 2
        })
    );
    assert_eq!(
        build_graph(
            &[1],
            &[BoundedSynergyEdge {
                from_id: 1,
                to_id: 99,
                weight_bps: 100
            }]
        ),
        Err(SynergyAuditError::UnknownEndpoint { node_id: 99 })
    );
    assert_eq!(
        build_graph(
            &[1, 2],
            &[BoundedSynergyEdge {
                from_id: 1,
                to_id: 2,
                weight_bps: MAX_SYNERGY_BPS + 1
            }]
        ),
        Err(SynergyAuditError::WeightOutOfBounds {
            weight_bps: MAX_SYNERGY_BPS + 1
        })
    );

    // Valid DAG rejects insufficient step budget and yields insertion-order-independent order.
    let dag_edges = [
        BoundedSynergyEdge {
            from_id: 10,
            to_id: 20,
            weight_bps: 3_000,
        },
        BoundedSynergyEdge {
            from_id: 20,
            to_id: 30,
            weight_bps: 4_000,
        },
    ];
    let dag_a = build_graph(&[30, 10, 20], &dag_edges).expect("dag a");
    let dag_b = build_graph(&[10, 20, 30], &dag_edges).expect("dag b");
    assert_eq!(
        dag_a.traverse_dependencies_bounded(2),
        Err(SynergyAuditError::StepBudgetExceeded { max_steps: 2 })
    );
    let sum_a = dag_a.traverse_dependencies_bounded(16).expect("sum a");
    let sum_b = dag_b.traverse_dependencies_bounded(16).expect("sum b");
    assert_eq!(sum_a.ordered_nodes, vec![10, 20, 30]);
    assert_eq!(sum_a.ordered_nodes, sum_b.ordered_nodes);
    assert_eq!(sum_a.canonical_digest, sum_b.canonical_digest);

    // Showcase digest stays deterministic and passes verification.
    let rep_a = showcase_commander_synergy_graph().expect("showcase a");
    let rep_b = showcase_commander_synergy_graph().expect("showcase b");
    assert_eq!(rep_a.digest_fnv1a64, rep_b.digest_fnv1a64);
    assert_eq!(verify_report_digest(&rep_a), Ok(true));
}

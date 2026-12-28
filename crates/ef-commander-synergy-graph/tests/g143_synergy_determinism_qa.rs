#![forbid(unsafe_code)]

use ef_commander_synergy_graph::{
    BoundedSynergyEdge, BoundedSynergyGraph, MAX_SYNERGY_BPS, MAX_SYNERGY_EDGES, MAX_SYNERGY_NODES,
    SynergyAuditError, showcase_commander_synergy_graph, showcase_commander_synergy_graph_json,
    verify_report_digest,
};

#[test]
fn g143_diamond_dag_ordering_and_node_edge_caps() {
    // Diamond DAG: 1 -> {2, 3} -> 4. Insertion order must not change canonical order or digest.
    let edges = [
        BoundedSynergyEdge {
            from_id: 1,
            to_id: 3,
            weight_bps: 3_000,
        },
        BoundedSynergyEdge {
            from_id: 1,
            to_id: 2,
            weight_bps: 2_500,
        },
        BoundedSynergyEdge {
            from_id: 2,
            to_id: 4,
            weight_bps: 4_000,
        },
        BoundedSynergyEdge {
            from_id: 3,
            to_id: 4,
            weight_bps: 4_500,
        },
    ];

    let mut g1 = BoundedSynergyGraph::new();
    for id in [4, 3, 2, 1] {
        g1.insert_node(id).expect("insert node");
    }
    for e in edges {
        g1.insert_edge(e).expect("insert edge");
    }

    let mut g2 = BoundedSynergyGraph::new();
    for id in [1, 2, 3, 4] {
        g2.insert_node(id).expect("insert node");
    }
    for e in edges.into_iter().rev() {
        g2.insert_edge(e).expect("insert edge");
    }

    let s1 = g1.traverse_dependencies_bounded(32).expect("traverse g1");
    let s2 = g2.traverse_dependencies_bounded(32).expect("traverse g2");
    assert_eq!(s1.ordered_nodes, vec![1, 2, 3, 4]);
    assert_eq!(s1.ordered_nodes, s2.ordered_nodes);
    assert_eq!(s1.canonical_digest, s2.canonical_digest);
    assert!(s1.cycle_free);
    assert!(s1.max_combo_score_bps <= MAX_SYNERGY_BPS);

    // Enforce MAX_SYNERGY_NODES hard cap.
    let mut full_nodes = BoundedSynergyGraph::new();
    for id in 0..MAX_SYNERGY_NODES {
        full_nodes.insert_node(id as u32).expect("within node cap");
    }
    assert!(matches!(
        full_nodes.insert_node(MAX_SYNERGY_NODES as u32),
        Err(SynergyAuditError::NodeLimitExceeded)
    ));

    // Enforce MAX_SYNERGY_EDGES hard cap.
    let mut edge_count = 0usize;
    'outer: for from in 0..MAX_SYNERGY_NODES {
        for to in (from + 1)..MAX_SYNERGY_NODES {
            let res = full_nodes.insert_edge(BoundedSynergyEdge {
                from_id: from as u32,
                to_id: to as u32,
                weight_bps: 100,
            });
            if edge_count == MAX_SYNERGY_EDGES {
                assert!(matches!(res, Err(SynergyAuditError::EdgeLimitExceeded)));
                break 'outer;
            }
            res.expect("within edge cap");
            edge_count += 1;
        }
    }
}

#[test]
fn g143_synergy_showcase_json_and_digest_tamper_fail_closed() {
    let rep = showcase_commander_synergy_graph().expect("showcase report");
    assert_eq!(verify_report_digest(&rep), Ok(true));

    let mut tampered = rep.clone();
    tampered.digest_fnv1a64 = tampered.digest_fnv1a64.wrapping_add(1);
    assert_eq!(verify_report_digest(&tampered), Ok(false));

    let j1 = showcase_commander_synergy_graph_json().expect("json 1");
    let j2 = showcase_commander_synergy_graph_json().expect("json 2");
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    assert!(!j1.is_empty());
}

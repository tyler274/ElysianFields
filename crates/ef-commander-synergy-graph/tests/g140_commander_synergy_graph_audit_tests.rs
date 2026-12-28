#![forbid(unsafe_code)]

//! Targeted regression tests for the G140 ef-commander-synergy-graph audit.

use ef_commander_synergy_graph::{
    BoundedSynergyGraph, CardSynergyProfile, ComboKind, ComboLine, MAX_SYNERGY_NODES,
    SynergyAuditError, SynergyError, analyze_commander_synergy,
};

#[test]
fn deserialized_graph_rejects_oversized_and_desynced_payloads() {
    let nodes: Vec<u32> = (0..=(MAX_SYNERGY_NODES as u32)).collect();
    let oversized_json = serde_json::json!({
        "nodes": nodes,
        "edges": [],
        "edge_weights": [],
        "adjacency": {},
        "indegree": {}
    });
    let oversized: BoundedSynergyGraph =
        serde_json::from_value(oversized_json).expect("deserialize oversized");
    assert_eq!(
        oversized.traverse_dependencies_bounded(512),
        Err(SynergyAuditError::NodeLimitExceeded)
    );

    // Desynced adjacency/indegree with a phantom node 99 must be ignored in favor of canonical edges.
    let desynced_json = serde_json::json!({
        "nodes": [1, 2],
        "edges": [[1, 2]],
        "edge_weights": [[[1, 2], 1000]],
        "adjacency": {"99": [[2, 1000]]},
        "indegree": {"1": 0, "2": 5, "99": 0}
    });
    let desynced: BoundedSynergyGraph =
        serde_json::from_value(desynced_json).expect("deserialize desynced");
    let summary = desynced
        .traverse_dependencies_bounded(16)
        .expect("canonical traversal ignores phantom metadata");
    assert_eq!(summary.ordered_nodes, vec![1, 2]);
    assert_eq!(summary.steps_executed, 2);

    // Deserialized self-loop edge must fail closed.
    let self_loop_json = serde_json::json!({
        "nodes": [1],
        "edges": [[1, 1]],
        "edge_weights": [],
        "adjacency": {},
        "indegree": {}
    });
    let self_loop: BoundedSynergyGraph =
        serde_json::from_value(self_loop_json).expect("deserialize self-loop");
    assert_eq!(
        self_loop.traverse_dependencies_bounded(16),
        Err(SynergyAuditError::SelfLoopForbidden { node_id: 1 })
    );
}

#[test]
fn whitespace_padded_duplicate_ids_and_pieces_are_rejected() {
    let commander = CardSynergyProfile::new("cmd-1", "Commander", 3);
    let dup_card = CardSynergyProfile::new("cmd-1 ", "Duplicate", 2);
    let err = analyze_commander_synergy("Test Deck", &commander, &[dup_card], &[])
        .expect_err("whitespace-padded duplicate card_id must fail");
    assert!(matches!(err, SynergyError::DuplicateCardId { .. }));

    let c1 = ComboLine::new("combo-a", "A", ["x", "y"], ComboKind::Lock, 3, "desc");
    let c2 = ComboLine::new("combo-a ", "A2", ["x", "z"], ComboKind::Lock, 3, "desc");
    let err_combo = analyze_commander_synergy("Test Deck", &commander, &[], &[c1, c2])
        .expect_err("whitespace-padded duplicate combo id must fail");
    assert!(matches!(err_combo, SynergyError::DuplicateComboId { .. }));

    let bad_piece = ComboLine::new("combo-b", "B", ["x", "x "], ComboKind::Lock, 3, "desc");
    let err_piece = analyze_commander_synergy("Test Deck", &commander, &[], &[bad_piece])
        .expect_err("whitespace-padded duplicate piece must fail");
    assert!(matches!(
        err_piece,
        SynergyError::DuplicateComboPiece { .. }
    ));
}

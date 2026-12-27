//! Integration tests for subgame boundary isolation and bounded replacement DAG guards.

use std::collections::BTreeSet;

use ef_mtg_subgames::{
    DEFAULT_MAX_REPLACEMENT_STEPS, ReplacementDagError, ReplacementDagNode,
    SUBGAME_GUARDS_KANI_HARNESS_COUNT, SubgameBoundaryError, SubgameBoundarySnapshot,
    SubgameBoundaryTransition, resolve_replacement_dag_bounded, validate_subgame_boundary,
};

fn sample_parent() -> SubgameBoundarySnapshot {
    SubgameBoundarySnapshot {
        parent_starter_cards: BTreeSet::from([1, 2, 3]),
        parent_learned_designs: BTreeSet::from([10, 11]),
        parent_ante_escrow_ids: BTreeSet::from([20]),
        parent_ownership_ids: BTreeSet::from([1, 2, 3, 100, 101]),
    }
}

#[test]
fn subgame_boundary_blocks_protected_mutations_duplicates_and_leakage() {
    let parent = sample_parent();

    let ok = validate_subgame_boundary(
        &parent,
        &SubgameBoundaryTransition {
            entering_ownership_ids: vec![100, 101, 200],
            exiting_ownership_ids: vec![100, 200],
            proposed_starter_removals: vec![],
            proposed_design_removals: vec![],
            proposed_ante_cross_transfers: vec![],
        },
    )
    .expect("clean subgame boundary passes");
    assert!(ok.boundary_isolated);
    assert_eq!(ok.parent_starters_preserved, 3);
    assert_eq!(ok.parent_designs_preserved, 2);
    assert_eq!(ok.parent_ante_escrow_preserved, 1);
    assert_eq!(ok.unique_ownership_count, 6);

    let starter_err = validate_subgame_boundary(
        &parent,
        &SubgameBoundaryTransition {
            proposed_starter_removals: vec![2],
            ..SubgameBoundaryTransition::default()
        },
    )
    .expect_err("starter removal must fail closed");
    assert_eq!(
        starter_err,
        SubgameBoundaryError::StarterDeckMutationBlocked { card_ids: vec![2] }
    );

    let design_err = validate_subgame_boundary(
        &parent,
        &SubgameBoundaryTransition {
            proposed_design_removals: vec![11],
            ..SubgameBoundaryTransition::default()
        },
    )
    .expect_err("learned design removal must fail closed");
    assert_eq!(
        design_err,
        SubgameBoundaryError::LearnedDesignMutationBlocked {
            design_ids: vec![11]
        }
    );

    let ante_err = validate_subgame_boundary(
        &parent,
        &SubgameBoundaryTransition {
            proposed_ante_cross_transfers: vec![20],
            ..SubgameBoundaryTransition::default()
        },
    )
    .expect_err("ante cross-transfer must fail closed");
    assert_eq!(
        ante_err,
        SubgameBoundaryError::AnteEscrowLeakageBlocked {
            escrow_ids: vec![20]
        }
    );

    let dup_err = validate_subgame_boundary(
        &parent,
        &SubgameBoundaryTransition {
            entering_ownership_ids: vec![100, 100],
            ..SubgameBoundaryTransition::default()
        },
    )
    .expect_err("duplicate ownership id must fail closed");
    assert_eq!(
        dup_err,
        SubgameBoundaryError::DuplicateOwnershipId {
            duplicate_ids: vec![100]
        }
    );

    let leak_err = validate_subgame_boundary(
        &parent,
        &SubgameBoundaryTransition {
            entering_ownership_ids: vec![100],
            exiting_ownership_ids: vec![999],
            ..SubgameBoundaryTransition::default()
        },
    )
    .expect_err("foreign card exiting subgame must fail closed");
    assert_eq!(
        leak_err,
        SubgameBoundaryError::CrossBoundaryCardLeakage {
            leaked_ids: vec![999]
        }
    );
}

#[test]
fn replacement_dag_is_order_independent_detects_cycles_and_enforces_budget() {
    let nodes_a = vec![
        ReplacementDagNode {
            node_id: 30,
            priority_rank: 2,
            depends_on: vec![10, 20],
        },
        ReplacementDagNode {
            node_id: 20,
            priority_rank: 1,
            depends_on: vec![],
        },
        ReplacementDagNode {
            node_id: 10,
            priority_rank: 1,
            depends_on: vec![],
        },
    ];
    let nodes_b = vec![nodes_a[2].clone(), nodes_a[0].clone(), nodes_a[1].clone()];

    let res_a = resolve_replacement_dag_bounded(&nodes_a, DEFAULT_MAX_REPLACEMENT_STEPS)
        .expect("dag A resolves");
    let res_b = resolve_replacement_dag_bounded(&nodes_b, DEFAULT_MAX_REPLACEMENT_STEPS)
        .expect("dag B resolves");
    assert_eq!(res_a, res_b);
    assert_eq!(res_a.ordered_nodes, vec![10, 20, 30]);
    assert_eq!(res_a.steps_taken, 3);

    let budget_err = resolve_replacement_dag_bounded(&nodes_a, 2)
        .expect_err("step budget smaller than node count fails closed");
    assert_eq!(
        budget_err,
        ReplacementDagError::StepBudgetExceeded {
            step_count: 2,
            max_steps: 2,
        }
    );

    let cycle = vec![
        ReplacementDagNode {
            node_id: 1,
            priority_rank: 0,
            depends_on: vec![2],
        },
        ReplacementDagNode {
            node_id: 2,
            priority_rank: 0,
            depends_on: vec![1],
        },
    ];
    let cycle_err = resolve_replacement_dag_bounded(&cycle, DEFAULT_MAX_REPLACEMENT_STEPS)
        .expect_err("cycle must return explicit error");
    assert_eq!(
        cycle_err,
        ReplacementDagError::CycleDetected {
            step_count: 0,
            remaining_nodes: vec![1, 2],
        }
    );
    assert_eq!(SUBGAME_GUARDS_KANI_HARNESS_COUNT, 2);
}

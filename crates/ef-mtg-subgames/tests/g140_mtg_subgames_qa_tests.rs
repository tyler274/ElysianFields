#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{FormatRules, GameState, ObjectId, PlayerId};
use ef_mtg_subgames::{
    BoundedSubgameReturnStack, DEFAULT_MAX_REPLACEMENT_STEPS, DEFAULT_SUBGAME_DEPTH_CAP,
    HARD_SUBGAME_DEPTH_CAP, OwnedCardSlot, SUBGAME_GUARDS_KANI_HARNESS_COUNT,
    SUBGAME_STACK_BOUNDS_KANI_HARNESS_COUNT, SubgameBoundaryError, SubgameBoundarySnapshot,
    SubgameBoundaryTransition, SubgameConfig, SubgameError, SubgameLossPenalty, SubgameSession,
    SubgameStackBoundsError, advance_bounded_step_pure, can_push_subgame_pure,
    canonical_tiebreak_cmp_pure, compute_life_loss, resolve_parent_life_after_subgame_pure,
    try_pop_subgame_pure, validate_subgame_boundary, verify_ownership_restoration,
};

fn make_state(life_by_player: &[(u32, i32)]) -> GameState {
    let players: Vec<PlayerId> = life_by_player.iter().map(|&(id, _)| PlayerId(id)).collect();
    let mut state = GameState::new_game(FormatRules::Commander, players).expect("valid game");
    for &(id, life) in life_by_player {
        state.players.get_mut(&PlayerId(id)).expect("player").life = life;
    }
    state
}

#[test]
fn subgame_session_depth_limits_library_return_and_life_penalty_isolation() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let parent = make_state(&[(1, 40), (2, 31)]);

    let mut libs = BTreeMap::new();
    libs.insert(p1, vec![ObjectId(101), ObjectId(102)]);
    libs.insert(p2, vec![ObjectId(201), ObjectId(202)]);

    let cfg = |max_depth: usize, penalty: SubgameLossPenalty, name: &str| SubgameConfig {
        max_depth,
        starting_life: 20,
        penalty,
        source_spell_name: name.to_owned(),
    };

    let mut session = SubgameSession::new();
    assert_eq!(session.current_depth(), 0);
    assert!(matches!(
        session.resolve_current_subgame(&[p2]),
        Err(SubgameError::NoActiveSubgame)
    ));

    session
        .enter_subgame(
            cfg(2, SubgameLossPenalty::HalveLifeRoundedUp, "Outer Subgame"),
            &parent,
            libs.clone(),
        )
        .expect("enter depth 1");
    assert_eq!(session.current_depth(), 1);

    let sub1 = session.active_state().expect("depth 1 state").clone();
    assert_eq!(sub1.players[&p1].life, 20);
    assert_eq!(sub1.players[&p2].life, 20);

    session
        .enter_subgame(
            cfg(2, SubgameLossPenalty::FixedLifeLoss(5), "Inner Subgame"),
            &sub1,
            libs.clone(),
        )
        .expect("enter depth 2");
    assert_eq!(session.current_depth(), 2);

    let sub2 = session.active_state().expect("depth 2 state").clone();
    assert!(matches!(
        session.enter_subgame(
            cfg(2, SubgameLossPenalty::None, "Overflow Subgame"),
            &sub2,
            libs,
        ),
        Err(SubgameError::MaxDepthExceeded {
            current_depth: 2,
            max_depth: 2,
        })
    ));

    let (after_inner, inner_report) = session
        .resolve_current_subgame(&[p1, p1])
        .expect("resolve depth 2");
    assert_eq!(inner_report.resolved_depth, 2);
    assert_eq!(inner_report.losers, vec![p1]);
    assert_eq!(inner_report.returned_library_cards, 4);
    assert_eq!(after_inner.players[&p1].life, 15);
    assert_eq!(after_inner.players[&p2].life, 20);
    assert_eq!(session.current_depth(), 1);

    let (after_outer, outer_report) = session
        .resolve_current_subgame(&[p2])
        .expect("resolve depth 1");
    assert_eq!(outer_report.resolved_depth, 1);
    assert_eq!(outer_report.losers, vec![p2]);
    assert_eq!(outer_report.returned_library_cards, 4);
    assert_eq!(after_outer.players[&p1].life, 40);
    assert_eq!(after_outer.players[&p2].life, 15);
    assert_eq!(session.current_depth(), 0);
}

#[test]
fn bounded_return_stack_boundary_isolation_and_ownership_guards() {
    assert_eq!(SUBGAME_STACK_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(SUBGAME_GUARDS_KANI_HARNESS_COUNT, 3);
    const {
        assert!(DEFAULT_SUBGAME_DEPTH_CAP <= HARD_SUBGAME_DEPTH_CAP);
        assert!(DEFAULT_MAX_REPLACEMENT_STEPS > 0);
    }

    assert_eq!(
        can_push_subgame_pure(0, 0),
        Err(SubgameStackBoundsError::InvalidDepthCap { cap: 0 })
    );
    assert_eq!(
        can_push_subgame_pure(0, HARD_SUBGAME_DEPTH_CAP + 1),
        Err(SubgameStackBoundsError::InvalidDepthCap {
            cap: HARD_SUBGAME_DEPTH_CAP + 1,
        })
    );
    assert_eq!(
        try_pop_subgame_pure(0, 1, 1, 0, 0),
        Err(SubgameStackBoundsError::EmptySubgameStack)
    );

    let mut stack =
        BoundedSubgameReturnStack::new(DEFAULT_SUBGAME_DEPTH_CAP).expect("default stack");
    assert_eq!(
        stack
            .push_subgame(0xABCD, 2, SubgameLossPenalty::HalveLifeRoundedUp)
            .expect("push"),
        1
    );
    let slots = [
        OwnedCardSlot {
            card_id: 1,
            owner_seat: 0,
        },
        OwnedCardSlot {
            card_id: 2,
            owner_seat: 1,
        },
    ];
    let swapped = [
        OwnedCardSlot {
            card_id: 1,
            owner_seat: 1,
        },
        OwnedCardSlot {
            card_id: 2,
            owner_seat: 0,
        },
    ];
    assert_eq!(verify_ownership_restoration(&slots, &slots), Ok(2));
    assert!(matches!(
        verify_ownership_restoration(&slots, &swapped),
        Err(SubgameStackBoundsError::OwnershipMismatch { .. })
    ));
    assert!(matches!(
        stack.pop_and_restore(0xDEAD, &slots, &slots, false),
        Err(SubgameStackBoundsError::ParentChecksumMismatch { .. })
    ));
    let frame = stack
        .pop_and_restore(0xABCD, &slots, &slots, true)
        .expect("restore");
    assert!(frame.ended_by_concession);
    assert_eq!(stack.depth(), 0);

    let parent_snap = SubgameBoundarySnapshot {
        parent_starter_cards: BTreeSet::from([10, 11]),
        parent_learned_designs: BTreeSet::from([20]),
        parent_ante_escrow_ids: BTreeSet::from([30]),
        parent_ownership_ids: BTreeSet::from([10, 11, 40, 41]),
    };
    let clean_tx = SubgameBoundaryTransition {
        entering_ownership_ids: vec![40, 41],
        exiting_ownership_ids: vec![40, 41],
        proposed_starter_removals: Vec::new(),
        proposed_design_removals: Vec::new(),
        proposed_ante_cross_transfers: Vec::new(),
    };
    let audit = validate_subgame_boundary(&parent_snap, &clean_tx).expect("isolated boundary");
    assert!(audit.boundary_isolated);
    assert_eq!(audit.parent_starters_preserved, 2);
    assert_eq!(audit.parent_designs_preserved, 1);
    assert_eq!(audit.parent_ante_escrow_preserved, 1);

    let bad_starter_tx = SubgameBoundaryTransition {
        proposed_starter_removals: vec![10],
        ..clean_tx.clone()
    };
    assert!(matches!(
        validate_subgame_boundary(&parent_snap, &bad_starter_tx),
        Err(SubgameBoundaryError::StarterDeckMutationBlocked { .. })
    ));

    let bad_design_tx = SubgameBoundaryTransition {
        proposed_design_removals: vec![20],
        ..clean_tx.clone()
    };
    assert!(matches!(
        validate_subgame_boundary(&parent_snap, &bad_design_tx),
        Err(SubgameBoundaryError::LearnedDesignMutationBlocked { .. })
    ));

    let bad_ante_tx = SubgameBoundaryTransition {
        proposed_ante_cross_transfers: vec![30],
        ..clean_tx
    };
    assert!(matches!(
        validate_subgame_boundary(&parent_snap, &bad_ante_tx),
        Err(SubgameBoundaryError::AnteEscrowLeakageBlocked { .. })
    ));
}

#[test]
fn subgame_snapshot_roundtrip_step_bounds_and_life_penalties() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let parent = make_state(&[(1, 35), (2, 27)]);
    let mut libs = BTreeMap::new();
    libs.insert(p1, vec![ObjectId(1)]);
    libs.insert(p2, vec![ObjectId(2)]);

    let mut session = SubgameSession::new();
    session
        .enter_subgame(
            SubgameConfig {
                max_depth: 3,
                starting_life: 20,
                penalty: SubgameLossPenalty::HalveLifeRoundedUp,
                source_spell_name: "Snapshot Check".to_owned(),
            },
            &parent,
            libs,
        )
        .expect("enter subgame");

    let json_a = session.to_snapshot_json().expect("serialize session");
    let restored = SubgameSession::from_snapshot_json(&json_a).expect("deserialize session");
    let json_b = restored.to_snapshot_json().expect("re-serialize session");
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);
    assert_eq!(restored, session);

    assert_eq!(advance_bounded_step_pure(0, 64), Some(1));
    assert_eq!(advance_bounded_step_pure(63, 64), Some(64));
    assert_eq!(advance_bounded_step_pure(64, 64), None);

    assert!(canonical_tiebreak_cmp_pure(0, 10, 1, 10).is_lt());
    assert!(canonical_tiebreak_cmp_pure(1, 10, 0, 10).is_gt());
    assert!(canonical_tiebreak_cmp_pure(1, 5, 1, 9).is_lt());
    assert!(canonical_tiebreak_cmp_pure(1, 5, 1, 5).is_eq());

    assert_eq!(
        compute_life_loss(21, SubgameLossPenalty::HalveLifeRoundedUp),
        11
    );
    assert_eq!(
        compute_life_loss(15, SubgameLossPenalty::FixedLifeLoss(5)),
        5
    );
    assert_eq!(compute_life_loss(15, SubgameLossPenalty::None), 0);
    assert_eq!(
        resolve_parent_life_after_subgame_pure(21, SubgameLossPenalty::HalveLifeRoundedUp, true),
        10
    );
    assert_eq!(
        resolve_parent_life_after_subgame_pure(21, SubgameLossPenalty::HalveLifeRoundedUp, false),
        21
    );
}

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_recursive_subgame_engine::{
    COMMANDER_STARTING_LIFE, CardDefId, CardPartition, LossPenalty, MAX_SUBGAME_DEPTH,
    MIN_SUBGAME_DEPTH, ObjectId, PlayerId, RecursiveSubgameEngine, SideboardCard, StackItemKind,
    SubgameBoundsError, SubgameConfig, SubgameDepthState, SubgameEngineError, SubgameOriginKind,
    SubgameOutcome, WishRejectionReason, apply_life_penalty, clamp_subgame_depth_cap_pure,
    clamp_subgame_depth_pure, compute_life_loss, partition_cards_pure, pop_subgame_depth_pure,
    push_subgame_depth_pure, restore_parent_cards_pure, run_recursive_subgame_showcase,
    run_recursive_subgame_showcase_json, validate_card_partition_conservation_pure,
};

#[test]
fn depth_clamping_push_pop_symmetry_and_card_partition_conservation() {
    assert_eq!(clamp_subgame_depth_cap_pure(0), 0);
    assert_eq!(clamp_subgame_depth_cap_pure(2), 2);
    assert_eq!(
        clamp_subgame_depth_cap_pure(MAX_SUBGAME_DEPTH + 100),
        MAX_SUBGAME_DEPTH
    );
    assert_eq!(clamp_subgame_depth_cap_pure(usize::MAX), MAX_SUBGAME_DEPTH);

    assert_eq!(
        clamp_subgame_depth_pure(usize::MAX, 3),
        3,
        "observed depth clamps to effective cap"
    );
    assert_eq!(
        push_subgame_depth_pure(MAX_SUBGAME_DEPTH, usize::MAX),
        Err(SubgameBoundsError::MaxDepthReached {
            depth: MAX_SUBGAME_DEPTH,
            cap: MAX_SUBGAME_DEPTH,
        })
    );
    assert_eq!(
        pop_subgame_depth_pure(MIN_SUBGAME_DEPTH),
        Err(SubgameBoundsError::EmptySubgameStack)
    );

    let mut state = SubgameDepthState::new(usize::MAX);
    assert!(state.is_at_root());
    assert_eq!(state.depth_cap, MAX_SUBGAME_DEPTH);
    for expected in 1..=MAX_SUBGAME_DEPTH {
        state = state.push_subgame_pure().expect("push within cap succeeds");
        assert_eq!(state.current_depth, expected);
    }
    assert!(matches!(
        state.push_subgame_pure(),
        Err(SubgameBoundsError::MaxDepthReached {
            depth: MAX_SUBGAME_DEPTH,
            cap: MAX_SUBGAME_DEPTH,
        })
    ));
    for expected in (0..MAX_SUBGAME_DEPTH).rev() {
        state = state.pop_subgame_pure().expect("pop within stack succeeds");
        assert_eq!(state.current_depth, expected);
    }
    assert!(state.is_at_root());
    assert_eq!(
        state.pop_subgame_pure(),
        Err(SubgameBoundsError::EmptySubgameStack)
    );

    // Card partition conservation and u32 overflow checks.
    for &(total, sub) in &[(0u32, 0u32), (100, 0), (100, 37), (100, 100), (u32::MAX, 1)] {
        let part = partition_cards_pure(total, sub).expect("valid partition");
        assert!(part.is_conserved());
        assert_eq!(restore_parent_cards_pure(part), Ok(total));
    }
    assert_eq!(
        partition_cards_pure(50, 51),
        Err(SubgameBoundsError::SubgameCardCountExceedsTotal {
            subgame_cards: 51,
            total_cards: 50,
        })
    );
    let overflow_part = CardPartition {
        total_cards: u32::MAX,
        subgame_cards: u32::MAX,
        remaining_cards: 1,
    };
    assert!(!overflow_part.is_conserved());
    assert_eq!(
        validate_card_partition_conservation_pure(u32::MAX, 1, u32::MAX),
        Err(SubgameBoundsError::PartitionConservationMismatch {
            subgame_cards: u32::MAX,
            remaining_cards: 1,
            total_cards: u32::MAX,
        })
    );
}

#[test]
fn engine_enforces_cr727_depth_cap_config_validation_and_sideboard_wish_boundaries() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    // Invalid root configurations fail closed.
    assert!(matches!(
        RecursiveSubgameEngine::new_root(
            "Solo",
            vec![p1],
            COMMANDER_STARTING_LIFE,
            BTreeMap::new(),
            BTreeMap::new()
        ),
        Err(SubgameEngineError::InsufficientPlayers { .. })
    ));
    assert!(matches!(
        RecursiveSubgameEngine::new_root(
            "Dup",
            vec![p1, p1],
            COMMANDER_STARTING_LIFE,
            BTreeMap::new(),
            BTreeMap::new()
        ),
        Err(SubgameEngineError::DuplicatePlayer { player }) if player == p1
    ));
    assert!(matches!(
        RecursiveSubgameEngine::new_root(
            "ZeroLife",
            vec![p1, p2],
            0,
            BTreeMap::new(),
            BTreeMap::new()
        ),
        Err(SubgameEngineError::InvalidConfig { .. })
    ));

    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("G141 Pod").expect("pod init");
    assert!(matches!(
        engine.resolve_current_subgame(SubgameOutcome::Draw {
            participants: vec![p1, p2, p3, p4],
        }),
        Err(SubgameEngineError::NoActiveSubgame)
    ));
    assert!(matches!(
        engine.pop_stack_frame(),
        Err(SubgameEngineError::EmptyStack { depth: 0 })
    ));

    // Invalid subgame configs fail closed without pushing a frame.
    let mut over_cap = SubgameConfig::shahrazad(20, "Over Cap");
    over_cap.max_depth = MAX_SUBGAME_DEPTH + 1;
    assert!(matches!(
        engine.enter_subgame(over_cap),
        Err(SubgameEngineError::InvalidMaxDepthConfig { .. })
    ));
    let mut neg_penalty = SubgameConfig::shahrazad(20, "Neg Penalty");
    neg_penalty.penalty = LossPenalty::FixedLifeLoss(-5);
    assert!(matches!(
        engine.enter_subgame(neg_penalty),
        Err(SubgameEngineError::InvalidConfig { .. })
    ));
    assert_eq!(engine.current_depth(), 0);

    // Register true sideboard cards for p1 and p2.
    let p1_wish = ObjectId(9001);
    let p2_wish = ObjectId(9002);
    engine
        .register_sideboard_card(SideboardCard {
            object_id: p1_wish,
            card_def: CardDefId::new("sb.p1_relic"),
            name: "Relic".to_owned(),
            owner: p1,
        })
        .expect("register p1 wish");
    engine
        .register_sideboard_card(SideboardCard {
            object_id: p2_wish,
            card_def: CardDefId::new("sb.p2_charm"),
            name: "Charm".to_owned(),
            owner: p2,
        })
        .expect("register p2 wish");

    // Push a spell onto root stack (8001) so we can verify parent cards cannot be wished.
    engine
        .push_stack_frame(
            ObjectId(8001),
            p1,
            StackItemKind::SubgameSpell,
            "Shahrazad",
            vec![p1, p2, p3, p4],
        )
        .expect("push root stack");

    // Push down to depth 4 and confirm depth 5 is rejected.
    for depth in 1..=MAX_SUBGAME_DEPTH {
        let mut cfg = SubgameConfig::shahrazad(20, format!("Subgame {depth}"));
        cfg.origin_kind = match depth {
            1 => SubgameOriginKind::Shahrazad,
            2 => SubgameOriginKind::EnterTheDungeon,
            3 => SubgameOriginKind::ChaosMirror,
            _ => SubgameOriginKind::NestedWish,
        };
        let _ = engine.enter_subgame(cfg).expect("enter valid subgame");
        assert_eq!(engine.current_depth(), depth);
    }
    assert!(matches!(
        engine.enter_subgame(SubgameConfig::shahrazad(10, "Depth 5")),
        Err(SubgameEngineError::DepthCapExceeded {
            current_depth: 4,
            max_depth: 4,
        })
    ));

    // Wish boundary checks at depth 4.
    assert!(matches!(
        engine.check_wish_boundary(p1, ObjectId(8001)),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::InSuspendedParentGame,
            ..
        })
    ));
    assert!(matches!(
        engine.check_wish_boundary(p1, ObjectId(1002)),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::AlreadyInActiveSubgame,
            ..
        })
    ));
    assert!(matches!(
        engine.check_wish_boundary(p1, p2_wish),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::NotOwnedByRequester,
            ..
        })
    ));
    assert!(matches!(
        engine.check_wish_boundary(p1, ObjectId(9999)),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::NotInSideboardPool,
            ..
        })
    ));

    let _ = engine.pull_wish_card(p1, p1_wish).expect("valid wish pull");
    assert!(matches!(
        engine.check_wish_boundary(p1, p1_wish),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::AlreadyInActiveSubgame,
            ..
        })
    ));

    // Unwind all 4 levels and confirm released wish claim + exact parent digests.
    for expected_remaining in (0..MAX_SUBGAME_DEPTH).rev() {
        let report = engine
            .resolve_current_subgame(SubgameOutcome::Winner {
                winner: p1,
                losers: vec![p2, p3, p4],
            })
            .expect("unwind succeeds");
        assert!(report.parent_digest_parity_ok);
        assert!(report.parent_tax_isolated);
        assert!(report.parent_damage_isolated);
        assert!(report.parent_stack_isolated);
        assert_eq!(engine.current_depth(), expected_remaining);
    }
    assert!(engine.wish_claims().is_empty());
}

#[test]
fn tampered_parent_snapshot_digest_fails_closed_on_unwind() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Tamper Pod").expect("pod init");
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(20, "Inner"))
        .expect("enter subgame");

    let raw_json = engine.to_snapshot_json().expect("serialize snapshot");
    let mut doc: serde_json::Value = serde_json::from_str(&raw_json).expect("json value parses");
    let orig = doc["suspended_parents"][0]["parent_digest_before"]
        .as_u64()
        .expect("digest field exists");
    doc["suspended_parents"][0]["parent_digest_before"] =
        serde_json::Value::from(orig.wrapping_add(1));

    let tampered_json = serde_json::to_string(&doc).expect("re-serialize tampered json");
    let mut restored =
        RecursiveSubgameEngine::from_snapshot_json(&tampered_json).expect("deserializes");
    let err = restored
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: PlayerId(1),
            losers: vec![PlayerId(2), PlayerId(3), PlayerId(4)],
        })
        .expect_err("tampered parent digest must fail closed");
    assert!(matches!(
        err,
        SubgameEngineError::ParentDigestMismatch { .. }
    ));
    // Engine preserves the suspended frame on unwind failure.
    assert_eq!(restored.current_depth(), 1);
    assert_eq!(restored.suspended_parents().len(), 1);

    // Mismatched active.depth vs suspended_parents.len() rejected at snapshot load.
    let mut bad_depth_doc: serde_json::Value =
        serde_json::from_str(&raw_json).expect("json value parses");
    bad_depth_doc["active"]["depth"] = serde_json::Value::from(3u64);
    let bad_depth_json = serde_json::to_string(&bad_depth_doc).expect("re-serialize bad depth");
    assert!(matches!(
        RecursiveSubgameEngine::from_snapshot_json(&bad_depth_json),
        Err(SubgameEngineError::InvalidConfig { .. })
    ));
}

#[test]
fn life_halving_math_snapshot_roundtrip_and_showcase_are_deterministic() {
    assert_eq!(compute_life_loss(40, LossPenalty::HalveLifeRoundedUp), 20);
    assert_eq!(apply_life_penalty(40, LossPenalty::HalveLifeRoundedUp), 20);
    assert_eq!(compute_life_loss(21, LossPenalty::HalveLifeRoundedUp), 11);
    assert_eq!(apply_life_penalty(21, LossPenalty::HalveLifeRoundedUp), 10);
    assert_eq!(compute_life_loss(1, LossPenalty::HalveLifeRoundedUp), 1);
    assert_eq!(apply_life_penalty(1, LossPenalty::HalveLifeRoundedUp), 0);
    assert_eq!(compute_life_loss(0, LossPenalty::HalveLifeRoundedUp), 0);
    assert_eq!(compute_life_loss(-7, LossPenalty::HalveLifeRoundedUp), 0);
    assert_eq!(
        compute_life_loss(i32::MAX, LossPenalty::HalveLifeRoundedUp),
        1_073_741_824
    );
    assert_eq!(compute_life_loss(10, LossPenalty::None), 0);
    assert_eq!(apply_life_penalty(10, LossPenalty::FixedLifeLoss(15)), -5);

    let r1 = run_recursive_subgame_showcase().expect("showcase 1 succeeds");
    let r2 = run_recursive_subgame_showcase().expect("showcase 2 succeeds");
    assert_eq!(r1, r2);
    assert_eq!(r1.max_depth_cap, MAX_SUBGAME_DEPTH);
    assert_eq!(r1.max_depth_reached, MAX_SUBGAME_DEPTH);
    assert!(r1.depth_5_rejected_fail_closed);
    assert!(r1.all_parent_digests_exact);
    assert!(r1.all_commander_scopes_isolated);
    assert!(r1.sideboard_boundary_enforced);
    assert_eq!(r1.unwound_frame_count, MAX_SUBGAME_DEPTH);

    let json_1 = run_recursive_subgame_showcase_json().expect("json 1 succeeds");
    let json_2 = run_recursive_subgame_showcase_json().expect("json 2 succeeds");
    assert_eq!(json_1, json_2);
    assert!(json_1.is_ascii());
}

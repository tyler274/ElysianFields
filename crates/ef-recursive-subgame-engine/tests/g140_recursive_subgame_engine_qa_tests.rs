//! Integration QA tests for `ef-recursive-subgame-engine`.
//!
//! Covers CR 727 recursive depth limits, stack/commander/zone isolation,
//! card-partition conservation, wish boundary enforcement, CR 727.4 return
//! penalties, snapshot round-trips, and deterministic showcase digests.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_recursive_subgame_engine::{
    CardDefId, CardPartition, LossPenalty, MAX_SUBGAME_DEPTH, MIN_SUBGAME_DEPTH, ObjectId,
    PlayerId, RecursiveSubgameEngine, RecursiveSubgameShowcaseReport,
    SUBGAME_BOUNDS_KANI_HARNESS_COUNT, SideboardCard, StackItemKind, SubgameBoundsError,
    SubgameConfig, SubgameDepthState, SubgameEngineError, SubgameOriginKind, SubgameOutcome,
    WishRejectionReason, apply_life_penalty, compute_life_loss, partition_cards_pure,
    restore_parent_cards_pure, run_recursive_subgame_showcase, run_recursive_subgame_showcase_json,
    validate_card_partition_conservation_pure,
};

#[test]
fn depth_cap_bounds_invalid_configs_and_root_unwind_guards() {
    assert_eq!(SUBGAME_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_SUBGAME_DEPTH, 0);
    assert_eq!(MAX_SUBGAME_DEPTH, 4);

    let mut depth_state = SubgameDepthState::new(99);
    assert_eq!(depth_state.depth_cap, MAX_SUBGAME_DEPTH);
    assert!(depth_state.is_at_root());
    assert_eq!(
        depth_state.pop_subgame_pure(),
        Err(SubgameBoundsError::EmptySubgameStack)
    );
    for expected in 1..=MAX_SUBGAME_DEPTH {
        depth_state = depth_state.push_subgame_pure().expect("push within cap");
        assert_eq!(depth_state.current_depth, expected);
    }
    assert_eq!(
        depth_state.push_subgame_pure(),
        Err(SubgameBoundsError::MaxDepthReached {
            depth: MAX_SUBGAME_DEPTH,
            cap: MAX_SUBGAME_DEPTH,
        })
    );
    for expected in (0..MAX_SUBGAME_DEPTH).rev() {
        depth_state = depth_state.pop_subgame_pure().expect("pop back to root");
        assert_eq!(depth_state.current_depth, expected);
    }
    assert!(depth_state.is_at_root());

    // Root validation guards.
    assert!(matches!(
        RecursiveSubgameEngine::new_root(
            "solo",
            vec![PlayerId(1)],
            40,
            BTreeMap::new(),
            BTreeMap::new()
        ),
        Err(SubgameEngineError::InsufficientPlayers {
            min_players: 2,
            actual: 1
        })
    ));
    assert!(matches!(
        RecursiveSubgameEngine::new_root(
            "zero-life",
            vec![PlayerId(1), PlayerId(2)],
            0,
            BTreeMap::new(),
            BTreeMap::new(),
        ),
        Err(SubgameEngineError::InvalidConfig { .. })
    ));
    assert!(matches!(
        RecursiveSubgameEngine::new_root(
            "dup",
            vec![PlayerId(1), PlayerId(1)],
            40,
            BTreeMap::new(),
            BTreeMap::new(),
        ),
        Err(SubgameEngineError::DuplicatePlayer {
            player: PlayerId(1)
        })
    ));

    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("root-qa").expect("4p pod");
    assert!(matches!(
        engine.resolve_current_subgame(SubgameOutcome::Draw {
            participants: vec![PlayerId(1), PlayerId(2)]
        }),
        Err(SubgameEngineError::NoActiveSubgame)
    ));

    let mut over_cap = SubgameConfig::shahrazad(20, "Over Cap");
    over_cap.max_depth = MAX_SUBGAME_DEPTH + 1;
    assert!(matches!(
        engine.enter_subgame(over_cap),
        Err(SubgameEngineError::InvalidMaxDepthConfig { .. })
    ));

    let mut bad_life = SubgameConfig::shahrazad(0, "Bad Life");
    bad_life.max_depth = MAX_SUBGAME_DEPTH;
    assert!(matches!(
        engine.enter_subgame(bad_life),
        Err(SubgameEngineError::InvalidConfig { .. })
    ));

    let mut neg_penalty = SubgameConfig::shahrazad(20, "Neg Penalty");
    neg_penalty.penalty = LossPenalty::FixedLifeLoss(-5);
    assert!(matches!(
        engine.enter_subgame(neg_penalty),
        Err(SubgameEngineError::InvalidConfig { .. })
    ));

    // Push up to MAX_SUBGAME_DEPTH and verify the next push fails closed.
    for depth in 1..=MAX_SUBGAME_DEPTH {
        let _ = engine
            .enter_subgame(SubgameConfig::shahrazad(20, format!("Subgame {depth}")))
            .expect("enter subgame");
        assert_eq!(engine.current_depth(), depth);
    }
    assert!(matches!(
        engine.enter_subgame(SubgameConfig::shahrazad(20, "Too Deep")),
        Err(SubgameEngineError::DepthCapExceeded {
            current_depth: MAX_SUBGAME_DEPTH,
            max_depth: MAX_SUBGAME_DEPTH,
        })
    ));
}

#[test]
fn nested_stack_state_isolation_and_digest_parity_across_unwind() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("isolation-qa").expect("pod");
    engine.set_player_life(PlayerId(2), 21).expect("set p2");
    engine.set_player_life(PlayerId(3), 1).expect("set p3");
    let _ = engine
        .record_commander_cast(PlayerId(1), ObjectId(1001))
        .expect("root tax");
    let _ = engine
        .record_commander_damage(PlayerId(2), ObjectId(1001), 7)
        .expect("root dmg");
    engine
        .push_stack_frame(
            ObjectId(9001),
            PlayerId(1),
            StackItemKind::SubgameSpell,
            "Shahrazad",
            vec![],
        )
        .expect("root stack");

    let root_digest_before = engine.active_digest();

    // Enter depth 1 and mutate isolated tax, damage, and stack.
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(20, "Shahrazad-1"))
        .expect("depth 1");
    let _ = engine
        .record_commander_cast(PlayerId(1), ObjectId(1001))
        .expect("d1 tax");
    let _ = engine
        .record_commander_damage(PlayerId(2), ObjectId(1001), 15)
        .expect("d1 dmg");
    engine
        .push_stack_frame(
            ObjectId(9002),
            PlayerId(2),
            StackItemKind::Spell,
            "D1 Bolt",
            vec![PlayerId(1)],
        )
        .expect("d1 stack");
    let d1_digest_before = engine.active_digest();

    // Enter depth 2 and mutate grandchild.
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(15, "Shahrazad-2"))
        .expect("depth 2");
    let _ = engine
        .record_commander_cast(PlayerId(3), ObjectId(3001))
        .expect("d2 tax");
    let _ = engine
        .record_commander_damage(PlayerId(4), ObjectId(3001), 21)
        .expect("d2 lethal");

    let r2 = engine
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: PlayerId(1),
            losers: vec![PlayerId(2)],
        })
        .expect("unwind d2");
    assert_eq!(r2.resolved_depth, 2);
    assert_eq!(r2.parent_digest_before, d1_digest_before);
    assert!(r2.parent_digest_parity_ok);
    assert!(r2.parent_tax_isolated);
    assert!(r2.parent_damage_isolated);
    assert!(r2.parent_stack_isolated);
    assert_eq!(r2.discarded_subgame_commander_casts, 1);
    assert_eq!(r2.discarded_subgame_commander_damage, 21);

    // Unwind depth 1 back to root and verify exact life-halving rounded up (21 -> 10, 1 -> 0).
    let r1 = engine
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: PlayerId(1),
            losers: vec![PlayerId(2), PlayerId(3)],
        })
        .expect("unwind d1");
    assert_eq!(r1.resolved_depth, 1);
    assert_eq!(r1.parent_digest_before, root_digest_before);
    assert!(r1.parent_digest_parity_ok);
    assert!(r1.parent_tax_isolated);
    assert!(r1.parent_damage_isolated);
    assert!(r1.parent_stack_isolated);
    assert_eq!(r1.discarded_subgame_stack_frames, 1);
    assert_eq!(r1.life_changes[&PlayerId(2)].before, 21);
    assert_eq!(r1.life_changes[&PlayerId(2)].loss, 11);
    assert_eq!(r1.life_changes[&PlayerId(2)].after, 10);
    assert!(!r1.life_changes[&PlayerId(2)].eliminated_by_penalty);
    assert_eq!(r1.life_changes[&PlayerId(3)].before, 1);
    assert_eq!(r1.life_changes[&PlayerId(3)].after, 0);
    assert!(r1.life_changes[&PlayerId(3)].eliminated_by_penalty);

    assert!(engine.active_scope().players[&PlayerId(3)].eliminated);
    assert_eq!(engine.active_scope().commander_scope.total_casts(), 1);
    assert_eq!(engine.active_scope().commander_scope.total_damage(), 7);
    assert_eq!(engine.active_scope().stack_frames.len(), 1);
}

#[test]
fn card_partition_conservation_and_wish_boundary_guards() {
    assert_eq!(
        partition_cards_pure(100, 101),
        Err(SubgameBoundsError::SubgameCardCountExceedsTotal {
            subgame_cards: 101,
            total_cards: 100,
        })
    );
    let part = partition_cards_pure(99, 39).expect("valid partition");
    assert!(part.is_conserved());
    assert_eq!(part.remaining_cards, 60);
    assert_eq!(restore_parent_cards_pure(part), Ok(99));

    assert_eq!(
        validate_card_partition_conservation_pure(u32::MAX, 1, u32::MAX),
        Err(SubgameBoundsError::PartitionConservationMismatch {
            subgame_cards: u32::MAX,
            remaining_cards: 1,
            total_cards: u32::MAX,
        })
    );
    let bad_part = CardPartition {
        total_cards: 10,
        subgame_cards: 6,
        remaining_cards: 5,
    };
    assert!(!bad_part.is_conserved());

    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("wish-qa").expect("pod");
    let sb_p1 = SideboardCard {
        object_id: ObjectId(50_001),
        card_def: CardDefId::new("sb-relic"),
        name: "Sideboard Relic".to_owned(),
        owner: PlayerId(1),
    };
    let sb_p2 = SideboardCard {
        object_id: ObjectId(50_002),
        card_def: CardDefId::new("sb-charm"),
        name: "Sideboard Charm".to_owned(),
        owner: PlayerId(2),
    };
    engine.register_sideboard_card(sb_p1).expect("reg p1");
    engine.register_sideboard_card(sb_p2).expect("reg p2");

    // Draw a root card so it sits in the suspended parent hand after enter_subgame.
    let parent_card = engine.draw_card(PlayerId(1)).expect("draw").expect("card");
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(20, "Wish Subgame"))
        .expect("enter");

    assert!(matches!(
        engine.check_wish_boundary(PlayerId(1), parent_card),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::InSuspendedParentGame,
            ..
        })
    ));
    assert!(matches!(
        engine.check_wish_boundary(PlayerId(1), ObjectId(1001)),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::AlreadyInActiveSubgame,
            ..
        })
    ));
    assert!(matches!(
        engine.check_wish_boundary(PlayerId(1), ObjectId(50_002)),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::NotOwnedByRequester,
            ..
        })
    ));
    assert!(matches!(
        engine.check_wish_boundary(PlayerId(1), ObjectId(99_999)),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::NotInSideboardPool,
            ..
        })
    ));

    let _claim = engine
        .pull_wish_card(PlayerId(1), ObjectId(50_001))
        .expect("wish allowed");
    assert_eq!(engine.wish_claims().len(), 1);
    assert!(matches!(
        engine.check_wish_boundary(PlayerId(1), ObjectId(50_001)),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::AlreadyInActiveSubgame,
            ..
        })
    ));

    let report = engine
        .resolve_current_subgame(SubgameOutcome::Draw {
            participants: vec![PlayerId(1), PlayerId(2)],
        })
        .expect("unwind");
    assert_eq!(report.released_wish_claims, 1);
    assert!(engine.wish_claims().is_empty());
}

#[test]
fn penalty_variants_snapshot_roundtrip_and_showcase_determinism() {
    assert_eq!(compute_life_loss(40, LossPenalty::HalveLifeRoundedUp), 20);
    assert_eq!(compute_life_loss(21, LossPenalty::HalveLifeRoundedUp), 11);
    assert_eq!(compute_life_loss(1, LossPenalty::HalveLifeRoundedUp), 1);
    assert_eq!(compute_life_loss(0, LossPenalty::HalveLifeRoundedUp), 0);
    assert_eq!(compute_life_loss(-5, LossPenalty::HalveLifeRoundedUp), 0);
    assert_eq!(apply_life_penalty(15, LossPenalty::FixedLifeLoss(6)), 9);
    assert_eq!(compute_life_loss(15, LossPenalty::FixedLifeLoss(-4)), 0);
    assert_eq!(apply_life_penalty(15, LossPenalty::None), 15);

    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("snap-qa").expect("pod");
    let _ = engine
        .enter_subgame(SubgameConfig {
            max_depth: MAX_SUBGAME_DEPTH,
            starting_life: 20,
            penalty: LossPenalty::FixedLifeLoss(5),
            origin_kind: SubgameOriginKind::EnterTheDungeon,
            source_spell_name: "Dungeon".to_owned(),
            draw_penalizes_all: true,
            return_shuffle_seed: Some(77),
        })
        .expect("enter");

    let snap_json = engine.to_snapshot_json().expect("serialize engine");
    let restored = RecursiveSubgameEngine::from_snapshot_json(&snap_json).expect("restore");
    assert_eq!(restored.full_stack_digest(), engine.full_stack_digest());

    let s1 = run_recursive_subgame_showcase().expect("showcase 1");
    let s2 = run_recursive_subgame_showcase().expect("showcase 2");
    assert_eq!(s1, s2);
    let json = run_recursive_subgame_showcase_json().expect("showcase json");
    assert!(json.is_ascii());
    let decoded: RecursiveSubgameShowcaseReport =
        serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(decoded, s1);
}

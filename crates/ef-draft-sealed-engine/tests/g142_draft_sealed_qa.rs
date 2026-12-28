//! Targeted QA regression tests for Draft/Sealed booster rarity slot counts,
//! deterministic seeded collation, duplicate/seat conservation during pack passing,
//! pick validation, and malformed input rejections.
#![forbid(unsafe_code)]

use ef_draft_sealed_engine::{
    BoosterDraftEngine, BotStrategy, CardPool, CollationPolicy, DEFAULT_DRAFT_SEATS,
    DEFAULT_PACK_SIZE, DEFAULT_PACKS_PER_SEAT, DraftConfig, DraftEngineError, DraftRingGuard,
    PACK_COMMON_SLOTS, PACK_LAND_WILDCARD_SLOTS, PACK_RARE_MYTHIC_SLOTS, PACK_UNCOMMON_SLOTS,
    PackGenerator, PassDirection, PodConservationError, SEALED_MIN_DECK_SIZE, SEALED_POOL_SIZE,
    SealedPoolGuard, generate_standard_sealed_pool, pass_target_seat_pure,
    run_draft_sealed_showcase, step_draft_pick_pure,
};

#[test]
fn booster_rarity_slots_and_seeded_collation_are_deterministic() {
    let pool = CardPool::from_combined_hsr_and_mtg();
    let mut gen_a =
        PackGenerator::new(0xD2AF_7001, pool.clone(), CollationPolicy::FallbackFromPool);
    let mut gen_b =
        PackGenerator::new(0xD2AF_7001, pool.clone(), CollationPolicy::FallbackFromPool);
    let mut gen_c =
        PackGenerator::new(0xD2AF_7002, pool.clone(), CollationPolicy::FallbackFromPool);

    let pack_a = gen_a.generate_pack(0, 0, 0).expect("pack a");
    let pack_b = gen_b.generate_pack(0, 0, 0).expect("pack b");
    let pack_c = gen_c.generate_pack(0, 0, 0).expect("pack c");

    assert_eq!(pack_a, pack_b);
    assert_ne!(pack_a, pack_c);
    assert_eq!(pack_a.len(), DEFAULT_PACK_SIZE);
    assert_eq!(pack_a.rare_mythic_count(), PACK_RARE_MYTHIC_SLOTS);
    assert_eq!(pack_a.uncommon_count(), PACK_UNCOMMON_SLOTS);
    assert_eq!(pack_a.common_count(), PACK_COMMON_SLOTS);
    assert_eq!(pack_a.land_wildcard_count(), PACK_LAND_WILDCARD_SLOTS);
    assert!(pack_a.verify_collation());

    let sealed_a = generate_standard_sealed_pool(pool.clone(), 0x5EA1_ED01).expect("sealed a");
    let sealed_b = generate_standard_sealed_pool(pool, 0x5EA1_ED01).expect("sealed b");
    assert_eq!(sealed_a.len(), SEALED_POOL_SIZE);
    assert_eq!(sealed_a.unique_uid_count(), SEALED_POOL_SIZE);
    assert_eq!(sealed_a, sealed_b);
}

#[test]
fn draft_ring_conservation_pick_validation_and_malformed_rejections() {
    // Reject invalid DraftConfig seat counts.
    let pool = CardPool::from_combined_hsr_and_mtg();
    let bad_cfg = DraftConfig {
        seat_count: 0,
        packs_per_seat: DEFAULT_PACKS_PER_SEAT,
        pack_size: DEFAULT_PACK_SIZE,
        pick_timer_seconds: 45,
        seed: 7,
        policy: CollationPolicy::FallbackFromPool,
        bot_strategies: vec![BotStrategy::Balanced],
    };
    assert!(matches!(
        BoosterDraftEngine::new(pool.clone(), bad_cfg),
        Err(DraftEngineError::InvalidConfig { .. })
    ));

    // DraftRingGuard rejects duplicate opened IDs, OOB seats, missing cards, and premature rounds.
    assert!(matches!(
        DraftRingGuard::from_packs(0, vec![vec![1, 2], vec![2, 3]]),
        Err(PodConservationError::DuplicatePick { card_id: 2 })
    ));

    let mut ring = DraftRingGuard::from_packs(0, vec![vec![10, 11], vec![20, 21], vec![30, 31]])
        .expect("valid ring");
    assert!(ring.is_conserved());
    assert_eq!(ring.current_direction(), PassDirection::Left);
    assert!(matches!(
        ring.pick_card(3, 10),
        Err(PodConservationError::SeatOutOfBounds {
            seat: 3,
            seat_count: 3
        })
    ));
    assert!(matches!(
        ring.pick_card(0, 999),
        Err(PodConservationError::CardNotInPack {
            seat: 0,
            card_id: 999
        })
    ));
    ring.pick_card(0, 10).expect("seat 0 picks 10");
    assert!(matches!(
        ring.pick_card(1, 10),
        Err(PodConservationError::DuplicatePick { card_id: 10 })
    ));
    ring.pick_card(1, 20).expect("seat 1 picks 20");
    ring.pick_card(2, 30).expect("seat 2 picks 30");
    let dir = ring.rotate_packs();
    assert_eq!(dir, PassDirection::Left);
    assert_eq!(pass_target_seat_pure(0, 3, dir), 1);
    assert!(ring.is_conserved());
    assert!(matches!(
        ring.open_next_round(vec![vec![40], vec![50], vec![60]]),
        Err(PodConservationError::UnpickedCardsRemaining { remaining: 3 })
    ));
    ring.pick_card(0, 31).expect("seat 0 picks wheeled 31");
    ring.pick_card(1, 11).expect("seat 1 picks 11");
    ring.pick_card(2, 21).expect("seat 2 picks 21");
    ring.open_next_round(vec![vec![40], vec![50], vec![60]])
        .expect("open round 2");
    assert_eq!(ring.current_direction(), PassDirection::Right);
    assert!(ring.is_conserved());

    // Pure pick counter rejects unbalanced or empty-pack transitions.
    assert_eq!(step_draft_pick_pure(0, 5, 5), (0, 5, false));
    assert_eq!(step_draft_pick_pure(3, 1, 5), (3, 1, false));
    assert_eq!(step_draft_pick_pure(3, 2, 5), (2, 3, true));

    // SealedPoolGuard enforces min 40, unique IDs, and main+side conservation.
    let too_small: Vec<u32> = (0..(SEALED_MIN_DECK_SIZE as u32 - 1)).collect();
    assert!(matches!(
        SealedPoolGuard::new(too_small, vec![]),
        Err(PodConservationError::DeckBelowMinimum { .. })
    ));
    let mut main: Vec<u32> = (0..(SEALED_MIN_DECK_SIZE as u32)).collect();
    main[0] = 1;
    assert!(matches!(
        SealedPoolGuard::new(main, vec![]),
        Err(PodConservationError::DuplicateSealedCard { card_id: 1 })
    ));
    let valid_main: Vec<u32> = (0..(SEALED_MIN_DECK_SIZE as u32)).collect();
    let mut guard = SealedPoolGuard::new(valid_main, vec![100, 101]).expect("valid sealed");
    assert!(matches!(
        guard.move_to_side(0),
        Err(PodConservationError::DeckBelowMinimum { .. })
    ));
    guard.move_to_main(100).expect("move side -> main");
    guard.move_to_side(100).expect("move main -> side");
    assert_eq!(guard.maindeck_ids.len(), SEALED_MIN_DECK_SIZE);
    assert_eq!(guard.sideboard_ids.len(), 2);

    // Full 8-seat showcase is deterministic and conserves all opened cards.
    let rep_a = run_draft_sealed_showcase();
    let rep_b = run_draft_sealed_showcase();
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.seat_count, DEFAULT_DRAFT_SEATS);
}

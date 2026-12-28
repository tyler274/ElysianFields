//! Integration QA tests for `ef-draft-sealed-engine` covering pack generation
//! determinism, L-R-L pick/pass ring bounds, sealed pool legality, 40-card deck
//! construction invariants, and showcase report determinism.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_draft_sealed_engine::{
    BasicLandSuggestion, BoosterDraftEngine, CardPool, CollationPolicy, DEFAULT_DRAFT_SEATS,
    DEFAULT_PACK_SIZE, DEFAULT_POD_TOTAL_CARDS, DraftConfig, DraftEngineError, DraftRingGuard,
    PackGenerator, PassDirection, PodConservationError, SEALED_MIN_DECK_SIZE, SEALED_PACK_COUNT,
    SEALED_POOL_SIZE, SealedPoolGuard, build_recommended_sealed_deck, generate_sealed_pool,
    generate_standard_sealed_pool, pass_target_seat_pure, run_draft_sealed_showcase,
    run_draft_sealed_showcase_json, step_draft_pick_pure, validate_sealed_deck,
};

#[test]
fn pack_generation_is_deterministic_seed_sensitive_and_properly_collated() {
    let pool = CardPool::from_hsr_combined();
    let mut gen_a = PackGenerator::new(0x1234_5678, pool.clone(), CollationPolicy::Strict);
    let mut gen_b = PackGenerator::new(0x1234_5678, pool.clone(), CollationPolicy::Strict);
    let mut gen_c = PackGenerator::new(0x8765_4321, pool, CollationPolicy::Strict);

    let pack_a = gen_a.generate_pack(0, 0, 0).expect("pack a");
    let pack_b = gen_b.generate_pack(0, 0, 0).expect("pack b");
    let pack_c = gen_c.generate_pack(0, 0, 0).expect("pack c");

    assert_eq!(pack_a.len(), DEFAULT_PACK_SIZE);
    assert!(pack_a.verify_collation());
    assert_eq!(pack_a, pack_b);
    assert_ne!(pack_a.cards, pack_c.cards);

    let uids: BTreeSet<u64> = pack_a.cards.iter().map(|c| c.uid).collect();
    assert_eq!(uids.len(), DEFAULT_PACK_SIZE);
}

#[test]
fn draft_ring_bounds_lrl_pass_wrap_and_fail_closed_guards_hold() {
    // Pure wrap-around math across an 8-seat pod.
    assert_eq!(
        pass_target_seat_pure(0, DEFAULT_DRAFT_SEATS, PassDirection::Left),
        1
    );
    assert_eq!(
        pass_target_seat_pure(
            DEFAULT_DRAFT_SEATS - 1,
            DEFAULT_DRAFT_SEATS,
            PassDirection::Left
        ),
        0
    );
    assert_eq!(
        pass_target_seat_pure(0, DEFAULT_DRAFT_SEATS, PassDirection::Right),
        7
    );
    assert_eq!(
        pass_target_seat_pure(
            DEFAULT_DRAFT_SEATS - 1,
            DEFAULT_DRAFT_SEATS,
            PassDirection::Right
        ),
        6
    );
    let total_u32 = u32::try_from(DEFAULT_POD_TOTAL_CARDS).expect("fits in u32");
    assert!(!step_draft_pick_pure(0, total_u32, total_u32).2);
    assert!(!step_draft_pick_pure(10, 355, total_u32).2);

    // Full 8-seat draft conserves all 360 unique cards and builds 8 legal 40-card decks.
    let pool = CardPool::from_hsr_combined();
    let mut engine =
        BoosterDraftEngine::new(pool, DraftConfig::standard_8p(0xCAFE_BABE)).expect("draft engine");
    assert!(matches!(
        engine.seat_pool(DEFAULT_DRAFT_SEATS),
        Err(DraftEngineError::InvalidSeat { .. })
    ));
    let summary = engine.run_full_draft().expect("run full draft");
    assert_eq!(summary.seat_count, DEFAULT_DRAFT_SEATS);
    assert_eq!(
        summary.pass_directions,
        vec![
            PassDirection::Left,
            PassDirection::Right,
            PassDirection::Left
        ]
    );
    assert_eq!(summary.total_cards_drafted, DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(summary.pick_log_len, DEFAULT_POD_TOTAL_CARDS);

    let mut seen_uids = BTreeSet::new();
    for seat in 0..DEFAULT_DRAFT_SEATS {
        for card in engine.seat_pool(seat).expect("seat pool") {
            assert!(seen_uids.insert(card.uid), "duplicate uid {}", card.uid);
        }
        let build = engine.build_seat_deck(seat).expect("build deck");
        assert!(build.legality.mainboard_count >= SEALED_MIN_DECK_SIZE);
        assert!(build.legality.is_legal);
    }
    assert_eq!(seen_uids.len(), DEFAULT_POD_TOTAL_CARDS);

    // Guard rejects duplicate picks across seats.
    let packs: Vec<Vec<u32>> = (0..DEFAULT_DRAFT_SEATS)
        .map(|s| vec![(s as u32) * 10 + 1, (s as u32) * 10 + 2])
        .collect();
    let mut ring = DraftRingGuard::from_packs(0, packs).expect("ring");
    ring.pick_card(0, 1).expect("first pick");
    assert!(matches!(
        ring.pick_card(1, 1),
        Err(PodConservationError::DuplicatePick { card_id: 1 })
    ));
}

#[test]
fn sealed_pool_legality_deck_bounds_and_showcase_determinism_hold() {
    let pool = CardPool::from_hsr_combined();
    let catalog = pool.to_catalog_snapshot().expect("catalog");

    assert!(matches!(
        generate_sealed_pool(pool.clone(), 42, 0, CollationPolicy::Strict),
        Err(DraftEngineError::InvalidPackCount {
            expected: 1,
            actual: 0
        })
    ));

    let sealed_a = generate_standard_sealed_pool(pool.clone(), 0x5EED_0042).expect("sealed a");
    let sealed_b = generate_standard_sealed_pool(pool, 0x5EED_0042).expect("sealed b");
    assert_eq!(sealed_a.packs.len(), SEALED_PACK_COUNT);
    assert_eq!(sealed_a.len(), SEALED_POOL_SIZE);
    assert_eq!(sealed_a.unique_uid_count(), SEALED_POOL_SIZE);
    assert_eq!(sealed_a.cards, sealed_b.cards);

    // Too-small deck and foreign card UID both fail closed.
    let too_few: Vec<u64> = sealed_a.cards.iter().take(20).map(|c| c.uid).collect();
    assert!(matches!(
        validate_sealed_deck(
            &sealed_a,
            &too_few,
            BasicLandSuggestion::default(),
            &catalog
        ),
        Err(DraftEngineError::SealedDeckTooSmall {
            min: SEALED_MIN_DECK_SIZE,
            actual: 20
        })
    ));
    let mut foreign: Vec<u64> = sealed_a.cards.iter().take(39).map(|c| c.uid).collect();
    foreign.push(u64::MAX);
    assert!(matches!(
        validate_sealed_deck(&sealed_a, &foreign, BasicLandSuggestion::default(), &catalog),
        Err(DraftEngineError::CardNotInPool { card_uid }) if card_uid == u64::MAX
    ));

    // Duplicate UID fails closed.
    let mut dup: Vec<u64> = sealed_a.cards.iter().take(39).map(|c| c.uid).collect();
    dup.push(dup[0]);
    assert!(matches!(
        validate_sealed_deck(&sealed_a, &dup, BasicLandSuggestion::default(), &catalog),
        Err(DraftEngineError::DuplicateCardUid { .. })
    ));

    // Recommended deck is legal and meets the 40-card minimum.
    let build = build_recommended_sealed_deck(&sealed_a, &catalog).expect("recommended");
    assert!(build.legality.mainboard_count >= SEALED_MIN_DECK_SIZE);
    assert!(build.legality.is_legal);

    // SealedPoolGuard enforces conservation and rejects shrinking below 40.
    let guard = SealedPoolGuard::new((1..=40).collect(), (41..=90).collect()).expect("guard");
    assert!(guard.verify().is_ok());

    // Showcase report & JSON export are deterministic and pure ASCII.
    let report_a = run_draft_sealed_showcase();
    let report_b = run_draft_sealed_showcase();
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.duplicate_uid_count, 0);
    assert_eq!(report_a.unique_uid_count, DEFAULT_POD_TOTAL_CARDS);
    assert!(report_a.draft_all_seats_legal);
    assert!(report_a.sealed_deck_legal);
    assert!(report_a.hsr_planar_all_legal);
    assert!(run_draft_sealed_showcase_json().is_ascii());
}

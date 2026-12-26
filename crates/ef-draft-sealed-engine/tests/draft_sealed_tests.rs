//! Integration tests for `ef-draft-sealed-engine`.

use std::collections::BTreeSet;

use ef_draft_sealed_engine::{
    BasicLandSuggestion, BoosterDraftEngine, BotStrategy, CardPool, CollationPolicy, ColorMask,
    DEFAULT_DRAFT_SEATS, DEFAULT_PACK_SIZE, DEFAULT_PACKS_PER_SEAT, DEFAULT_PICKS_PER_SEAT,
    DEFAULT_POD_TOTAL_CARDS, DraftCardTemplate, DraftColor, DraftConfig, DraftEngineError,
    DraftPhase, DraftSealedReport, PACK_COMMON_SLOTS, PACK_LAND_WILDCARD_SLOTS,
    PACK_RARE_MYTHIC_SLOTS, PACK_UNCOMMON_SLOTS, PackGenerator, PassDirection, PoolSource,
    SEALED_MIN_DECK_SIZE, SEALED_PACK_COUNT, SEALED_POOL_SIZE, STANDARD_PACK_SIZE,
    SeatSignalTracker, build_recommended_sealed_deck, generate_sealed_pool,
    generate_standard_sealed_pool, run_draft_sealed_showcase, run_draft_sealed_showcase_json,
    suggest_basic_lands, validate_sealed_deck,
};
use ef_hsr_planar_expansion::ExpansionSetCode;
use ef_hsr_sets::CardRarity;
use ef_mtg_deckbuilder::DeckFormat;

fn full_test_pool() -> CardPool {
    CardPool::from_hsr_combined()
}

#[test]
fn booster_pack_collation_invariants_hold_for_hsr_and_mtg_pools() {
    let pools = [
        CardPool::from_hsr_full_catalog(),
        CardPool::from_hsr_planar_expansion(),
        CardPool::from_hsr_combined(),
        CardPool::from_mtg_archetypes(),
        CardPool::from_combined_hsr_and_mtg(),
    ];

    for (idx, pool) in pools.into_iter().enumerate() {
        let mut generator =
            PackGenerator::new(1000 + idx as u64, pool, CollationPolicy::FallbackFromPool);
        for pack_id in 0..8 {
            let pack = generator
                .generate_pack(pack_id, pack_id / 4, pack_id % 4)
                .expect("pack generation should succeed");
            assert_eq!(pack.len(), STANDARD_PACK_SIZE);
            assert_eq!(pack.rare_mythic_count(), PACK_RARE_MYTHIC_SLOTS);
            assert_eq!(pack.uncommon_count(), PACK_UNCOMMON_SLOTS);
            assert_eq!(pack.common_count(), PACK_COMMON_SLOTS);
            assert_eq!(pack.land_wildcard_count(), PACK_LAND_WILDCARD_SLOTS);
            assert!(pack.verify_collation(), "pack failed collation invariant");
        }
    }
}

#[test]
fn strict_collation_succeeds_on_combined_cube_and_fails_on_tiny_pool() {
    let combined = CardPool::from_combined_hsr_and_mtg();
    let mut strict_gen = PackGenerator::new(77, combined, CollationPolicy::Strict);
    for i in 0..10 {
        let pack = strict_gen
            .generate_pack(i, 0, i)
            .expect("combined cube must satisfy strict collation");
        assert!(pack.verify_collation());
    }

    let tiny = CardPool::from_templates(
        "Tiny",
        PoolSource::Custom {
            label: "Tiny".to_owned(),
        },
        vec![DraftCardTemplate::basic_land(DraftColor::White)],
    )
    .expect("tiny pool should build");
    let mut failing_gen = PackGenerator::new(77, tiny, CollationPolicy::Strict);
    let err = failing_gen
        .generate_pack(0, 0, 0)
        .expect_err("strict collation must reject missing rare slot");
    assert!(matches!(
        err,
        DraftEngineError::MissingRaritySlot {
            rarity: CardRarity::Rare,
            ..
        }
    ));
}

#[test]
fn common_slot_color_balance_covers_multiple_colors() {
    let pool = full_test_pool();
    let mut generator = PackGenerator::new(4242, pool, CollationPolicy::FallbackFromPool);
    for i in 0..6 {
        let pack = generator.generate_pack(i, 0, i).expect("pack");
        let dist = pack.color_distribution();
        assert!(
            dist.len() >= 4,
            "pack {i} should span at least 4 colors, got {dist:?}"
        );
    }
}

#[test]
fn full_8p_360_card_draft_completes_with_exact_conservation_and_zero_duplicate_uids() {
    let pool = full_test_pool();
    let mut engine =
        BoosterDraftEngine::new(pool, DraftConfig::standard_8p(9001)).expect("engine init");
    assert_eq!(engine.total_cards_dealt(), DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(engine.remaining_pack_cards(), DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(engine.drafted_card_count(), 0);

    let summary = engine.run_full_draft().expect("run full draft");
    assert_eq!(engine.phase(), DraftPhase::Complete);
    assert_eq!(summary.seat_count, DEFAULT_DRAFT_SEATS);
    assert_eq!(summary.packs_per_seat, DEFAULT_PACKS_PER_SEAT);
    assert_eq!(summary.pack_size, DEFAULT_PACK_SIZE);
    assert_eq!(summary.total_cards_drafted, DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(summary.pick_log_len, DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(summary.unique_uid_count, DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(engine.remaining_pack_cards(), 0);
    assert_eq!(engine.drafted_card_count(), DEFAULT_POD_TOTAL_CARDS);

    let mut all_uids = BTreeSet::new();
    for seat in 0..DEFAULT_DRAFT_SEATS {
        let seat_pool = engine.seat_pool(seat).expect("seat pool");
        assert_eq!(seat_pool.len(), DEFAULT_PICKS_PER_SEAT);
        for card in seat_pool {
            assert!(
                all_uids.insert(card.uid),
                "duplicate uid {} in seat {seat}",
                card.uid
            );
        }
    }
    assert_eq!(all_uids.len(), DEFAULT_POD_TOTAL_CARDS);
}

#[test]
fn pass_directions_alternate_left_right_left_and_packs_move_correctly() {
    let pool = full_test_pool();
    let mut engine =
        BoosterDraftEngine::new(pool, DraftConfig::standard_8p(1234)).expect("engine init");

    assert_eq!(engine.current_round(), 0);
    assert_eq!(engine.pass_direction(), PassDirection::Left);
    let round0_pack_ids: Vec<usize> = (0..8)
        .map(|s| engine.current_pack_for(s).expect("pack").pack_id)
        .collect();

    // After 1 pick passing Left, seat (s + 1) % 8 holds seat s's pack.
    let _ = engine.step_all_bots().expect("pick 0");
    let after_left: Vec<usize> = (0..8)
        .map(|s| engine.current_pack_for(s).expect("pack").pack_id)
        .collect();
    for s in 0..8 {
        assert_eq!(after_left[(s + 1) % 8], round0_pack_ids[s]);
    }

    // Complete round 0.
    for _ in 1..15 {
        let _ = engine.step_all_bots().expect("round 0 step");
    }

    // Round 1 must pass Right.
    assert_eq!(engine.current_round(), 1);
    assert_eq!(engine.pass_direction(), PassDirection::Right);
    let round1_pack_ids: Vec<usize> = (0..8)
        .map(|s| engine.current_pack_for(s).expect("pack").pack_id)
        .collect();

    let _ = engine.step_all_bots().expect("round 1 pick 0");
    let after_right: Vec<usize> = (0..8)
        .map(|s| engine.current_pack_for(s).expect("pack").pack_id)
        .collect();
    for s in 0..8 {
        assert_eq!(after_right[(s + 7) % 8], round1_pack_ids[s]);
    }

    // Complete round 1.
    for _ in 1..15 {
        let _ = engine.step_all_bots().expect("round 1 step");
    }

    // Round 2 must pass Left again.
    assert_eq!(engine.current_round(), 2);
    assert_eq!(engine.pass_direction(), PassDirection::Left);
    let summary = engine.run_full_draft().expect("finish draft");
    assert_eq!(
        summary.pass_directions,
        vec![
            PassDirection::Left,
            PassDirection::Right,
            PassDirection::Left
        ]
    );
}

#[test]
fn wheeled_cards_are_tracked_when_packs_return_to_origin_seat() {
    let pool = full_test_pool();
    let mut engine =
        BoosterDraftEngine::new(pool, DraftConfig::standard_8p(31415)).expect("engine init");
    let summary = engine.run_full_draft().expect("run draft");

    // In 8p x 3 x 15, packs return on pick_in_round >= 8 (7 remaining cards per pack, 24 packs).
    assert!(
        summary.wheeled_card_count > 0,
        "expected wheeled cards across 3 rounds"
    );
    for event in engine.wheel_events() {
        assert!(event.returned_at_pick >= DEFAULT_DRAFT_SEATS);
        let seat_state = engine.seat_state(event.seat).expect("seat state");
        assert!(seat_state.wheeled_card_uids.contains(&event.card_uid));
    }

    let log_wheeled_count = engine.pick_log().iter().filter(|p| p.was_wheeled).count();
    assert_eq!(log_wheeled_count, engine.wheel_events().len());
}

#[test]
fn interactive_human_pick_and_timer_timeout_work_cleanly() {
    let pool = full_test_pool();
    let mut engine =
        BoosterDraftEngine::new(pool, DraftConfig::standard_8p(555)).expect("engine init");

    assert!(!engine.tick_timer(20));
    assert_eq!(engine.pick_timer().seconds_remaining, 25);
    assert!(engine.tick_timer(30));
    assert!(engine.pick_timer().timed_out);

    let first_uid = engine.current_pack_for(0).expect("seat 0 pack").cards[0].uid;
    let pick = engine
        .submit_pick(0, first_uid)
        .expect("human pick should succeed");
    assert!(!pick.was_auto_pick);
    assert_eq!(pick.card_uid, first_uid);

    // Reject duplicate pick in same synchronized step.
    let dup = engine.submit_pick(0, first_uid);
    assert!(matches!(
        dup,
        Err(DraftEngineError::SeatAlreadyPicked { seat: 0 })
    ));

    // Reject unknown UID for seat 1.
    let bad = engine.submit_pick(1, 999_999);
    assert!(matches!(
        bad,
        Err(DraftEngineError::CardUidNotInPack { seat: 1, .. })
    ));

    // Bots complete remaining seats; timer resets after synchronized step.
    let rest = engine
        .auto_pick_remaining_seats()
        .expect("remaining bot picks");
    assert_eq!(rest.len(), 7);
    assert!(!engine.pick_timer().timed_out);
    assert_eq!(
        engine.pick_timer().seconds_remaining,
        engine.pick_timer().limit_seconds
    );
    assert_eq!(engine.pick_in_round(), 1);
}

#[test]
fn card_conservation_invariant_holds_at_every_pick_step() {
    let pool = full_test_pool();
    let mut engine =
        BoosterDraftEngine::new(pool, DraftConfig::standard_8p(8080)).expect("engine init");

    let mut step = 0usize;
    while engine.phase() == DraftPhase::WaitingForPicks {
        let _ = engine.step_all_bots().expect("step");
        step += 1;
        let drafted = engine.drafted_card_count();
        let remaining = engine.remaining_pack_cards();
        assert_eq!(drafted, step * DEFAULT_DRAFT_SEATS);
        assert_eq!(
            drafted + remaining,
            DEFAULT_POD_TOTAL_CARDS,
            "conservation violated at step {step}"
        );
    }
    assert_eq!(step, DEFAULT_PICKS_PER_SEAT);
}

#[test]
fn signal_tracker_detects_open_colors_from_passed_rares() {
    let pool = full_test_pool();
    let mut generator = PackGenerator::new(2025, pool, CollationPolicy::FallbackFromPool);
    let mut tracker = SeatSignalTracker::default();

    let mut expected_color_hits = 0usize;
    for pack_id in 0..4 {
        let pack = generator.generate_pack(pack_id, 0, pack_id).expect("pack");
        tracker.observe_pack(&pack, pack_id + 1);
        expected_color_hits += pack.cards.len();
    }

    assert!(expected_color_hits > 0);
    assert_eq!(tracker.packs_observed, 4);
    assert!(tracker.passed_rare_signals >= 4);
    let open = tracker.top_open_colors();
    assert_eq!(open.len(), 2);
    assert!(
        tracker.card_signal_score(ColorMask::from_color(open[0]))
            >= tracker.card_signal_score(ColorMask::from_color(open[1]))
    );
}

#[test]
fn hate_draft_bot_strategy_triggers_on_off_color_bombs_in_later_rounds() {
    let pool = full_test_pool();
    let mut config = DraftConfig::standard_8p(77_777);
    config.bot_strategies = vec![BotStrategy::HateDrafter; 8];
    let mut engine = BoosterDraftEngine::new(pool, config).expect("engine init");
    let summary = engine.run_full_draft().expect("run draft");

    let hate_picks: Vec<_> = engine
        .pick_log()
        .iter()
        .filter(|p| p.was_hate_draft)
        .collect();
    assert_eq!(hate_picks.len(), summary.hate_draft_count);
    assert!(
        summary.hate_draft_count > 0,
        "hate drafters should pick at least one off-color bomb in packs 2-3"
    );
    assert!(
        hate_picks
            .iter()
            .all(|p| p.round >= 1 && p.pick_in_round <= 3)
    );
}

#[test]
fn draft_seat_deck_exports_legal_40_card_limited_decks_for_all_8_seats() {
    let pool = full_test_pool();
    let mut engine =
        BoosterDraftEngine::new(pool, DraftConfig::standard_8p(2468)).expect("engine init");
    let _ = engine.run_full_draft().expect("run draft");

    for seat in 0..DEFAULT_DRAFT_SEATS {
        let build = engine.build_seat_deck(seat).expect("build seat deck");
        assert!(
            build.legality.is_legal,
            "seat {seat} illegal: {:?}",
            build.legality.issues
        );
        assert_eq!(build.legality.format, DeckFormat::Limited40);
        assert!(build.legality.mainboard_count >= SEALED_MIN_DECK_SIZE);
        assert!(build.exported_text.contains("Deck"));
        assert!(build.analytics.total_cards >= SEALED_MIN_DECK_SIZE);
    }
}

#[test]
fn sealed_6_pack_90_card_pool_and_recommended_deck_are_legal() {
    let pool = full_test_pool();
    let catalog = pool.to_catalog_snapshot().expect("catalog");
    let sealed = generate_standard_sealed_pool(pool, 98765).expect("sealed pool");

    assert_eq!(sealed.packs.len(), SEALED_PACK_COUNT);
    assert_eq!(sealed.len(), SEALED_POOL_SIZE);
    assert_eq!(sealed.unique_uid_count(), SEALED_POOL_SIZE);
    for pack in &sealed.packs {
        assert!(pack.verify_collation());
    }

    let build = build_recommended_sealed_deck(&sealed, &catalog).expect("recommended build");
    assert!(
        build.legality.is_legal,
        "issues: {:?}",
        build.legality.issues
    );
    assert!(build.legality.mainboard_count >= SEALED_MIN_DECK_SIZE);
    assert_eq!(
        build.nonland_count + build.nonbasic_land_count + build.basic_land_count,
        build.legality.mainboard_count
    );
    assert_eq!(
        build.nonland_count + build.nonbasic_land_count + build.sideboard_count,
        SEALED_POOL_SIZE
    );
    assert!(build.suggested_basics.total() > 0);
}

#[test]
fn validate_sealed_deck_enforces_40_card_min_and_rejects_bad_or_duplicate_uids() {
    let pool = full_test_pool();
    let catalog = pool.to_catalog_snapshot().expect("catalog");
    let sealed = generate_standard_sealed_pool(pool, 1111).expect("sealed pool");

    let too_few: Vec<u64> = sealed.cards.iter().take(20).map(|c| c.uid).collect();
    let err = validate_sealed_deck(&sealed, &too_few, BasicLandSuggestion::default(), &catalog)
        .expect_err("under 40 must fail");
    assert!(matches!(
        err,
        DraftEngineError::SealedDeckTooSmall {
            min: 40,
            actual: 20
        }
    ));

    let dup_uid = sealed.cards[0].uid;
    let err_dup = validate_sealed_deck(
        &sealed,
        &[dup_uid, dup_uid],
        BasicLandSuggestion::default(),
        &catalog,
    )
    .expect_err("duplicate uid must fail");
    assert!(matches!(err_dup, DraftEngineError::DuplicateCardUid { .. }));

    let err_missing = validate_sealed_deck(
        &sealed,
        &[999_999],
        BasicLandSuggestion::default(),
        &catalog,
    )
    .expect_err("missing uid must fail");
    assert!(matches!(
        err_missing,
        DraftEngineError::CardNotInPool { .. }
    ));

    let valid_uids: Vec<u64> = sealed.cards.iter().take(23).map(|c| c.uid).collect();
    let tpl_refs: Vec<_> = sealed.cards.iter().take(23).map(|c| &c.template).collect();
    let basics = suggest_basic_lands(&tpl_refs, SEALED_MIN_DECK_SIZE);
    assert_eq!(basics.total(), 17);

    let ok = validate_sealed_deck(&sealed, &valid_uids, basics, &catalog).expect("valid build");
    assert!(ok.legality.is_legal, "issues: {:?}", ok.legality.issues);
    assert_eq!(ok.legality.mainboard_count, 40);
}

#[test]
fn hsr_planar_expansion_and_individual_sets_draft_cleanly() {
    let expansion_pool = CardPool::from_hsr_planar_expansion();
    let mut engine = BoosterDraftEngine::new(expansion_pool, DraftConfig::standard_8p(4444))
        .expect("expansion draft init");
    let summary = engine.run_full_draft().expect("expansion draft");
    assert_eq!(summary.total_cards_drafted, DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(summary.unique_uid_count, DEFAULT_POD_TOTAL_CARDS);
    for seat in 0..DEFAULT_DRAFT_SEATS {
        let build = engine.build_seat_deck(seat).expect("build");
        assert!(build.legality.is_legal);
    }

    for set_code in ExpansionSetCode::ALL {
        let single_pool = CardPool::from_hsr_expansion_set(set_code);
        let sealed = generate_sealed_pool(single_pool, 333, 6, CollationPolicy::FallbackFromPool)
            .expect("single planar set sealed");
        assert_eq!(sealed.len(), SEALED_POOL_SIZE);
    }
}

#[test]
fn identical_seeds_produce_bit_for_bit_identical_drafts_and_different_seeds_diverge() {
    let run = |seed: u64| {
        let mut engine = BoosterDraftEngine::new(full_test_pool(), DraftConfig::standard_8p(seed))
            .expect("engine");
        let _ = engine.run_full_draft().expect("run");
        engine
            .pick_log()
            .iter()
            .map(|p| (p.seat, p.card_uid, p.card_id.clone(), p.was_wheeled))
            .collect::<Vec<_>>()
    };

    let a = run(20261226);
    let b = run(20261226);
    let c = run(20261227);

    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn showcase_report_and_json_round_trip_are_deterministic_and_complete() {
    let report_a = run_draft_sealed_showcase();
    let report_b = run_draft_sealed_showcase();
    assert_eq!(report_a, report_b);

    assert_eq!(report_a.total_pod_cards, DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(report_a.draft_pick_count, DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(report_a.unique_uid_count, DEFAULT_POD_TOTAL_CARDS);
    assert_eq!(report_a.duplicate_uid_count, 0);
    assert!(report_a.draft_all_seats_legal);
    assert_eq!(report_a.draft_deck_sizes.len(), DEFAULT_DRAFT_SEATS);
    assert!(report_a.draft_deck_sizes.iter().all(|&sz| sz >= 40));
    assert_eq!(report_a.sealed_pack_count, SEALED_PACK_COUNT);
    assert_eq!(report_a.sealed_pool_size, SEALED_POOL_SIZE);
    assert!(report_a.sealed_deck_size >= SEALED_MIN_DECK_SIZE);
    assert!(report_a.sealed_deck_legal);
    assert_eq!(report_a.hsr_planar_draft_cards, DEFAULT_POD_TOTAL_CARDS);
    assert!(report_a.hsr_planar_all_legal);
    assert_eq!(report_a.mtg_archetype_pack_cards, STANDARD_PACK_SIZE);
    assert_eq!(
        report_a.pass_directions,
        vec![
            PassDirection::Left,
            PassDirection::Right,
            PassDirection::Left
        ]
    );

    let json = run_draft_sealed_showcase_json();
    let decoded: DraftSealedReport = serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(decoded, report_a);
}

#[test]
fn suggest_basic_lands_handles_colorless_and_weighted_pip_distributions() {
    let mut white_heavy = DraftCardTemplate::basic_land(DraftColor::White);
    white_heavy.is_land = false;
    white_heavy.is_basic_land = false;
    white_heavy.color_mask = ColorMask::from_color(DraftColor::White);
    white_heavy.color_pips.insert(DraftColor::White, 3);

    let mut blue_light = DraftCardTemplate::basic_land(DraftColor::Blue);
    blue_light.is_land = false;
    blue_light.is_basic_land = false;
    blue_light.color_mask = ColorMask::from_color(DraftColor::Blue);
    blue_light.color_pips.insert(DraftColor::Blue, 1);

    let weighted = suggest_basic_lands(&[&white_heavy, &blue_light], 18);
    assert_eq!(weighted.total(), 16);
    assert_eq!(weighted.plains, 12);
    assert_eq!(weighted.island, 4);

    let colorless = DraftCardTemplate {
        color_mask: ColorMask::EMPTY,
        ..white_heavy
    };
    let mut c_only = colorless;
    c_only.color_pips.clear();
    let even = suggest_basic_lands(&[&c_only], 11);
    assert_eq!(even.total(), 10);
    assert_eq!(even.plains, 2);
    assert_eq!(even.island, 2);
    assert_eq!(even.swamp, 2);
    assert_eq!(even.mountain, 2);
    assert_eq!(even.forest, 2);
}

#[test]
fn invalid_configs_and_sealed_pack_count_zero_return_typed_errors() {
    let pool = full_test_pool();
    let mut bad_seats = DraftConfig::standard_8p(1);
    bad_seats.seat_count = 0;
    assert!(matches!(
        BoosterDraftEngine::new(pool.clone(), bad_seats),
        Err(DraftEngineError::InvalidConfig { .. })
    ));

    let mut bad_pack = DraftConfig::standard_8p(1);
    bad_pack.pack_size = 12;
    assert!(matches!(
        BoosterDraftEngine::new(pool.clone(), bad_pack),
        Err(DraftEngineError::InvalidConfig { .. })
    ));

    assert!(matches!(
        generate_sealed_pool(pool, 1, 0, CollationPolicy::FallbackFromPool),
        Err(DraftEngineError::InvalidPackCount {
            expected: 1,
            actual: 0
        })
    ));
}

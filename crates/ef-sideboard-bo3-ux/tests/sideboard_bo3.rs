use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::{
    Bo3Phase, Bo3SideboardController, CardMeta, CardType, CompanionKind, CompanionViolation,
    DeckPool, GameOutcomeKind, LegalityConfig, LegalityIssue, PlayDrawChoice, SIDEBOARD_TIMER_MS,
    SeatId, SideboardError, SideboardEvent, check_companion, find_duplicate_mana_symbol, fnv1a_64,
    parse_mana_symbols, showcase_sideboard_bo3_ux, showcase_sideboard_bo3_ux_json, validate_deck,
};

fn base_catalog() -> BTreeMap<String, CardMeta> {
    let cards = vec![
        CardMeta::basic_land("Plains"),
        CardMeta::basic_land("Island"),
        CardMeta::basic_land("Swamp"),
        CardMeta::basic_land("Mountain"),
        CardMeta::basic_land("Forest"),
        CardMeta::land("Field of Ruin", true),
        CardMeta::land("Dark Depths", false),
        CardMeta::spell("Lightning Bolt", "{R}", 1, vec![CardType::Instant], vec![]),
        CardMeta::spell("Counterspell", "{U}{U}", 2, vec![CardType::Instant], vec![]),
        CardMeta::spell("Negate", "{1}{U}", 2, vec![CardType::Instant], vec![]),
        CardMeta::spell("Fatal Push", "{B}", 1, vec![CardType::Instant], vec![]),
        CardMeta::spell(
            "Wrath of God",
            "{2}{W}{W}",
            4,
            vec![CardType::Sorcery],
            vec![],
        ),
        CardMeta::spell(
            "Murderous Cut",
            "{4}{B}",
            5,
            vec![CardType::Instant],
            vec![],
        ),
        CardMeta::spell(
            "Grizzly Bears",
            "{1}{G}",
            2,
            vec![CardType::Creature],
            vec!["Bear"],
        ),
        CardMeta::spell(
            "Savannah Lions",
            "{W}",
            1,
            vec![CardType::Creature],
            vec!["Cat"],
        ),
        CardMeta::spell(
            "Solitude",
            "{3}{W}{W}",
            5,
            vec![CardType::Creature],
            vec!["Elemental", "Incarnation"],
        ),
        CardMeta::spell(
            "Rotting Regisaur",
            "{2}{B}",
            3,
            vec![CardType::Creature],
            vec!["Zombie", "Dinosaur"],
        ),
        CardMeta::spell(
            "Ragavan, Nimble Pilferer",
            "{R}",
            1,
            vec![CardType::Creature],
            vec!["Monkey", "Pirate"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Sheoldred, the Apocalypse",
            "{2}{B}{B}",
            4,
            vec![CardType::Creature],
            vec!["Phyrexian", "Praetor"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Relentless Rats",
            "{1}{B}{B}",
            3,
            vec![CardType::Creature],
            vec!["Rat"],
        )
        .with_allow_any_number(),
        CardMeta::spell(
            "Mishra's Bauble",
            "{0}",
            0,
            vec![CardType::Artifact],
            vec![],
        )
        .with_activated_ability(),
        CardMeta::spell(
            "Soul-Guide Lantern",
            "{1}",
            1,
            vec![CardType::Artifact],
            vec![],
        )
        .with_activated_ability(),
        CardMeta::spell("Aether Vial", "{1}", 1, vec![CardType::Artifact], vec![])
            .with_activated_ability(),
        CardMeta::spell(
            "Walking Ballista",
            "{X}{X}",
            0,
            vec![CardType::Artifact, CardType::Creature],
            vec!["Construct"],
        )
        .with_activated_ability(),
        CardMeta::spell(
            "Lurrus of the Dream-Den",
            "{1}{W/B}{W/B}",
            3,
            vec![CardType::Creature],
            vec!["Cat", "Nightmare"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Keruga, the Macrosage",
            "{3}{G/U}{G/U}",
            5,
            vec![CardType::Creature],
            vec!["Hippo", "Dinosaur"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Jegantha, the Wellspring",
            "{4}{R/G}",
            5,
            vec![CardType::Creature],
            vec!["Elemental", "Elk"],
        )
        .with_legendary()
        .with_activated_ability(),
        CardMeta::spell(
            "Yorion, Sky Nomad",
            "{3}{W/U}{W/U}",
            5,
            vec![CardType::Creature],
            vec!["Bird", "Serpent"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Zirda, the Dawnwaker",
            "{1}{R/W}{R/W}",
            3,
            vec![CardType::Creature],
            vec!["Elemental", "Fox"],
        )
        .with_legendary()
        .with_activated_ability(),
        CardMeta::spell(
            "Kaheera, the Orphanguard",
            "{1}{G/W}{G/W}",
            3,
            vec![CardType::Creature],
            vec!["Cat", "Beast"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Obosh, the Preypiercer",
            "{3}{B/R}{B/R}",
            5,
            vec![CardType::Creature],
            vec!["Hellion", "Horror"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Gyruda, Doom of Depths",
            "{4}{U/B}{U/B}",
            6,
            vec![CardType::Creature],
            vec!["Demon", "Kraken"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Lutri, the Spellchaser",
            "{1}{U/R}{U/R}",
            3,
            vec![CardType::Creature],
            vec!["Elemental", "Otter"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Umori, the Collector",
            "{2}{B/G}{B/G}",
            4,
            vec![CardType::Creature],
            vec!["Ooze"],
        )
        .with_legendary(),
        CardMeta::spell(
            "Hybrid Test Card",
            "{G/W}{G}",
            2,
            vec![CardType::Creature],
            vec!["Cat"],
        ),
        CardMeta::spell(
            "Duplicate Hybrid",
            "{G/W}{G/W}",
            2,
            vec![CardType::Creature],
            vec!["Cat"],
        ),
    ];
    cards.into_iter().map(|c| (c.name.clone(), c)).collect()
}

fn simple_60_deck() -> DeckPool {
    let mut main = BTreeMap::new();
    let _ = main.insert("Island".to_owned(), 24);
    let _ = main.insert("Mountain".to_owned(), 20);
    let _ = main.insert("Lightning Bolt".to_owned(), 4);
    let _ = main.insert("Fatal Push".to_owned(), 4);
    let _ = main.insert("Negate".to_owned(), 4);
    let _ = main.insert("Savannah Lions".to_owned(), 4);

    let mut side = BTreeMap::new();
    let _ = side.insert("Soul-Guide Lantern".to_owned(), 4);
    let _ = side.insert("Counterspell".to_owned(), 4);
    let _ = side.insert("Lurrus of the Dream-Den".to_owned(), 1);
    let _ = side.insert("Kaheera, the Orphanguard".to_owned(), 1);
    let _ = side.insert("Mishra's Bauble".to_owned(), 2);

    DeckPool::new(main, side, None)
}

fn advance_to_game2_sideboarding(ctrl: &mut Bo3SideboardController, winner: SeatId) {
    let chooser = match ctrl.phase {
        Bo3Phase::PlayDrawChoice { chooser, .. } => chooser,
        other => panic!("expected PlayDrawChoice, got {other:?}"),
    };
    let _ = ctrl
        .choose_play_or_draw(chooser, PlayDrawChoice::Play)
        .expect("game 1 play/draw");
    let _ = ctrl
        .record_game_result(GameOutcomeKind::Win { winner }, 6, "Combat")
        .expect("record game 1");
}

#[test]
fn initial_state_requests_game1_play_draw() {
    let ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    assert_eq!(
        ctrl.phase,
        Bo3Phase::PlayDrawChoice {
            upcoming_game: 1,
            chooser: SeatId::SeatA,
        }
    );
    assert_eq!(ctrl.timer_remaining_ms, SIDEBOARD_TIMER_MS);
    assert_eq!(ctrl.formatted_timer(), "02:00");
}

#[test]
fn play_draw_rejects_wrong_seat() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    let err = ctrl
        .choose_play_or_draw(SeatId::SeatB, PlayDrawChoice::Play)
        .unwrap_err();
    assert_eq!(
        err,
        SideboardError::NotPlayDrawChooser {
            actual: SeatId::SeatB,
            expected: SeatId::SeatA,
        }
    );
}

#[test]
fn play_and_draw_assign_correct_starting_player() {
    let mut ctrl_play = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    let _ = ctrl_play
        .choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Play)
        .unwrap();
    assert_eq!(
        ctrl_play.phase,
        Bo3Phase::ReadyToPlayGame {
            game_number: 1,
            starting_player: SeatId::SeatA,
        }
    );

    let mut ctrl_draw = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    let _ = ctrl_draw
        .choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Draw)
        .unwrap();
    assert_eq!(
        ctrl_draw.phase,
        Bo3Phase::ReadyToPlayGame {
            game_number: 1,
            starting_player: SeatId::SeatB,
        }
    );
}

#[test]
fn game1_win_opens_game2_sideboarding_with_fresh_timer() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);
    assert_eq!(ctrl.phase, Bo3Phase::Sideboarding { upcoming_game: 2 });
    assert_eq!(ctrl.wins_seat_a, 1);
    assert_eq!(ctrl.wins_seat_b, 0);
    assert_eq!(ctrl.timer_remaining_ms, SIDEBOARD_TIMER_MS);
}

#[test]
fn swap_in_and_swap_out_conserve_multiset() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatB);

    let _ = ctrl.swap_out(SeatId::SeatA, "Lightning Bolt", 2).unwrap();
    let _ = ctrl
        .swap_in(SeatId::SeatA, "Soul-Guide Lantern", 2)
        .unwrap();

    let state = ctrl.seat(SeatId::SeatA);
    assert_eq!(state.current.mainboard_count(), 60);
    assert_eq!(state.current.sideboard_count(), 12);
    assert_eq!(state.current.mainboard.get("Lightning Bolt"), Some(&2));
    assert_eq!(state.current.sideboard.get("Lightning Bolt"), Some(&2));
    assert_eq!(state.current.mainboard.get("Soul-Guide Lantern"), Some(&2));
    assert_eq!(state.current.sideboard.get("Soul-Guide Lantern"), Some(&2));
    assert!(ctrl.check_legality(SeatId::SeatA).is_legal);
}

#[test]
fn swap_pair_is_atomic_on_error() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);
    let before = ctrl.seat(SeatId::SeatA).current.clone();

    let err = ctrl
        .swap_pair(SeatId::SeatA, "Lightning Bolt", "Soul-Guide Lantern", 5)
        .unwrap_err();
    assert!(matches!(err, SideboardError::InsufficientCopies { .. }));
    assert_eq!(ctrl.seat(SeatId::SeatA).current, before);
}

#[test]
fn swap_validation_rejects_bad_inputs() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);

    assert_eq!(
        ctrl.swap_in(SeatId::SeatA, "Soul-Guide Lantern", 0)
            .unwrap_err(),
        SideboardError::ZeroSwapCount
    );
    assert_eq!(
        ctrl.swap_in(SeatId::SeatA, "   ", 1).unwrap_err(),
        SideboardError::EmptyCardName
    );
    assert_eq!(
        ctrl.swap_out(SeatId::SeatA, "Nonexistent Card", 1)
            .unwrap_err(),
        SideboardError::UnknownCard("Nonexistent Card".to_owned())
    );
    assert_eq!(
        ctrl.swap_pair(SeatId::SeatA, "Lightning Bolt", "Lightning Bolt", 1)
            .unwrap_err(),
        SideboardError::IdenticalSwapPair("Lightning Bolt".to_owned())
    );
}

#[test]
fn undo_reverses_all_operation_kinds_including_reset() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);

    let orig = ctrl.seat(SeatId::SeatA).current.clone();
    let _ = ctrl.swap_out(SeatId::SeatA, "Negate", 2).unwrap();
    let _ = ctrl.swap_in(SeatId::SeatA, "Counterspell", 2).unwrap();
    let _ = ctrl
        .swap_pair(SeatId::SeatA, "Lightning Bolt", "Soul-Guide Lantern", 1)
        .unwrap();
    let _ = ctrl
        .set_companion(SeatId::SeatA, Some("Lurrus of the Dream-Den"))
        .unwrap();
    let edited = ctrl.seat(SeatId::SeatA).current.clone();

    let _ = ctrl.reset_to_registered(SeatId::SeatA).unwrap();
    assert_eq!(ctrl.seat(SeatId::SeatA).current, orig);
    assert!(ctrl.verify_revert_to_game1(SeatId::SeatA).is_exact_match);

    // Undo reset restores prior edits.
    let _ = ctrl.undo(SeatId::SeatA).unwrap();
    assert_eq!(ctrl.seat(SeatId::SeatA).current, edited);

    // Undo companion, pair, swap_in, swap_out.
    let _ = ctrl.undo(SeatId::SeatA).unwrap();
    let _ = ctrl.undo(SeatId::SeatA).unwrap();
    let _ = ctrl.undo(SeatId::SeatA).unwrap();
    let _ = ctrl.undo(SeatId::SeatA).unwrap();
    assert_eq!(ctrl.seat(SeatId::SeatA).current, orig);
    assert_eq!(
        ctrl.undo(SeatId::SeatA).unwrap_err(),
        SideboardError::NothingToUndo(SeatId::SeatA)
    );
}

#[test]
fn verify_revert_to_game1_reports_exact_deltas() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);

    let _ = ctrl
        .swap_pair(SeatId::SeatA, "Fatal Push", "Soul-Guide Lantern", 3)
        .unwrap();
    let _ = ctrl
        .set_companion(SeatId::SeatA, Some("Lurrus of the Dream-Den"))
        .unwrap();

    let diff = ctrl.verify_revert_to_game1(SeatId::SeatA);
    assert!(!diff.is_exact_match);
    assert_eq!(diff.mainboard_deltas.len(), 2);
    assert_eq!(diff.sideboard_deltas.len(), 2);
    assert_eq!(
        diff.companion_change,
        Some((None, Some("Lurrus of the Dream-Den".to_owned())))
    );
}

#[test]
fn editing_blocked_outside_sideboarding_and_after_submit() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    assert!(matches!(
        ctrl.swap_in(SeatId::SeatA, "Soul-Guide Lantern", 1),
        Err(SideboardError::NotSideboardingPhase(_))
    ));

    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);
    let _ = ctrl.submit(SeatId::SeatA).unwrap();
    assert_eq!(
        ctrl.swap_in(SeatId::SeatA, "Soul-Guide Lantern", 1)
            .unwrap_err(),
        SideboardError::SeatAlreadySubmitted(SeatId::SeatA)
    );
    assert_eq!(
        ctrl.submit(SeatId::SeatA).unwrap_err(),
        SideboardError::SeatAlreadySubmitted(SeatId::SeatA)
    );
}

#[test]
fn legality_checks_main_min_and_side_max() {
    let catalog = base_catalog();
    let reg = simple_60_deck();

    let mut small = reg.clone();
    let _ = small.mainboard.insert("Island".to_owned(), 20);
    let _ = small.sideboard.insert("Island".to_owned(), 4);
    let report = validate_deck(&reg, &small, &catalog, LegalityConfig::default());
    assert!(!report.is_legal);
    assert!(report.issues.iter().any(|i| matches!(
        i,
        LegalityIssue::MainboardTooSmall {
            actual: 56,
            minimum: 60
        }
    )));
    assert!(report.issues.iter().any(|i| matches!(
        i,
        LegalityIssue::SideboardTooLarge {
            actual: 16,
            maximum: 15
        }
    )));
}

#[test]
fn legality_enforces_four_copy_limit_except_basics_and_exempt() {
    let catalog = base_catalog();
    let mut main = BTreeMap::new();
    let _ = main.insert("Swamp".to_owned(), 30);
    let _ = main.insert("Relentless Rats".to_owned(), 25);
    let _ = main.insert("Lightning Bolt".to_owned(), 5);
    let deck = DeckPool::new(main, BTreeMap::new(), None);

    let report = validate_deck(&deck, &deck, &catalog, LegalityConfig::default());
    assert!(!report.is_legal);
    assert_eq!(
        report.issues,
        vec![LegalityIssue::CopyLimitExceeded {
            card: "Lightning Bolt".to_owned(),
            actual: 5,
            limit: 4
        }]
    );
}

#[test]
fn legality_rejects_multiset_mismatch() {
    let catalog = base_catalog();
    let reg = simple_60_deck();
    let mut tampered = reg.clone();
    let _ = tampered.mainboard.remove("Fatal Push");
    let _ = tampered.mainboard.insert("Murderous Cut".to_owned(), 4);

    let report = validate_deck(&reg, &tampered, &catalog, LegalityConfig::default());
    assert!(!report.is_legal);
    assert!(report.issues.iter().any(|i| matches!(
        i,
        LegalityIssue::MultisetMismatch { card, .. } if card == "Fatal Push"
    )));
    assert!(report.issues.iter().any(|i| matches!(
        i,
        LegalityIssue::MultisetMismatch { card, .. } if card == "Murderous Cut"
    )));
}

#[test]
fn companion_lurrus_allows_mv3_instant_and_rejects_mv3_permanent() {
    let catalog = base_catalog();
    let mut main = BTreeMap::new();
    let _ = main.insert("Swamp".to_owned(), 24);
    let _ = main.insert("Fatal Push".to_owned(), 4);
    let _ = main.insert("Murderous Cut".to_owned(), 4); // MV 5 instant is legal!
    let mut side = BTreeMap::new();
    let _ = side.insert("Lurrus of the Dream-Den".to_owned(), 1);
    let ok_deck = DeckPool::new(
        main.clone(),
        side.clone(),
        Some("Lurrus of the Dream-Den".to_owned()),
    );
    assert!(check_companion(CompanionKind::Lurrus, &ok_deck, &catalog, 60).is_legal);

    let _ = main.insert("Rotting Regisaur".to_owned(), 1); // MV 3 permanent fails!
    let bad_deck = DeckPool::new(main, side, Some("Lurrus of the Dream-Den".to_owned()));
    let res = check_companion(CompanionKind::Lurrus, &bad_deck, &catalog, 60);
    assert!(!res.is_legal);
    assert!(res.violations.iter().any(|v| matches!(
        v,
        CompanionViolation::CardDisallowed { card, .. } if card == "Rotting Regisaur"
    )));
}

#[test]
fn companion_lurrus_rejects_being_swapped_into_mainboard() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);
    let _ = ctrl
        .set_companion(SeatId::SeatA, Some("Lurrus of the Dream-Den"))
        .unwrap();
    let _ = ctrl
        .swap_pair(
            SeatId::SeatA,
            "Lightning Bolt",
            "Lurrus of the Dream-Den",
            1,
        )
        .unwrap();

    let report = ctrl.check_legality(SeatId::SeatA);
    assert!(!report.is_legal);
    assert!(report.issues.iter().any(|i| matches!(
        i,
        LegalityIssue::CompanionViolation {
            companion: CompanionKind::Lurrus,
            violation: CompanionViolation::NotInSideboard { .. }
        }
    )));
}

#[test]
fn companion_keruga_allows_lands_and_rejects_mv2_nonland() {
    let catalog = base_catalog();
    let mut main = BTreeMap::new();
    let _ = main.insert("Forest".to_owned(), 24);
    let _ = main.insert("Solitude".to_owned(), 4);
    let mut side = BTreeMap::new();
    let _ = side.insert("Keruga, the Macrosage".to_owned(), 1);
    let ok = DeckPool::new(main.clone(), side.clone(), None);
    assert!(check_companion(CompanionKind::Keruga, &ok, &catalog, 60).is_legal);

    let _ = main.insert("Negate".to_owned(), 1);
    let bad = DeckPool::new(main, side, None);
    assert!(!check_companion(CompanionKind::Keruga, &bad, &catalog, 60).is_legal);
}

#[test]
fn companion_jegantha_mana_symbol_parsing_and_duplicate_check() {
    assert_eq!(parse_mana_symbols("{1}{R}{R}"), vec!["1", "R", "R"]);
    assert_eq!(
        find_duplicate_mana_symbol("{1}{R}{R}"),
        Some("R".to_owned())
    );
    assert_eq!(find_duplicate_mana_symbol("{G/W}{G}"), None);
    assert_eq!(
        find_duplicate_mana_symbol("{G/W}{G/W}"),
        Some("G/W".to_owned())
    );

    let catalog = base_catalog();
    let mut main = BTreeMap::new();
    let _ = main.insert("Plains".to_owned(), 20);
    let _ = main.insert("Hybrid Test Card".to_owned(), 4);
    let mut side = BTreeMap::new();
    let _ = side.insert("Jegantha, the Wellspring".to_owned(), 1);
    assert!(
        check_companion(
            CompanionKind::Jegantha,
            &DeckPool::new(main.clone(), side.clone(), None),
            &catalog,
            60
        )
        .is_legal
    );

    let _ = main.insert("Duplicate Hybrid".to_owned(), 1);
    assert!(
        !check_companion(
            CompanionKind::Jegantha,
            &DeckPool::new(main, side, None),
            &catalog,
            60
        )
        .is_legal
    );
}

#[test]
fn companion_yorion_requires_twenty_above_minimum() {
    let catalog = base_catalog();
    let mut side = BTreeMap::new();
    let _ = side.insert("Yorion, Sky Nomad".to_owned(), 1);

    let mut main_60 = BTreeMap::new();
    let _ = main_60.insert("Plains".to_owned(), 60);
    let deck_60 = DeckPool::new(main_60, side.clone(), None);
    assert!(!check_companion(CompanionKind::Yorion, &deck_60, &catalog, 60).is_legal);
    assert!(check_companion(CompanionKind::Yorion, &deck_60, &catalog, 40).is_legal);

    let mut main_80 = BTreeMap::new();
    let _ = main_80.insert("Plains".to_owned(), 80);
    let deck_80 = DeckPool::new(main_80, side, None);
    assert!(check_companion(CompanionKind::Yorion, &deck_80, &catalog, 60).is_legal);
}

#[test]
fn companion_zirda_checks_activated_abilities_on_permanents() {
    let catalog = base_catalog();
    let mut main = BTreeMap::new();
    let _ = main.insert("Plains".to_owned(), 20);
    let _ = main.insert("Field of Ruin".to_owned(), 4);
    let _ = main.insert("Aether Vial".to_owned(), 4);
    let _ = main.insert("Lightning Bolt".to_owned(), 4); // instant exempt
    let mut side = BTreeMap::new();
    let _ = side.insert("Zirda, the Dawnwaker".to_owned(), 1);
    assert!(
        check_companion(
            CompanionKind::Zirda,
            &DeckPool::new(main.clone(), side.clone(), None),
            &catalog,
            60
        )
        .is_legal
    );

    let _ = main.insert("Dark Depths".to_owned(), 1);
    assert!(
        !check_companion(
            CompanionKind::Zirda,
            &DeckPool::new(main, side, None),
            &catalog,
            60
        )
        .is_legal
    );
}

#[test]
fn companion_kaheera_checks_creature_subtypes() {
    let catalog = base_catalog();
    let mut main = BTreeMap::new();
    let _ = main.insert("Plains".to_owned(), 20);
    let _ = main.insert("Savannah Lions".to_owned(), 4);
    let _ = main.insert("Solitude".to_owned(), 4);
    let _ = main.insert("Counterspell".to_owned(), 4);
    let mut side = BTreeMap::new();
    let _ = side.insert("Kaheera, the Orphanguard".to_owned(), 1);
    assert!(
        check_companion(
            CompanionKind::Kaheera,
            &DeckPool::new(main.clone(), side.clone(), None),
            &catalog,
            60
        )
        .is_legal
    );

    let _ = main.insert("Grizzly Bears".to_owned(), 1);
    assert!(
        !check_companion(
            CompanionKind::Kaheera,
            &DeckPool::new(main, side, None),
            &catalog,
            60
        )
        .is_legal
    );
}

#[test]
fn companion_obosh_and_gyruda_parity_rules() {
    let catalog = base_catalog();
    let mut side = BTreeMap::new();
    let _ = side.insert("Obosh, the Preypiercer".to_owned(), 1);
    let _ = side.insert("Gyruda, Doom of Depths".to_owned(), 1);

    let mut odd_main = BTreeMap::new();
    let _ = odd_main.insert("Swamp".to_owned(), 24);
    let _ = odd_main.insert("Lightning Bolt".to_owned(), 4);
    let _ = odd_main.insert("Rotting Regisaur".to_owned(), 4);
    let odd_deck = DeckPool::new(odd_main.clone(), side.clone(), None);
    assert!(check_companion(CompanionKind::Obosh, &odd_deck, &catalog, 60).is_legal);
    assert!(!check_companion(CompanionKind::Gyruda, &odd_deck, &catalog, 60).is_legal);

    // 0-MV nonland is even -> fails Obosh, passes Gyruda!
    let _ = odd_main.insert("Mishra's Bauble".to_owned(), 1);
    assert!(
        !check_companion(
            CompanionKind::Obosh,
            &DeckPool::new(odd_main, side.clone(), None),
            &catalog,
            60
        )
        .is_legal
    );

    let mut even_main = BTreeMap::new();
    let _ = even_main.insert("Island".to_owned(), 24);
    let _ = even_main.insert("Negate".to_owned(), 4);
    let _ = even_main.insert("Mishra's Bauble".to_owned(), 4);
    let even_deck = DeckPool::new(even_main, side, None);
    assert!(check_companion(CompanionKind::Gyruda, &even_deck, &catalog, 60).is_legal);
    assert!(!check_companion(CompanionKind::Obosh, &even_deck, &catalog, 60).is_legal);
}

#[test]
fn companion_lutri_and_umori_predicates() {
    let catalog = base_catalog();
    let mut side = BTreeMap::new();
    let _ = side.insert("Lutri, the Spellchaser".to_owned(), 1);
    let _ = side.insert("Umori, the Collector".to_owned(), 1);

    let mut singleton_main = BTreeMap::new();
    let _ = singleton_main.insert("Mountain".to_owned(), 30);
    let _ = singleton_main.insert("Lightning Bolt".to_owned(), 1);
    let _ = singleton_main.insert("Negate".to_owned(), 1);
    assert!(
        check_companion(
            CompanionKind::Lutri,
            &DeckPool::new(singleton_main.clone(), side.clone(), None),
            &catalog,
            60
        )
        .is_legal
    );
    assert!(
        check_companion(
            CompanionKind::Umori,
            &DeckPool::new(singleton_main.clone(), side.clone(), None),
            &catalog,
            60
        )
        .is_legal
    );

    let mut mixed_main = singleton_main.clone();
    let _ = mixed_main.insert("Savannah Lions".to_owned(), 1);
    assert!(
        !check_companion(
            CompanionKind::Umori,
            &DeckPool::new(mixed_main, side.clone(), None),
            &catalog,
            60
        )
        .is_legal
    );

    let _ = singleton_main.insert("Lightning Bolt".to_owned(), 2);
    assert!(
        !check_companion(
            CompanionKind::Lutri,
            &DeckPool::new(singleton_main, side.clone(), None),
            &catalog,
            60
        )
        .is_legal
    );

    let mut artifact_main = BTreeMap::new();
    let _ = artifact_main.insert("Plains".to_owned(), 24);
    let _ = artifact_main.insert("Aether Vial".to_owned(), 4);
    let _ = artifact_main.insert("Walking Ballista".to_owned(), 4);
    assert!(
        check_companion(
            CompanionKind::Umori,
            &DeckPool::new(artifact_main, side, None),
            &catalog,
            60
        )
        .is_legal
    );
}

#[test]
fn set_companion_rejects_invalid_and_absent_cards() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);

    assert!(matches!(
        ctrl.set_companion(SeatId::SeatA, Some("Lightning Bolt")),
        Err(SideboardError::NotACompanion(_))
    ));
    assert!(matches!(
        ctrl.set_companion(SeatId::SeatA, Some("Yorion, Sky Nomad")),
        Err(SideboardError::CompanionNotInSideboard(_))
    ));
    assert!(
        ctrl.set_companion(SeatId::SeatA, Some("Kaheera, the Orphanguard"))
            .is_ok()
    );
    assert!(ctrl.set_companion(SeatId::SeatA, None).is_ok());
}

#[test]
fn manual_submit_rejects_illegal_deck_and_allows_legal_transition() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);

    // Swap out 2 cards without bringing 2 in -> 58-card mainboard!
    let _ = ctrl.swap_out(SeatId::SeatA, "Lightning Bolt", 2).unwrap();
    let err = ctrl.submit(SeatId::SeatA).unwrap_err();
    assert!(matches!(
        err,
        SideboardError::IllegalDeck {
            seat: SeatId::SeatA,
            ..
        }
    ));

    // Fix it by swapping 2 in.
    let _ = ctrl
        .swap_in(SeatId::SeatA, "Soul-Guide Lantern", 2)
        .unwrap();
    let ev_a = ctrl.submit(SeatId::SeatA).unwrap();
    assert_eq!(ev_a.len(), 1);
    assert_eq!(ctrl.phase, Bo3Phase::Sideboarding { upcoming_game: 2 });

    let ev_b = ctrl.submit(SeatId::SeatB).unwrap();
    assert_eq!(ev_b.len(), 2);
    // SeatB lost Game 1, so SeatB chooses Play/Draw for Game 2.
    assert_eq!(
        ctrl.phase,
        Bo3Phase::PlayDrawChoice {
            upcoming_game: 2,
            chooser: SeatId::SeatB,
        }
    );
}

#[test]
fn timer_expiry_auto_submits_legal_and_reverts_illegal() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatA);

    // SeatA leaves a legal swap.
    let _ = ctrl
        .swap_pair(SeatId::SeatA, "Negate", "Counterspell", 2)
        .unwrap();
    // SeatB leaves an illegal 59-card mainboard.
    let _ = ctrl.swap_out(SeatId::SeatB, "Fatal Push", 1).unwrap();

    assert!(ctrl.tick(30_000).is_empty());
    assert_eq!(ctrl.formatted_timer(), "01:30");

    let events = ctrl.tick(90_000);
    assert_eq!(ctrl.timer_remaining_ms, 0);
    assert_eq!(ctrl.formatted_timer(), "00:00");
    assert!(events.iter().any(|e| matches!(
        e,
        SideboardEvent::AutoSubmitted {
            seat: SeatId::SeatA,
            reverted_to_registered: false,
            ..
        }
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        SideboardEvent::AutoSubmitted {
            seat: SeatId::SeatB,
            reverted_to_registered: true,
            ..
        }
    )));
    assert!(!ctrl.verify_revert_to_game1(SeatId::SeatA).is_exact_match);
    assert!(ctrl.verify_revert_to_game1(SeatId::SeatB).is_exact_match);
    assert_eq!(
        ctrl.phase,
        Bo3Phase::PlayDrawChoice {
            upcoming_game: 2,
            chooser: SeatId::SeatB,
        }
    );
}

#[test]
fn timer_expiry_preserves_already_submitted_seat() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatB);

    let _ = ctrl
        .swap_pair(SeatId::SeatA, "Negate", "Counterspell", 1)
        .unwrap();
    let _ = ctrl.submit(SeatId::SeatA).unwrap();
    let _ = ctrl.tick(120_000);

    assert!(!ctrl.seat(SeatId::SeatA).auto_submitted);
    assert!(ctrl.seat(SeatId::SeatB).auto_submitted);
}

#[test]
fn drawn_game_tracks_score_and_preserves_play_draw_chooser() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    let _ = ctrl
        .choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Play)
        .unwrap();
    let _ = ctrl
        .record_game_result(GameOutcomeKind::Draw, 12, "Mutual lethal damage")
        .unwrap();

    assert_eq!(ctrl.draws, 1);
    assert!(ctrl.score_banner().contains("0-0-1"));
    let _ = ctrl.submit(SeatId::SeatA).unwrap();
    let _ = ctrl.submit(SeatId::SeatB).unwrap();
    assert_eq!(
        ctrl.phase,
        Bo3Phase::PlayDrawChoice {
            upcoming_game: 2,
            chooser: SeatId::SeatA,
        }
    );
}

#[test]
fn full_three_game_match_completes_and_locks_further_results() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    // Game 1: SeatA wins.
    let _ = ctrl
        .choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Play)
        .unwrap();
    let _ = ctrl
        .record_game_result(
            GameOutcomeKind::Win {
                winner: SeatId::SeatA,
            },
            5,
            "Burn",
        )
        .unwrap();

    // Game 2: SeatB chooses Play (loser of G1) and wins.
    let _ = ctrl.submit(SeatId::SeatA).unwrap();
    let _ = ctrl.submit(SeatId::SeatB).unwrap();
    let _ = ctrl
        .choose_play_or_draw(SeatId::SeatB, PlayDrawChoice::Play)
        .unwrap();
    let _ = ctrl
        .record_game_result(
            GameOutcomeKind::Win {
                winner: SeatId::SeatB,
            },
            8,
            "Tempo",
        )
        .unwrap();

    // Game 3: SeatA chooses Play (loser of G2) and wins 2-1.
    let _ = ctrl.submit(SeatId::SeatA).unwrap();
    let _ = ctrl.submit(SeatId::SeatB).unwrap();
    let _ = ctrl
        .choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Play)
        .unwrap();
    let _ = ctrl
        .record_game_result(
            GameOutcomeKind::Win {
                winner: SeatId::SeatA,
            },
            9,
            "Topdeck",
        )
        .unwrap();

    assert_eq!(
        ctrl.phase,
        Bo3Phase::MatchComplete {
            winner: SeatId::SeatA,
        }
    );
    assert_eq!(ctrl.wins_seat_a, 2);
    assert_eq!(ctrl.wins_seat_b, 1);
    assert_eq!(ctrl.games.len(), 3);
    assert!(ctrl.score_banner().contains("2-1"));
    assert_eq!(
        ctrl.record_game_result(
            GameOutcomeKind::Win {
                winner: SeatId::SeatB
            },
            1,
            "Invalid",
        )
        .unwrap_err(),
        SideboardError::MatchComplete
    );
}

#[test]
fn json_round_trip_and_fnv1a_digest_are_lossless_and_deterministic() {
    let mut ctrl = Bo3SideboardController::new(
        simple_60_deck(),
        simple_60_deck(),
        base_catalog(),
        SeatId::SeatA,
    );
    advance_to_game2_sideboarding(&mut ctrl, SeatId::SeatB);
    let _ = ctrl
        .swap_pair(SeatId::SeatA, "Lightning Bolt", "Soul-Guide Lantern", 2)
        .unwrap();
    let _ = ctrl.tick(45_000);

    let json = ctrl.to_json().unwrap();
    let decoded = Bo3SideboardController::from_json(&json).unwrap();
    assert_eq!(decoded, ctrl);
    assert_eq!(decoded.state_digest(), ctrl.state_digest());
    assert_eq!(decoded.state_digest().len(), 16);

    // Canonical FNV-1a 64-bit test vector for "foobar".
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn showcase_is_deterministic_and_consistent() {
    let a = showcase_sideboard_bo3_ux();
    let b = showcase_sideboard_bo3_ux();
    assert_eq!(a, b);
    assert!(a.lurrus_still_legal);
    assert!(a.reverted_cleanly);
    assert_eq!(a.match_score.wins_seat_a, 0);
    assert_eq!(a.match_score.wins_seat_b, 1);
    assert!(!a.seat_a_game2_diff.is_exact_match);
    assert!(a.final_banner.contains("Game 2 Ready (SeatA on the Play)"));
    assert!(showcase_sideboard_bo3_ux_json().contains(&a.showcase_digest));
}

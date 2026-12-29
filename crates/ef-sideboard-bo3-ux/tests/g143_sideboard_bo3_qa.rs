//! Regression QA suite for `ef-sideboard-bo3-ux` covering all 10 companions,
//! tournament clock overtime/expiry/slow-play escalation, and controller
//! reset-undo and timer auto-submit revert invariants.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::{
    AntiSlowPlayTracker, Bo3MatchClock, Bo3Phase, Bo3SideboardController, CardMeta, CardType,
    ClockResolution, CompanionKind, CompanionViolation, DEFAULT_SLOW_PLAY_THRESHOLD_MS, DeckPool,
    EXTRA_OVERTIME_TURNS, GameOutcomeKind, LegalityConfig, PlayDrawChoice, SeatId, SideboardError,
    SlowPlayEscalation, check_companion, find_duplicate_mana_symbol, parse_mana_symbols,
    showcase_sideboard_bo3_ux,
};

fn build_catalog() -> BTreeMap<String, CardMeta> {
    let mut cat = BTreeMap::new();
    for meta in [
        CardMeta::basic_land("Plains"),
        CardMeta::spell("Opt", "{U}", 1, vec![CardType::Instant], vec![]),
        CardMeta::spell("Bear", "{1}{G}", 2, vec![CardType::Creature], vec!["Bear"]),
        CardMeta::spell("Lynx", "{W}", 1, vec![CardType::Creature], vec!["cat"])
            .with_activated_ability(),
        CardMeta::spell(
            "Golem",
            "{3}",
            3,
            vec![CardType::Artifact, CardType::Creature],
            vec!["Golem"],
        ),
        CardMeta::spell("TwinSpark", "{R}{R}", 2, vec![CardType::Sorcery], vec![]),
    ] {
        cat.insert(meta.name.clone(), meta);
    }
    for kind in [
        CompanionKind::Lurrus,
        CompanionKind::Keruga,
        CompanionKind::Jegantha,
        CompanionKind::Yorion,
        CompanionKind::Zirda,
        CompanionKind::Kaheera,
        CompanionKind::Obosh,
        CompanionKind::Gyruda,
        CompanionKind::Lutri,
        CompanionKind::Umori,
    ] {
        let name = kind.card_name();
        cat.insert(
            name.to_owned(),
            CardMeta::spell(name, "{3}", 3, vec![CardType::Creature], vec!["Elemental"]),
        );
    }
    cat
}

fn pool_with_companion(main: &[(&str, u32)], companion: CompanionKind) -> DeckPool {
    let mainboard = main.iter().map(|&(k, v)| (k.to_owned(), v)).collect();
    let mut sideboard = BTreeMap::new();
    sideboard.insert(companion.card_name().to_owned(), 1);
    DeckPool::new(mainboard, sideboard, Some(companion.card_name().to_owned()))
}

#[test]
fn companion_matrix_covers_all_ten_companions_and_mana_parser() {
    assert_eq!(
        parse_mana_symbols("{2}{R}{R}{W/U}"),
        vec!["2", "R", "R", "W/U"]
    );
    assert_eq!(
        find_duplicate_mana_symbol("{1}{R}{R}"),
        Some("R".to_owned())
    );
    assert_eq!(find_duplicate_mana_symbol("{1}{W}{U}"), None);

    let cat = build_catalog();

    for kind in [
        CompanionKind::Lurrus,
        CompanionKind::Keruga,
        CompanionKind::Jegantha,
        CompanionKind::Yorion,
        CompanionKind::Zirda,
        CompanionKind::Kaheera,
        CompanionKind::Obosh,
        CompanionKind::Gyruda,
        CompanionKind::Lutri,
        CompanionKind::Umori,
    ] {
        assert_eq!(CompanionKind::from_card_name(kind.card_name()), Some(kind));
        assert!(kind.restriction_summary().is_ascii());
    }

    assert!(
        !check_companion(
            CompanionKind::Lurrus,
            &pool_with_companion(&[("Golem", 1)], CompanionKind::Lurrus),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        !check_companion(
            CompanionKind::Keruga,
            &pool_with_companion(&[("Bear", 1)], CompanionKind::Keruga),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        !check_companion(
            CompanionKind::Jegantha,
            &pool_with_companion(&[("TwinSpark", 1)], CompanionKind::Jegantha),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        !check_companion(
            CompanionKind::Yorion,
            &pool_with_companion(&[("Plains", 79)], CompanionKind::Yorion),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        check_companion(
            CompanionKind::Yorion,
            &pool_with_companion(&[("Plains", 80)], CompanionKind::Yorion),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        !check_companion(
            CompanionKind::Zirda,
            &pool_with_companion(&[("Bear", 1)], CompanionKind::Zirda),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        check_companion(
            CompanionKind::Zirda,
            &pool_with_companion(&[("Lynx", 1), ("Plains", 1)], CompanionKind::Zirda),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        check_companion(
            CompanionKind::Kaheera,
            &pool_with_companion(&[("Lynx", 1)], CompanionKind::Kaheera),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        !check_companion(
            CompanionKind::Kaheera,
            &pool_with_companion(&[("Bear", 1)], CompanionKind::Kaheera),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        !check_companion(
            CompanionKind::Obosh,
            &pool_with_companion(&[("Bear", 1)], CompanionKind::Obosh),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        !check_companion(
            CompanionKind::Gyruda,
            &pool_with_companion(&[("Opt", 1)], CompanionKind::Gyruda),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        !check_companion(
            CompanionKind::Lutri,
            &pool_with_companion(&[("Opt", 2)], CompanionKind::Lutri),
            &cat,
            60
        )
        .is_legal
    );
    assert!(
        check_companion(
            CompanionKind::Lutri,
            &pool_with_companion(&[("Plains", 4), ("Opt", 1)], CompanionKind::Lutri),
            &cat,
            60
        )
        .is_legal
    );
    let umori_fail = check_companion(
        CompanionKind::Umori,
        &pool_with_companion(&[("Opt", 1), ("Bear", 1)], CompanionKind::Umori),
        &cat,
        60,
    );
    assert!(
        umori_fail
            .violations
            .contains(&CompanionViolation::NoSharedCardType)
    );
    assert!(
        check_companion(
            CompanionKind::Umori,
            &pool_with_companion(&[("Plains", 4)], CompanionKind::Umori),
            &cat,
            60
        )
        .is_legal
    );
}

#[test]
fn tournament_clock_overtime_concession_and_slow_play_escalation() {
    let mut clock = Bo3MatchClock::new(10_000, 1_000);
    assert!(clock.tick(1_000).is_none());
    assert_eq!(clock.overtime_turns_remaining, Some(EXTRA_OVERTIME_TURNS));
    clock
        .record_game_result(Some(SeatId::SeatA))
        .expect("record game 1");
    for _ in 0..(EXTRA_OVERTIME_TURNS - 1) {
        assert!(clock.complete_overtime_turn().is_none());
    }
    assert_eq!(
        clock.complete_overtime_turn(),
        Some(ClockResolution::WinnerByGameScoreInOvertime {
            winner: SeatId::SeatA,
            score: (1, 0, 0),
        })
    );
    assert!(clock.record_game_result(Some(SeatId::SeatB)).is_err());

    let mut tie_clock = Bo3MatchClock::new(10_000, 500);
    assert!(tie_clock.tick(500).is_none());
    for _ in 0..(EXTRA_OVERTIME_TURNS - 1) {
        assert!(tie_clock.complete_overtime_turn().is_none());
    }
    assert_eq!(
        tie_clock.complete_overtime_turn(),
        Some(ClockResolution::DrawByOvertimeTurns { score: (0, 0, 0) })
    );

    let mut expire_clock = Bo3MatchClock::new(500, 5_000);
    expire_clock.set_active_seat(SeatId::SeatB);
    assert_eq!(
        expire_clock.tick(u64::MAX),
        Some(ClockResolution::WinnerByClockExpiry {
            winner: SeatId::SeatA,
            expired_seat: SeatId::SeatB,
        })
    );

    let mut conc_clock = Bo3MatchClock::default();
    assert_eq!(
        conc_clock.record_concession(SeatId::SeatA),
        ClockResolution::WinnerByConcession {
            winner: SeatId::SeatB,
            conceded_seat: SeatId::SeatA,
        }
    );

    let mut slow = AntiSlowPlayTracker::new(0);
    assert_eq!(slow.threshold_ms, DEFAULT_SLOW_PLAY_THRESHOLD_MS);
    assert_eq!(
        slow.record_idle(SeatId::SeatA, DEFAULT_SLOW_PLAY_THRESHOLD_MS - 1),
        SlowPlayEscalation::Normal
    );
    slow.record_action(SeatId::SeatA);
    assert_eq!(
        slow.record_idle(SeatId::SeatA, DEFAULT_SLOW_PLAY_THRESHOLD_MS),
        SlowPlayEscalation::Warning
    );
    assert_eq!(
        slow.record_idle(SeatId::SeatA, DEFAULT_SLOW_PLAY_THRESHOLD_MS),
        SlowPlayEscalation::FinalWarning
    );
    assert_eq!(
        slow.record_idle(SeatId::SeatA, DEFAULT_SLOW_PLAY_THRESHOLD_MS),
        SlowPlayEscalation::GameLossPenalty
    );
    assert_eq!(slow.warning_count(SeatId::SeatA), 3);
}

#[test]
fn bo3_controller_undo_reset_undo_and_auto_submit_revert() {
    let cat = build_catalog();
    let reg_a = DeckPool::new(
        [("Plains".to_owned(), 58), ("Bear".to_owned(), 2)]
            .into_iter()
            .collect(),
        [("Opt".to_owned(), 2)].into_iter().collect(),
        None,
    );
    let reg_b = reg_a.clone();
    let mut ctrl = Bo3SideboardController::new(reg_a, reg_b, cat, SeatId::SeatA).with_config(
        LegalityConfig {
            min_mainboard_size: 60,
            max_sideboard_size: 15,
            max_copies_per_card: 4,
        },
        10_000,
    );

    ctrl.choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Play)
        .expect("choose play");
    ctrl.record_game_result(
        GameOutcomeKind::Win {
            winner: SeatId::SeatA,
        },
        5,
        "Combat",
    )
    .expect("game 1");
    assert_eq!(ctrl.phase, Bo3Phase::Sideboarding { upcoming_game: 2 });

    // Swap out 2 Bears without bringing Opt back -> illegal (< 60 mainboard).
    ctrl.swap_out(SeatId::SeatA, "Bear", 2).expect("swap out");
    assert!(matches!(
        ctrl.submit(SeatId::SeatA),
        Err(SideboardError::IllegalDeck {
            seat: SeatId::SeatA,
            ..
        })
    ));

    // Reset restores Game-1; undo restores the pre-reset working decklist.
    ctrl.reset_to_registered(SeatId::SeatA).expect("reset");
    assert_eq!(ctrl.seat(SeatId::SeatA).current.mainboard_count(), 60);
    ctrl.undo(SeatId::SeatA).expect("undo reset");
    assert_eq!(ctrl.seat(SeatId::SeatA).current.mainboard_count(), 58);

    // SeatB makes a legal swap_pair and submits manually.
    ctrl.swap_pair(SeatId::SeatB, "Bear", "Opt", 2)
        .expect("swap pair");
    ctrl.submit(SeatId::SeatB).expect("seat B submits");

    // Timer expiry auto-submits SeatA by reverting to registered Game-1 list.
    let events = ctrl.tick(10_000);
    assert!(!events.is_empty());
    assert!(ctrl.seat(SeatId::SeatA).auto_submitted);
    assert!(ctrl.seat(SeatId::SeatA).reverted_on_timeout);
    assert_eq!(ctrl.seat(SeatId::SeatA).current.mainboard_count(), 60);
    assert_eq!(
        ctrl.phase,
        Bo3Phase::PlayDrawChoice {
            upcoming_game: 2,
            chooser: SeatId::SeatB,
        }
    );

    let s1 = showcase_sideboard_bo3_ux();
    let s2 = showcase_sideboard_bo3_ux();
    assert_eq!(s1.state_digest, s2.state_digest);
}

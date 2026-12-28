use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::tournament_clock_and_wishboard::{model_clock_tick, model_sideboard_swap};
use ef_sideboard_bo3_ux::{
    AntiSlowPlayTracker, Bo3MatchClock, COMMANDER_WISHBOARD_MAX_CARDS, CardMeta, CardSupertype,
    CardType, ClockResolution, CommanderWishboard, CompanionKind, DeckPool, EXTRA_OVERTIME_TURNS,
    SeatId, SideboardGuide, SideboardSwapEntry, SlowPlayEscalation, TournamentClockError,
    WishboardMode, execute_wish_swap, validate_and_apply_guide,
};

fn card_meta(name: &str, mv: u32, is_basic: bool, card_types: Vec<CardType>) -> CardMeta {
    CardMeta {
        name: name.to_owned(),
        mana_value: mv,
        mana_cost: format!("{{{mv}}}"),
        card_types,
        supertypes: if is_basic {
            vec![CardSupertype::Basic]
        } else {
            Vec::new()
        },
        subtypes: Vec::new(),
        has_activated_ability: false,
        allow_any_number: false,
    }
}

fn sample_pool() -> DeckPool {
    let mut mainboard = BTreeMap::new();
    let _ = mainboard.insert("Plains".to_owned(), 24);
    let _ = mainboard.insert("Bolt".to_owned(), 4);
    let _ = mainboard.insert("Bear".to_owned(), 4);
    let _ = mainboard.insert("Angel".to_owned(), 28);

    let mut sideboard = BTreeMap::new();
    let _ = sideboard.insert("Negate".to_owned(), 3);
    let _ = sideboard.insert("RestInPeace".to_owned(), 2);

    DeckPool {
        mainboard,
        sideboard,
        companion: None,
    }
}

#[test]
fn sideboard_guide_validates_balance_conservation_and_availability() {
    let pool = sample_pool();
    let good = SideboardGuide {
        matchup_id: "control".to_owned(),
        on_play: true,
        cards_in: vec![
            SideboardSwapEntry::new("Negate", 2),
            SideboardSwapEntry::new("RestInPeace", 1),
        ],
        cards_out: vec![SideboardSwapEntry::new("Bear", 3)],
        notes: "Trim bears for stack interaction.".to_owned(),
    };

    let updated = validate_and_apply_guide(&pool, &good).expect("valid guide");
    assert_eq!(updated.mainboard.values().sum::<u32>(), 60);
    assert_eq!(updated.sideboard.values().sum::<u32>(), 5);
    assert_eq!(updated.mainboard.get("Negate"), Some(&2));
    assert_eq!(updated.mainboard.get("Bear"), Some(&1));
    assert_eq!(updated.sideboard.get("Bear"), Some(&3));
    assert_eq!(good.digest(), good.digest());

    // Unbalanced guide fails closed.
    let bad_balance = SideboardGuide {
        matchup_id: "bad".to_owned(),
        on_play: false,
        cards_in: vec![SideboardSwapEntry::new("Negate", 2)],
        cards_out: vec![SideboardSwapEntry::new("Bear", 1)],
        notes: String::new(),
    };
    assert_eq!(
        validate_and_apply_guide(&pool, &bad_balance),
        Err(TournamentClockError::UnbalancedGuide {
            matchup_id: "bad".to_owned(),
            cards_in: 2,
            cards_out: 1,
        })
    );

    // Shortage in sideboard fails closed.
    let bad_qty = SideboardGuide {
        matchup_id: "short".to_owned(),
        on_play: true,
        cards_in: vec![SideboardSwapEntry::new("Negate", 4)],
        cards_out: vec![SideboardSwapEntry::new("Bear", 4)],
        notes: String::new(),
    };
    assert_eq!(
        validate_and_apply_guide(&pool, &bad_qty),
        Err(TournamentClockError::InsufficientCopies {
            card: "Negate".to_owned(),
            zone: "sideboard",
            need: 4,
            have: 3,
        })
    );
}

#[test]
fn commander_wishboard_enforces_rule0_cap_singleton_color_identity_and_companion() {
    let mut catalog = BTreeMap::new();
    let _ = catalog.insert(
        "Sol Ring".to_owned(),
        card_meta("Sol Ring", 1, false, vec![CardType::Artifact]),
    );
    let _ = catalog.insert(
        "Sword".to_owned(),
        card_meta("Sword", 2, false, vec![CardType::Artifact]),
    );
    let _ = catalog.insert(
        "Big Dragon".to_owned(),
        card_meta("Big Dragon", 5, false, vec![CardType::Creature]),
    );

    let mut main_99 = BTreeMap::new();
    let _ = main_99.insert("Sol Ring".to_owned(), 1);
    let _ = main_99.insert("Sword".to_owned(), 1);

    let mut disabled = CommanderWishboard {
        mode: WishboardMode::Disabled,
        commander_color_identity_mask: 0b00011,
        cards: BTreeMap::from([("Sword".to_owned(), 1)]),
        companion: None,
    };
    assert_eq!(
        execute_wish_swap(
            &mut main_99,
            &mut disabled,
            "Sol Ring",
            "Sword",
            &catalog,
            0,
            2
        ),
        Err(TournamentClockError::WishboardDisabled)
    );

    // Enable Rule-0 10-card wishboard with Lurrus companion (MV <= 2 permanents).
    let mut wb = CommanderWishboard {
        mode: WishboardMode::Rule0TenCardWishboard,
        commander_color_identity_mask: 0b00011,
        cards: BTreeMap::from([
            ("Sword".to_owned(), 1),
            ("Lurrus of the Dream-Den".to_owned(), 1),
            ("Big Dragon".to_owned(), 1),
        ]),
        companion: Some(CompanionKind::Lurrus),
    };

    // Out-of-identity wish card fails closed.
    assert_eq!(
        execute_wish_swap(
            &mut main_99,
            &mut wb,
            "Sol Ring",
            "Sword",
            &catalog,
            0b01000,
            2
        ),
        Err(TournamentClockError::ColorIdentityViolation {
            card: "Sword".to_owned(),
            card_ci: 0b01000,
            commander_ci: 0b00011,
        })
    );

    // Violating Lurrus (MV 5 permanent) fails closed without mutating deck.
    assert!(matches!(
        execute_wish_swap(
            &mut main_99,
            &mut wb,
            "Sol Ring",
            "Big Dragon",
            &catalog,
            0b00001,
            2
        ),
        Err(TournamentClockError::CompanionInvalid {
            companion: CompanionKind::Lurrus,
            ..
        })
    ));
    assert!(main_99.contains_key("Sol Ring"));

    // Valid legal swap preserves exact total card count.
    let summary = execute_wish_swap(&mut main_99, &mut wb, "Sol Ring", "Sword", &catalog, 0, 2)
        .expect("valid wish swap");
    assert_eq!(summary.total_cards_conserved, 5);
    assert_eq!(main_99.get("Sword"), Some(&2));
    assert_eq!(wb.cards.get("Sol Ring"), Some(&1));

    // Singleton & max-cap validation checks.
    wb.cards.insert("Sol Ring".to_owned(), 2);
    assert!(matches!(
        wb.validate(&catalog, &BTreeMap::new()),
        Err(TournamentClockError::WishboardNotSingleton { .. })
    ));
    wb.cards.clear();
    wb.cards
        .insert("Sol Ring".to_owned(), COMMANDER_WISHBOARD_MAX_CARDS + 1);
    assert!(matches!(
        wb.validate(&catalog, &BTreeMap::new()),
        Err(TournamentClockError::WishboardTooLarge { .. })
    ));
}

#[test]
fn match_clock_overtime_turns_expiry_concession_and_anti_slowplay() {
    let mut clock = Bo3MatchClock::new(10_000, 5_000);
    // Round expires -> enters 5 extra turns.
    assert_eq!(clock.tick(5_000), None);
    assert_eq!(clock.overtime_turns_remaining, Some(EXTRA_OVERTIME_TURNS));

    // Exhaust 5 extra turns at 0-0 -> DrawByOvertimeTurns.
    for _ in 0..4 {
        assert_eq!(clock.complete_overtime_turn(), None);
    }
    assert_eq!(
        clock.complete_overtime_turn(),
        Some(ClockResolution::DrawByOvertimeTurns { score: (0, 0, 0) })
    );

    // Individual chess clock expiry.
    let mut chess = Bo3MatchClock::new(1_000, 10_000);
    chess.set_active_seat(SeatId::SeatB);
    assert_eq!(
        chess.tick(5_000),
        Some(ClockResolution::WinnerByClockExpiry {
            winner: SeatId::SeatA,
            expired_seat: SeatId::SeatB,
        })
    );
    assert_eq!(chess.remaining_ms[1], 0);

    // Concession path.
    let mut conc = Bo3MatchClock::default();
    assert_eq!(
        conc.record_concession(SeatId::SeatA),
        ClockResolution::WinnerByConcession {
            winner: SeatId::SeatB,
            conceded_seat: SeatId::SeatA,
        }
    );

    // Anti-slowplay escalation & action reset.
    let mut sp = AntiSlowPlayTracker::new(30_000);
    assert_eq!(
        sp.record_idle(SeatId::SeatA, 15_000),
        SlowPlayEscalation::Normal
    );
    sp.record_action(SeatId::SeatA);
    assert_eq!(
        sp.record_idle(SeatId::SeatA, 20_000),
        SlowPlayEscalation::Normal
    );
    assert_eq!(
        sp.record_idle(SeatId::SeatA, 10_000),
        SlowPlayEscalation::Warning
    );
    assert_eq!(
        sp.record_idle(SeatId::SeatA, 30_000),
        SlowPlayEscalation::FinalWarning
    );
    assert_eq!(
        sp.record_idle(SeatId::SeatA, 30_000),
        SlowPlayEscalation::GameLossPenalty
    );
    assert_eq!(sp.warning_count(SeatId::SeatA), 3);
}

#[test]
fn pure_formal_models_hold_over_boundary_cases() {
    for main in [0u16, 40, 60, 100] {
        for side in [0u16, 5, 10, 15] {
            for s_in in [0u16, 1, 5, 20] {
                for s_out in [0u16, 1, 5, 20] {
                    let (ma, sa) = model_sideboard_swap(main, side, s_in, s_out);
                    assert_eq!(
                        u32::from(ma) + u32::from(sa),
                        u32::from(main) + u32::from(side)
                    );
                    assert_eq!(ma, main);
                    assert_eq!(sa, side);
                }
            }
        }
    }

    for rem in [0u64, 1, 10_000, u64::MAX] {
        for el in [0u64, 1, 10_000, u64::MAX] {
            let after = model_clock_tick(rem, el);
            assert!(after <= rem);
            if el >= rem {
                assert_eq!(after, 0);
            }
        }
    }
}

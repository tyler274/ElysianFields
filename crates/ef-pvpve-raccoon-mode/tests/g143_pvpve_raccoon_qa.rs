#![forbid(unsafe_code)]

use ef_pvpve_raccoon_mode::narrator::EscalationStage;
use ef_pvpve_raccoon_mode::{
    AHA_COMMERCIAL_NARRATOR_UUID, BetrayalGuard, BetrayalResponse,
    DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS, DEFAULT_MIN_BETRAYAL_TURN, DEFAULT_MIN_VAULT_FRAGMENTS,
    ExtractionPoolState, FRAME_NARRATOR_SPEAKER, MAX_BETRAYAL_COOLDOWN_TURNS,
    MAX_BETRAYAL_STACK_CAP, RaccoonBoundsError, RaccoonRaidSession, SeatId, SeatSetup,
    TrashPandaAgenda, build_narrator_callout, can_forfeit_deck_item, can_forfeit_starter_deck,
    can_trigger_betrayal_pure, clamp_betrayal_cooldown_pure, clamp_betrayal_stacks_pure,
    showcase_pvpve_raccoon_mode, tick_betrayal_cooldown_pure,
};

fn build_four_seat_session(session_id: &str) -> RaccoonRaidSession {
    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: 40,
            },
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(2),
            name: "Dan Heng".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
        SeatSetup {
            seat: SeatId(3),
            name: "Welt".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::HoardCurios { target: 2 },
        },
    ];
    RaccoonRaidSession::new(
        session_id,
        setups,
        "Lordly Trashcan Omega",
        100,
        0,
        BetrayalGuard::default(),
    )
    .expect("valid 4-player session")
}

#[test]
fn g143_extraction_pool_conservation_and_error_guards() {
    assert!(!can_forfeit_starter_deck());
    assert!(!can_forfeit_deck_item(true));
    assert!(can_forfeit_deck_item(false));

    let pool = ExtractionPoolState::new(150);
    assert!(pool.is_conserved());

    // Starter deck forfeiture is rejected unconditionally before mutating state.
    assert_eq!(
        pool.forfeit_checked(1, true),
        Err(RaccoonBoundsError::StarterDeckProtected)
    );
    assert_eq!(
        pool.forfeit_checked(0, true),
        Err(RaccoonBoundsError::StarterDeckProtected)
    );

    let after_extract = pool.extract_checked(45).expect("extract 45");
    assert!(after_extract.is_conserved());
    assert_eq!(after_extract.extracted, 45);
    assert_eq!(after_extract.remaining, 105);

    let after_forfeit = after_extract
        .forfeit_checked(30, false)
        .expect("forfeit non-starter 30");
    assert!(after_forfeit.is_conserved());
    assert_eq!(after_forfeit.forfeited, 30);
    assert_eq!(after_forfeit.remaining, 75);

    assert_eq!(
        after_forfeit.extract_checked(76),
        Err(RaccoonBoundsError::InsufficientRemaining {
            requested: 76,
            remaining: 75,
        })
    );
    assert_eq!(
        after_forfeit.forfeit_checked(76, false),
        Err(RaccoonBoundsError::InsufficientRemaining {
            requested: 76,
            remaining: 75,
        })
    );

    let tampered = ExtractionPoolState {
        total: 100,
        extracted: 60,
        forfeited: 20,
        remaining: 25,
    };
    assert!(!tampered.is_conserved());
    assert_eq!(
        tampered.extract_checked(5),
        Err(RaccoonBoundsError::PoolConservationMismatch {
            accounted: 105,
            total: 100,
        })
    );
    assert_eq!(
        tampered.forfeit_checked(5, false),
        Err(RaccoonBoundsError::PoolConservationMismatch {
            accounted: 105,
            total: 100,
        })
    );
}

#[test]
fn g143_betrayal_pure_bounds_and_cooldown_monotonicity() {
    assert_eq!(
        clamp_betrayal_cooldown_pure(0),
        DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS
    );
    assert_eq!(
        clamp_betrayal_cooldown_pure(u32::MAX),
        MAX_BETRAYAL_COOLDOWN_TURNS
    );
    assert_eq!(tick_betrayal_cooldown_pure(3, 10), 0);
    assert_eq!(tick_betrayal_cooldown_pure(5, 2), 3);

    assert_eq!(clamp_betrayal_stacks_pure(0), 0);
    assert_eq!(clamp_betrayal_stacks_pure(2), 2);
    assert_eq!(clamp_betrayal_stacks_pure(u8::MAX), MAX_BETRAYAL_STACK_CAP);

    assert!(!can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN.saturating_sub(1),
        DEFAULT_MIN_VAULT_FRAGMENTS,
        0,
        0
    ));
    assert!(!can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN,
        DEFAULT_MIN_VAULT_FRAGMENTS.saturating_sub(1),
        0,
        0
    ));
    assert!(!can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN,
        DEFAULT_MIN_VAULT_FRAGMENTS,
        1,
        0
    ));
    assert!(!can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN,
        DEFAULT_MIN_VAULT_FRAGMENTS,
        0,
        MAX_BETRAYAL_STACK_CAP
    ));
    assert!(can_trigger_betrayal_pure(
        DEFAULT_MIN_BETRAYAL_TURN,
        DEFAULT_MIN_VAULT_FRAGMENTS,
        0,
        MAX_BETRAYAL_STACK_CAP - 1
    ));
}

#[test]
fn g143_agenda_redaction_and_post_betrayal_reveal() {
    let mut session = build_four_seat_session("g143-redaction-01");
    session
        .deposit_loot(80, Some(("Star Rail Ticket".to_owned(), "Rare".to_owned())))
        .expect("deposit loot");

    let view0 = session.player_view(SeatId(0));
    assert!(view0.my_secret.is_some());
    assert_eq!(
        view0.my_secret.as_ref().map(|s| &s.agenda),
        Some(&TrashPandaAgenda::BetrayWhenBossBelowHpPct {
            hp_pct_threshold: 40,
        })
    );
    for p in &view0.players {
        if p.seat == SeatId(0) {
            assert!(p.revealed_agenda.is_some());
        } else {
            assert!(p.revealed_agenda.is_none());
        }
    }

    let spec_before = session.spectator_view();
    assert!(
        spec_before
            .players
            .iter()
            .all(|p| p.revealed_agenda.is_none())
    );

    session.advance_turn().expect("advance turn");
    let _ = session.attack_boss(SeatId(1), 65).expect("damage boss");
    let _ = session.trigger_betrayal(SeatId(0)).expect("betray");
    session
        .respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("fortify");
    session
        .respond_to_betrayal(SeatId(2), BetrayalResponse::BraceForCounterattack)
        .expect("brace");
    session
        .respond_to_betrayal(SeatId(3), BetrayalResponse::Pass)
        .expect("pass");
    let _ = session.finalize_betrayal_window().expect("finalize");

    let spec_after = session.spectator_view();
    for p in &spec_after.players {
        if p.seat == SeatId(0) {
            assert!(p.is_traitor);
            assert!(p.revealed_agenda.is_some());
        } else {
            assert!(p.revealed_agenda.is_none());
        }
    }

    let report = session.verify_loot_conservation();
    assert!(report.conserved);
}

#[test]
fn g143_narrator_callouts_ascii_and_commercial_uuid() {
    let stages = [
        EscalationStage::CoopShielded,
        EscalationStage::CoopRaid,
        EscalationStage::HeelTurnWarning,
        EscalationStage::ArchTraitorActive,
        EscalationStage::BountyShifted,
        EscalationStage::FfaEscalation,
        EscalationStage::CoopVictory,
        EscalationStage::TraitorVictory,
        EscalationStage::FfaVictory,
        EscalationStage::BossWipe,
    ];

    for stage in stages {
        let callout = build_narrator_callout(stage, "Stelle\n\t\u{2014}Prime", 42);
        assert_eq!(callout.stage, stage);
        assert_eq!(callout.speaker, FRAME_NARRATOR_SPEAKER);
        assert_eq!(callout.narrator_uuid, AHA_COMMERCIAL_NARRATOR_UUID);
        assert!(callout.commercial_safe);
        assert!(callout.line.is_ascii());
        assert!(!callout.line.contains('\n'));
        assert!(!callout.line.contains('\t'));

        let fallback = build_narrator_callout(stage, "  \n\t  ", 0);
        assert!(fallback.line.contains("Trailblazer"));
        assert!(fallback.line.is_ascii());
    }
}

#[test]
fn g143_showcase_deterministic_and_conserved() {
    let run_a = showcase_pvpve_raccoon_mode();
    let run_b = showcase_pvpve_raccoon_mode();
    assert_eq!(run_a.replay_digest, run_b.replay_digest);
    assert_eq!(run_a.player_count, 4);
    assert!(run_a.turn_one_betrayal_blocked);
    assert!(run_a.conservation.conserved);
    assert!(!run_a.replay_digest.is_empty());
    assert!(run_a.warning_banner.is_ascii());
}

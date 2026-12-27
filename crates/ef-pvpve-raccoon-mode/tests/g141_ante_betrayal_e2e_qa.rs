#![forbid(unsafe_code)]
//! End-to-end QA tests for Ante/bounty escrow, starter-deck protection,
//! betrayal cooldown/stack caps, chaos-flip FFA escalation, traitor escape,
//! secret-agenda redaction, and conservation invariants in `ef-pvpve-raccoon-mode`.

use ef_pvpve_raccoon_mode::{
    AllianceState, BACKSTAB_BONUS_DAMAGE, BetrayalGuard, BetrayalResponse, ExtractionPoolState,
    RaccoonBoundsError, RaccoonRaidSession, RaidError, RaidOutcome, RaidPhase, SeatId, SeatSetup,
    TraitorVictoryReason, TrashPandaAgenda,
};

fn four_player_setups() -> Vec<SeatSetup> {
    vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 15,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: 40,
            },
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: 15,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(2),
            name: "Dan Heng".to_owned(),
            max_hp: 40,
            starting_fragments: 15,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
        SeatSetup {
            seat: SeatId(3),
            name: "Silver Wolf".to_owned(),
            max_hp: 40,
            starting_fragments: 15,
            agenda: TrashPandaAgenda::HoardCurios { target: 2 },
        },
    ]
}

fn two_player_setups() -> Vec<SeatSetup> {
    four_player_setups().into_iter().take(2).collect()
}

#[test]
fn invalid_roster_and_guard_configs_fail_closed() {
    let one_seat = vec![two_player_setups()[0].clone()];
    assert!(matches!(
        RaccoonRaidSession::new("bad-1", one_seat, "Boss", 100, 0, BetrayalGuard::default()),
        Err(RaidError::InvalidPlayerCount(1))
    ));

    let mut five_seats = four_player_setups();
    five_seats.push(SeatSetup {
        seat: SeatId(4),
        name: "Extra".to_owned(),
        max_hp: 40,
        starting_fragments: 0,
        agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
    });
    assert!(matches!(
        RaccoonRaidSession::new(
            "bad-5",
            five_seats,
            "Boss",
            100,
            0,
            BetrayalGuard::default()
        ),
        Err(RaidError::InvalidPlayerCount(5))
    ));

    let dup_seats = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "A".to_owned(),
            max_hp: 40,
            starting_fragments: 0,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(0),
            name: "B".to_owned(),
            max_hp: 40,
            starting_fragments: 0,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
    ];
    assert_eq!(
        RaccoonRaidSession::new(
            "bad-dup",
            dup_seats,
            "Boss",
            100,
            0,
            BetrayalGuard::default()
        )
        .expect_err("duplicate seat rejected"),
        RaidError::DuplicateSeat(SeatId(0))
    );

    for bad_guard in [
        BetrayalGuard {
            base_heist_pct: 0,
            ..BetrayalGuard::default()
        },
        BetrayalGuard {
            base_heist_pct: 91,
            ..BetrayalGuard::default()
        },
        BetrayalGuard {
            bounty_escrow_pct: 81,
            ..BetrayalGuard::default()
        },
    ] {
        assert!(matches!(
            RaccoonRaidSession::new("bad-guard", two_player_setups(), "Boss", 100, 0, bad_guard),
            Err(RaidError::InvalidGuardConfig(_))
        ));
    }
}

#[test]
fn coop_pvp_disabled_self_target_rejected_and_boss_shield_absorbs_first() {
    let mut session = RaccoonRaidSession::new(
        "qa-shield",
        two_player_setups(),
        "Shielded Boss",
        100,
        50,
        BetrayalGuard::default(),
    )
    .expect("session")
    .with_boss_shield(50);

    assert!(matches!(
        session.attack_player(SeatId(0), SeatId(1), 5),
        Err(RaidError::PvpDisabledInCoop)
    ));
    assert!(matches!(
        session.attack_player(SeatId(0), SeatId(0), 5),
        Err(RaidError::PvpDisabledInCoop)
    ));

    let defeated = session.attack_boss(SeatId(0), 30).expect("hit shield");
    assert!(!defeated);
    assert_eq!(session.boss.shield, 20);
    assert_eq!(session.boss.hp, 100);

    let defeated = session.attack_boss(SeatId(1), 30).expect("break shield");
    assert!(!defeated);
    assert_eq!(session.boss.shield, 0);
    assert_eq!(session.boss.hp, 90);
    assert!(session.verify_loot_conservation().conserved);
}

#[test]
fn double_betrayal_cooldown_bounty_escrow_and_chaos_flip_ffa_conserve_loot() {
    let mut session = RaccoonRaidSession::new(
        "qa-ffa",
        four_player_setups(),
        "Vault Sovereign",
        120,
        80,
        BetrayalGuard::default(),
    )
    .expect("session");

    let _ = session
        .deposit_loot(40, Some(("Curio A".to_owned(), "Stellar".to_owned())))
        .expect("loot a");
    let _ = session
        .deposit_loot(40, Some(("Curio B".to_owned(), "Weighted".to_owned())))
        .expect("loot b");
    session.advance_turn().expect("turn 2");

    let _ = session.trigger_betrayal(SeatId(0)).expect("seat 0 betrays");
    assert_eq!(session.phase, RaidPhase::BetrayalPending);

    // Pending window blocks non-response actions and rejects instigator self-response.
    assert!(matches!(
        session.advance_turn(),
        Err(RaidError::BetrayalWindowPending)
    ));
    assert!(matches!(
        session.attack_boss(SeatId(1), 10),
        Err(RaidError::BetrayalWindowPending)
    ));
    assert!(matches!(
        session.respond_to_betrayal(SeatId(0), BetrayalResponse::Pass),
        Err(RaidError::NotInResponseQueue(SeatId(0)))
    ));

    for seat in [SeatId(1), SeatId(2), SeatId(3)] {
        session
            .respond_to_betrayal(seat, BetrayalResponse::Pass)
            .expect("loyalist responds");
    }
    let _ = session.finalize_betrayal_window().expect("fracture");
    assert_eq!(
        session.alliance_state,
        AllianceState::ArchTraitorVsLoyalists { traitor: SeatId(0) }
    );
    assert!(session.total_bounty_fragments() > 0);
    assert!(session.verify_loot_conservation().conserved);
    assert!(session.verify_loot_conservation().all_curios_unique);

    // Second betrayal on the same turn is blocked by double-betrayal cooldown.
    assert!(matches!(
        session.trigger_betrayal(SeatId(1)),
        Err(RaidError::DoubleBetrayalCooldown { .. })
    ));

    // Non-traitor cannot trigger chaos flip; traitor can escalate to AllAgainstAll.
    assert!(matches!(
        session.chaos_flip(SeatId(1)),
        Err(RaidError::ChaosFlipNotAllowed)
    ));
    session.chaos_flip(SeatId(0)).expect("traitor flips to FFA");
    assert_eq!(session.alliance_state, AllianceState::AllAgainstAll);

    // Backstab check and conservation after escalation.
    let c = session.verify_loot_conservation();
    assert!(c.conserved);
    assert!(c.all_curios_unique);
    assert_eq!(c.expected_fragments, c.actual_fragments);
    assert_eq!(c.expected_curios, c.actual_curios);

    // Self-target stays forbidden even in FFA.
    assert!(matches!(
        session.attack_player(SeatId(0), SeatId(0), 5),
        Err(RaidError::SelfTargetNotAllowed(SeatId(0)))
    ));

    // Eliminate traitor and confirm eliminated seat cannot act.
    let _ = session
        .attack_player(SeatId(1), SeatId(0), 40)
        .expect("eliminate traitor");
    assert!(matches!(
        session.attack_boss(SeatId(0), 5),
        Err(RaidError::SeatEliminated(SeatId(0)))
    ));
    assert!(session.verify_loot_conservation().conserved);
}

#[test]
fn traitor_escape_denied_below_threshold_and_succeeds_at_threshold() {
    let mut low_session = RaccoonRaidSession::new(
        "qa-escape-low",
        two_player_setups(),
        "Keeper",
        100,
        20,
        BetrayalGuard {
            escape_fragment_threshold: 120,
            ..BetrayalGuard::default()
        },
    )
    .expect("low session");
    low_session.advance_turn().expect("turn 2");
    let _ = low_session.trigger_betrayal(SeatId(0)).expect("betray");
    low_session
        .respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("fortify");
    let _ = low_session.finalize_betrayal_window().expect("fracture");
    assert!(matches!(
        low_session.attempt_traitor_escape(SeatId(0)),
        Err(RaidError::EscapeNotAllowed { .. })
    ));

    // High vault lets traitor exceed threshold and extract cleanly.
    let mut rich_session = RaccoonRaidSession::new(
        "qa-escape-ok",
        two_player_setups(),
        "Keeper",
        100,
        300,
        BetrayalGuard {
            escape_fragment_threshold: 120,
            ..BetrayalGuard::default()
        },
    )
    .expect("rich session");
    rich_session.advance_turn().expect("turn 2");
    let _ = rich_session.trigger_betrayal(SeatId(0)).expect("betray");
    rich_session
        .respond_to_betrayal(SeatId(1), BetrayalResponse::Pass)
        .expect("pass");
    let _ = rich_session.finalize_betrayal_window().expect("fracture");

    // Check backstab bonus before escaping.
    assert_eq!(
        rich_session.backstab_damage_for(SeatId(0), SeatId(1), 10),
        10 + BACKSTAB_BONUS_DAMAGE
    );

    rich_session
        .attempt_traitor_escape(SeatId(0))
        .expect("escape succeeds");
    assert_eq!(rich_session.phase, RaidPhase::Finished);
    assert!(matches!(
        rich_session.outcome,
        Some(RaidOutcome::ArchTraitorHeistVictory {
            traitor: SeatId(0),
            reason: TraitorVictoryReason::ExtractedWithLoot,
            ..
        })
    ));
    assert!(matches!(
        rich_session.advance_turn(),
        Err(RaidError::SessionFinished)
    ));
    assert!(rich_session.verify_loot_conservation().conserved);
}

#[test]
fn secret_agendas_stay_redacted_and_replay_digests_are_deterministic() {
    let run = || {
        let mut s = RaccoonRaidSession::new(
            "qa-redact",
            four_player_setups(),
            "Boss",
            100,
            50,
            BetrayalGuard::default(),
        )
        .expect("session");

        let p1_view = s.player_view(SeatId(1));
        assert!(
            p1_view
                .players
                .iter()
                .find(|p| p.seat == SeatId(0))
                .expect("seat 0")
                .revealed_agenda
                .is_none()
        );
        assert!(
            p1_view
                .players
                .iter()
                .find(|p| p.seat == SeatId(1))
                .expect("seat 1")
                .revealed_agenda
                .is_some()
        );

        let spec = s.spectator_view();
        assert!(spec.players.iter().all(|p| p.revealed_agenda.is_none()));

        s.advance_turn().expect("turn 2");
        let _ = s.attack_boss(SeatId(2), 20).expect("attack");
        s.replay_digest()
    };

    assert_eq!(run(), run());

    // Overflow and starter-deck checks on ExtractionPoolState.
    let overflow_pool = ExtractionPoolState {
        total: u64::MAX,
        extracted: u64::MAX,
        forfeited: 0,
        remaining: 0,
    };
    assert_eq!(
        overflow_pool.extract_checked(1),
        Err(RaccoonBoundsError::InsufficientRemaining {
            requested: 1,
            remaining: 0,
        })
    );
    assert_eq!(
        ExtractionPoolState::new(100).forfeit_checked(1, true),
        Err(RaccoonBoundsError::StarterDeckProtected)
    );
}

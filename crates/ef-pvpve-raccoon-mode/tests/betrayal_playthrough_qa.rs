//! End-to-end scripted playthrough QA gauntlet for `ef-pvpve-raccoon-mode`.
//!
//! Covers:
//! - 4-player Co-op -> Trashy Raccoon Betrayal transition (Turn-1 & empty-vault
//!   guards, secret agenda redaction, warning banner, priority responses,
//!   bounty escrow, and `BetrayedRally` loyalist buffs).
//! - Traitor victory paths: `ExtractedWithLoot`, `EliminatedAllLoyalists`, and
//!   `StoleBossKillingBlow`.
//! - Loyalist victory path (eliminating Arch-Traitor + claiming bounty + boss kill).
//! - Double-betrayal rejection (same seat + cooldown) and post-cooldown escalation
//!   to `AllAgainstAll` FFA -> `FfaLastRaccoonStanding`.
//! - Eliminated-seat, self-target, co-op PvP, pending-window, and finished-session
//!   edge cases.
//! - Lossless JSON round-trip & exact integer fragment/curio conservation.

use ef_pvpve_raccoon_mode::{
    AllianceState, BetrayalGuard, BetrayalResponse, RaccoonRaidSession, RaidError, RaidOutcome,
    RaidPhase, SeatId, SeatSetup, TraitorVictoryReason, TrashPandaAgenda,
};

fn make_four_player_raid(id: &str, boss_hp: u32, starting_frags: u64) -> RaccoonRaidSession {
    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: starting_frags,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: 50,
            },
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: starting_frags,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
        SeatSetup {
            seat: SeatId(2),
            name: "Dan Heng".to_owned(),
            max_hp: 40,
            starting_fragments: starting_frags,
            agenda: TrashPandaAgenda::DealKillingBlowToBoss,
        },
        SeatSetup {
            seat: SeatId(3),
            name: "Silver Wolf".to_owned(),
            max_hp: 40,
            starting_fragments: starting_frags,
            agenda: TrashPandaAgenda::HoardCurios { target: 2 },
        },
    ];
    RaccoonRaidSession::new(
        id,
        setups,
        "Lordly Trashcan Prime",
        boss_hp,
        0,
        BetrayalGuard::default(),
    )
    .expect("valid 4-player raid")
}

fn setup_betrayal_ready(session: &mut RaccoonRaidSession, vault_frags: u64) {
    let _ = session
        .deposit_loot(
            vault_frags,
            Some(("Golden Trash Lid".to_owned(), "Stellar".to_owned())),
        )
        .expect("deposit curio 1");
    let _ = session
        .deposit_loot(
            40,
            Some(("Crumpled Receipt".to_owned(), "Weighted".to_owned())),
        )
        .expect("deposit curio 2");
    session.advance_turn().expect("advance to turn 2");
}

#[test]
fn coop_to_betrayal_loyalist_victory_with_redaction_and_json_roundtrip() {
    let mut session = make_four_player_raid("qa-loyalist-win", 100, 10);

    // Turn 1 betrayal blocked by anti-griefing guard.
    assert!(matches!(
        session.trigger_betrayal(SeatId(0)),
        Err(RaidError::BetrayalTooEarly { .. })
    ));

    // Advance to turn 2 with empty vault -> still blocked.
    session.advance_turn().expect("turn 2");
    assert!(matches!(
        session.trigger_betrayal(SeatId(0)),
        Err(RaidError::VaultEmptyForBetrayal { .. })
    ));

    // Deposit loot and verify PvP is disabled while in Co-op.
    let _ = session
        .deposit_loot(80, Some(("Starlight Cap".to_owned(), "Stellar".to_owned())))
        .expect("deposit loot 1");
    let _ = session
        .deposit_loot(40, Some(("Scrap Ticket".to_owned(), "Weighted".to_owned())))
        .expect("deposit loot 2");
    assert!(matches!(
        session.attack_player(SeatId(0), SeatId(1), 5),
        Err(RaidError::PvpDisabledInCoop)
    ));

    // Secret agendas strictly redacted from rivals & spectators before betrayal.
    let p1_view = session.player_view(SeatId(1));
    assert!(
        p1_view
            .players
            .iter()
            .find(|p| p.seat == SeatId(0))
            .expect("seat 0")
            .revealed_agenda
            .is_none()
    );
    let spec_view = session.spectator_view();
    assert!(
        spec_view
            .players
            .iter()
            .all(|p| p.revealed_agenda.is_none())
    );

    // Bring boss below 50% HP and trigger betrayal warning window.
    let _ = session.attack_boss(SeatId(1), 60).expect("damage boss");
    let warning = session
        .trigger_betrayal(SeatId(0))
        .expect("trigger betrayal");
    assert_eq!(session.phase, RaidPhase::BetrayalPending);
    assert!(warning.warning_banner.contains("RACCOON ALERT"));

    // Mid-window guard: cannot attack boss while betrayal warning awaits resolution.
    assert!(matches!(
        session.attack_boss(SeatId(1), 10),
        Err(RaidError::BetrayalWindowPending)
    ));
    // Instigator is not in loyalist response queue.
    assert!(matches!(
        session.respond_to_betrayal(SeatId(0), BetrayalResponse::Pass),
        Err(RaidError::NotInResponseQueue(SeatId(0)))
    ));

    // Lossless JSON round-trip mid-betrayal-window.
    let mid_json = serde_json::to_string(&session).expect("serialize mid-window");
    let mut restored: RaccoonRaidSession =
        serde_json::from_str(&mid_json).expect("deserialize mid-window");
    assert_eq!(session.replay_digest(), restored.replay_digest());

    // Loyalists respond and finalize fracture on both twins.
    for s in [&mut session, &mut restored] {
        s.respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
            .expect("march fortifies");
        s.respond_to_betrayal(SeatId(2), BetrayalResponse::BraceForCounterattack)
            .expect("dan heng braces");
        s.respond_to_betrayal(SeatId(3), BetrayalResponse::Pass)
            .expect("silver wolf passes");
        let res = s.finalize_betrayal_window().expect("finalize fracture");
        assert_eq!(
            res.new_alliance,
            AllianceState::ArchTraitorVsLoyalists { traitor: SeatId(0) }
        );
        assert_eq!(res.rallied_loyalists, vec![SeatId(1), SeatId(2), SeatId(3)]);
        assert!(res.bounty_fragments > 0);
        assert!(s.verify_loot_conservation().conserved);
    }
    assert_eq!(session.replay_digest(), restored.replay_digest());

    // Verify rallied loyalist bonuses & bounty escrow.
    assert!(session.players[&SeatId(1)].rally.barrier > 0);
    assert!(
        session.players[&SeatId(2)].rally.bonus_cards_drawn
            > session.players[&SeatId(3)].rally.bonus_cards_drawn
    );
    assert!(session.total_bounty_fragments() > 0);

    // Loyalists eliminate traitor and defeat boss -> CoopJointVictory.
    assert!(
        session
            .attack_player(SeatId(1), SeatId(0), 40)
            .expect("eliminate traitor")
    );
    assert_eq!(session.total_bounty_fragments(), 0);
    assert!(session.verify_loot_conservation().conserved);

    assert!(
        session
            .attack_boss(SeatId(2), 40)
            .expect("dan heng kills boss")
    );
    assert_eq!(session.phase, RaidPhase::Finished);
    assert!(matches!(
        session.outcome,
        Some(RaidOutcome::CoopJointVictory { .. })
    ));
    assert!(session.verify_loot_conservation().conserved);

    // Post-finish calls rejected cleanly.
    assert!(matches!(
        session.advance_turn(),
        Err(RaidError::SessionFinished)
    ));
}

#[test]
fn traitor_victory_paths_escape_eliminate_and_boss_kill_steal() {
    // Path A: ExtractedWithLoot
    {
        let mut s = make_four_player_raid("qa-traitor-escape", 100, 30);
        setup_betrayal_ready(&mut s, 260);
        let _ = s.trigger_betrayal(SeatId(0)).expect("trigger");
        let _ = s.finalize_betrayal_window().expect("finalize");
        s.attempt_traitor_escape(SeatId(0))
            .expect("escape with >= 120 fragments");
        assert!(matches!(
            s.outcome,
            Some(RaidOutcome::ArchTraitorHeistVictory {
                traitor: SeatId(0),
                reason: TraitorVictoryReason::ExtractedWithLoot,
                ..
            })
        ));
        assert!(s.verify_loot_conservation().conserved);
    }

    // Path B: EliminatedAllLoyalists
    {
        let mut s = make_four_player_raid("qa-traitor-elim", 100, 10);
        setup_betrayal_ready(&mut s, 80);
        let _ = s.trigger_betrayal(SeatId(0)).expect("trigger");
        let _ = s.finalize_betrayal_window().expect("finalize");
        for loyalist in [SeatId(1), SeatId(2), SeatId(3)] {
            assert!(
                s.attack_player(SeatId(0), loyalist, 40)
                    .expect("eliminate loyalist")
            );
        }
        assert!(matches!(
            s.outcome,
            Some(RaidOutcome::ArchTraitorHeistVictory {
                traitor: SeatId(0),
                reason: TraitorVictoryReason::EliminatedAllLoyalists,
                ..
            })
        ));
        assert!(s.verify_loot_conservation().conserved);
    }

    // Path C: StoleBossKillingBlow
    {
        let mut s = make_four_player_raid("qa-traitor-steal", 100, 10);
        setup_betrayal_ready(&mut s, 80);
        let _ = s.trigger_betrayal(SeatId(0)).expect("trigger");
        let _ = s.finalize_betrayal_window().expect("finalize");
        assert!(s.attack_boss(SeatId(0), 100).expect("traitor steals kill"));
        assert!(matches!(
            s.outcome,
            Some(RaidOutcome::ArchTraitorHeistVictory {
                traitor: SeatId(0),
                reason: TraitorVictoryReason::StoleBossKillingBlow,
                ..
            })
        ));
        assert!(s.verify_loot_conservation().conserved);
    }
}

#[test]
fn double_betrayal_rejection_cooldown_and_ffa_escalation() {
    let mut s = make_four_player_raid("qa-double-betray", 100, 10);
    setup_betrayal_ready(&mut s, 100);
    let _ = s.trigger_betrayal(SeatId(0)).expect("first betrayal");
    let _ = s.finalize_betrayal_window().expect("finalize first");

    // Same seat cannot betray twice.
    assert!(matches!(
        s.trigger_betrayal(SeatId(0)),
        Err(RaidError::AlreadyTraitor(SeatId(0)))
    ));

    // Another seat blocked by double-betrayal cooldown on the same turn.
    assert!(matches!(
        s.trigger_betrayal(SeatId(1)),
        Err(RaidError::DoubleBetrayalCooldown { .. })
    ));

    // Advance past cooldown -> double betrayal escalates into AllAgainstAll FFA!
    s.advance_turn().expect("advance past cooldown");
    let _ = s.trigger_betrayal(SeatId(1)).expect("second betrayal");
    let res = s.finalize_betrayal_window().expect("finalize second");
    assert_eq!(res.new_alliance, AllianceState::AllAgainstAll);

    // Eliminate two rivals -> last raccoon standing wins FFA.
    assert!(s.attack_player(SeatId(1), SeatId(0), 40).expect("ko 0"));
    assert!(s.attack_player(SeatId(1), SeatId(2), 40).expect("ko 2"));
    assert!(s.attack_player(SeatId(1), SeatId(3), 40).expect("ko 3"));
    assert!(matches!(
        s.outcome,
        Some(RaidOutcome::FfaLastRaccoonStanding {
            winner: SeatId(1),
            ..
        })
    ));
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn eliminated_disconnect_and_self_target_edge_cases() {
    let mut s = make_four_player_raid("qa-edges", 100, 10);
    setup_betrayal_ready(&mut s, 80);

    // Eliminate Seat 3 via boss strike (simulating disconnect/drop before betrayal).
    s.boss_strike_player(SeatId(3), 40)
        .expect("boss eliminates seat 3");

    // Eliminated seat cannot betray or attack boss.
    assert!(matches!(
        s.trigger_betrayal(SeatId(3)),
        Err(RaidError::SeatEliminated(SeatId(3)))
    ));
    assert!(matches!(
        s.attack_boss(SeatId(3), 10),
        Err(RaidError::SeatEliminated(SeatId(3)))
    ));

    // Trigger betrayal from Seat 0: eliminated Seat 3 must NOT be in response queue.
    let win = s.trigger_betrayal(SeatId(0)).expect("trigger betrayal");
    assert!(!win.priority_order.contains(&SeatId(3)));
    let _ = s.finalize_betrayal_window().expect("finalize");

    // Self-target and attacking eliminated seat must fail cleanly.
    assert!(matches!(
        s.attack_player(SeatId(0), SeatId(0), 5),
        Err(RaidError::SelfTargetNotAllowed(SeatId(0)))
    ));
    assert!(matches!(
        s.attack_player(SeatId(0), SeatId(3), 5),
        Err(RaidError::SeatEliminated(SeatId(3)))
    ));

    // Eliminated seat cannot act even after fracture.
    assert!(matches!(
        s.attack_player(SeatId(3), SeatId(0), 5),
        Err(RaidError::SeatEliminated(SeatId(3)))
    ));
    assert!(s.verify_loot_conservation().conserved);
}

use ef_pvpve_raccoon_mode::{
    AHA_COMMERCIAL_NARRATOR_UUID, AllianceState, BACKSTAB_BONUS_DAMAGE, BetrayalGuard,
    BetrayalResponse, DEFAULT_BETRAY_HP_THRESHOLD_PCT, EscalationStage, FORTIFY_BARRIER_BONUS,
    FRAME_NARRATOR_SPEAKER, RALLY_BONUS_MANA, RALLY_CARDS_DRAWN, RaccoonRaidSession, RaidAction,
    RaidError, RaidOutcome, RaidPhase, SeatId, SeatSetup, TraitorVictoryReason, TrashPandaAgenda,
    build_narrator_callout, showcase_pvpve_raccoon_mode,
};

fn default_four_players() -> Vec<SeatSetup> {
    vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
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
    ]
}

fn new_four_player_session(boss_hp: u32, initial_vault: u64) -> RaccoonRaidSession {
    RaccoonRaidSession::new(
        "test-raid-01",
        default_four_players(),
        "Ebon Deer Simulacrum",
        boss_hp,
        initial_vault,
        BetrayalGuard::default(),
    )
    .expect("valid 4-player session")
}

#[test]
fn rejects_invalid_player_counts_and_duplicates() {
    let one = vec![default_four_players().remove(0)];
    assert!(matches!(
        RaccoonRaidSession::new("s1", one, "Boss", 50, 0, BetrayalGuard::default()),
        Err(RaidError::InvalidPlayerCount(1))
    ));

    let mut five = default_four_players();
    five.push(SeatSetup {
        seat: SeatId(4),
        name: "Himeko".to_owned(),
        max_hp: 40,
        starting_fragments: 0,
        agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
    });
    assert!(matches!(
        RaccoonRaidSession::new("s5", five, "Boss", 50, 0, BetrayalGuard::default()),
        Err(RaidError::InvalidPlayerCount(5))
    ));

    let mut dup = default_four_players();
    dup[1].seat = SeatId(0);
    assert!(matches!(
        RaccoonRaidSession::new("sdup", dup, "Boss", 50, 0, BetrayalGuard::default()),
        Err(RaidError::DuplicateSeat(SeatId(0)))
    ));
}

#[test]
fn supports_two_and_three_player_sessions() {
    let two = default_four_players().into_iter().take(2).collect();
    let s2 = RaccoonRaidSession::new("s2", two, "Boss", 50, 20, BetrayalGuard::default())
        .expect("2-player valid");
    assert_eq!(s2.players.len(), 2);
    assert!(s2.verify_loot_conservation().conserved);

    let three = default_four_players().into_iter().take(3).collect();
    let s3 = RaccoonRaidSession::new("s3", three, "Boss", 50, 20, BetrayalGuard::default())
        .expect("3-player valid");
    assert_eq!(s3.players.len(), 3);
    assert!(s3.verify_loot_conservation().conserved);
}

#[test]
fn four_player_coop_joint_victory_splits_vault_evenly_with_remainder() {
    let mut s = new_four_player_session(100, 0);
    s.deposit_loot(
        101,
        Some(("Amber Spindle".to_owned(), "Stellar".to_owned())),
    )
    .expect("deposit");
    s.deposit_loot(0, Some(("Cosmic Die".to_owned(), "Weighted".to_owned())))
        .expect("deposit curio");
    s.deposit_loot(0, Some(("Void Coin".to_owned(), "Negative".to_owned())))
        .expect("deposit curio");

    let killed = s.attack_boss(SeatId(2), 100).expect("killing blow");
    assert!(killed);
    assert_eq!(s.phase, RaidPhase::Finished);
    assert_eq!(s.vault.fragments, 0);
    assert!(s.vault.curios.is_empty());

    match s.outcome.as_ref().expect("outcome") {
        RaidOutcome::CoopJointVictory {
            survivors,
            agendas_completed,
        } => {
            assert_eq!(survivors.len(), 4);
            assert!(agendas_completed.contains(&SeatId(1)));
            assert!(agendas_completed.contains(&SeatId(2)));
            assert!(!agendas_completed.contains(&SeatId(0)));
        }
        other => panic!("expected CoopJointVictory, got {other:?}"),
    }

    // 101 split 4 ways -> killer (Seat 2) receives 26, others receive 25 (plus 10 starting).
    assert_eq!(s.players[&SeatId(2)].fragments, 36);
    assert_eq!(s.players[&SeatId(0)].fragments, 35);
    assert_eq!(s.players[&SeatId(1)].fragments, 35);
    assert_eq!(s.players[&SeatId(3)].fragments, 35);
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn anti_griefing_blocks_turn_one_betrayal() {
    let mut s = new_four_player_session(100, 50);
    let err = s
        .trigger_betrayal(SeatId(0))
        .expect_err("blocked on turn 1");
    assert_eq!(
        err,
        RaidError::BetrayalTooEarly {
            current_turn: 1,
            min_turn: 2
        }
    );
    assert_eq!(s.alliance_state, AllianceState::CoopRaiders);
}

#[test]
fn anti_griefing_blocks_betrayal_when_vault_empty() {
    let mut s = new_four_player_session(100, 0);
    s.advance_turn().expect("turn 2");
    let err = s
        .trigger_betrayal(SeatId(0))
        .expect_err("blocked when vault empty");
    assert_eq!(err, RaidError::VaultEmptyForBetrayal { min_fragments: 1 });
}

#[test]
fn betrayal_allowed_on_turn_two_with_only_curio_in_vault() {
    let mut s = new_four_player_session(100, 0);
    s.advance_turn().expect("turn 2");
    s.deposit_loot(
        0,
        Some(("Lone Trash Lid".to_owned(), "Weighted".to_owned())),
    )
    .expect("deposit curio");
    let w = s.trigger_betrayal(SeatId(0)).expect("allowed with curio");
    assert!(w.warning_banner.contains("RACCOON ALERT"));
    let res = s.finalize_betrayal_window().expect("finalize");
    assert_eq!(res.heist_curios, 1);
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn pvp_attack_is_blocked_during_coop_phase() {
    let mut s = new_four_player_session(100, 40);
    let err = s
        .attack_player(SeatId(0), SeatId(1), 10)
        .expect_err("pvp blocked in co-op");
    assert_eq!(err, RaidError::PvpDisabledInCoop);
}

#[test]
fn betrayal_warning_window_blocks_other_actions_until_finalized() {
    let mut s = new_four_player_session(100, 80);
    s.advance_turn().expect("turn 2");
    let window = s.trigger_betrayal(SeatId(0)).expect("open warning");
    assert_eq!(s.phase, RaidPhase::BetrayalPending);
    assert_eq!(window.priority_order, vec![SeatId(1), SeatId(2), SeatId(3)]);
    assert_eq!(window.next_pending_seat(), Some(SeatId(1)));
    assert!(!window.all_responded());

    assert_eq!(
        s.attack_boss(SeatId(1), 10),
        Err(RaidError::BetrayalWindowPending)
    );
    assert_eq!(s.advance_turn(), Err(RaidError::BetrayalWindowPending));
    assert_eq!(
        s.respond_to_betrayal(SeatId(0), BetrayalResponse::Pass),
        Err(RaidError::NotInResponseQueue(SeatId(0)))
    );

    s.respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("r1");
    s.respond_to_betrayal(SeatId(2), BetrayalResponse::BraceForCounterattack)
        .expect("r2");
    assert!(!s.pending_warning.as_ref().unwrap().all_responded());
    s.respond_to_betrayal(SeatId(3), BetrayalResponse::Pass)
        .expect("r3");
    assert!(s.pending_warning.as_ref().unwrap().all_responded());
    assert_eq!(
        s.pending_warning.as_ref().unwrap().next_pending_seat(),
        None
    );
}

#[test]
fn arch_traitor_flip_vault_heist_emblem_bounty_and_loyalist_rally() {
    let mut s = new_four_player_session(100, 100);
    s.deposit_loot(0, Some(("Relic A".to_owned(), "Stellar".to_owned())))
        .expect("c1");
    s.deposit_loot(0, Some(("Relic B".to_owned(), "Stellar".to_owned())))
        .expect("c2");
    s.deposit_loot(0, Some(("Relic C".to_owned(), "Weighted".to_owned())))
        .expect("c3");
    s.advance_turn().expect("turn 2");

    s.trigger_betrayal(SeatId(0)).expect("open");
    s.respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("fortify");
    s.respond_to_betrayal(SeatId(2), BetrayalResponse::BraceForCounterattack)
        .expect("brace");
    s.respond_to_betrayal(SeatId(3), BetrayalResponse::Pass)
        .expect("pass");

    let res = s.finalize_betrayal_window().expect("finalize");
    assert_eq!(
        res.new_alliance,
        AllianceState::ArchTraitorVsLoyalists { traitor: SeatId(0) }
    );
    // Base 50% - 10% (one FortifyStash) = 40% of 100 = 40.
    assert_eq!(res.heist_fragments, 40);
    // Bounty = 25% of remaining 60 = 15.
    assert_eq!(res.bounty_fragments, 15);
    assert_eq!(s.vault.fragments, 45);
    assert_eq!(s.total_bounty_fragments(), 15);

    let traitor = &s.players[&SeatId(0)];
    assert!(traitor.is_traitor);
    assert_eq!(traitor.stolen_fragments, 40);
    assert_eq!(
        traitor.raccoon_emblem.as_ref().unwrap().title,
        "Golden Trash Crown"
    );

    // Loyalists received BetrayedRally counterbalance.
    assert_eq!(s.players[&SeatId(1)].rally.rally_stacks, 1);
    assert_eq!(
        s.players[&SeatId(1)].rally.bonus_cards_drawn,
        RALLY_CARDS_DRAWN
    );
    assert_eq!(s.players[&SeatId(1)].rally.bonus_mana, RALLY_BONUS_MANA);
    assert_eq!(s.players[&SeatId(1)].rally.barrier, FORTIFY_BARRIER_BONUS);

    assert_eq!(
        s.players[&SeatId(2)].rally.bonus_cards_drawn,
        RALLY_CARDS_DRAWN + 1
    );
    assert_eq!(
        s.players[&SeatId(3)].rally.bonus_cards_drawn,
        RALLY_CARDS_DRAWN
    );
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn bounty_payout_and_stolen_curios_split_on_traitor_elimination() {
    let mut s = new_four_player_session(100, 100);
    s.deposit_loot(0, Some(("Relic 1".to_owned(), "Stellar".to_owned())))
        .expect("c1");
    s.deposit_loot(0, Some(("Relic 2".to_owned(), "Stellar".to_owned())))
        .expect("c2");
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("open");
    let res = s.finalize_betrayal_window().expect("finalize");
    let expected_payout_pool = res.heist_fragments + res.bounty_fragments;

    let before_sum: u64 = [SeatId(1), SeatId(2), SeatId(3)]
        .iter()
        .map(|id| s.players[id].fragments)
        .sum();
    let killed = s
        .attack_player(SeatId(2), SeatId(0), 40)
        .expect("eliminate traitor");
    assert!(killed);
    assert_eq!(s.total_bounty_fragments(), 0);
    assert_eq!(s.players[&SeatId(0)].stolen_fragments, 0);
    assert!(s.players[&SeatId(0)].stolen_curios.is_empty());

    let after_sum: u64 = [SeatId(1), SeatId(2), SeatId(3)]
        .iter()
        .map(|id| s.players[id].fragments)
        .sum();
    assert_eq!(after_sum - before_sum, expected_payout_pool);
    assert_eq!(s.players[&SeatId(2)].eliminations, 1);
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn boss_killing_traitor_returns_bounty_and_stolen_loot_to_vault() {
    let mut s = new_four_player_session(100, 100);
    s.deposit_loot(0, Some(("Curio X".to_owned(), "Weighted".to_owned())))
        .expect("cx");
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("open");
    let res = s.finalize_betrayal_window().expect("finalize");
    let vault_before = s.vault.fragments;

    s.boss_strike_player(SeatId(0), 40)
        .expect("boss downs traitor");
    assert_eq!(s.total_bounty_fragments(), 0);
    assert_eq!(
        s.vault.fragments,
        vault_before + res.heist_fragments + res.bounty_fragments
    );
    assert_eq!(s.vault.curios.len(), 1);
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn double_betrayal_cooldown_blocks_immediate_second_betrayal() {
    let mut s = new_four_player_session(100, 100);
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("1st betrayal");
    s.finalize_betrayal_window().expect("finalize 1st");

    let err = s
        .trigger_betrayal(SeatId(1))
        .expect_err("cooldown active on same turn");
    assert_eq!(err, RaidError::DoubleBetrayalCooldown { ready_on_turn: 3 });
}

#[test]
fn double_betrayal_after_cooldown_escalates_to_ffa_pvpve() {
    let mut s = new_four_player_session(100, 120);
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("1st");
    s.finalize_betrayal_window().expect("fin 1st");

    s.advance_turn().expect("turn 3");
    let w2 = s.trigger_betrayal(SeatId(1)).expect("2nd");
    assert!(w2.warning_banner.contains("DOUBLE BETRAYAL"));
    let res2 = s.finalize_betrayal_window().expect("fin 2nd");
    assert_eq!(res2.new_alliance, AllianceState::AllAgainstAll);
    assert_eq!(s.alliance_state, AllianceState::AllAgainstAll);
    assert!(s.players[&SeatId(0)].is_traitor);
    assert!(s.players[&SeatId(1)].is_traitor);
    assert_eq!(
        s.players[&SeatId(1)].raccoon_emblem.as_ref().unwrap().title,
        "Splintered Dumpster Signet"
    );

    // Boss remains hostile to everyone in FFA.
    s.boss_aoe_attack(5).expect("boss hits everyone");
    assert!(s.players.values().all(|p| p.hp < p.max_hp));
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn chaos_flip_shifts_arch_traitor_mode_into_ffa() {
    let mut s = new_four_player_session(100, 80);
    assert_eq!(s.chaos_flip(SeatId(0)), Err(RaidError::ChaosFlipNotAllowed));

    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("1st");
    s.finalize_betrayal_window().expect("fin");

    assert_eq!(s.chaos_flip(SeatId(1)), Err(RaidError::ChaosFlipNotAllowed));
    s.chaos_flip(SeatId(0)).expect("traitor flips again");
    assert_eq!(s.alliance_state, AllianceState::AllAgainstAll);
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn arch_traitor_wins_by_eliminating_all_loyalists() {
    let mut s = new_four_player_session(100, 80);
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("1st");
    s.finalize_betrayal_window().expect("fin");

    s.attack_player(SeatId(0), SeatId(1), 40).expect("ko 1");
    s.attack_player(SeatId(0), SeatId(2), 40).expect("ko 2");
    s.attack_player(SeatId(0), SeatId(3), 40).expect("ko 3");

    assert_eq!(s.phase, RaidPhase::Finished);
    match s.outcome.as_ref().expect("outcome") {
        RaidOutcome::ArchTraitorHeistVictory {
            traitor,
            reason,
            loot_escaped,
            ..
        } => {
            assert_eq!(*traitor, SeatId(0));
            assert_eq!(*reason, TraitorVictoryReason::EliminatedAllLoyalists);
            assert_eq!(*loot_escaped, 90);
        }
        other => panic!("expected ArchTraitorHeistVictory, got {other:?}"),
    }
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn arch_traitor_wins_by_stealing_final_boss_killing_blow() {
    let mut s = new_four_player_session(100, 80);
    s.advance_turn().expect("turn 2");
    s.attack_boss(SeatId(1), 70).expect("weaken boss to 30%");
    s.trigger_betrayal(SeatId(0)).expect("betray at 30% hp");
    s.finalize_betrayal_window().expect("fin");
    s.attack_boss(SeatId(0), 30).expect("steal boss kill");

    match s.outcome.as_ref().expect("outcome") {
        RaidOutcome::ArchTraitorHeistVictory {
            traitor,
            reason,
            agendas_completed,
            ..
        } => {
            assert_eq!(*traitor, SeatId(0));
            assert_eq!(*reason, TraitorVictoryReason::StoleBossKillingBlow);
            assert!(agendas_completed.contains(&SeatId(0)));
        }
        other => panic!("expected StoleBossKillingBlow, got {other:?}"),
    }
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn arch_traitor_wins_by_extraction_escape_when_threshold_met() {
    let mut s = new_four_player_session(100, 260);
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("1st");
    s.finalize_betrayal_window().expect("fin");

    // Heist = 130 + 10 starting = 140 >= 120 default threshold.
    s.attempt_traitor_escape(SeatId(0))
        .expect("escape succeeds");
    match s.outcome.as_ref().expect("outcome") {
        RaidOutcome::ArchTraitorHeistVictory {
            traitor,
            reason,
            loot_escaped,
            ..
        } => {
            assert_eq!(*traitor, SeatId(0));
            assert_eq!(*reason, TraitorVictoryReason::ExtractedWithLoot);
            assert_eq!(*loot_escaped, 270);
        }
        other => panic!("expected ExtractedWithLoot, got {other:?}"),
    }
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn arch_traitor_escape_denied_below_threshold() {
    let mut s = new_four_player_session(100, 40);
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("1st");
    s.finalize_betrayal_window().expect("fin");

    let err = s
        .attempt_traitor_escape(SeatId(0))
        .expect_err("below loot threshold");
    assert!(matches!(err, RaidError::EscapeNotAllowed { .. }));
}

#[test]
fn ffa_last_raccoon_standing_victory() {
    let mut s = new_four_player_session(100, 100);
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("1st");
    s.finalize_betrayal_window().expect("fin");
    s.chaos_flip(SeatId(0)).expect("ffa");

    s.attack_player(SeatId(3), SeatId(0), 40).expect("ko 0");
    s.attack_player(SeatId(3), SeatId(1), 40).expect("ko 1");
    s.attack_player(SeatId(3), SeatId(2), 40).expect("ko 2");

    assert_eq!(s.phase, RaidPhase::Finished);
    match s.outcome.as_ref().expect("outcome") {
        RaidOutcome::FfaLastRaccoonStanding { winner, .. } => {
            assert_eq!(*winner, SeatId(3));
        }
        other => panic!("expected FfaLastRaccoonStanding, got {other:?}"),
    }
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn ffa_boss_kill_awards_highest_fragment_survivor() {
    let mut s = new_four_player_session(100, 100);
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("1st");
    s.finalize_betrayal_window().expect("fin");
    s.chaos_flip(SeatId(0)).expect("ffa");

    // Seat 0 holds 50 stolen + 10 personal = 60 fragments, highest at table.
    s.attack_boss(SeatId(1), 100).expect("seat 1 kills boss");
    match s.outcome.as_ref().expect("outcome") {
        RaidOutcome::FfaLastRaccoonStanding { winner, .. } => {
            assert_eq!(*winner, SeatId(0));
        }
        other => panic!("expected FfaLastRaccoonStanding, got {other:?}"),
    }
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn boss_wipe_ends_raid_and_conserves_all_loot() {
    let mut s = new_four_player_session(100, 80);
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("1st");
    s.finalize_betrayal_window().expect("fin");

    s.boss_aoe_attack(50).expect("wipe everyone");
    assert_eq!(s.phase, RaidPhase::Finished);
    assert_eq!(
        s.outcome,
        Some(RaidOutcome::BossWipe {
            boss_hp_remaining: 100
        })
    );
    assert_eq!(s.total_bounty_fragments(), 0);
    assert!(s.verify_loot_conservation().conserved);
}

#[test]
fn hidden_agenda_and_betrayal_readiness_strictly_redacted() {
    let mut s = new_four_player_session(100, 80);

    let v0 = s.player_view(SeatId(0));
    assert_eq!(
        v0.my_secret.as_ref().unwrap().agenda,
        TrashPandaAgenda::BetrayWhenBossBelowHpPct {
            hp_pct_threshold: 40
        }
    );
    assert!(!v0.my_secret.as_ref().unwrap().can_betray_now);
    assert!(
        v0.my_secret
            .as_ref()
            .unwrap()
            .betrayal_block_reason
            .is_some()
    );

    // Seat 0 sees own agenda, NO rival agendas.
    for p in &v0.players {
        if p.seat == SeatId(0) {
            assert!(p.revealed_agenda.is_some());
        } else {
            assert!(p.revealed_agenda.is_none());
        }
    }

    // Spectator sees NO agendas before betrayal or finish.
    let spec = s.spectator_view();
    assert!(spec.players.iter().all(|p| p.revealed_agenda.is_none()));

    // Once Seat 0 betrays, Seat 0's agenda becomes publicly visible while rivals stay hidden.
    s.advance_turn().expect("turn 2");
    assert!(s.player_view(SeatId(0)).my_secret.unwrap().can_betray_now);
    s.trigger_betrayal(SeatId(0)).expect("open");
    s.finalize_betrayal_window().expect("fin");

    let v1 = s.player_view(SeatId(1));
    for p in &v1.players {
        if p.seat == SeatId(0) || p.seat == SeatId(1) {
            assert!(p.revealed_agenda.is_some());
        } else {
            assert!(p.revealed_agenda.is_none());
        }
    }

    // After raid finishes, all agendas reveal cleanly.
    s.boss_aoe_attack(50).expect("wipe");
    let spec_end = s.spectator_view();
    assert!(spec_end.players.iter().all(|p| p.revealed_agenda.is_some()));
}

#[test]
fn fifty_randomized_raids_preserve_exact_integer_loot_conservation() {
    struct Xorshift64(u64);
    impl Xorshift64 {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
        fn range(&mut self, upper: u64) -> u64 {
            self.next() % upper
        }
    }

    for seed in 1u64..=50 {
        let mut rng = Xorshift64(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x517c_c1b7_2722_0a95);
        let player_count = 2 + (rng.range(3) as usize);
        let setups: Vec<SeatSetup> = (0..player_count)
            .map(|i| SeatSetup {
                seat: SeatId(i as u8),
                name: format!("Raider {i}"),
                max_hp: 30 + (rng.range(21) as u32),
                starting_fragments: rng.range(15),
                agenda: match rng.range(4) {
                    0 => TrashPandaAgenda::HoardCurios { target: 2 },
                    1 => TrashPandaAgenda::DealKillingBlowToBoss,
                    2 => TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                        hp_pct_threshold: 40,
                    },
                    _ => TrashPandaAgenda::SurviveAsLoyalTrailblazer,
                },
            })
            .collect();

        let mut s = RaccoonRaidSession::new(
            format!("fuzz-{seed}"),
            setups,
            "Swarm King Echo",
            120 + (rng.range(100) as u32),
            rng.range(40),
            BetrayalGuard::default(),
        )
        .expect("valid random session");

        for step in 0..45 {
            if s.phase == RaidPhase::Finished {
                break;
            }
            if s.phase == RaidPhase::BetrayalPending {
                let pending = s
                    .pending_warning
                    .as_ref()
                    .and_then(|w| w.next_pending_seat());
                if let Some(seat) = pending {
                    let resp = match rng.range(3) {
                        0 => BetrayalResponse::Pass,
                        1 => BetrayalResponse::FortifyStash,
                        _ => BetrayalResponse::BraceForCounterattack,
                    };
                    let _ = s.apply_action(RaidAction::RespondToBetrayal {
                        seat,
                        response: resp,
                    });
                } else {
                    let _ = s.apply_action(RaidAction::FinalizeBetrayalWindow);
                }
            } else {
                let seat = SeatId(rng.range(player_count as u64) as u8);
                let target = SeatId(rng.range(player_count as u64) as u8);
                let action = match rng.range(9) {
                    0 => RaidAction::AdvanceTurn,
                    1 => RaidAction::DepositLoot {
                        fragments: 1 + rng.range(35),
                        curio_name: (rng.range(2) == 0).then(|| format!("Curio-{seed}-{step}")),
                        curio_rarity: Some("Weighted".to_owned()),
                    },
                    2 => RaidAction::AttackBoss {
                        attacker: seat,
                        damage: 1 + (rng.range(25) as u32),
                    },
                    3 => RaidAction::AttackPlayer {
                        attacker: seat,
                        target,
                        damage: 1 + (rng.range(20) as u32),
                    },
                    4 => RaidAction::BossAoeAttack {
                        damage: 1 + (rng.range(10) as u32),
                    },
                    5 => RaidAction::BossStrikePlayer {
                        target,
                        damage: 1 + (rng.range(15) as u32),
                    },
                    6 => RaidAction::TriggerBetrayal { seat },
                    7 => RaidAction::ChaosFlip { traitor: seat },
                    _ => RaidAction::AttemptTraitorEscape { traitor: seat },
                };
                let _ = s.apply_action(action);
            }

            let report = s.verify_loot_conservation();
            assert!(
                report.conserved,
                "conservation violated on seed {seed}, step {step}: {report:?}"
            );
        }
    }
}

#[test]
fn replay_digest_is_deterministic_and_sensitive_to_actions() {
    let run = |extra_loot: u64| {
        let mut s = new_four_player_session(100, 50);
        s.deposit_loot(extra_loot, Some(("Die".to_owned(), "Weighted".to_owned())))
            .expect("deposit");
        s.advance_turn().expect("t2");
        s.trigger_betrayal(SeatId(0)).expect("open");
        s.respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
            .expect("fortify");
        s.finalize_betrayal_window().expect("fin");
        s.replay_digest()
    };

    let d1 = run(25);
    let d2 = run(25);
    let d3 = run(26);
    assert_eq!(d1.len(), 16);
    assert_eq!(d1, d2);
    assert_ne!(d1, d3);
}

#[test]
fn fortify_barrier_absorbs_incoming_damage_before_hp() {
    let mut s = new_four_player_session(100, 100);
    s.advance_turn().expect("turn 2");
    s.trigger_betrayal(SeatId(0)).expect("open");
    s.respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("fortify");
    s.finalize_betrayal_window().expect("fin");

    assert_eq!(s.players[&SeatId(1)].rally.barrier, FORTIFY_BARRIER_BONUS);
    s.attack_player(SeatId(0), SeatId(1), 5)
        .expect("partial hit");
    assert_eq!(
        s.players[&SeatId(1)].rally.barrier,
        FORTIFY_BARRIER_BONUS - 5
    );
    assert_eq!(s.players[&SeatId(1)].hp, 40);

    s.attack_player(SeatId(0), SeatId(1), 10)
        .expect("break barrier");
    assert_eq!(s.players[&SeatId(1)].rally.barrier, 0);
    assert_eq!(s.players[&SeatId(1)].hp, 33);
}

#[test]
fn showcase_helper_executes_cleanly_and_serializes_to_json() {
    let showcase = showcase_pvpve_raccoon_mode();
    assert_eq!(showcase.player_count, 4);
    assert!(showcase.turn_one_betrayal_blocked);
    assert!(showcase.warning_banner.contains("RACCOON ALERT"));
    assert!(showcase.conservation.conserved);
    assert_eq!(showcase.replay_digest.len(), 16);
    assert!(matches!(
        showcase.outcome,
        RaidOutcome::CoopJointVictory { .. }
    ));

    let json = serde_json::to_string(&showcase).expect("serialize showcase");
    assert!(json.contains("showcase-trashy-raccoon-v1"));
}

#[test]
fn raccoon_mode_hud_labels_views_and_showcase_are_ascii_safe() {
    let assert_ascii = |label: &str, value: &str| {
        assert!(
            value.is_ascii(),
            "non-ASCII HUD/display glyph found in {label}: {value:?}"
        );
    };

    for agenda in [
        TrashPandaAgenda::HoardCurios { target: 3 },
        TrashPandaAgenda::DealKillingBlowToBoss,
        TrashPandaAgenda::BetrayWhenBossBelowHpPct {
            hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
        },
        TrashPandaAgenda::SurviveAsLoyalTrailblazer,
    ] {
        assert_ascii("agenda.description", &agenda.description());
    }

    let mut s = new_four_player_session(120, 80);
    s.advance_turn().expect("turn 2");
    let w1 = s.trigger_betrayal(SeatId(0)).expect("coop flip warning");
    assert_ascii("warning.coop", &w1.warning_banner);
    let pv = s.player_view(SeatId(1));
    assert_ascii(
        "player_view.json",
        &serde_json::to_string(&pv).expect("player view json"),
    );
    assert_ascii(
        "spectator_view.json",
        &serde_json::to_string(&s.spectator_view()).expect("spectator view json"),
    );
    s.finalize_betrayal_window().expect("finalize first flip");
    assert_ascii(
        "emblem.first",
        &s.players[&SeatId(0)]
            .raccoon_emblem
            .as_ref()
            .expect("emblem")
            .title,
    );

    s.advance_turn().expect("turn 3");
    let w2 = s.trigger_betrayal(SeatId(1)).expect("double flip warning");
    assert_ascii("warning.double", &w2.warning_banner);
    s.finalize_betrayal_window().expect("finalize double flip");
    assert_ascii(
        "emblem.second",
        &s.players[&SeatId(1)]
            .raccoon_emblem
            .as_ref()
            .expect("second emblem")
            .title,
    );

    let showcase = showcase_pvpve_raccoon_mode();
    assert_ascii("showcase.warning_banner", &showcase.warning_banner);
    assert_ascii(
        "showcase.json",
        &serde_json::to_string(&showcase).expect("showcase json"),
    );
}

#[test]
fn betrayal_flip_recovery_and_action_log_replay_preserve_invariants() {
    let mut s = new_four_player_session(120, 100);
    let initial_digest = s.replay_digest();

    // Failed Turn-1 betrayal must not mutate state or digest.
    assert!(s.trigger_betrayal(SeatId(0)).is_err());
    assert_eq!(s.replay_digest(), initial_digest);
    assert_eq!(s.alliance_state, AllianceState::CoopRaiders);
    assert!(s.verify_loot_conservation().conserved);

    let _ = s
        .deposit_loot(
            40,
            Some(("Starlight Receipt".to_owned(), "Stellar".to_owned())),
        )
        .expect("deposit");
    s.advance_turn().expect("turn 2");
    assert!(s.trigger_betrayal(SeatId(0)).is_ok());
    // Pending window rejects unrelated actions until finalized.
    assert!(s.attack_boss(SeatId(1), 10).is_err());
    s.respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("fortify");
    let res = s.finalize_betrayal_window().expect("finalize");
    assert_eq!(
        res.new_alliance,
        AllianceState::ArchTraitorVsLoyalists { traitor: SeatId(0) }
    );
    assert!(s.verify_loot_conservation().conserved);

    // Boss killing traitor returns bounty & stolen loot back to the shared vault.
    s.boss_strike_player(SeatId(0), 100)
        .expect("boss downs traitor");
    assert!(s.verify_loot_conservation().conserved);
    assert_eq!(
        s.bounty_escrow.get(&SeatId(0)).map_or(0, |b| b.fragments),
        0
    );

    // Double-betrayal cooldown blocks immediate re-flip; succeeds after advancing turn.
    assert!(matches!(
        s.trigger_betrayal(SeatId(2)),
        Err(RaidError::DoubleBetrayalCooldown { .. })
    ));
    s.advance_turn().expect("turn 3");
    let _ = s.trigger_betrayal(SeatId(2)).expect("second flip");
    let res2 = s.finalize_betrayal_window().expect("finalize second");
    assert_eq!(res2.new_alliance, AllianceState::AllAgainstAll);
    assert!(s.verify_loot_conservation().conserved);

    // Full action-log replay from fresh initial session yields identical digest and conservation.
    let mut replay = new_four_player_session(120, 100);
    for rec in &s.action_log {
        replay
            .apply_action(rec.action.clone())
            .expect("replay action succeeds");
        assert!(replay.verify_loot_conservation().conserved);
    }
    assert_eq!(replay.replay_digest(), s.replay_digest());
    assert_eq!(replay.alliance_state, s.alliance_state);
    assert_eq!(replay.vault, s.vault);
}

#[test]
fn coop_boss_shield_backstab_bounty_shift_and_aha_narrator_loop() {
    let mut s = new_four_player_session(100, 100).with_boss_shield(40);
    assert_eq!(s.escalation_stage, EscalationStage::CoopShielded);
    assert!(s.boss.shield_active());
    assert_eq!(
        s.latest_callout().unwrap().narrator_uuid,
        AHA_COMMERCIAL_NARRATOR_UUID
    );
    assert_eq!(s.latest_callout().unwrap().speaker, FRAME_NARRATOR_SPEAKER);
    assert!(s.latest_callout().unwrap().commercial_safe);

    // Partial hit drains shield without damaging HP.
    let killed = s.attack_boss(SeatId(1), 25).expect("partial shield hit");
    assert!(!killed);
    assert_eq!(s.boss.shield, 15);
    assert_eq!(s.boss.hp, 100);
    assert_eq!(s.escalation_stage, EscalationStage::CoopShielded);

    // Breaking shield spills remainder into HP and transitions to CoopRaid.
    let killed = s.attack_boss(SeatId(2), 35).expect("break shield");
    assert!(!killed);
    assert_eq!(s.boss.shield, 0);
    assert_eq!(s.boss.hp, 80);
    assert_eq!(s.escalation_stage, EscalationStage::CoopRaid);

    // Advance to turn 2, trigger heel-turn warning and finalize fracture.
    s.advance_turn().expect("turn 2");
    let _ = s.trigger_betrayal(SeatId(0)).expect("heel turn warning");
    assert_eq!(s.escalation_stage, EscalationStage::HeelTurnWarning);
    s.respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("fortify");
    s.finalize_betrayal_window().expect("finalize fracture");
    assert_eq!(s.escalation_stage, EscalationStage::ArchTraitorActive);
    assert_eq!(s.bounty_shift_count, 1);

    // Arch-Traitor backstab applies bonus damage against loyalists.
    let expected = 10 + BACKSTAB_BONUS_DAMAGE;
    assert_eq!(s.backstab_damage_for(SeatId(0), SeatId(2), 10), expected);
    let (ko, dealt) = s
        .attack_player_backstab(SeatId(0), SeatId(2), 10)
        .expect("backstab hit");
    assert!(!ko);
    assert_eq!(dealt, expected);
    assert_eq!(s.players[&SeatId(2)].hp, 40 - expected);

    // Loyalists eliminate traitor -> bounty shifts and escalates cleanly.
    let eliminated = s
        .attack_player(SeatId(1), SeatId(0), 40)
        .expect("claim traitor bounty");
    assert!(eliminated);
    assert_eq!(s.bounty_shift_count, 2);
    assert_eq!(s.escalation_stage, EscalationStage::BountyShifted);

    // Finishing the boss emits CoopVictory callout and conserves all loot.
    let boss_down = s.attack_boss(SeatId(1), 80).expect("slay boss");
    assert!(boss_down);
    assert_eq!(s.escalation_stage, EscalationStage::CoopVictory);
    assert!(s.verify_loot_conservation().conserved);

    // Every emitted narrator callout uses the canonical Commercial UUID, pure ASCII, zero leaks.
    let banned = ["ni", "hilux"].concat();
    assert!(s.narrator_log.len() >= 6);
    for callout in &s.narrator_log {
        assert_eq!(
            callout.narrator_uuid,
            "00613a3b-6460-4b4c-81df-13b06418310e"
        );
        assert!(callout.commercial_safe);
        assert!(callout.line.is_ascii());
        assert!(!callout.line.to_ascii_lowercase().contains(&banned));
    }

    // Deterministic replay digest matches identical shielded walkthrough.
    let mut s2 = new_four_player_session(100, 100).with_boss_shield(40);
    s2.attack_boss(SeatId(1), 25).expect("hit 1");
    s2.attack_boss(SeatId(2), 35).expect("break");
    s2.advance_turn().expect("turn 2");
    s2.trigger_betrayal(SeatId(0)).expect("warn");
    s2.respond_to_betrayal(SeatId(1), BetrayalResponse::FortifyStash)
        .expect("fortify");
    s2.finalize_betrayal_window().expect("fin");
    s2.attack_player_backstab(SeatId(0), SeatId(2), 10)
        .expect("backstab");
    s2.attack_player(SeatId(1), SeatId(0), 40).expect("elim");
    s2.attack_boss(SeatId(1), 80).expect("boss down");
    assert_eq!(s.replay_digest(), s2.replay_digest());
}

#[test]
fn all_narrator_callout_stages_are_ascii_commercial_and_spoiler_free() {
    let banned = ["ni", "hilux"].concat();
    for stage in [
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
    ] {
        let callout = build_narrator_callout(stage, "Stelle", 42);
        assert_eq!(callout.narrator_uuid, AHA_COMMERCIAL_NARRATOR_UUID);
        assert_eq!(callout.speaker, FRAME_NARRATOR_SPEAKER);
        assert!(callout.commercial_safe);
        assert!(callout.line.is_ascii());
        assert!(!callout.line.to_ascii_lowercase().contains(&banned));
    }
}

#[test]
fn ffa_escalation_and_shield_digest_sensitivity() {
    let shielded = new_four_player_session(100, 80).with_boss_shield(30);
    let unshielded = new_four_player_session(100, 80);
    assert_ne!(shielded.replay_digest(), unshielded.replay_digest());

    let mut ffa = new_four_player_session(100, 80);
    ffa.advance_turn().expect("turn 2");
    ffa.trigger_betrayal(SeatId(0)).expect("flip 1");
    ffa.finalize_betrayal_window().expect("fin 1");
    ffa.chaos_flip(SeatId(0)).expect("chaos flip");
    assert_eq!(ffa.escalation_stage, EscalationStage::FfaEscalation);
    assert_eq!(
        ffa.latest_callout().unwrap().narrator_uuid,
        AHA_COMMERCIAL_NARRATOR_UUID
    );
    ffa.attack_player(SeatId(1), SeatId(0), 40).expect("ko 0");
    ffa.attack_player(SeatId(1), SeatId(2), 40).expect("ko 2");
    ffa.attack_player(SeatId(1), SeatId(3), 40).expect("ko 3");
    assert_eq!(ffa.escalation_stage, EscalationStage::FfaVictory);
    assert!(ffa.verify_loot_conservation().conserved);
}

//! Comprehensive tests for the 2-4p Co-Op and Trashy Raccoon 1v3 betrayal raid engine.

use ef_commander_lobby::CommanderRoom;
use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{
    BADGE_ARCH_RACCOON, BADGE_BOUNTY_HUNTER, BADGE_LOYAL_TRAILBLAZER, BADGE_TRASH_CAN_SURVIVOR,
    BetrayalPlan, DEFAULT_AHA_ANNOUNCEMENT_CUE, DEFAULT_BASE_BOSS_HP, DEFAULT_SEAT_STARTING_GOLD,
    DamageTarget, PvPvERaidSession, RaidError, RaidPhase, arm_betrayal_plan, derive_secret_token,
    settle_raid, simulate_pvpve_raccoon_betrayal, trigger_raccoon_betrayal,
};
use ef_roguelike_pvpve::{Allegiance, BetrayalLobbyRule, DEFAULT_EXTRACTION_STASH_TARGET};

fn enabled_rule() -> BetrayalLobbyRule {
    BetrayalLobbyRule::PvPvEBetrayalEnabled {
        extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
        max_syndicate_size: 2,
    }
}

fn new_four_seat_session(rule: BetrayalLobbyRule, vault: u32) -> PvPvERaidSession {
    PvPvERaidSession::new(
        "test-raid-01",
        vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
        rule,
        "Star-Crusher Trashlord",
        DEFAULT_BASE_BOSS_HP,
        DEFAULT_SEAT_STARTING_GOLD,
        vault,
    )
    .expect("valid 4-seat session")
}

#[test]
fn seat_count_bounds_and_uniqueness_are_enforced() {
    for count in [0usize, 1, 5] {
        let seats: Vec<PlayerId> = (1..=count)
            .map(|i| PlayerId(u32::try_from(i).expect("small seat index")))
            .collect();
        let err = PvPvERaidSession::new("bad-seats", seats, enabled_rule(), "Boss", 100, 50, 100)
            .expect_err("invalid seat count must fail");
        assert_eq!(err, RaidError::InvalidSeatCount { count });
    }

    for count in [2usize, 3, 4] {
        let seats: Vec<PlayerId> = (1..=count)
            .map(|i| PlayerId(u32::try_from(i).expect("small seat index")))
            .collect();
        let session =
            PvPvERaidSession::new("ok-seats", seats, enabled_rule(), "Boss", 100, 50, 100)
                .expect("valid 2..=4 seat session");
        assert_eq!(session.seats.len(), count);
        assert_eq!(session.phase, RaidPhase::Lobby);
    }

    let dup_err = PvPvERaidSession::new(
        "dup-seats",
        vec![PlayerId(1), PlayerId(1)],
        enabled_rule(),
        "Boss",
        100,
        50,
        100,
    )
    .expect_err("duplicate seats must fail");
    assert_eq!(
        dup_err,
        RaidError::DuplicateSeat {
            player_id: PlayerId(1)
        }
    );
}

#[test]
fn from_commander_room_and_currency_wars_boss_scaling() {
    let mut room = CommanderRoom::new("astral-raid", PlayerId(10), "Stelle", "Baseballer");
    room.join(PlayerId(11), "March 7th", "Ice")
        .expect("seat 2 joins");
    room.join(PlayerId(12), "Dan Heng", "Spear")
        .expect("seat 3 joins");

    let session =
        PvPvERaidSession::from_commander_room(&room, enabled_rule(), "Doomsday Trash", 100, 40, 80)
            .expect("session created from commander room");
    assert_eq!(session.session_id, "astral-raid");
    assert_eq!(session.seats.len(), 3);
    // 3 seats => base 100 * (100 + 75 * 2) / 100 = 250 HP.
    assert_eq!(session.boss_max_hp, 250);
    assert_eq!(session.boss_hp, 250);
    assert_eq!(session.boss_plan.seat_count, 3);
    assert_eq!(session.initial_total_gold, 3 * 40 + 80);
}

#[test]
fn vault_contributions_conserve_gold_and_validate_errors() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    let initial = session.total_gold_in_circulation();

    let err_zero = session
        .contribute_to_vault(PlayerId(1), 0)
        .expect_err("zero contribution rejected");
    assert_eq!(
        err_zero,
        RaidError::ZeroAmount {
            action: "contribute_to_vault"
        }
    );

    let err_over = session
        .contribute_to_vault(PlayerId(1), 51)
        .expect_err("overdraft contribution rejected");
    assert_eq!(
        err_over,
        RaidError::InsufficientGold {
            player_id: PlayerId(1),
            requested: 51,
            available: 50,
        }
    );

    let err_unknown = session
        .contribute_to_vault(PlayerId(99), 10)
        .expect_err("unknown seat rejected");
    assert_eq!(
        err_unknown,
        RaidError::UnknownSeat {
            player_id: PlayerId(99)
        }
    );

    let vault = session
        .contribute_to_vault(PlayerId(1), 25)
        .expect("valid contribution");
    assert_eq!(vault, 125);
    assert_eq!(session.seats[&PlayerId(1)].personal_gold, 25);
    assert_eq!(session.total_gold_in_circulation(), initial);
}

#[test]
fn pure_coop_victory_conserves_economy_and_awards_loyal_badges() {
    let mut session = new_four_seat_session(BetrayalLobbyRule::PureCoOpOnly, 100);
    session.start_boss_fight().expect("start fight");
    let boss_hp = session.boss_max_hp;
    let out = session
        .attack_boss(PlayerId(1), boss_hp)
        .expect("slay boss");
    assert!(out.target_defeated);
    assert_eq!(out.target, DamageTarget::Boss);
    assert_eq!(out.phase_after, RaidPhase::SurvivorsWin);
    assert_eq!(session.seats[&PlayerId(1)].damage_dealt_to_boss, boss_hp);

    let report = settle_raid(&session).expect("settle coop victory");
    assert!(report.economy_conserved);
    assert_eq!(report.unallocated_gold, 0);
    assert_eq!(report.unallocated_shards, 0);
    assert_eq!(report.total_gold_distributed, session.initial_total_gold);
    assert_eq!(
        report.total_shards_distributed,
        session.initial_total_shards
    );
    for payout in &report.payouts {
        assert!(!payout.is_betrayer);
        assert_eq!(payout.title_badge, BADGE_LOYAL_TRAILBLAZER);
        assert_eq!(payout.vault_share_gold, 25);
        assert_eq!(payout.final_gold, 75);
        assert_eq!(payout.shards, 25);
    }
}

#[test]
fn pure_coop_lobby_blocks_arming_and_triggering_betrayal() {
    let mut session = new_four_seat_session(BetrayalLobbyRule::PureCoOpOnly, 100);
    session.start_boss_fight().expect("start fight");
    let plan = BetrayalPlan::new(PlayerId(2), 50, DEFAULT_AHA_ANNOUNCEMENT_CUE).expect("plan");
    let err_arm = arm_betrayal_plan(&mut session, plan, "secret").expect_err("must block arm");
    assert_eq!(err_arm, RaidError::BetrayalDisabled);

    let err_trig =
        trigger_raccoon_betrayal(&mut session, PlayerId(2), "secret").expect_err("must block");
    assert_eq!(err_trig, RaidError::BetrayalDisabled);
}

#[test]
fn betrayal_plan_enforces_heist_percentage_bounds() {
    assert_eq!(
        BetrayalPlan::new(PlayerId(1), 34, "cue").expect_err("below min"),
        RaidError::InvalidLootHeistPct { pct: 34 }
    );
    assert_eq!(
        BetrayalPlan::new(PlayerId(1), 61, "cue").expect_err("above max"),
        RaidError::InvalidLootHeistPct { pct: 61 }
    );
    for pct in [35u8, 50, 60] {
        let plan = BetrayalPlan::new(PlayerId(1), pct, "cue").expect("valid pct");
        assert_eq!(plan.loot_heist_pct, pct);
    }
}

#[test]
fn trigger_betrayal_rejects_bad_token_and_unarmed_seat_without_mutation() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    session.start_boss_fight().expect("start fight");

    let unarmed_err =
        trigger_raccoon_betrayal(&mut session, PlayerId(1), "nope").expect_err("unarmed rejected");
    assert_eq!(
        unarmed_err,
        RaidError::NoBetrayalPlan {
            player_id: PlayerId(1)
        }
    );

    let plan = BetrayalPlan::new(PlayerId(2), 45, "aha-cue").expect("valid plan");
    arm_betrayal_plan(&mut session, plan, "correct-token").expect("arm plan");
    let pre_gold = session.team_vault_gold;

    let bad_tok_err = trigger_raccoon_betrayal(&mut session, PlayerId(2), "wrong-token")
        .expect_err("wrong token rejected");
    assert_eq!(
        bad_tok_err,
        RaidError::InvalidSecretToken {
            player_id: PlayerId(2)
        }
    );
    assert_eq!(session.phase, RaidPhase::CoOpBossFight);
    assert_eq!(session.team_vault_gold, pre_gold);
    assert_eq!(session.active_betrayer, None);
    assert!(!session.seats[&PlayerId(2)].is_betrayer);
}

#[test]
fn atomic_heist_flips_phase_emits_cue_and_conserves_odd_vault_gold() {
    // Use an odd vault amount (101) and non-round pct (37) to test exact integer rounding.
    let mut session = new_four_seat_session(enabled_rule(), 101);
    let initial_total = session.total_gold_in_circulation();
    session.start_boss_fight().expect("start fight");

    let token = derive_secret_token(&session.session_id, PlayerId(3), 42);
    let plan = BetrayalPlan::new(PlayerId(3), 37, "aha-spotlight-reveal").expect("plan");
    arm_betrayal_plan(&mut session, plan, token.clone()).expect("arm");

    let ev = trigger_raccoon_betrayal(&mut session, PlayerId(3), &token).expect("trigger");
    // floor(101 * 37 / 100) = 37; remaining = 64; bounty = 32; vault = 32.
    assert_eq!(ev.gold_stolen, 37);
    assert_eq!(ev.bounty_pool_assigned, 32);
    assert_eq!(ev.remaining_team_vault, 32);
    assert_eq!(ev.new_phase, RaidPhase::BetrayalRevealed1v3);
    assert_eq!(ev.survivor_count, 3);
    assert_eq!(ev.aha_announcement_cue, "aha-spotlight-reveal");
    assert_eq!(session.emitted_cues, vec!["aha-spotlight-reveal"]);
    assert_eq!(session.seats[&PlayerId(3)].personal_gold, 87);
    assert_eq!(session.seats[&PlayerId(3)].bounty_value, 32);
    assert!(session.seats[&PlayerId(3)].is_betrayer);
    assert_eq!(session.bounty_escrow_gold, 32);
    assert_eq!(session.total_gold_in_circulation(), initial_total);

    // One more odd vault check (vault = 1, pct = 60 => stolen = 0, bounty = 1, vault = 0).
    let mut tiny = new_four_seat_session(enabled_rule(), 1);
    let tiny_initial = tiny.total_gold_in_circulation();
    tiny.start_boss_fight().expect("start tiny");
    let tiny_plan = BetrayalPlan::new(PlayerId(1), 60, "tiny-cue").expect("tiny plan");
    arm_betrayal_plan(&mut tiny, tiny_plan, "tok").expect("arm tiny");
    let tiny_ev = trigger_raccoon_betrayal(&mut tiny, PlayerId(1), "tok").expect("trigger tiny");
    assert_eq!(tiny_ev.gold_stolen, 0);
    assert_eq!(tiny_ev.bounty_pool_assigned, 1);
    assert_eq!(tiny_ev.remaining_team_vault, 0);
    assert_eq!(tiny.total_gold_in_circulation(), tiny_initial);
}

#[test]
fn double_betrayal_and_second_betrayer_are_strictly_rejected() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    session.start_boss_fight().expect("start fight");

    let plan1 = BetrayalPlan::new(PlayerId(1), 50, "cue-1").expect("plan1");
    arm_betrayal_plan(&mut session, plan1.clone(), "tok-1").expect("arm 1");
    assert_eq!(
        arm_betrayal_plan(&mut session, plan1, "tok-1b").expect_err("double arm rejected"),
        RaidError::DoubleBetrayal {
            player_id: PlayerId(1)
        }
    );

    let plan2 = BetrayalPlan::new(PlayerId(2), 45, "cue-2").expect("plan2");
    arm_betrayal_plan(&mut session, plan2, "tok-2").expect("arm 2");

    trigger_raccoon_betrayal(&mut session, PlayerId(1), "tok-1").expect("trigger 1");
    assert_eq!(
        trigger_raccoon_betrayal(&mut session, PlayerId(1), "tok-1")
            .expect_err("double betrayal rejected"),
        RaidError::DoubleBetrayal {
            player_id: PlayerId(1)
        }
    );
    assert_eq!(
        trigger_raccoon_betrayal(&mut session, PlayerId(2), "tok-2")
            .expect_err("second betrayer rejected"),
        RaidError::BetrayalAlreadyActive {
            active_betrayer: PlayerId(1)
        }
    );
}

#[test]
fn eliminated_player_and_lobby_phase_cannot_trigger_betrayal() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    let plan = BetrayalPlan::new(PlayerId(4), 50, "cue").expect("plan");
    arm_betrayal_plan(&mut session, plan, "tok").expect("arm");

    let lobby_err =
        trigger_raccoon_betrayal(&mut session, PlayerId(4), "tok").expect_err("lobby rejected");
    assert_eq!(
        lobby_err,
        RaidError::InvalidPhase {
            expected: "co_op_boss_fight",
            actual: RaidPhase::Lobby,
        }
    );

    session.start_boss_fight().expect("start fight");
    let _ = session
        .apply_boss_strike(PlayerId(4), 99)
        .expect("boss eliminates seat 4");
    assert!(!session.seats[&PlayerId(4)].alive);

    let dead_err =
        trigger_raccoon_betrayal(&mut session, PlayerId(4), "tok").expect_err("dead rejected");
    assert_eq!(
        dead_err,
        RaidError::PlayerEliminated {
            player_id: PlayerId(4)
        }
    );
}

#[test]
fn friendly_fire_and_self_attacks_are_blocked() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    session.start_boss_fight().expect("start fight");

    let coop_pvp_err = session
        .attack_seat(PlayerId(1), PlayerId(2), 10)
        .expect_err("no pvp in coop phase");
    assert_eq!(
        coop_pvp_err,
        RaidError::InvalidPhase {
            expected: "betrayal_revealed_1v3",
            actual: RaidPhase::CoOpBossFight,
        }
    );

    let plan = BetrayalPlan::new(PlayerId(4), 50, "cue").expect("plan");
    arm_betrayal_plan(&mut session, plan, "tok").expect("arm");
    trigger_raccoon_betrayal(&mut session, PlayerId(4), "tok").expect("trigger");

    let ff_err = session
        .attack_seat(PlayerId(1), PlayerId(2), 10)
        .expect_err("loyalist friendly fire rejected");
    assert_eq!(
        ff_err,
        RaidError::FriendlyFireDisabled {
            attacker: PlayerId(1),
            target: PlayerId(2),
        }
    );

    let self_err = session
        .attack_seat(PlayerId(4), PlayerId(4), 10)
        .expect_err("self attack rejected");
    assert_eq!(
        self_err,
        RaidError::InvalidTarget {
            attacker: PlayerId(4),
            target: PlayerId(4),
            reason: "cannot target self",
        }
    );
}

#[test]
fn bounty_claim_and_survivor_victory_assign_bounty_hunter_badge() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    session.start_boss_fight().expect("start fight");

    let plan = BetrayalPlan::new(PlayerId(4), 50, "cue").expect("plan");
    arm_betrayal_plan(&mut session, plan, "tok").expect("arm");
    let ev = trigger_raccoon_betrayal(&mut session, PlayerId(4), "tok").expect("trigger");
    assert_eq!(ev.gold_stolen, 50);
    assert_eq!(ev.bounty_pool_assigned, 25);
    assert_eq!(ev.remaining_team_vault, 25);

    let kill = session
        .attack_seat(PlayerId(2), PlayerId(4), 40)
        .expect("bounty kill");
    assert!(kill.target_defeated);
    assert_eq!(kill.bounty_claimed_by, Some(PlayerId(2)));
    assert_eq!(kill.bounty_gold_claimed, 25);
    assert_eq!(session.bounty_escrow_gold, 0);
    assert_eq!(session.seats[&PlayerId(2)].personal_gold, 75);
    assert_eq!(session.seats[&PlayerId(4)].bounty_value, 0);
    // Boss still alive => phase stays active until boss dies.
    assert_eq!(kill.phase_after, RaidPhase::BetrayalRevealed1v3);

    let remaining_boss = u32::try_from(session.boss_hp).expect("positive boss hp");
    let fin = session
        .attack_boss(PlayerId(1), remaining_boss)
        .expect("finish boss");
    assert_eq!(fin.phase_after, RaidPhase::SurvivorsWin);

    let report = settle_raid(&session).expect("settle");
    assert!(report.economy_conserved);
    assert_eq!(report.total_gold_distributed, session.initial_total_gold);
    assert_eq!(report.unallocated_gold, 0);
    assert_eq!(
        report.total_shards_distributed,
        session.initial_total_shards
    );
    assert_eq!(report.unallocated_shards, 0);

    let by_id = |id: PlayerId| {
        report
            .payouts
            .iter()
            .find(|p| p.player_id == id)
            .expect("payout present")
    };
    assert_eq!(by_id(PlayerId(2)).title_badge, BADGE_BOUNTY_HUNTER);
    assert_eq!(by_id(PlayerId(1)).title_badge, BADGE_LOYAL_TRAILBLAZER);
    assert_eq!(by_id(PlayerId(3)).title_badge, BADGE_LOYAL_TRAILBLAZER);
    assert_eq!(by_id(PlayerId(4)).title_badge, BADGE_ARCH_RACCOON);
    assert_eq!(by_id(PlayerId(4)).shards, 0);
}

#[test]
fn arch_raccoon_wins_by_eliminating_loyalists_and_sweeps_entire_pool() {
    let mut session = new_four_seat_session(enabled_rule(), 120);
    session.start_boss_fight().expect("start fight");
    let plan = BetrayalPlan::new(PlayerId(1), 50, "cue").expect("plan");
    arm_betrayal_plan(&mut session, plan, "tok").expect("arm");
    trigger_raccoon_betrayal(&mut session, PlayerId(1), "tok").expect("trigger");

    let _ = session
        .attack_seat(PlayerId(1), PlayerId(2), 40)
        .expect("ko p2");
    let _ = session
        .attack_seat(PlayerId(1), PlayerId(3), 40)
        .expect("ko p3");
    let final_hit = session
        .attack_seat(PlayerId(1), PlayerId(4), 40)
        .expect("ko p4");
    assert_eq!(final_hit.phase_after, RaidPhase::ArchRaccoonWins);

    let report = settle_raid(&session).expect("settle");
    assert!(report.economy_conserved);
    assert_eq!(report.unallocated_gold, 0);
    assert_eq!(report.unallocated_shards, 0);
    let p1 = report
        .payouts
        .iter()
        .find(|p| p.player_id == PlayerId(1))
        .expect("p1 payout");
    assert_eq!(p1.title_badge, BADGE_ARCH_RACCOON);
    // P1 keeps starting 50 + heist 60 + escrow 30 + remaining vault 30 = 170.
    assert_eq!(p1.final_gold, 170);
    assert_eq!(p1.shards, session.initial_total_shards);
    for id in [PlayerId(2), PlayerId(3), PlayerId(4)] {
        let p = report
            .payouts
            .iter()
            .find(|row| row.player_id == id)
            .expect("loyalist payout");
        assert_eq!(p.title_badge, BADGE_TRASH_CAN_SURVIVOR);
        assert_eq!(p.final_gold, 50);
        assert_eq!(p.shards, 0);
    }
}

#[test]
fn arch_raccoon_wins_if_boss_falls_with_only_betrayer_alive() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    session.start_boss_fight().expect("start fight");
    let plan = BetrayalPlan::new(PlayerId(1), 40, "cue").expect("plan");
    arm_betrayal_plan(&mut session, plan, "tok").expect("arm");
    trigger_raccoon_betrayal(&mut session, PlayerId(1), "tok").expect("trigger");

    // Boss drops all loyalists first while betrayer survives.
    let _ = session
        .apply_boss_strike(PlayerId(2), 40)
        .expect("boss downs p2");
    let _ = session
        .apply_boss_strike(PlayerId(3), 40)
        .expect("boss downs p3");
    // Killing the boss after all loyalists are down yields ArchRaccoonWins immediately on last loyalist ko.
    let last = session
        .apply_boss_strike(PlayerId(4), 40)
        .expect("boss downs p4");
    assert_eq!(last.phase_after, RaidPhase::ArchRaccoonWins);

    let report = settle_raid(&session).expect("settle");
    assert!(report.economy_conserved);
    assert_eq!(report.final_phase, RaidPhase::ArchRaccoonWins);
}

#[test]
fn boss_aoe_wipe_sets_boss_wins_and_accounts_for_unallocated_pool() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    session.start_boss_fight().expect("start fight");
    let plan = BetrayalPlan::new(PlayerId(2), 50, "cue").expect("plan");
    arm_betrayal_plan(&mut session, plan, "tok").expect("arm");
    trigger_raccoon_betrayal(&mut session, PlayerId(2), "tok").expect("trigger");

    let outcomes = session.apply_boss_aoe(40).expect("aoe wipes all 4 seats");
    assert_eq!(outcomes.len(), 4);
    assert!(outcomes.iter().all(|o| o.target_defeated));
    assert_eq!(session.phase, RaidPhase::BossWins);

    let report = settle_raid(&session).expect("settle boss win");
    assert!(report.economy_conserved);
    // Remaining vault (25) + unclaimed bounty escrow (25) retained by boss.
    assert_eq!(report.unallocated_gold, 50);
    assert_eq!(
        report.total_gold_distributed + report.unallocated_gold,
        report.total_gold_pool
    );
    assert_eq!(report.total_shards_distributed, 0);
    assert_eq!(report.unallocated_shards, report.total_shards_pool);
}

#[test]
fn settle_raid_rejects_non_terminal_phases() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    assert_eq!(
        settle_raid(&session).expect_err("lobby non-terminal"),
        RaidError::RaidNotTerminal {
            phase: RaidPhase::Lobby
        }
    );
    session.start_boss_fight().expect("start fight");
    assert_eq!(
        settle_raid(&session).expect_err("coop non-terminal"),
        RaidError::RaidNotTerminal {
            phase: RaidPhase::CoOpBossFight
        }
    );
    let plan = BetrayalPlan::new(PlayerId(1), 50, "cue").expect("plan");
    arm_betrayal_plan(&mut session, plan, "tok").expect("arm");
    trigger_raccoon_betrayal(&mut session, PlayerId(1), "tok").expect("trigger");
    assert_eq!(
        settle_raid(&session).expect_err("1v3 non-terminal"),
        RaidError::RaidNotTerminal {
            phase: RaidPhase::BetrayalRevealed1v3
        }
    );
}

#[test]
fn pvpve_state_projection_and_json_snapshot_roundtrip() {
    let mut session = new_four_seat_session(enabled_rule(), 100);
    session.start_boss_fight().expect("start fight");
    let plan = BetrayalPlan::new(PlayerId(3), 55, "cue-aha").expect("plan");
    arm_betrayal_plan(&mut session, plan, "secret-xyz").expect("arm");
    trigger_raccoon_betrayal(&mut session, PlayerId(3), "secret-xyz").expect("trigger");

    let projected = session.to_pvpve_state();
    assert!(matches!(
        projected.seats.get(&PlayerId(3)),
        Some(Allegiance::OvertRaccoon { .. })
    ));
    assert!(matches!(
        projected.seats.get(&PlayerId(1)),
        Some(Allegiance::Loyalist)
    ));
    assert_eq!(projected.emitted_cues, vec!["cue-aha"]);

    let json = session.to_snapshot_json().expect("serialize json");
    let restored = PvPvERaidSession::from_snapshot_json(&json).expect("deserialize json");
    assert_eq!(restored, session);
}

#[test]
fn simulate_pvpve_raccoon_betrayal_is_deterministic_across_all_branches() {
    let r0_a = simulate_pvpve_raccoon_betrayal(0);
    let r0_b = simulate_pvpve_raccoon_betrayal(0);
    assert_eq!(r0_a, r0_b);
    assert_eq!(r0_a.final_phase, RaidPhase::SurvivorsWin);
    assert!(r0_a.economy_conserved);

    let r1 = simulate_pvpve_raccoon_betrayal(1 << 8);
    assert_eq!(r1.final_phase, RaidPhase::ArchRaccoonWins);
    assert!(r1.economy_conserved);

    let r2 = simulate_pvpve_raccoon_betrayal(2 << 8);
    assert_eq!(r2.final_phase, RaidPhase::BossWins);
    assert!(r2.economy_conserved);

    for report in [&r0_a, &r1, &r2] {
        assert_eq!(report.player_count, 4);
        assert_eq!(
            report.betrayal_event.new_phase,
            RaidPhase::BetrayalRevealed1v3
        );
        assert_eq!(
            report.betrayal_event.aha_announcement_cue,
            DEFAULT_AHA_ANNOUNCEMENT_CUE
        );
        assert!(!report.emitted_cues.is_empty());
    }
}

#[test]
fn pure_coop_wipe_and_bounty_dead_betrayer_boss_kill_conserve_economy() {
    let mut coop = new_four_seat_session(BetrayalLobbyRule::PureCoOpOnly, 100);
    coop.start_boss_fight().expect("start coop");
    let _ = coop.apply_boss_aoe(40).expect("wipe coop");
    assert_eq!(coop.phase, RaidPhase::BossWins);
    let coop_report = settle_raid(&coop).expect("settle coop wipe");
    assert!(coop_report.economy_conserved);
    assert_eq!(coop_report.unallocated_gold, 100);
    assert_eq!(coop_report.unallocated_shards, coop.initial_total_shards);

    // If the boss kills the betrayer (no loyalist killer), remaining loyalists inherit the escrow on boss kill.
    let mut session = new_four_seat_session(enabled_rule(), 100);
    session.start_boss_fight().expect("start fight");
    let plan = BetrayalPlan::new(PlayerId(4), 50, "cue").expect("plan");
    arm_betrayal_plan(&mut session, plan, "tok").expect("arm");
    trigger_raccoon_betrayal(&mut session, PlayerId(4), "tok").expect("trigger");
    let _ = session
        .apply_boss_strike(PlayerId(4), 40)
        .expect("boss downs betrayer");
    assert_eq!(session.bounty_escrow_gold, 25);
    let rem = u32::try_from(session.boss_hp).expect("positive boss hp");
    let _ = session.attack_boss(PlayerId(1), rem).expect("slay boss");
    assert_eq!(session.phase, RaidPhase::SurvivorsWin);
    let report = settle_raid(&session).expect("settle");
    assert!(report.economy_conserved);
    assert_eq!(report.unallocated_gold, 0);
    assert_eq!(report.total_gold_distributed, session.initial_total_gold);
    // All 3 living loyalists split 25 vault + 25 escrow = 50 (17, 17, 16) + 50 personal.
    let p4 = report
        .payouts
        .iter()
        .find(|p| p.player_id == PlayerId(4))
        .expect("p4");
    assert_eq!(p4.title_badge, BADGE_ARCH_RACCOON);
    assert_eq!(p4.shards, 0);
}

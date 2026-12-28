use ef_commander_politics_hud::{
    COMMANDER_DANGER_THRESHOLD, COMMANDER_LETHAL_THRESHOLD, CommanderDamageAlertKind,
    DayNightState, DealKind, DealStatus, MAX_RING_TEMPTS_LEVEL, POISON_LETHAL_THRESHOLD,
    PoliticsActionKind, PoliticsHudController, PoliticsHudError, SeatBoardInput, UndercityRoom,
};
use serde_json::Value;

#[test]
fn partner_commander_damage_lethality_independent_across_both_slots() {
    let mut hud = PoliticsHudController::new_commander_pod();

    // 20 from slot 0 + 20 from slot 1 = 40 combined, yet STILL non-lethal per CR 903.10a.
    let a0 = hud.record_commander_damage(0, 0, 2, 20).unwrap();
    let a1 = hud.record_commander_damage(0, 1, 2, 20).unwrap();
    assert_eq!(a0.len(), 1);
    assert_eq!(a0[0].kind, CommanderDamageAlertKind::DangerAlert);
    assert_eq!(a0[0].commander_slot, 0);
    assert_eq!(a1.len(), 1);
    assert_eq!(a1[0].kind, CommanderDamageAlertKind::DangerAlert);
    assert_eq!(a1[0].commander_slot, 1);
    assert!(!hud.commander_damage().is_lethal_to(2));
    assert_eq!(hud.commander_damage().max_damage_dealt_by(0), 20);

    // Push slot 1 alone to 21: slot 1 becomes lethal, slot 0 stays DangerAlert (20).
    let lethal1 = hud.record_commander_damage(0, 1, 2, 1).unwrap();
    assert_eq!(lethal1.len(), 1);
    assert_eq!(lethal1[0].commander_slot, 1);
    assert_eq!(
        lethal1[0].kind,
        CommanderDamageAlertKind::LethalCommanderDamage
    );
    assert_eq!(lethal1[0].total_damage, COMMANDER_LETHAL_THRESHOLD);
    assert!(hud.commander_damage().is_lethal_to(2));

    let active = hud.commander_damage().active_alerts();
    assert_eq!(active.len(), 2);
    let slot0_alert = active.iter().find(|a| a.commander_slot == 0).unwrap();
    let slot1_alert = active.iter().find(|a| a.commander_slot == 1).unwrap();
    assert_eq!(slot0_alert.kind, CommanderDamageAlertKind::DangerAlert);
    assert_eq!(slot0_alert.total_damage, 20);
    assert_eq!(
        slot1_alert.kind,
        CommanderDamageAlertKind::LethalCommanderDamage
    );
    assert_eq!(slot1_alert.total_damage, 21);

    // Now push slot 0 to 21 independently and confirm a fresh lethal alert fires for slot 0 only.
    let lethal0 = hud.record_commander_damage(0, 0, 2, 1).unwrap();
    assert_eq!(lethal0.len(), 1);
    assert_eq!(lethal0[0].commander_slot, 0);
    assert_eq!(
        lethal0[0].kind,
        CommanderDamageAlertKind::LethalCommanderDamage
    );

    // Follow-up hits after lethal do NOT re-emit crossing alerts, and saturate safely at u16::MAX.
    let repeat = hud.record_commander_damage(0, 1, 2, u16::MAX).unwrap();
    assert!(repeat.is_empty());
    assert_eq!(
        hud.commander_damage().damage_dealt(0, 1, 2).unwrap(),
        u16::MAX
    );

    // Different attacker's damage to the same defender never pools with seat 0's slots.
    assert!(hud.record_commander_damage(3, 0, 2, 14).unwrap().is_empty());
    assert!(hud.record_commander_damage(3, 1, 2, 14).unwrap().is_empty());
    assert_eq!(hud.commander_damage().damage_dealt(3, 0, 2).unwrap(), 14);
    assert_eq!(hud.commander_damage().damage_dealt(3, 1, 2).unwrap(), 14);
    assert!(!hud.commander_damage().is_lethal_to(0));
    assert!(!hud.commander_damage().is_lethal_to(1));
    assert!(!hud.commander_damage().is_lethal_to(3));
}

#[test]
fn partner_commander_damage_8_seat_matrix_and_self_damage() {
    let mut hud = PoliticsHudController::new(8).unwrap();
    // Self-commander damage is tracked independently (e.g., redirected combat damage).
    let self_danger = hud
        .record_commander_damage(7, 1, 7, COMMANDER_DANGER_THRESHOLD)
        .unwrap();
    assert_eq!(self_danger.len(), 1);
    assert_eq!(self_danger[0].attacker_seat, 7);
    assert_eq!(self_danger[0].defender_seat, 7);
    assert_eq!(self_danger[0].commander_slot, 1);

    let self_lethal = hud.record_commander_damage(7, 1, 7, 6).unwrap();
    assert_eq!(
        self_lethal[0].kind,
        CommanderDamageAlertKind::LethalCommanderDamage
    );
    assert!(hud.commander_damage().is_lethal_to(7));
    assert_eq!(hud.commander_damage().damage_dealt(7, 0, 7).unwrap(), 0);

    let m0 = hud.commander_damage().matrix_for_slot(0).unwrap();
    let m1 = hud.commander_damage().matrix_for_slot(1).unwrap();
    assert_eq!(m0.len(), 8);
    assert_eq!(m1.len(), 8);
    assert_eq!(m0[7][7], 0);
    assert_eq!(m1[7][7], 21);
    assert_eq!(
        hud.commander_damage().matrix_for_slot(2),
        Err(PoliticsHudError::InvalidCommanderSlot { slot: 2 })
    );
}

#[test]
fn record_combat_damage_atomic_on_invalid_commander_slot() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let truce = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 2 })
        .unwrap();
    hud.accept_deal(truce, 1).unwrap();
    hud.trackers_mut().set_monarch(0).unwrap();
    hud.trackers_mut().take_initiative(0).unwrap();
    let before_digest = hud.state_digest();

    let err = hud.record_combat_damage(1, 0, 12, Some(2)).unwrap_err();
    assert_eq!(err, PoliticsHudError::InvalidCommanderSlot { slot: 2 });

    // No partial mutation: truce remains active, crowns stay on seat 0, digest unchanged.
    assert_eq!(hud.deals().deal(truce).unwrap().status, DealStatus::Active);
    assert!(!hud.deals().reputation(1).unwrap().oathbreaker_badge);
    assert_eq!(hud.trackers().monarch, Some(0));
    assert_eq!(hud.trackers().initiative, Some(0));
    assert_eq!(hud.state_digest(), before_digest);
}

#[test]
fn record_combat_damage_zero_damage_breaks_truce_but_keeps_crowns() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let truce = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 2 })
        .unwrap();
    hud.accept_deal(truce, 1).unwrap();
    hud.trackers_mut().set_monarch(0).unwrap();
    hud.trackers_mut().take_initiative(0).unwrap();

    // Attack declared with 0 damage dealt: violates truce, does NOT steal Monarch/Initiative
    // or alter commander damage / defender life.
    let zero_outcome = hud.record_combat_damage(1, 0, 0, Some(0)).unwrap();
    assert_eq!(zero_outcome.broken_deals.len(), 1);
    assert!(!zero_outcome.monarch_transferred);
    assert!(zero_outcome.initiative_advance.is_none());
    assert!(zero_outcome.commander_alerts.is_empty());
    assert_eq!(hud.trackers().monarch, Some(0));
    assert_eq!(hud.trackers().initiative, Some(0));
    assert_eq!(hud.commander_damage().damage_dealt(1, 0, 0).unwrap(), 0);
    assert_eq!(
        hud.threat_radar()
            .seats
            .iter()
            .find(|s| s.seat == 0)
            .unwrap()
            .breakdown
            .life_bps,
        1_000
    );

    // Follow-up positive damage steals both crowns cleanly.
    let hit = hud.record_combat_damage(1, 0, 3, Some(0)).unwrap();
    assert!(hit.broken_deals.is_empty());
    assert!(hit.monarch_transferred);
    assert!(hit.initiative_advance.is_some());
    assert_eq!(hud.trackers().monarch, Some(1));
    assert_eq!(hud.trackers().initiative, Some(1));
}

#[test]
fn oathbreaker_double_violation_breaks_both_and_prevents_expiry_credit() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let short_truce = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 1 })
        .unwrap();
    let long_truce = hud
        .propose_deal(1, 0, DealKind::NonAggressionTruce { turns: 3 })
        .unwrap();
    let draw_pact = hud.propose_deal(0, 1, DealKind::MutualDrawPact).unwrap();
    hud.accept_deal(short_truce, 1).unwrap();
    hud.accept_deal(long_truce, 0).unwrap();
    hud.accept_deal(draw_pact, 1).unwrap();

    // Advance to turn 2 (both truces still active: short expires after turn 2, long after turn 4).
    assert!(hud.advance_turn().is_empty());
    assert_eq!(hud.current_turn(), 2);

    // Single attack breaks BOTH active truces simultaneously while leaving non-truce pact intact.
    let events = hud
        .record_hostile_action(0, 1, PoliticsActionKind::Attack)
        .unwrap();
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|e| e.violator_seat == 0 && e.victim_seat == 1)
    );
    assert_eq!(
        hud.deals().deal(draw_pact).unwrap().status,
        DealStatus::Active
    );

    let rep0 = hud.deals().reputation(0).unwrap();
    assert!(rep0.oathbreaker_badge);
    assert_eq!(rep0.broken_deals_count, 2);
    assert_eq!(rep0.active_deals_count, 1);

    // Advancing past both original expiry turns must NOT expire broken deals or award honored credit.
    for _ in 0..4 {
        assert!(hud.advance_turn().is_empty());
    }
    assert_eq!(hud.deals().reputation(0).unwrap().honored_deals_count, 0);
    assert_eq!(hud.deals().reputation(1).unwrap().honored_deals_count, 0);

    // Re-breaking an already broken deal is rejected.
    assert!(matches!(
        hud.break_deal(short_truce, 0, "second break"),
        Err(PoliticsHudError::InvalidDealState {
            expected: "active",
            ..
        })
    ));
}

#[test]
fn oathbreaker_staggered_expiry_race_and_permanent_badge() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let truce_1t = hud
        .propose_deal(0, 2, DealKind::NonAggressionTruce { turns: 1 })
        .unwrap();
    let truce_3t = hud
        .propose_deal(0, 2, DealKind::NonAggressionTruce { turns: 3 })
        .unwrap();
    hud.accept_deal(truce_1t, 2).unwrap(); // expires after turn 2
    hud.accept_deal(truce_3t, 2).unwrap(); // expires after turn 4

    // Turn 2: exact expiry boundary -- truce_1t is still active!
    assert!(hud.advance_turn().is_empty());
    // Turn 3: truce_1t expires cleanly (honored +1 for both seats); truce_3t still active.
    assert_eq!(hud.advance_turn(), vec![truce_1t]);
    assert_eq!(hud.deals().reputation(0).unwrap().honored_deals_count, 1);
    assert_eq!(hud.deals().reputation(2).unwrap().honored_deals_count, 1);
    assert_eq!(hud.deals().reputation(2).unwrap().active_deals_count, 1);

    // Seat 2 targets seat 0 on turn 3: breaks ONLY truce_3t!
    let violations = hud
        .record_hostile_action(2, 0, PoliticsActionKind::Target)
        .unwrap();
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].deal_id, truce_3t);
    assert_eq!(violations[0].violator_seat, 2);
    assert_eq!(violations[0].victim_seat, 0);

    // Verify non-party cannot break a deal.
    let truce_new = hud
        .propose_deal(2, 3, DealKind::NonAggressionTruce { turns: 1 })
        .unwrap();
    hud.accept_deal(truce_new, 3).unwrap();
    assert!(matches!(
        hud.break_deal(truce_new, 1, "bystander"),
        Err(PoliticsHudError::NotDealCounterparty { .. })
    ));

    // Honoring a later deal does NOT clear seat 2's Oathbreaker badge.
    assert!(hud.advance_turn().is_empty()); // turn 4
    assert_eq!(hud.advance_turn(), vec![truce_new]); // turn 5
    let rep2 = hud.deals().reputation(2).unwrap();
    assert!(rep2.oathbreaker_badge);
    assert_eq!(rep2.honored_deals_count, 2);
    assert_eq!(rep2.broken_deals_count, 1);
    assert_eq!(rep2.active_deals_count, 0);
}

#[test]
fn monarch_and_initiative_double_combat_transfer_chain_preserves_undercity_progress() {
    let mut hud = PoliticsHudController::new_commander_pod();
    hud.trackers_mut().set_monarch(0).unwrap();
    let start = hud.trackers_mut().take_initiative(0).unwrap();
    assert_eq!(start.entered_room, UndercityRoom::SecretEntrance);

    // Advance seat 0 once more so returning Initiative later resumes from Forge -> Trap/Arena.
    let s0_forge = hud
        .trackers_mut()
        .venture_undercity(0, Some(UndercityRoom::Forge))
        .unwrap();
    assert_eq!(s0_forge.entered_room, UndercityRoom::Forge);

    // Chain double transfers: 0 -> 1 -> 2 -> 3 -> 0.
    for (att, def) in [(1, 0), (2, 1), (3, 2), (0, 3)] {
        let outcome = hud.record_combat_damage(att, def, 4, None).unwrap();
        assert!(outcome.monarch_transferred);
        let init = outcome
            .initiative_advance
            .expect("initiative must transfer with monarch");
        assert_eq!(init.seat, att);
        assert_eq!(hud.trackers().monarch, Some(att));
        assert_eq!(hud.trackers().initiative, Some(att));

        let radar = hud.threat_radar();
        let att_summary = radar.seats.iter().find(|s| s.seat == att).unwrap();
        let def_summary = radar.seats.iter().find(|s| s.seat == def).unwrap();
        assert!(att_summary.crowns.monarch && att_summary.crowns.initiative);
        assert_eq!(att_summary.breakdown.crown_bps, 1_100);
        assert!(!def_summary.crowns.monarch && !def_summary.crowns.initiative);
        assert_eq!(def_summary.breakdown.crown_bps, 0);
    }

    // Seat 0 resumed from Forge (default next = Trap!), NOT reset to SecretEntrance.
    let s0_uc = &hud.trackers().counters_for(0).unwrap().undercity;
    assert_eq!(s0_uc.current_room, Some(UndercityRoom::Trap));
    assert_eq!(
        s0_uc.visited_history,
        vec![
            UndercityRoom::SecretEntrance,
            UndercityRoom::Forge,
            UndercityRoom::Trap,
        ]
    );

    // Self-combat-damage must NOT transfer Monarch or re-venture Initiative.
    let self_hit = hud.record_combat_damage(0, 0, 2, None).unwrap();
    assert!(!self_hit.monarch_transferred);
    assert!(self_hit.initiative_advance.is_none());
    assert_eq!(
        hud.trackers()
            .counters_for(0)
            .unwrap()
            .undercity
            .visited_history
            .len(),
        3
    );
}

#[test]
fn undercity_multi_lap_wrap_around_and_invalid_branch_protection() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let paths: &[&[UndercityRoom]] = &[
        // Lap 1: Forge -> Trap -> Archives -> Throne
        &[
            UndercityRoom::SecretEntrance,
            UndercityRoom::Forge,
            UndercityRoom::Trap,
            UndercityRoom::Archives,
            UndercityRoom::ThroneOfTheDeadThree,
        ],
        // Lap 2: Forge -> Arena -> Catacombs -> Throne
        &[
            UndercityRoom::SecretEntrance,
            UndercityRoom::Forge,
            UndercityRoom::Arena,
            UndercityRoom::Catacombs,
            UndercityRoom::ThroneOfTheDeadThree,
        ],
        // Lap 3: LostWell -> Stash -> Catacombs -> Throne
        &[
            UndercityRoom::SecretEntrance,
            UndercityRoom::LostWell,
            UndercityRoom::Stash,
            UndercityRoom::Catacombs,
            UndercityRoom::ThroneOfTheDeadThree,
        ],
    ];

    let mut expected_completions = 0u32;
    for (lap_idx, path) in paths.iter().enumerate() {
        for (step_idx, &room) in path.iter().enumerate() {
            let res = hud.trackers_mut().venture_undercity(1, Some(room)).unwrap();
            assert_eq!(res.entered_room, room);
            let wrapped = lap_idx > 0 && step_idx == 0;
            if wrapped {
                expected_completions += 1;
            }
            assert_eq!(res.completed_dungeon, wrapped);
            assert_eq!(res.completions, expected_completions);
        }
    }

    // Wrap one final time via default_next() from Throne -> SecretEntrance.
    let final_wrap = hud.trackers_mut().venture_undercity(1, None).unwrap();
    assert_eq!(final_wrap.entered_room, UndercityRoom::SecretEntrance);
    assert!(final_wrap.completed_dungeon);
    assert_eq!(final_wrap.completions, 3);

    // Invalid jump from SecretEntrance directly to Throne leaves state untouched.
    let history_len = hud
        .trackers()
        .counters_for(1)
        .unwrap()
        .undercity
        .visited_history
        .len();
    assert!(matches!(
        hud.trackers_mut()
            .venture_undercity(1, Some(UndercityRoom::ThroneOfTheDeadThree)),
        Err(PoliticsHudError::InvalidDungeonChoice { .. })
    ));
    assert_eq!(
        hud.trackers()
            .counters_for(1)
            .unwrap()
            .undercity
            .visited_history
            .len(),
        history_len
    );
}

#[test]
fn poison_lethal_boundary_multi_seat_and_saturation() {
    let mut hud = PoliticsHudController::new_commander_pod();
    assert!(hud.trackers_mut().add_poison(0, 9).unwrap().is_none());
    assert!(hud.trackers().poison_alerts().is_empty());

    let p0 = hud.trackers_mut().add_poison(0, 1).unwrap().unwrap();
    assert_eq!(p0.seat, 0);
    assert_eq!(p0.poison_counters, POISON_LETHAL_THRESHOLD);

    // Additional poison above 10 saturates cleanly and still appears once in poison_alerts().
    let p0_sat = hud.trackers_mut().add_poison(0, u16::MAX).unwrap().unwrap();
    assert_eq!(p0_sat.poison_counters, u16::MAX);

    let p2 = hud.trackers_mut().add_poison(2, 12).unwrap().unwrap();
    assert_eq!(p2.seat, 2);
    assert_eq!(p2.poison_counters, 12);

    let alerts = hud.trackers().poison_alerts();
    assert_eq!(alerts.len(), 2);
    assert_eq!(alerts[0].seat, 0);
    assert_eq!(alerts[1].seat, 2);
    assert!(!hud.trackers().counters_for(1).unwrap().is_poison_lethal());
}

#[test]
fn threat_radar_clamps_negative_life_and_caps_all_components() {
    let mut hud = PoliticsHudController::new_commander_pod();
    hud.update_seat_board(SeatBoardInput {
        seat: 0,
        life: -25,
        total_power: 1_000,
        open_mana: 500,
        hand_count: 100,
    })
    .unwrap();
    hud.record_commander_damage(0, 0, 1, 100).unwrap();
    hud.trackers_mut().set_monarch(0).unwrap();
    hud.trackers_mut().take_initiative(0).unwrap();
    let d = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 1 })
        .unwrap();
    hud.accept_deal(d, 1).unwrap();
    hud.break_deal(d, 0, "betrayal").unwrap();

    let radar = hud.threat_radar();
    let s0 = radar.seats.iter().find(|s| s.seat == 0).unwrap();
    assert_eq!(s0.breakdown.life_bps, 0);
    assert_eq!(s0.breakdown.power_bps, 4_500);
    assert_eq!(s0.breakdown.open_mana_bps, 2_000);
    assert_eq!(s0.breakdown.hand_bps, 1_500);
    assert_eq!(s0.breakdown.crown_bps, 1_100);
    assert_eq!(s0.breakdown.commander_damage_bps, 2_000);
    assert_eq!(s0.score_bps, 11_100);
    assert!(s0.is_archenemy);
    assert!(s0.oathbreaker_badge);
}

#[test]
fn json_round_trip_and_tamper_rejection() {
    let mut hud = PoliticsHudController::new(8).unwrap();
    let d = hud
        .propose_deal(
            0,
            7,
            DealKind::CustomRule0Deal {
                summary: "no infinite combos before turn 6".to_owned(),
            },
        )
        .unwrap();
    hud.accept_deal(d, 7).unwrap();
    hud.trackers_mut().set_monarch(3).unwrap();
    hud.trackers_mut().take_initiative(5).unwrap();
    hud.trackers_mut().set_day_night(DayNightState::Night);
    hud.trackers_mut()
        .set_ring_level(4, MAX_RING_TEMPTS_LEVEL)
        .unwrap();
    hud.trackers_mut().add_poison(6, 10).unwrap();
    hud.trackers_mut().record_commander_cast(7, 0).unwrap();
    hud.trackers_mut().record_commander_cast(7, 1).unwrap();
    hud.record_commander_damage(2, 1, 7, 21).unwrap();

    let json = hud.to_json().unwrap();
    let restored = PoliticsHudController::from_json(&json).unwrap();
    assert_eq!(restored, hud);
    assert_eq!(restored.state_digest(), hud.state_digest());
    assert_eq!(restored.snapshot().digest, hud.snapshot().digest);

    // Every structural tamper must be rejected cleanly with PoliticsHudError::Serialization.
    type TamperCase = (&'static str, fn(&mut Value));
    let tamper_cases: &[TamperCase] = &[
        ("seat_count_below_min", |v| v["seat_count"] = Value::from(1)),
        ("seat_count_above_max", |v| v["seat_count"] = Value::from(9)),
        ("turn_zero", |v| v["turn"] = Value::from(0)),
        ("truncated_board_inputs", |v| {
            v["board_inputs"].as_array_mut().unwrap().pop();
        }),
        ("truncated_commander_entries", |v| {
            v["commander_damage"]["entries"]
                .as_array_mut()
                .unwrap()
                .pop();
        }),
        ("truncated_reputations", |v| {
            v["deals"]["reputations"].as_array_mut().unwrap().pop();
        }),
        ("truncated_seat_counters", |v| {
            v["trackers"]["seat_counters"].as_array_mut().unwrap().pop();
        }),
        ("monarch_out_of_range", |v| {
            v["trackers"]["monarch"] = Value::from(8);
        }),
        ("initiative_out_of_range", |v| {
            v["trackers"]["initiative"] = Value::from(99);
        }),
        ("ring_level_above_max", |v| {
            v["trackers"]["seat_counters"][0]["ring_tempts_level"] = Value::from(5);
        }),
        ("deal_same_seat", |v| {
            v["deals"]["deals"][0]["counterparty_seat"] =
                v["deals"]["deals"][0]["proposer_seat"].clone();
        }),
        ("deal_invalid_id", |v| {
            v["deals"]["deals"][0]["id"] = Value::from(0);
        }),
    ];

    for (label, mutate) in tamper_cases {
        let mut tampered: Value = serde_json::from_str(&json).unwrap();
        mutate(&mut tampered);
        let raw = serde_json::to_string(&tampered).unwrap();
        let res = PoliticsHudController::from_json(&raw);
        assert!(
            matches!(res, Err(PoliticsHudError::Serialization(_))),
            "tamper case `{label}` should fail with Serialization error, got {res:?}"
        );
    }

    assert!(matches!(
        PoliticsHudController::from_json("{not valid json"),
        Err(PoliticsHudError::Serialization(_))
    ));
}

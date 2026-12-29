use ef_commander_politics_hud::{
    COMMANDER_DANGER_THRESHOLD, COMMANDER_LETHAL_THRESHOLD, CommanderDamageAlertKind,
    DayNightState, DealKind, DealStatus, MAX_RING_TEMPTS_LEVEL, POISON_LETHAL_THRESHOLD,
    PoliticsActionKind, PoliticsHudController, PoliticsHudError, SeatBoardInput, UndercityRoom,
    showcase_commander_politics_hud,
};

#[test]
fn pod_creation_and_invalid_seat_count() {
    let pod = PoliticsHudController::new_commander_pod();
    assert_eq!(pod.seat_count(), 4);
    assert_eq!(pod.current_turn(), 1);
    assert_eq!(
        PoliticsHudController::new(1),
        Err(PoliticsHudError::InvalidSeatCount { seat_count: 1 })
    );
    assert_eq!(
        PoliticsHudController::new(9),
        Err(PoliticsHudError::InvalidSeatCount { seat_count: 9 })
    );
    assert!(PoliticsHudController::new(2).is_ok());
    assert!(PoliticsHudController::new(8).is_ok());
}

#[test]
fn deal_propose_accept_and_active_counts() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let id = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 2 })
        .unwrap();
    assert_eq!(hud.deals().deal(id).unwrap().status, DealStatus::Pending);
    assert_eq!(hud.deals().reputation(0).unwrap().active_deals_count, 0);

    let accepted = hud.accept_deal(id, 1).unwrap();
    assert_eq!(accepted.status, DealStatus::Active);
    assert_eq!(accepted.accepted_turn, Some(1));
    assert_eq!(accepted.expires_after_turn, Some(3));
    assert_eq!(hud.deals().reputation(0).unwrap().active_deals_count, 1);
    assert_eq!(hud.deals().reputation(1).unwrap().active_deals_count, 1);
}

#[test]
fn deal_decline_leaves_no_active_count() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let id = hud.propose_deal(2, 3, DealKind::MutualDrawPact).unwrap();
    let declined = hud.decline_deal(id, 3).unwrap();
    assert_eq!(declined.status, DealStatus::Declined);
    assert_eq!(hud.deals().reputation(2).unwrap().active_deals_count, 0);
    assert_eq!(hud.deals().reputation(3).unwrap().active_deals_count, 0);
}

#[test]
fn deal_validation_errors() {
    let mut hud = PoliticsHudController::new_commander_pod();
    assert_eq!(
        hud.propose_deal(1, 1, DealKind::MutualDrawPact),
        Err(PoliticsHudError::SameSeat { seat: 1 })
    );
    assert_eq!(
        hud.propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 0 }),
        Err(PoliticsHudError::InvalidTurnDuration { turns: 0 })
    );
    assert_eq!(
        hud.propose_deal(
            0,
            1,
            DealKind::CustomRule0Deal {
                summary: "   ".to_string()
            }
        ),
        Err(PoliticsHudError::EmptySummary)
    );
    let id = hud
        .propose_deal(0, 1, DealKind::TargetRemovalPact { target_seat: 2 })
        .unwrap();
    assert_eq!(
        hud.accept_deal(id, 2),
        Err(PoliticsHudError::NotDealCounterparty {
            deal_id: id,
            actor: 2,
            expected: 1,
        })
    );
}

#[test]
fn truce_automatic_turn_expiry_honors_both_seats() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let id = hud
        .propose_deal(0, 2, DealKind::NonAggressionTruce { turns: 2 })
        .unwrap();
    hud.accept_deal(id, 2).unwrap();

    // Accepted on turn 1 for 2 turns => active through turn 3, expires on turn 4.
    assert!(hud.advance_turn().is_empty()); // turn 2
    assert!(hud.advance_turn().is_empty()); // turn 3
    let expired = hud.advance_turn(); // turn 4
    assert_eq!(expired, vec![id]);
    assert_eq!(hud.deals().deal(id).unwrap().status, DealStatus::Expired);
    assert_eq!(hud.deals().reputation(0).unwrap().honored_deals_count, 1);
    assert_eq!(hud.deals().reputation(2).unwrap().honored_deals_count, 1);
    assert_eq!(hud.deals().reputation(0).unwrap().active_deals_count, 0);
}

#[test]
fn attacking_truce_partner_breaks_deal_and_grants_oathbreaker() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let id = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 3 })
        .unwrap();
    hud.accept_deal(id, 1).unwrap();

    let events = hud
        .record_hostile_action(1, 0, PoliticsActionKind::Attack)
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].deal_id, id);
    assert_eq!(events[0].violator_seat, 1);
    assert_eq!(events[0].victim_seat, 0);
    assert!(matches!(
        hud.deals().deal(id).unwrap().status,
        DealStatus::Broken {
            violator_seat: 1,
            ..
        }
    ));

    let rep1 = hud.deals().reputation(1).unwrap();
    assert!(rep1.oathbreaker_badge);
    assert_eq!(rep1.broken_deals_count, 1);
    assert_eq!(rep1.active_deals_count, 0);

    let rep0 = hud.deals().reputation(0).unwrap();
    assert!(!rep0.oathbreaker_badge);
    assert_eq!(rep0.broken_deals_count, 0);
}

#[test]
fn targeting_truce_partner_breaks_deal_and_increments_broken_count() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let truce_a = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 2 })
        .unwrap();
    let truce_b = hud
        .propose_deal(0, 3, DealKind::NonAggressionTruce { turns: 2 })
        .unwrap();
    hud.accept_deal(truce_a, 1).unwrap();
    hud.accept_deal(truce_b, 3).unwrap();

    let ev1 = hud
        .record_hostile_action(0, 1, PoliticsActionKind::Target)
        .unwrap();
    let ev2 = hud
        .record_hostile_action(0, 3, PoliticsActionKind::Attack)
        .unwrap();
    assert_eq!(ev1.len(), 1);
    assert_eq!(ev2.len(), 1);

    let rep0 = hud.deals().reputation(0).unwrap();
    assert!(rep0.oathbreaker_badge);
    assert_eq!(rep0.broken_deals_count, 2);
}

#[test]
fn attacking_after_truce_expiry_does_not_trigger_oathbreaker() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let id = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 1 })
        .unwrap();
    hud.accept_deal(id, 1).unwrap();
    assert!(hud.advance_turn().is_empty()); // turn 2 (still active)
    assert_eq!(hud.advance_turn(), vec![id]); // turn 3 (expired)

    let events = hud
        .record_hostile_action(0, 1, PoliticsActionKind::Attack)
        .unwrap();
    assert!(events.is_empty());
    assert!(!hud.deals().reputation(0).unwrap().oathbreaker_badge);
}

#[test]
fn explicit_break_deal_on_custom_rule0_and_mutual_draw_pact() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let rule0 = hud
        .propose_deal(
            0,
            2,
            DealKind::CustomRule0Deal {
                summary: "no land destruction".to_string(),
            },
        )
        .unwrap();
    hud.accept_deal(rule0, 2).unwrap();

    let ev = hud.break_deal(rule0, 2, "cast Armageddon anyway").unwrap();
    assert_eq!(ev.victim_seat, 0);
    assert!(hud.deals().reputation(2).unwrap().oathbreaker_badge);
    assert_eq!(hud.deals().reputation(2).unwrap().broken_deals_count, 1);
}

#[test]
fn partner_commander_damage_never_pools_cr_903_10a() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let a1 = hud.record_commander_damage(0, 0, 1, 14).unwrap();
    let a2 = hud.record_commander_damage(0, 1, 1, 14).unwrap();

    // 14 + 14 = 28 combined, but Partner slots are tracked separately per CR 903.10a!
    assert!(a1.is_empty());
    assert!(a2.is_empty());
    assert!(!hud.commander_damage().is_lethal_to(1));
    assert_eq!(hud.commander_damage().damage_dealt(0, 0, 1).unwrap(), 14);
    assert_eq!(hud.commander_damage().damage_dealt(0, 1, 1).unwrap(), 14);
    assert_eq!(hud.commander_damage().max_damage_dealt_by(0), 14);
}

#[test]
fn commander_damage_danger_alert_at_15() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let alerts = hud
        .record_commander_damage(2, 0, 3, COMMANDER_DANGER_THRESHOLD)
        .unwrap();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, CommanderDamageAlertKind::DangerAlert);
    assert_eq!(alerts[0].total_damage, 15);
    assert!(!hud.commander_damage().is_lethal_to(3));

    // Additional damage still below lethal does not re-emit initial crossing alert.
    let follow = hud.record_commander_damage(2, 0, 3, 5).unwrap();
    assert!(follow.is_empty());
    assert_eq!(hud.commander_damage().active_alerts().len(), 1);
    assert_eq!(hud.commander_damage().active_alerts()[0].total_damage, 20);
}

#[test]
fn commander_damage_lethal_alert_at_21() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let _ = hud.record_commander_damage(1, 1, 0, 15).unwrap();
    let lethal = hud.record_commander_damage(1, 1, 0, 6).unwrap();
    assert_eq!(lethal.len(), 1);
    assert_eq!(
        lethal[0].kind,
        CommanderDamageAlertKind::LethalCommanderDamage
    );
    assert_eq!(lethal[0].total_damage, COMMANDER_LETHAL_THRESHOLD);
    assert!(hud.commander_damage().is_lethal_to(0));
    assert!(!hud.commander_damage().is_lethal_to(1));
}

#[test]
fn commander_damage_matrix_4x4_per_slot() {
    let mut hud = PoliticsHudController::new_commander_pod();
    hud.record_commander_damage(0, 0, 3, 7).unwrap();
    hud.record_commander_damage(2, 1, 1, 11).unwrap();

    let m0 = hud.commander_damage().matrix_for_slot(0).unwrap();
    let m1 = hud.commander_damage().matrix_for_slot(1).unwrap();
    assert_eq!(m0.len(), 4);
    assert_eq!(m0[0].len(), 4);
    assert_eq!(m0[0][3], 7);
    assert_eq!(m1[0][3], 0);
    assert_eq!(m1[2][1], 11);
}

#[test]
fn commander_damage_single_hit_lethal_and_validation_errors() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let alerts = hud.record_commander_damage(3, 0, 2, 24).unwrap();
    assert_eq!(alerts.len(), 1);
    assert_eq!(
        alerts[0].kind,
        CommanderDamageAlertKind::LethalCommanderDamage
    );
    assert_eq!(
        hud.record_commander_damage(0, 2, 1, 5),
        Err(PoliticsHudError::InvalidCommanderSlot { slot: 2 })
    );
    assert_eq!(
        hud.record_commander_damage(4, 0, 1, 5),
        Err(PoliticsHudError::InvalidSeat {
            seat: 4,
            seat_count: 4,
        })
    );
}

#[test]
fn monarch_assignment_and_combat_damage_transfer() {
    let mut hud = PoliticsHudController::new_commander_pod();
    hud.trackers_mut().set_monarch(0).unwrap();
    assert_eq!(hud.trackers().monarch, Some(0));

    // Damaging a non-monarch does not transfer the crown.
    let moved_none = hud
        .trackers_mut()
        .transfer_monarch_on_combat_damage(2, 1)
        .unwrap();
    assert!(!moved_none);
    assert_eq!(hud.trackers().monarch, Some(0));

    let moved = hud
        .trackers_mut()
        .transfer_monarch_on_combat_damage(2, 0)
        .unwrap();
    assert!(moved);
    assert_eq!(hud.trackers().monarch, Some(2));
}

#[test]
fn initiative_take_and_combat_damage_transfer_ventures_attacker() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let first = hud.trackers_mut().take_initiative(1).unwrap();
    assert_eq!(hud.trackers().initiative, Some(1));
    assert_eq!(first.entered_room, UndercityRoom::SecretEntrance);
    assert!(!first.completed_dungeon);

    let stolen = hud
        .trackers_mut()
        .transfer_initiative_on_combat_damage(3, 1)
        .unwrap()
        .expect("initiative should transfer");
    assert_eq!(hud.trackers().initiative, Some(3));
    assert_eq!(stolen.seat, 3);
    assert_eq!(stolen.entered_room, UndercityRoom::SecretEntrance);
}

#[test]
fn undercity_full_traversal_and_throne_completion_wrap() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let r1 = hud.trackers_mut().venture_undercity(0, None).unwrap();
    assert_eq!(r1.entered_room, UndercityRoom::SecretEntrance);
    let r2 = hud
        .trackers_mut()
        .venture_undercity(0, Some(UndercityRoom::Forge))
        .unwrap();
    assert_eq!(r2.entered_room, UndercityRoom::Forge);
    let r3 = hud
        .trackers_mut()
        .venture_undercity(0, Some(UndercityRoom::Trap))
        .unwrap();
    assert_eq!(r3.entered_room, UndercityRoom::Trap);
    let r4 = hud
        .trackers_mut()
        .venture_undercity(0, Some(UndercityRoom::Archives))
        .unwrap();
    assert_eq!(r4.entered_room, UndercityRoom::Archives);
    let r5 = hud
        .trackers_mut()
        .venture_undercity(0, Some(UndercityRoom::ThroneOfTheDeadThree))
        .unwrap();
    assert_eq!(r5.entered_room, UndercityRoom::ThroneOfTheDeadThree);
    assert!(!r5.completed_dungeon);

    // Next advance completes the Throne and wraps back to Secret Entrance.
    let wrapped = hud.trackers_mut().venture_undercity(0, None).unwrap();
    assert_eq!(wrapped.entered_room, UndercityRoom::SecretEntrance);
    assert!(wrapped.completed_dungeon);
    assert_eq!(wrapped.completions, 1);
    assert_eq!(
        hud.trackers()
            .counters_for(0)
            .unwrap()
            .undercity
            .visited_history
            .len(),
        6
    );
}

#[test]
fn undercity_alternate_branches_and_invalid_choice_error() {
    let mut hud = PoliticsHudController::new_commander_pod();
    assert_eq!(
        hud.trackers_mut()
            .venture_undercity(0, Some(UndercityRoom::Arena)),
        Err(PoliticsHudError::InvalidDungeonChoice {
            from: "outside",
            next: "Arena",
        })
    );

    hud.trackers_mut().venture_undercity(0, None).unwrap();
    hud.trackers_mut()
        .venture_undercity(0, Some(UndercityRoom::LostWell))
        .unwrap();
    assert_eq!(
        hud.trackers_mut()
            .venture_undercity(0, Some(UndercityRoom::Trap)),
        Err(PoliticsHudError::InvalidDungeonChoice {
            from: "Lost Well",
            next: "Trap!",
        })
    );

    hud.trackers_mut()
        .venture_undercity(0, Some(UndercityRoom::Stash))
        .unwrap();
    hud.trackers_mut()
        .venture_undercity(0, Some(UndercityRoom::Catacombs))
        .unwrap();
    let throne = hud.trackers_mut().venture_undercity(0, None).unwrap();
    assert_eq!(throne.entered_room, UndercityRoom::ThroneOfTheDeadThree);
}

#[test]
fn day_night_cycle_transitions() {
    let mut hud = PoliticsHudController::new_commander_pod();
    assert_eq!(hud.trackers().day_night, DayNightState::Neither);
    assert_eq!(hud.trackers_mut().advance_day_night(), DayNightState::Day);
    assert_eq!(hud.trackers_mut().advance_day_night(), DayNightState::Night);
    assert_eq!(hud.trackers_mut().advance_day_night(), DayNightState::Day);
    hud.trackers_mut().set_day_night(DayNightState::Night);
    assert_eq!(hud.trackers().day_night, DayNightState::Night);
}

#[test]
fn ring_tempts_caps_at_4_and_rejects_invalid_level() {
    let mut hud = PoliticsHudController::new_commander_pod();
    for expected in 1..=MAX_RING_TEMPTS_LEVEL {
        assert_eq!(hud.trackers_mut().tempt_by_ring(2).unwrap(), expected);
    }
    assert_eq!(
        hud.trackers_mut().tempt_by_ring(2).unwrap(),
        MAX_RING_TEMPTS_LEVEL
    );
    assert_eq!(
        hud.trackers_mut().set_ring_level(2, 5),
        Err(PoliticsHudError::InvalidRingLevel { level: 5 })
    );
}

#[test]
fn poison_tracks_and_emits_lethal_alert_at_10() {
    let mut hud = PoliticsHudController::new_commander_pod();
    assert!(hud.trackers_mut().add_poison(3, 9).unwrap().is_none());
    let alert = hud
        .trackers_mut()
        .add_poison(3, 1)
        .unwrap()
        .expect("poison 10 must emit lethal alert");
    assert_eq!(alert.seat, 3);
    assert_eq!(alert.poison_counters, POISON_LETHAL_THRESHOLD);
    assert!(hud.trackers().counters_for(3).unwrap().is_poison_lethal());
    assert_eq!(hud.trackers().poison_alerts().len(), 1);
}

#[test]
fn energy_experience_storm_and_partner_commander_tax() {
    let mut hud = PoliticsHudController::new_commander_pod();
    assert_eq!(hud.trackers_mut().add_energy(0, 5).unwrap(), 5);
    assert!(hud.trackers_mut().spend_energy(0, 3).unwrap());
    assert!(!hud.trackers_mut().spend_energy(0, 4).unwrap());
    assert_eq!(hud.trackers().counters_for(0).unwrap().energy, 2);

    assert_eq!(hud.trackers_mut().add_experience(1, 3).unwrap(), 3);
    assert_eq!(hud.trackers_mut().record_commander_cast(2, 0).unwrap(), 2);
    assert_eq!(hud.trackers_mut().record_commander_cast(2, 0).unwrap(), 4);
    assert_eq!(hud.trackers_mut().record_commander_cast(2, 1).unwrap(), 2);
    assert_eq!(
        hud.trackers().counters_for(2).unwrap().commander_tax,
        [4, 2]
    );

    assert_eq!(hud.trackers_mut().increment_storm(), 1);
    assert_eq!(hud.trackers_mut().increment_storm(), 2);
    hud.advance_turn();
    assert_eq!(hud.trackers().storm_count, 0);
}

#[test]
fn threat_radar_ranks_archenemy_from_all_factors() {
    let mut hud = PoliticsHudController::new_commander_pod();
    hud.update_seat_board(SeatBoardInput {
        seat: 0,
        life: 32,
        total_power: 4,
        open_mana: 1,
        hand_count: 3,
    })
    .unwrap();
    hud.update_seat_board(SeatBoardInput {
        seat: 2,
        life: 40,
        total_power: 18,
        open_mana: 5,
        hand_count: 7,
    })
    .unwrap();
    hud.trackers_mut().set_monarch(2).unwrap();
    hud.trackers_mut().take_initiative(2).unwrap();
    hud.record_commander_damage(2, 0, 0, 16).unwrap();

    let radar = hud.threat_radar();
    assert_eq!(radar.archenemy_seat, Some(2));
    assert_eq!(radar.seats[0].seat, 2);
    assert_eq!(radar.seats[0].rank, 1);
    assert!(radar.seats[0].is_archenemy);
    assert!(radar.seats[0].crowns.monarch);
    assert!(radar.seats[0].crowns.initiative);
    assert_eq!(radar.seats[0].max_commander_damage_dealt, 16);
    assert_eq!(radar.seats[0].breakdown.crown_bps, 1_100);
    assert_eq!(radar.seats[0].breakdown.commander_damage_bps, 1_280);
}

#[test]
fn threat_radar_tie_breaks_deterministically_by_seat() {
    let hud = PoliticsHudController::new_commander_pod();
    let radar = hud.threat_radar();
    assert_eq!(radar.archenemy_seat, Some(0));
    let seats: Vec<u8> = radar.seats.iter().map(|s| s.seat).collect();
    assert_eq!(seats, vec![0, 1, 2, 3]);
    assert_eq!(radar.seats[0].score_bps, radar.seats[3].score_bps);
}

#[test]
fn record_combat_damage_combines_truce_crowns_life_and_cmdr_damage() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let truce = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 2 })
        .unwrap();
    hud.accept_deal(truce, 1).unwrap();
    hud.trackers_mut().set_monarch(0).unwrap();
    hud.trackers_mut().take_initiative(0).unwrap();

    let outcome = hud.record_combat_damage(1, 0, 15, Some(0)).unwrap();
    assert_eq!(outcome.broken_deals.len(), 1);
    assert!(outcome.monarch_transferred);
    assert!(outcome.initiative_advance.is_some());
    assert_eq!(outcome.commander_alerts.len(), 1);
    assert_eq!(
        outcome.commander_alerts[0].kind,
        CommanderDamageAlertKind::DangerAlert
    );
    assert!(hud.deals().reputation(1).unwrap().oathbreaker_badge);
    assert_eq!(hud.trackers().monarch, Some(1));
    assert_eq!(hud.trackers().initiative, Some(1));
}

#[test]
fn state_digest_deterministic_and_sensitive_to_changes() {
    let mut a = PoliticsHudController::new_commander_pod();
    let b = PoliticsHudController::new_commander_pod();
    assert_eq!(a.state_digest(), b.state_digest());

    a.trackers_mut().increment_storm();
    assert_ne!(a.state_digest(), b.state_digest());
}

#[test]
fn json_round_trip_preserves_full_state_and_digest() {
    let mut hud = PoliticsHudController::new_commander_pod();
    let id = hud
        .propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 3 })
        .unwrap();
    hud.accept_deal(id, 1).unwrap();
    hud.trackers_mut().set_monarch(1).unwrap();
    hud.trackers_mut().take_initiative(2).unwrap();
    hud.trackers_mut().tempt_by_ring(0).unwrap();
    hud.trackers_mut().add_poison(3, 7).unwrap();
    hud.record_commander_damage(2, 1, 0, 15).unwrap();

    let json = hud.to_json().unwrap();
    let restored = PoliticsHudController::from_json(&json).unwrap();
    assert_eq!(restored, hud);
    assert_eq!(restored.state_digest(), hud.state_digest());
}

#[test]
fn showcase_helper_populates_rich_4_seat_snapshot() {
    let snap = showcase_commander_politics_hud();
    assert_eq!(snap.seat_count, 4);
    assert_eq!(snap.deals.len(), 2);
    assert_eq!(snap.threat_radar.archenemy_seat, Some(2));
    assert_eq!(snap.trackers.monarch, Some(2));
    assert_eq!(snap.trackers.initiative, Some(2));
    assert!(snap.reputations[1].oathbreaker_badge);
    assert_eq!(snap.trackers.day_night, DayNightState::Day);
    assert_eq!(snap.trackers.storm_count, 2);
    assert_eq!(snap.commander_alerts.len(), 1);
    assert_ne!(snap.digest, 0);
}

#[test]
fn politics_snapshot_is_ascii_safe_and_deterministic() {
    let first = showcase_commander_politics_hud();
    let second = showcase_commander_politics_hud();
    assert_eq!(first, second);
    assert_eq!(first.digest, second.digest);

    let first_json = serde_json::to_string_pretty(&first).expect("serialize showcase");
    let second_json = serde_json::to_string_pretty(&second).expect("serialize showcase");
    assert_eq!(first_json, second_json);
    assert!(
        first_json.is_ascii(),
        "politics showcase snapshot JSON contains non-ASCII chars"
    );

    let restored: ef_commander_politics_hud::PoliticsHudSnapshot =
        serde_json::from_str(&first_json).expect("deserialize showcase");
    assert_eq!(restored, first);
}

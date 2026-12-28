#![forbid(unsafe_code)]

use ef_commander_rules_bridge::{
    BridgeError, CastSpellSpec, CommandZoneDecision, CommanderRulesBridge, MAX_POD_SEATS,
    MIN_POD_SEATS, ManaCost, PHYREXIAN_LIFE_COST, PriorityPassOutcome, QueuedTrigger,
    RulesBridgeShowcaseSummary, RulesPriorityBoundsError, StackEffect, next_priority_seat_pure,
    showcase_rules_bridge, step_priority_pass_pure, validate_legal_action_index_pure,
};
use ef_mtg_rules::{AbilityId, CardDefId, Color, ManaUnit, PlayerId, ZoneKind};

fn make_pod() -> (CommanderRulesBridge, PlayerId, PlayerId, PlayerId, PlayerId) {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let bridge = CommanderRulesBridge::new(vec![
        (p1, "SeatOne".to_owned()),
        (p2, "SeatTwo".to_owned()),
        (p3, "SeatThree".to_owned()),
        (p4, "SeatFour".to_owned()),
    ])
    .expect("4-player pod initializes");
    (bridge, p1, p2, p3, p4)
}

#[test]
fn priority_rotation_autopass_termination_and_action_index_bounds() {
    const {
        assert!(MIN_POD_SEATS == 2);
        assert!(MAX_POD_SEATS == 6);
    }

    for bad_count in [0u8, 1, 7, u8::MAX] {
        assert_eq!(
            next_priority_seat_pure(0, bad_count),
            Err(RulesPriorityBoundsError::InvalidSeatCount { count: bad_count })
        );
        assert_eq!(
            step_priority_pass_pure(0, 0, bad_count, 0, false),
            Err(RulesPriorityBoundsError::InvalidSeatCount { count: bad_count })
        );
    }

    for seat_count in MIN_POD_SEATS..=MAX_POD_SEATS {
        assert_eq!(
            next_priority_seat_pure(seat_count, seat_count),
            Err(RulesPriorityBoundsError::InvalidSeatIndex {
                seat: seat_count,
                seat_count,
            })
        );
        let mut seat = 0u8;
        for step in 0..seat_count {
            let next = next_priority_seat_pure(seat, seat_count).expect("valid rotation");
            assert_eq!(next, (step + 1) % seat_count);
            seat = next;
        }
        assert_eq!(seat, 0);

        for active_seat in 0..seat_count {
            for stack_non_empty in [false, true] {
                let mut current = active_seat;
                let mut streak = 0u8;
                for pass in 1..seat_count {
                    let out = step_priority_pass_pure(
                        active_seat,
                        current,
                        seat_count,
                        streak,
                        stack_non_empty,
                    )
                    .expect("pass step");
                    assert_eq!(
                        out,
                        PriorityPassOutcome::PassToNextSeat {
                            next_seat: (current + 1) % seat_count,
                            consecutive_passes: pass,
                        }
                    );
                    current = (current + 1) % seat_count;
                    streak = pass;
                }
                let final_out = step_priority_pass_pure(
                    active_seat,
                    current,
                    seat_count,
                    streak,
                    stack_non_empty,
                )
                .expect("terminal pass");
                if stack_non_empty {
                    assert_eq!(
                        final_out,
                        PriorityPassOutcome::ResolveStackTop {
                            next_active_seat: active_seat,
                        }
                    );
                } else {
                    assert_eq!(
                        final_out,
                        PriorityPassOutcome::AdvancePhase {
                            next_active_seat: active_seat,
                        }
                    );
                }
            }
        }

        let saturated = step_priority_pass_pure(0, 0, seat_count, u8::MAX, true)
            .expect("saturated streak terminates");
        assert_eq!(
            saturated,
            PriorityPassOutcome::ResolveStackTop {
                next_active_seat: 0,
            }
        );
    }

    assert_eq!(
        validate_legal_action_index_pure(0, 0),
        Err(RulesPriorityBoundsError::NoLegalActions)
    );
    assert_eq!(
        validate_legal_action_index_pure(3, 3),
        Err(RulesPriorityBoundsError::InvalidActionIndex {
            index: 3,
            action_count: 3,
        })
    );
    assert_eq!(
        validate_legal_action_index_pure(usize::MAX, 4),
        Err(RulesPriorityBoundsError::InvalidActionIndex {
            index: usize::MAX,
            action_count: 4,
        })
    );
    assert_eq!(validate_legal_action_index_pure(2, 3), Ok(2));
}

#[test]
fn cr601_commander_tax_and_cr903_command_zone_replacement() {
    let (mut bridge, p1, _p2, _p3, _p4) = make_pod();
    let cmdr_id = bridge.alloc_object_id();
    bridge.register_commander_in_command_zone(p1, cmdr_id);
    assert_eq!(bridge.commander_tracker.commander_tax(cmdr_id), 0);

    if let Some(p) = bridge.players.get_mut(&p1) {
        p.mana_pool.add(ManaUnit::Colored(Color::White), 4);
        p.mana_pool.add(ManaUnit::Colorless, 6);
    }

    let (_, first_plan) = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("qa_commander"),
            object_id: Some(cmdr_id),
            from_command_zone: true,
            mana_cost: ManaCost::parse("{1}{W}").expect("valid cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::EnterBattlefieldPermanent {
                name: "Starlight Sentinel".to_owned(),
                is_creature: true,
                power_toughness: Some((3, 4)),
                is_commander: true,
            },
        })
        .expect("first cast succeeds");
    assert_eq!(first_plan.total_mana_spent, 2);
    assert_eq!(bridge.commander_tracker.commander_tax(cmdr_id), 2);
    let _ = bridge.resolve_top_of_stack();
    let first_perm_id = bridge
        .permanents
        .values()
        .find(|p| p.is_commander)
        .map(|p| p.object_id)
        .expect("commander permanent enters battlefield");

    let exile_choice = bridge
        .move_permanent_to_zone(first_perm_id, ZoneKind::Exile)
        .expect("exiling commander emits CR 903.9a choice");
    assert_eq!(exile_choice.commander_id, first_perm_id);
    assert_eq!(exile_choice.owner, p1);
    assert_eq!(exile_choice.destination, ZoneKind::Exile);

    assert_eq!(
        bridge.resolve_command_zone_choice(
            exile_choice.choice_id + 99,
            CommandZoneDecision::StayInZone
        ),
        Err(BridgeError::UnknownCommandZoneChoice(
            exile_choice.choice_id + 99
        ))
    );

    let redirected = bridge
        .resolve_command_zone_choice(
            exile_choice.choice_id,
            CommandZoneDecision::MoveToCommandZone,
        )
        .expect("redirect to command zone");
    assert_eq!(redirected, ZoneKind::Command);
    assert!(!bridge.players[&p1].exile.contains(&first_perm_id));
    assert!(bridge.players[&p1].command_zone.contains(&first_perm_id));

    let (_, second_plan) = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("qa_commander"),
            object_id: Some(cmdr_id),
            from_command_zone: true,
            mana_cost: ManaCost::parse("{1}{W}").expect("valid cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::EnterBattlefieldPermanent {
                name: "Starlight Sentinel".to_owned(),
                is_creature: true,
                power_toughness: Some((3, 4)),
                is_commander: true,
            },
        })
        .expect("second cast pays commander tax");
    assert_eq!(second_plan.total_mana_spent, 4);
    assert_eq!(bridge.commander_tracker.commander_tax(cmdr_id), 4);
    let _ = bridge.resolve_top_of_stack();
    let second_perm_id = bridge
        .permanents
        .values()
        .find(|p| p.is_commander)
        .map(|p| p.object_id)
        .expect("second commander permanent enters battlefield");

    let gy_choice = bridge
        .move_permanent_to_zone(second_perm_id, ZoneKind::Graveyard)
        .expect("graveyard move emits CR 903.9a choice");
    let kept = bridge
        .resolve_command_zone_choice(gy_choice.choice_id, CommandZoneDecision::StayInZone)
        .expect("stay in graveyard");
    assert_eq!(kept, ZoneKind::Graveyard);
    assert!(bridge.players[&p1].graveyard.contains(&second_perm_id));
    assert!(!bridge.players[&p1].command_zone.contains(&second_perm_id));
}

#[test]
fn showcase_apnap_determinism_and_serde_json_round_trip() {
    let summary_a = showcase_rules_bridge();
    let summary_b = showcase_rules_bridge();
    assert_eq!(summary_a, summary_b);
    assert!(summary_a.all_ok);
    assert_eq!(summary_a.player_count, 4);
    assert_eq!(summary_a.showcase_life_paid, PHYREXIAN_LIFE_COST);
    assert_eq!(summary_a.apnap_trigger_count, 2);
    assert!(summary_a.monarch_transferred);
    assert_eq!(summary_a.command_zone_choices_generated, 1);
    assert_eq!(summary_a.active_politics_deals, 1);
    assert_eq!(summary_a.commander_tax_after_cast, 4);

    let summary_json = serde_json::to_string(&summary_a).expect("serialize summary");
    assert!(summary_json.is_ascii());
    let summary_back: RulesBridgeShowcaseSummary =
        serde_json::from_str(&summary_json).expect("deserialize summary");
    assert_eq!(summary_back, summary_a);

    let run_pod = || {
        let (mut bridge, p1, _p2, p3, p4) = make_pod();
        let src = bridge.alloc_object_id();
        let pushed = bridge.push_triggers_apnap(vec![
            QueuedTrigger {
                source: src,
                controller: p4,
                ability_id: AbilityId(4),
                timing: "etb".to_owned(),
                order_hint: 0,
                targets: Vec::new(),
                effect: StackEffect::GainLife { amount: 2 },
            },
            QueuedTrigger {
                source: src,
                controller: p1,
                ability_id: AbilityId(1),
                timing: "etb".to_owned(),
                order_hint: 0,
                targets: Vec::new(),
                effect: StackEffect::GainLife { amount: 1 },
            },
            QueuedTrigger {
                source: src,
                controller: p3,
                ability_id: AbilityId(3),
                timing: "etb".to_owned(),
                order_hint: 0,
                targets: Vec::new(),
                effect: StackEffect::GainLife { amount: 3 },
            },
        ]);
        assert_eq!(pushed.len(), 3);
        let _ = bridge.resolve_top_of_stack();
        let _ = bridge.advance_turn();
        bridge
    };

    let pod_a = run_pod();
    let pod_b = run_pod();
    let json_a = serde_json::to_string(&pod_a).expect("serialize pod a");
    let json_b = serde_json::to_string(&pod_b).expect("serialize pod b");
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);

    let restored: CommanderRulesBridge = serde_json::from_str(&json_a).expect("deserialize pod");
    let reencoded = serde_json::to_string(&restored).expect("re-serialize pod");
    assert_eq!(reencoded, json_a);
}

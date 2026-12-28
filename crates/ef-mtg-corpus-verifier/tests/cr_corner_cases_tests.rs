use ef_mtg_corpus_verifier::cr_corner_cases::split_trample_deathtouch;
use ef_mtg_corpus_verifier::{
    ApnapTrigger, CombatKeywords, CombatScenario, CommanderPairingKind, CommanderZoneAction,
    CrCornerCaseError, CrLayer, LayerEffect, LayerEffectOp, LayerObjectState, ReplacementEffect,
    ReplacementOp, apply_replacement_order, evaluate_commander_tax_sequence, evaluate_layer_chain,
    order_apnap_stack, resolve_combat_math, run_cr_corner_case_corpus,
};

#[test]
fn cr613_humility_opalescence_blood_moon_and_dependency_cycle() {
    let base = LayerObjectState {
        controller: 0,
        type_label: "enchantment".to_owned(),
        text_flag: "printed".to_owned(),
        color_mask: 0b00001,
        ability_mask: 0b111,
        power: 2,
        toughness: 2,
        applied_order: Vec::new(),
    };

    // Humility (ts=1) then Opalescence (ts=2): abilities removed, 4/4 base P/T.
    let res1 = evaluate_layer_chain(
        base.clone(),
        &[
            LayerEffect {
                id: 1,
                layer: CrLayer::Abilities,
                timestamp: 1,
                depends_on: None,
                op: LayerEffectOp::RemoveAllAbilities,
            },
            LayerEffect {
                id: 2,
                layer: CrLayer::PtSet,
                timestamp: 1,
                depends_on: None,
                op: LayerEffectOp::SetBasePt {
                    power: 1,
                    toughness: 1,
                },
            },
            LayerEffect {
                id: 3,
                layer: CrLayer::PtSet,
                timestamp: 2,
                depends_on: None,
                op: LayerEffectOp::SetBasePt {
                    power: 4,
                    toughness: 4,
                },
            },
        ],
    );
    assert_eq!(res1.ability_mask, 0);
    assert_eq!((res1.power, res1.toughness), (4, 4));
    assert_eq!(res1.applied_order, vec![1, 2, 3]);

    // Reversed timestamps: Opalescence (ts=1) then Humility (ts=2) -> 1/1.
    let res2 = evaluate_layer_chain(
        base.clone(),
        &[
            LayerEffect {
                id: 2,
                layer: CrLayer::PtSet,
                timestamp: 2,
                depends_on: None,
                op: LayerEffectOp::SetBasePt {
                    power: 1,
                    toughness: 1,
                },
            },
            LayerEffect {
                id: 3,
                layer: CrLayer::PtSet,
                timestamp: 1,
                depends_on: None,
                op: LayerEffectOp::SetBasePt {
                    power: 4,
                    toughness: 4,
                },
            },
        ],
    );
    assert_eq!((res2.power, res2.toughness), (1, 1));

    // Dependency in Layer 4: Urborg (ts=1) depends on Blood Moon (ts=2) -> Blood Moon first.
    let res3 = evaluate_layer_chain(
        base.clone(),
        &[
            LayerEffect {
                id: 20,
                layer: CrLayer::Type,
                timestamp: 1,
                depends_on: Some(21),
                op: LayerEffectOp::SetType {
                    type_label: "swamp".to_owned(),
                },
            },
            LayerEffect {
                id: 21,
                layer: CrLayer::Type,
                timestamp: 2,
                depends_on: None,
                op: LayerEffectOp::SetType {
                    type_label: "mountain".to_owned(),
                },
            },
        ],
    );
    assert_eq!(res3.applied_order, vec![21, 20]);
    assert_eq!(res3.type_label, "swamp");

    // Dependency cycle (CR 613.8b): falls back to timestamp order.
    let res4 = evaluate_layer_chain(
        base,
        &[
            LayerEffect {
                id: 30,
                layer: CrLayer::Color,
                timestamp: 1,
                depends_on: Some(31),
                op: LayerEffectOp::SetColorMask { mask: 0b00100 },
            },
            LayerEffect {
                id: 31,
                layer: CrLayer::Color,
                timestamp: 2,
                depends_on: Some(30),
                op: LayerEffectOp::SetColorMask { mask: 0b10000 },
            },
        ],
    );
    assert_eq!(res4.applied_order, vec![30, 31]);
    assert_eq!(res4.color_mask, 0b10000);
}

#[test]
fn apnap_4p_simultaneous_triggers_and_error_guards() {
    let triggers = vec![
        ApnapTrigger {
            controller_seat: 0,
            trigger_id: 10,
            label: "a".to_owned(),
        },
        ApnapTrigger {
            controller_seat: 1,
            trigger_id: 20,
            label: "b".to_owned(),
        },
        ApnapTrigger {
            controller_seat: 2,
            trigger_id: 30,
            label: "c".to_owned(),
        },
        ApnapTrigger {
            controller_seat: 3,
            trigger_id: 40,
            label: "d".to_owned(),
        },
    ];

    let (push, resolve) = order_apnap_stack(1, 4, &triggers).expect("valid 4p apnap");
    assert_eq!(
        push.iter().map(|t| t.controller_seat).collect::<Vec<_>>(),
        vec![1, 2, 3, 0]
    );
    assert_eq!(
        resolve
            .iter()
            .map(|t| t.controller_seat)
            .collect::<Vec<_>>(),
        vec![0, 3, 2, 1]
    );
    assert_eq!(
        order_apnap_stack(0, 1, &triggers),
        Err(CrCornerCaseError::InvalidPodSize { pod_size: 1 })
    );
    assert_eq!(
        order_apnap_stack(4, 4, &triggers),
        Err(CrCornerCaseError::InvalidSeat {
            seat: 4,
            pod_size: 4
        })
    );
}

#[test]
fn cr616_replacement_self_ordering_and_single_shot_rule() {
    let add2 = ReplacementEffect {
        id: 1,
        label: "torbran".to_owned(),
        op: ReplacementOp::AddFlat(2),
    };
    let mult3 = ReplacementEffect {
        id: 2,
        label: "emancipation".to_owned(),
        op: ReplacementOp::Multiply(3),
    };
    let mult2 = ReplacementEffect {
        id: 3,
        label: "furnace".to_owned(),
        op: ReplacementOp::Multiply(2),
    };

    // Affected player chooses worst vs best ordering: 8 vs 18.
    let min_dmg = apply_replacement_order(1, &[mult3.clone(), mult2.clone(), add2.clone()]);
    assert_eq!(min_dmg.final_value, 8);
    let max_dmg = apply_replacement_order(1, &[add2.clone(), mult3, mult2]);
    assert_eq!(max_dmg.final_value, 18);

    // CR 614.5: duplicate effect ID applies only once.
    let dup = apply_replacement_order(1, &[add2.clone(), add2]);
    assert_eq!(dup.final_value, 3);
    assert_eq!(dup.applied_ids, vec![1]);

    let exile = apply_replacement_order(
        1,
        &[ReplacementEffect {
            id: 9,
            label: "rip".to_owned(),
            op: ReplacementOp::ExileInstead,
        }],
    );
    assert!(exile.redirected_to_exile);
}

#[test]
fn cr903_commander_tax_partner_background_and_free_tax() {
    let actions = vec![
        CommanderZoneAction::CastFromCommandZone { slot: 0 },
        CommanderZoneAction::MoveToGraveyard {
            slot: 0,
            return_to_command_zone: true,
        },
        CommanderZoneAction::CastFromCommandZone { slot: 0 },
        CommanderZoneAction::CastFromCommandZone { slot: 1 },
        CommanderZoneAction::MoveToExile {
            slot: 0,
            return_to_command_zone: true,
        },
        CommanderZoneAction::CastFromCommandZone { slot: 0 },
    ];
    let st = evaluate_commander_tax_sequence(
        CommanderPairingKind::Partner,
        &[0b00011, 0b01100],
        &actions,
        false,
    )
    .expect("partner tax ok");
    assert_eq!(st.color_identity_union, 0b01111);
    assert_eq!(st.casts_from_command_zone, vec![3, 1]);
    assert_eq!(st.next_command_tax, vec![6, 2]);
    // Slot 0 paid 0 + 2 + 4 = 6; slot 1 paid 0.
    assert_eq!(st.total_tax_paid, 6);

    let free = evaluate_commander_tax_sequence(
        CommanderPairingKind::ChooseABackground,
        &[0b00001, 0b10000],
        &actions,
        true,
    )
    .expect("free tax ok");
    assert_eq!(free.total_tax_paid, 0);
    assert_eq!(free.next_command_tax, vec![0, 0]);

    assert_eq!(
        evaluate_commander_tax_sequence(CommanderPairingKind::Solo, &[0b00001], &actions, false),
        Err(CrCornerCaseError::InvalidCommanderSlot {
            slot: 1,
            slot_count: 1
        })
    );
}

#[test]
fn combat_math_deathtouch_trample_first_strike_indestructible_protection_ward() {
    // 5/5 Deathtouch + Trample + Lifelink blocked by 4/4 Indestructible + Protection.
    let res = resolve_combat_math(CombatScenario {
        attacker_power: 5,
        attacker_toughness: 5,
        attacker_kw: CombatKeywords::DEATHTOUCH
            .union(CombatKeywords::TRAMPLE)
            .union(CombatKeywords::LIFELINK),
        blocker_power: 4,
        blocker_toughness: 4,
        blocker_kw: CombatKeywords::INDESTRUCTIBLE.union(CombatKeywords::PROTECTION),
        blocker_ward_cost: 2,
        ward_mana_available: 1,
    });
    assert_eq!(res.assigned_to_blocker, 1);
    assert_eq!(res.dealt_to_blocker, 0);
    assert_eq!(res.trampled_to_player, 4);
    assert_eq!(res.attacker_lifelink_gain, 4);
    assert!(!res.blocker_dies);
    assert!(res.spell_countered_by_ward);

    // First strike kills blocker before regular combat damage step.
    let fs = resolve_combat_math(CombatScenario {
        attacker_power: 1,
        attacker_toughness: 1,
        attacker_kw: CombatKeywords::FIRST_STRIKE.union(CombatKeywords::DEATHTOUCH),
        blocker_power: 10,
        blocker_toughness: 10,
        blocker_kw: CombatKeywords::NONE,
        blocker_ward_cost: 0,
        ward_mana_available: 0,
    });
    assert!(fs.blocker_dies);
    assert!(!fs.attacker_dies);
    assert_eq!(fs.dealt_to_attacker, 0);

    // Conservation check across small domain.
    for p in 0u32..=10 {
        for t in 0u32..=10 {
            for dt in [false, true] {
                for tr in [false, true] {
                    let (a, trp) = split_trample_deathtouch(p, t, dt, tr);
                    assert_eq!(a + trp, p);
                    if dt && tr && p > 0 && t > 0 {
                        assert_eq!(a, 1);
                    }
                }
            }
        }
    }
}

#[test]
fn full_cr_corner_case_corpus_is_deterministic_and_digested() {
    let r1 = run_cr_corner_case_corpus().expect("corpus run 1");
    let r2 = run_cr_corner_case_corpus().expect("corpus run 2");
    assert_eq!(r1, r2);
    assert_eq!(r1.layer_scenarios, 5);
    assert_eq!(r1.apnap_scenarios, 4);
    assert_eq!(r1.replacement_permutations, 25);
    assert_eq!(r1.commander_scenarios, 8);
    assert_eq!(r1.combat_scenarios, 105);
    assert_eq!(r1.total_scenarios, 147);
    assert_eq!(r1.sha256_digest.len(), 64);

    println!(
        "CR_CORNER_CASES: total={} (layers={} apnap={} replacement={} commander={} combat={}) fnv1a={:#018x} sha256={}",
        r1.total_scenarios,
        r1.layer_scenarios,
        r1.apnap_scenarios,
        r1.replacement_permutations,
        r1.commander_scenarios,
        r1.combat_scenarios,
        r1.fnv1a_digest,
        r1.sha256_digest
    );
}

use std::collections::BTreeSet;

use ef_mtg_mechanics::{
    AttachmentKind, AttachmentState, HostKind, LoyaltyAbility, PlaneswalkerState,
};
use ef_mtg_politics::{DealTerms, UndercityRoom};
use ef_mtg_rules::{
    AbilityId, CardDefId, Color, LossReason, ManaPool, ManaUnit, PlayerId, PlayerStatus, TapState,
    ZoneKind,
};

use crate::bridge::{
    ActivateAbilitySpec, AttachmentBonus, BridgeError, BridgeSbaEvent, CastSpellSpec,
    CommandZoneDecision, CommanderRulesBridge, DealEnforcement, PermanentRecord,
};
use crate::combat::{
    AttackerDecl, BlockerOrder, CombatKeyword, CombatRuleError, CreatureCombatSnapshot,
    resolve_multi_blocker_combat, validate_attackers, validate_blocker_orders,
};
use crate::mana::{
    CastCostRequest, CostModifier, ManaCost, ManaSymbol, PHYREXIAN_LIFE_COST, PhyrexianPolicy,
    pay_spell_cost, solve_payment_plan,
};
use crate::showcase_rules_bridge;
use crate::stack::{QueuedTrigger, StackEffect, StackPopOutcome, TargetRef};

fn four_player_bridge() -> CommanderRulesBridge {
    CommanderRulesBridge::new(vec![
        (PlayerId(1), "Alice".to_owned()),
        (PlayerId(2), "Bob".to_owned()),
        (PlayerId(3), "Carol".to_owned()),
        (PlayerId(4), "Dave".to_owned()),
    ])
    .expect("4p bridge")
}

fn creature_perm(
    id: u64,
    name: &str,
    owner: PlayerId,
    power: i32,
    toughness: i32,
    keywords: impl IntoIterator<Item = CombatKeyword>,
) -> PermanentRecord {
    PermanentRecord {
        object_id: ef_mtg_rules::ObjectId(id),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: HostKind::Creature,
        base_power: power,
        base_toughness: toughness,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: keywords.into_iter().collect(),
    }
}

fn pool_with(entries: &[(ManaUnit, u32)]) -> ManaPool {
    let mut pool = ManaPool::new();
    for &(unit, amt) in entries {
        pool.add(unit, amt);
    }
    pool
}

#[test]
fn t01_mana_cost_parse_all_symbol_kinds() {
    let cost = ManaCost::parse("{2}{W}{U}{B}{R}{G}{C}{W/U}{2/R}{G/P}{X}").expect("parse");
    assert_eq!(
        cost.symbols,
        vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Black),
            ManaSymbol::Colored(Color::Red),
            ManaSymbol::Colored(Color::Green),
            ManaSymbol::Colorless,
            ManaSymbol::Hybrid(Color::White, Color::Blue),
            ManaSymbol::Twobrid(Color::Red),
            ManaSymbol::Phyrexian(Color::Green),
            ManaSymbol::VariableX,
        ]
    );
    assert_eq!(cost.mana_value(), 2 + 5 + 1 + 1 + 2 + 1);
    assert!(ManaCost::parse("{2/Z}").is_err());
    assert!(ManaCost::parse("{2").is_err());
}

#[test]
fn t02_mana_solver_colored_and_colorless_rollback_on_failure() {
    let cost = ManaCost::parse("{1}{C}{U}").expect("parse");
    let mut pool = pool_with(&[
        (ManaUnit::Colored(Color::Blue), 2),
        (ManaUnit::Colored(Color::Red), 1),
    ]);
    let snapshot = pool;
    let mut life = 40;
    assert!(pay_spell_cost(&CastCostRequest::simple(cost), &mut pool, &mut life).is_err());
    assert_eq!(pool, snapshot, "pool must roll back untouched");
    assert_eq!(life, 40, "life must roll back untouched");
}

#[test]
fn t03_mana_solver_hybrid_backtracking_finds_tight_assignment() {
    // {W/U}{U} with 1W + 1U requires paying {W/U} with W and {U} with U.
    let cost = ManaCost::parse("{W/U}{U}").expect("parse");
    let pool = pool_with(&[
        (ManaUnit::Colored(Color::White), 1),
        (ManaUnit::Colored(Color::Blue), 1),
    ]);
    let plan = solve_payment_plan(&CastCostRequest::simple(cost), pool, 40).expect("solvable");
    assert_eq!(plan.total_mana_spent, 2);
    assert_eq!(plan.remaining_pool.total(), 0);
}

#[test]
fn t04_mana_solver_twobrid_prefers_colored_or_falls_back_to_two_generic() {
    let cost = ManaCost::parse("{2/W}").expect("parse");
    let colored_pool = pool_with(&[(ManaUnit::Colored(Color::White), 1)]);
    let p1 = solve_payment_plan(&CastCostRequest::simple(cost.clone()), colored_pool, 40)
        .expect("colored");
    assert_eq!(p1.total_mana_spent, 1);

    let generic_pool = pool_with(&[(ManaUnit::Colorless, 2)]);
    let p2 = solve_payment_plan(&CastCostRequest::simple(cost), generic_pool, 40).expect("generic");
    assert_eq!(p2.total_mana_spent, 2);
}

#[test]
fn t05_mana_solver_phyrexian_prefer_mana_vs_prefer_life() {
    let cost = ManaCost::parse("{B/P}{B/P}").expect("parse");
    let pool = pool_with(&[(ManaUnit::Colored(Color::Black), 1)]);

    let mut req_mana = CastCostRequest::simple(cost.clone());
    req_mana.phyrexian_policy = PhyrexianPolicy::PreferMana;
    let plan_mana = solve_payment_plan(&req_mana, pool, 40).expect("prefer mana");
    assert_eq!(plan_mana.total_mana_spent, 1);
    assert_eq!(plan_mana.life_paid, PHYREXIAN_LIFE_COST);
    assert_eq!(plan_mana.phyrexian_life_count, 1);

    let mut req_life = CastCostRequest::simple(cost);
    req_life.phyrexian_policy = PhyrexianPolicy::PreferLife;
    let plan_life = solve_payment_plan(&req_life, pool, 40).expect("prefer life");
    assert_eq!(plan_life.total_mana_spent, 0);
    assert_eq!(plan_life.life_paid, PHYREXIAN_LIFE_COST * 2);
}

#[test]
fn t06_mana_solver_phyrexian_fails_when_insufficient_life() {
    let cost = ManaCost::parse("{R/P}{R/P}").expect("parse");
    let pool = ManaPool::new();
    assert!(solve_payment_plan(&CastCostRequest::simple(cost), pool, 3).is_err());
}

#[test]
fn t07_mana_solver_x_commander_tax_affinity_increase_reduction_floor() {
    let cost = ManaCost::parse("{X}{1}{U}").expect("parse");
    let req = CastCostRequest {
        base_cost: cost,
        x_value: 3,
        commander_tax: 4, // cast twice before from command zone
        modifiers: vec![
            CostModifier::GenericIncrease {
                label: "sphere".to_owned(),
                amount: 1,
            },
            CostModifier::Affinity {
                permanent_kind: "artifacts".to_owned(),
                count: 5,
            },
            CostModifier::GenericReduction {
                label: "medallion".to_owned(),
                amount: 1,
            },
        ],
        phyrexian_policy: PhyrexianPolicy::PreferMana,
    };
    // generic = 1 + 3(X) + 4(tax) + 1(sphere) - 5(affinity) - 1(medallion) = 3; plus {U}
    let pool = pool_with(&[
        (ManaUnit::Colored(Color::Blue), 1),
        (ManaUnit::Colorless, 3),
    ]);
    let plan = solve_payment_plan(&req, pool, 40).expect("exact");
    assert_eq!(plan.final_generic_cost, 3);
    assert_eq!(plan.total_mana_spent, 4);
    assert_eq!(plan.remaining_pool.total(), 0);
}

#[test]
fn t08_mana_solver_convoke_colored_and_generic() {
    let cost = ManaCost::parse("{2}{G}{W}").expect("parse");
    let req = CastCostRequest {
        base_cost: cost,
        x_value: 0,
        commander_tax: 0,
        modifiers: vec![CostModifier::Convoke {
            payments: vec![Some(Color::Green), Some(Color::White), None],
        }],
        phyrexian_policy: PhyrexianPolicy::PreferMana,
    };
    let pool = pool_with(&[(ManaUnit::Colorless, 1)]);
    let plan = solve_payment_plan(&req, pool, 40).expect("convoke reduces to {1}");
    assert_eq!(plan.convoke_colored_used, 2);
    assert_eq!(plan.convoke_generic_used, 1);
    assert_eq!(plan.total_mana_spent, 1);
}

#[test]
fn t09_full_combined_hybrid_phyrexian_x_commander_tax_cast() {
    let mut bridge = four_player_bridge();
    let p1 = PlayerId(1);
    let cmdr = bridge.alloc_object_id();
    bridge.register_commander_in_command_zone(p1, cmdr);
    let _ = bridge.commander_tracker.record_cast_from_command_zone(cmdr);
    bridge.players.get_mut(&p1).unwrap().mana_pool = pool_with(&[
        (ManaUnit::Colored(Color::White), 1),
        (ManaUnit::Colored(Color::Blue), 1),
        (ManaUnit::Colorless, 4),
    ]);
    let (_, plan) = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("grand_cmdr"),
            object_id: Some(cmdr),
            from_command_zone: true,
            mana_cost: ManaCost::parse("{X}{W/U}{2/W}{B/P}").expect("cost"),
            x_value: 2,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::EnterBattlefieldPermanent {
                name: "Grand Cmdr".to_owned(),
                is_creature: true,
                power_toughness: Some((5, 5)),
                is_commander: true,
            },
        })
        .expect("cast succeeds");
    // tax=2 + X=2 + {2/W}=W + {W/U}=U + {B/P}=2 life -> 6 mana + 2 life
    assert_eq!(plan.total_mana_spent, 6);
    assert_eq!(plan.life_paid, 2);
    assert_eq!(bridge.players[&p1].life, 38);
    assert_eq!(bridge.commander_tracker.commander_tax(cmdr), 4);
}

#[test]
fn t10_cast_fails_cleanly_on_hexproof_target_without_charging_mana() {
    let mut bridge = four_player_bridge();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let target = bridge.add_permanent(creature_perm(
        10,
        "Slippery",
        p2,
        1,
        1,
        [CombatKeyword::Hexproof],
    ));
    let start_pool = pool_with(&[(ManaUnit::Colored(Color::Black), 2)]);
    bridge.players.get_mut(&p1).unwrap().mana_pool = start_pool;

    let res = bridge.cast_spell(CastSpellSpec {
        caster: p1,
        card_def_id: CardDefId::new("doom"),
        object_id: None,
        from_command_zone: false,
        mana_cost: ManaCost::parse("{1}{B}").expect("cost"),
        x_value: 0,
        modifiers: Vec::new(),
        targets: vec![TargetRef::Permanent(target)],
        effect: StackEffect::DestroyTarget,
    });
    assert!(matches!(res, Err(BridgeError::HexproofBlocked(_))));
    assert_eq!(bridge.players[&p1].mana_pool, start_pool);
}

#[test]
fn t11_apnap_four_player_trigger_ordering() {
    let mut bridge = four_player_bridge();
    // Advance active player to P2 -> APNAP is P2, P3, P4, P1.
    assert_eq!(bridge.advance_turn(), Some(PlayerId(2)));
    let src = ef_mtg_rules::ObjectId(50);
    let triggers = vec![
        QueuedTrigger {
            source: src,
            controller: PlayerId(1),
            ability_id: AbilityId(1),
            timing: "dies".to_owned(),
            order_hint: 0,
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 1 },
        },
        QueuedTrigger {
            source: src,
            controller: PlayerId(4),
            ability_id: AbilityId(4),
            timing: "dies".to_owned(),
            order_hint: 0,
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 4 },
        },
        QueuedTrigger {
            source: src,
            controller: PlayerId(2),
            ability_id: AbilityId(2),
            timing: "dies".to_owned(),
            order_hint: 0,
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 2 },
        },
        QueuedTrigger {
            source: src,
            controller: PlayerId(3),
            ability_id: AbilityId(3),
            timing: "dies".to_owned(),
            order_hint: 0,
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 3 },
        },
    ];
    let pushed = bridge.push_triggers_apnap(triggers);
    let push_order: Vec<PlayerId> = pushed.iter().map(|e| e.controller).collect();
    assert_eq!(
        push_order,
        vec![PlayerId(2), PlayerId(3), PlayerId(4), PlayerId(1)]
    );

    let resolve_order: Vec<PlayerId> = bridge.stack.iter_top_down().map(|e| e.controller).collect();
    assert_eq!(
        resolve_order,
        vec![PlayerId(1), PlayerId(4), PlayerId(3), PlayerId(2)]
    );
}

#[test]
fn t12_apnap_same_controller_respects_order_hint() {
    let mut bridge = four_player_bridge();
    let src = ef_mtg_rules::ObjectId(77);
    let pushed = bridge.push_triggers_apnap(vec![
        QueuedTrigger {
            source: src,
            controller: PlayerId(1),
            ability_id: AbilityId(10),
            timing: "etb".to_owned(),
            order_hint: 2,
            targets: Vec::new(),
            effect: StackEffect::DrawCards { count: 1 },
        },
        QueuedTrigger {
            source: src,
            controller: PlayerId(1),
            ability_id: AbilityId(11),
            timing: "etb".to_owned(),
            order_hint: 1,
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 1 },
        },
    ]);
    assert_eq!(pushed[0].effect, StackEffect::GainLife { amount: 1 });
    assert_eq!(pushed[1].effect, StackEffect::DrawCards { count: 1 });
}

#[test]
fn t13_counterspell_war_and_resolution() {
    let mut bridge = four_player_bridge();
    let (p1, p2, p3) = (PlayerId(1), PlayerId(2), PlayerId(3));
    for pid in [p1, p2, p3] {
        bridge.players.get_mut(&pid).unwrap().mana_pool = pool_with(&[
            (ManaUnit::Colored(Color::Blue), 2),
            (ManaUnit::Colorless, 2),
        ]);
    }
    let (orig, _) = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("big_draw"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{U}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::DrawCards { count: 3 },
        })
        .expect("orig");
    let (cs1, _) = bridge
        .cast_spell(CastSpellSpec {
            caster: p2,
            card_def_id: CardDefId::new("counter_1"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{U}{U}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: vec![TargetRef::StackItem(orig)],
            effect: StackEffect::CounterSpell,
        })
        .expect("cs1");
    let (_cs2, _) = bridge
        .cast_spell(CastSpellSpec {
            caster: p3,
            card_def_id: CardDefId::new("counter_2"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{U}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: vec![TargetRef::StackItem(cs1)],
            effect: StackEffect::CounterSpell,
        })
        .expect("cs2");

    // cs2 counters cs1; orig resolves and p1 draws 3.
    let _ = bridge.resolve_top_of_stack();
    assert!(!bridge.stack.contains(cs1));
    assert!(bridge.players[&p2].graveyard.contains(&cs1));
    let _ = bridge.resolve_top_of_stack();
    assert_eq!(bridge.players[&p1].cards_drawn, 3);
}

#[test]
fn t14_countering_commander_triggers_command_zone_choice() {
    let mut bridge = four_player_bridge();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let cmdr = bridge.alloc_object_id();
    bridge.register_commander_in_command_zone(p1, cmdr);
    bridge.players.get_mut(&p1).unwrap().mana_pool =
        pool_with(&[(ManaUnit::Colored(Color::Green), 2)]);
    bridge.players.get_mut(&p2).unwrap().mana_pool =
        pool_with(&[(ManaUnit::Colored(Color::Blue), 2)]);

    let (cmdr_stack, _) = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("cmdr"),
            object_id: Some(cmdr),
            from_command_zone: true,
            mana_cost: ManaCost::parse("{G}{G}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::EnterBattlefieldPermanent {
                name: "Cmdr".to_owned(),
                is_creature: true,
                power_toughness: Some((3, 3)),
                is_commander: true,
            },
        })
        .expect("cast cmdr");

    let _ = bridge
        .cast_spell(CastSpellSpec {
            caster: p2,
            card_def_id: CardDefId::new("counter"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{U}{U}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: vec![TargetRef::StackItem(cmdr_stack)],
            effect: StackEffect::CounterSpell,
        })
        .expect("cast counter");

    let report = bridge.resolve_top_of_stack();
    assert_eq!(report.command_zone_choices.len(), 1);
    let choice = &report.command_zone_choices[0];
    assert_eq!(choice.owner, p1);
    assert_eq!(choice.destination, ZoneKind::Graveyard);
    let dest = bridge
        .resolve_command_zone_choice(choice.choice_id, CommandZoneDecision::MoveToCommandZone)
        .expect("move");
    assert_eq!(dest, ZoneKind::Command);
    assert!(bridge.players[&p1].command_zone.contains(&cmdr_stack));
    assert!(!bridge.players[&p1].graveyard.contains(&cmdr_stack));
}

#[test]
fn t15_fizzle_rule_all_targets_illegal_on_resolution() {
    let mut bridge = four_player_bridge();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let creature = bridge.add_permanent(creature_perm(11, "Bear", p2, 2, 2, []));
    bridge.players.get_mut(&p1).unwrap().mana_pool =
        pool_with(&[(ManaUnit::Colored(Color::Red), 2)]);

    let _ = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("bolt"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{R}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: vec![TargetRef::Permanent(creature)],
            effect: StackEffect::DealDamage { amount: 3 },
        })
        .expect("bolt");

    // Target leaves battlefield before bolt resolves.
    let _ = bridge.move_permanent_to_zone(creature, ZoneKind::Exile);
    let report = bridge.resolve_top_of_stack();
    assert!(matches!(report.outcome, StackPopOutcome::Fizzled { .. }));
}

#[test]
fn t16_partial_target_legality_still_resolves_on_remaining_target() {
    let mut bridge = four_player_bridge();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let c1 = bridge.add_permanent(creature_perm(21, "Gone", p2, 2, 2, []));
    let c2 = bridge.add_permanent(creature_perm(22, "Here", p2, 4, 4, []));
    bridge.players.get_mut(&p1).unwrap().mana_pool =
        pool_with(&[(ManaUnit::Colored(Color::Red), 2)]);

    let _ = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("twin_bolt"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{R}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: vec![TargetRef::Permanent(c1), TargetRef::Permanent(c2)],
            effect: StackEffect::DealDamage { amount: 4 },
        })
        .expect("cast");

    let _ = bridge.move_permanent_to_zone(c1, ZoneKind::Graveyard);
    let report = bridge.resolve_top_of_stack();
    assert!(matches!(report.outcome, StackPopOutcome::Resolved { .. }));
    assert!(
        !bridge.permanents.contains_key(&c2),
        "c2 should die to 4 dmg"
    );
}

#[test]
fn t17_board_wipe_respects_indestructible_and_prompts_commander() {
    let mut bridge = four_player_bridge();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let normal = bridge.add_permanent(creature_perm(31, "Elf", p2, 1, 1, []));
    let god = bridge.add_permanent(creature_perm(
        32,
        "God",
        p2,
        5,
        5,
        [CombatKeyword::Indestructible],
    ));
    let mut cmdr = creature_perm(33, "Leader", p1, 3, 3, []);
    cmdr.is_commander = true;
    let cmdr_id = bridge.add_permanent(cmdr);

    bridge.players.get_mut(&p1).unwrap().mana_pool =
        pool_with(&[(ManaUnit::Colored(Color::White), 4)]);
    let _ = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("wrath"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{2}{W}{W}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::BoardWipeCreatures,
        })
        .expect("wrath");

    let report = bridge.resolve_top_of_stack();
    assert!(!bridge.permanents.contains_key(&normal));
    assert!(bridge.permanents.contains_key(&god));
    assert!(!bridge.permanents.contains_key(&cmdr_id));
    assert_eq!(report.command_zone_choices.len(), 1);
    assert_eq!(report.command_zone_choices[0].commander_id, cmdr_id);
}

#[test]
fn t18_exile_all_bypasses_indestructible() {
    let mut bridge = four_player_bridge();
    let p1 = PlayerId(1);
    let god = bridge.add_permanent(creature_perm(
        34,
        "Indestructible God",
        PlayerId(2),
        5,
        5,
        [CombatKeyword::Indestructible],
    ));
    bridge.players.get_mut(&p1).unwrap().mana_pool =
        pool_with(&[(ManaUnit::Colored(Color::White), 6)]);
    let _ = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("farewell"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{4}{W}{W}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::ExileAllCreatures,
        })
        .expect("farewell");
    let _ = bridge.resolve_top_of_stack();
    assert!(!bridge.permanents.contains_key(&god));
    assert!(bridge.players[&PlayerId(2)].exile.contains(&god));
}

#[test]
fn t19_cr903_9a_stay_in_graveyard_for_recursion_commander() {
    let mut bridge = four_player_bridge();
    let p1 = PlayerId(1);
    let mut cmdr = creature_perm(41, "Muldrotha-like", p1, 6, 6, []);
    cmdr.is_commander = true;
    let id = bridge.add_permanent(cmdr);

    let choice = bridge
        .move_permanent_to_zone(id, ZoneKind::Graveyard)
        .expect("prompt emitted");
    let final_zone = bridge
        .resolve_command_zone_choice(choice.choice_id, CommandZoneDecision::StayInZone)
        .expect("stay");
    assert_eq!(final_zone, ZoneKind::Graveyard);
    assert!(bridge.players[&p1].graveyard.contains(&id));
    assert!(!bridge.players[&p1].command_zone.contains(&id));
}

#[test]
fn t20_cr903_9a_hand_and_library_replacement_move_to_command_zone() {
    let mut bridge = four_player_bridge();
    let p1 = PlayerId(1);
    let mut c1 = creature_perm(42, "Bounce Cmdr", p1, 2, 2, []);
    c1.is_commander = true;
    let mut c2 = creature_perm(43, "Tuck Cmdr", p1, 2, 2, []);
    c2.is_commander = true;
    let id1 = bridge.add_permanent(c1);
    let id2 = bridge.add_permanent(c2);

    let ch1 = bridge
        .move_permanent_to_zone(id1, ZoneKind::Hand)
        .expect("hand prompt");
    assert_eq!(
        bridge
            .resolve_command_zone_choice(ch1.choice_id, CommandZoneDecision::MoveToCommandZone)
            .unwrap(),
        ZoneKind::Command
    );
    let ch2 = bridge
        .move_permanent_to_zone(id2, ZoneKind::Library)
        .expect("library prompt");
    assert_eq!(
        bridge
            .resolve_command_zone_choice(ch2.choice_id, CommandZoneDecision::MoveToCommandZone)
            .unwrap(),
        ZoneKind::Command
    );
    assert!(bridge.players[&p1].command_zone.contains(&id1));
    assert!(bridge.players[&p1].command_zone.contains(&id2));
}

#[test]
fn t21_activated_ability_tap_sacrifice_and_summoning_sickness() {
    let mut bridge = four_player_bridge();
    let p1 = PlayerId(1);
    let mut sick = creature_perm(51, "Sick Dork", p1, 1, 1, []);
    sick.summoning_sick = true;
    let sick_id = bridge.add_permanent(sick);
    assert!(
        bridge
            .activate_ability(ActivateAbilitySpec {
                controller: p1,
                source: sick_id,
                mana_cost: ManaCost::default(),
                requires_tap: true,
                sacrifice_source: false,
                targets: Vec::new(),
                effect: StackEffect::GainLife { amount: 1 },
                label: "tap".to_owned(),
            })
            .is_err()
    );

    let ready_id = bridge.add_permanent(creature_perm(52, "Sac Pawn", p1, 1, 1, []));
    bridge.players.get_mut(&p1).unwrap().mana_pool = pool_with(&[(ManaUnit::Colorless, 1)]);
    let _ = bridge
        .activate_ability(ActivateAbilitySpec {
            controller: p1,
            source: ready_id,
            mana_cost: ManaCost::parse("{1}").expect("1"),
            requires_tap: true,
            sacrifice_source: true,
            targets: Vec::new(),
            effect: StackEffect::DrawCards { count: 1 },
            label: "sac draw".to_owned(),
        })
        .expect("sac ability");
    assert!(!bridge.permanents.contains_key(&ready_id));
    assert!(bridge.players[&p1].graveyard.contains(&ready_id));
    let _ = bridge.resolve_top_of_stack();
    assert_eq!(bridge.players[&p1].cards_drawn, 1);
}

#[test]
fn t22_planeswalker_loyalty_once_per_turn_and_zero_loyalty_sba() {
    let mut bridge = four_player_bridge();
    let p1 = PlayerId(1);
    let pw_id = bridge.add_permanent(PermanentRecord {
        object_id: ef_mtg_rules::ObjectId(61),
        name: "Spark Mage".to_owned(),
        owner: p1,
        controller: p1,
        kind: HostKind::Other,
        base_power: 0,
        base_toughness: 0,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: BTreeSet::new(),
    });
    bridge.add_planeswalker(PlaneswalkerState {
        object_id: pw_id,
        controller: p1,
        loyalty: 3,
        activated_this_turn: false,
        abilities: vec![
            LoyaltyAbility {
                ability_index: 0,
                delta: 1,
                effect_label: "draw".to_owned(),
            },
            LoyaltyAbility {
                ability_index: 1,
                delta: -4,
                effect_label: "ult".to_owned(),
            },
        ],
    });
    let _ = bridge
        .activate_planeswalker_loyalty(p1, pw_id, 0)
        .expect("+1 ok");
    assert!(
        bridge.activate_planeswalker_loyalty(p1, pw_id, 1).is_err(),
        "once per turn enforced"
    );
    let _ = bridge.resolve_top_of_stack();
    let _ = bridge.advance_turn(); // p2
    let _ = bridge.advance_turn(); // p3
    let _ = bridge.advance_turn(); // p4
    let _ = bridge.advance_turn(); // p1 again -> loyalty reset
    let _ = bridge
        .activate_planeswalker_loyalty(p1, pw_id, 1)
        .expect("-4 puts loyalty to 0");
    let report = bridge.resolve_top_of_stack();
    assert!(
        report
            .sba_events
            .iter()
            .any(|e| matches!(e, BridgeSbaEvent::PlaneswalkerZeroLoyalty { object_id } if *object_id == pw_id))
    );
    assert!(!bridge.permanents.contains_key(&pw_id));
}

#[test]
fn t23_combat_validation_flying_reach_menace_defender_haste() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let flyer = CreatureCombatSnapshot {
        object_id: ef_mtg_rules::ObjectId(1),
        controller: p1,
        power: 2,
        toughness: 2,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: true,
        is_commander: false,
        keywords: [CombatKeyword::Flying, CombatKeyword::Haste]
            .into_iter()
            .collect(),
    };
    let wall = CreatureCombatSnapshot {
        object_id: ef_mtg_rules::ObjectId(2),
        controller: p1,
        power: 0,
        toughness: 4,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: [CombatKeyword::Defender].into_iter().collect(),
    };
    let ground = CreatureCombatSnapshot {
        object_id: ef_mtg_rules::ObjectId(3),
        controller: p2,
        power: 2,
        toughness: 2,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: BTreeSet::new(),
    };
    let spider = CreatureCombatSnapshot {
        object_id: ef_mtg_rules::ObjectId(4),
        controller: p2,
        power: 2,
        toughness: 4,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: [CombatKeyword::Reach].into_iter().collect(),
    };
    let menace = CreatureCombatSnapshot {
        object_id: ef_mtg_rules::ObjectId(5),
        controller: p1,
        power: 3,
        toughness: 3,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: [CombatKeyword::Menace].into_iter().collect(),
    };
    let creatures = [flyer, wall, ground, spider, menace]
        .into_iter()
        .map(|c| (c.object_id, c))
        .collect();
    let defenders = [p2].into_iter().collect();

    assert!(matches!(
        validate_attackers(
            p1,
            &[AttackerDecl {
                attacker: ef_mtg_rules::ObjectId(2),
                defender: p2
            }],
            &creatures,
            &defenders
        ),
        Err(CombatRuleError::HasDefender(_))
    ));
    let atk = [AttackerDecl {
        attacker: ef_mtg_rules::ObjectId(1),
        defender: p2,
    }];
    assert!(validate_attackers(p1, &atk, &creatures, &defenders).is_ok());
    assert!(matches!(
        validate_blocker_orders(
            &atk,
            &[BlockerOrder {
                attacker: ef_mtg_rules::ObjectId(1),
                ordered_blockers: vec![ef_mtg_rules::ObjectId(3)],
            }],
            &creatures
        ),
        Err(CombatRuleError::FlyingEvasion { .. })
    ));
    assert!(
        validate_blocker_orders(
            &atk,
            &[BlockerOrder {
                attacker: ef_mtg_rules::ObjectId(1),
                ordered_blockers: vec![ef_mtg_rules::ObjectId(4)],
            }],
            &creatures
        )
        .is_ok()
    );
    let menace_atk = [AttackerDecl {
        attacker: ef_mtg_rules::ObjectId(5),
        defender: p2,
    }];
    assert!(matches!(
        validate_blocker_orders(
            &menace_atk,
            &[BlockerOrder {
                attacker: ef_mtg_rules::ObjectId(5),
                ordered_blockers: vec![ef_mtg_rules::ObjectId(3)],
            }],
            &creatures
        ),
        Err(CombatRuleError::MenaceEvasion { .. })
    ));
}

#[test]
fn t24_combat_deathtouch_trample_multi_blocker_lethal_math() {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    // 6/6 deathtouch + trample blocked by 0/8 indestructible and 0/5 normal ->
    // assigns 1 to first, 1 to second, tramples 4 to defending player!
    let mut creatures = [
        CreatureCombatSnapshot {
            object_id: ef_mtg_rules::ObjectId(1),
            controller: p1,
            power: 6,
            toughness: 6,
            marked_damage: 0,
            tapped: TapState::Untapped,
            summoning_sick: false,
            is_commander: true,
            keywords: [
                CombatKeyword::Deathtouch,
                CombatKeyword::Trample,
                CombatKeyword::Lifelink,
            ]
            .into_iter()
            .collect(),
        },
        CreatureCombatSnapshot {
            object_id: ef_mtg_rules::ObjectId(2),
            controller: p2,
            power: 0,
            toughness: 8,
            marked_damage: 0,
            tapped: TapState::Untapped,
            summoning_sick: false,
            is_commander: false,
            keywords: [CombatKeyword::Indestructible].into_iter().collect(),
        },
        CreatureCombatSnapshot {
            object_id: ef_mtg_rules::ObjectId(3),
            controller: p2,
            power: 0,
            toughness: 5,
            marked_damage: 0,
            tapped: TapState::Untapped,
            summoning_sick: false,
            is_commander: false,
            keywords: BTreeSet::new(),
        },
    ]
    .into_iter()
    .map(|c| (c.object_id, c))
    .collect();
    let mut tracker = ef_mtg_rules::CommanderTracker::new();
    let res = resolve_multi_blocker_combat(
        &[AttackerDecl {
            attacker: ef_mtg_rules::ObjectId(1),
            defender: p2,
        }],
        &[BlockerOrder {
            attacker: ef_mtg_rules::ObjectId(1),
            ordered_blockers: vec![ef_mtg_rules::ObjectId(2), ef_mtg_rules::ObjectId(3)],
        }],
        &mut creatures,
        &mut tracker,
    );
    assert_eq!(res.player_life_lost.get(&p2).copied(), Some(4));
    assert_eq!(res.player_life_gained.get(&p1).copied(), Some(6));
    assert_eq!(
        tracker.combat_damage_dealt(p2, ef_mtg_rules::ObjectId(1)),
        4
    );
    assert!(
        !res.destroyed_creatures.contains(&ef_mtg_rules::ObjectId(2)),
        "indestructible survives"
    );
    assert!(
        res.destroyed_creatures.contains(&ef_mtg_rules::ObjectId(3)),
        "normal dies to 1 deathtouch"
    );
}

#[test]
fn t25_combat_double_strike_hits_both_substeps() {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut creatures = [(
        ef_mtg_rules::ObjectId(1),
        CreatureCombatSnapshot {
            object_id: ef_mtg_rules::ObjectId(1),
            controller: p1,
            power: 4,
            toughness: 4,
            marked_damage: 0,
            tapped: TapState::Untapped,
            summoning_sick: false,
            is_commander: true,
            keywords: [CombatKeyword::DoubleStrike, CombatKeyword::Vigilance]
                .into_iter()
                .collect(),
        },
    )]
    .into_iter()
    .collect();
    let mut tracker = ef_mtg_rules::CommanderTracker::new();
    let res = resolve_multi_blocker_combat(
        &[AttackerDecl {
            attacker: ef_mtg_rules::ObjectId(1),
            defender: p2,
        }],
        &[],
        &mut creatures,
        &mut tracker,
    );
    assert!(res.used_first_strike_step);
    assert!(res.attackers_to_tap.is_empty(), "vigilance does not tap");
    assert_eq!(res.player_life_lost.get(&p2).copied(), Some(8));
    assert_eq!(
        tracker.combat_damage_dealt(p2, ef_mtg_rules::ObjectId(1)),
        8
    );
}

#[test]
fn t26_combat_first_strike_kills_blocker_before_regular_step() {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut creatures = [
        CreatureCombatSnapshot {
            object_id: ef_mtg_rules::ObjectId(1),
            controller: p1,
            power: 3,
            toughness: 1,
            marked_damage: 0,
            tapped: TapState::Untapped,
            summoning_sick: false,
            is_commander: false,
            keywords: [CombatKeyword::FirstStrike].into_iter().collect(),
        },
        CreatureCombatSnapshot {
            object_id: ef_mtg_rules::ObjectId(2),
            controller: p2,
            power: 3,
            toughness: 3,
            marked_damage: 0,
            tapped: TapState::Untapped,
            summoning_sick: false,
            is_commander: false,
            keywords: BTreeSet::new(),
        },
    ]
    .into_iter()
    .map(|c| (c.object_id, c))
    .collect();
    let mut tracker = ef_mtg_rules::CommanderTracker::new();
    let res = resolve_multi_blocker_combat(
        &[AttackerDecl {
            attacker: ef_mtg_rules::ObjectId(1),
            defender: p2,
        }],
        &[BlockerOrder {
            attacker: ef_mtg_rules::ObjectId(1),
            ordered_blockers: vec![ef_mtg_rules::ObjectId(2)],
        }],
        &mut creatures,
        &mut tracker,
    );
    assert_eq!(res.destroyed_creatures, vec![ef_mtg_rules::ObjectId(2)]);
}

#[test]
fn t27_equipment_equip_reequip_and_unattach_on_death() {
    let mut bridge = four_player_bridge();
    let p1 = PlayerId(1);
    let c1 = bridge.add_permanent(creature_perm(71, "Knight", p1, 2, 2, []));
    let c2 = bridge.add_permanent(creature_perm(72, "Squire", p1, 1, 1, []));
    let eq = bridge.add_permanent(PermanentRecord {
        object_id: ef_mtg_rules::ObjectId(73),
        name: "Greatsword".to_owned(),
        owner: p1,
        controller: p1,
        kind: HostKind::Other,
        base_power: 0,
        base_toughness: 0,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: BTreeSet::new(),
    });
    bridge.add_attachment(
        AttachmentState {
            object_id: eq,
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: None,
            equip_cost: Some(ef_mtg_rules::ManaCost::new(vec![
                ef_mtg_rules::ManaSymbol::Generic(2),
            ])),
        },
        AttachmentBonus {
            power: 3,
            toughness: 2,
            keywords: [CombatKeyword::Trample].into_iter().collect(),
        },
    );
    bridge.players.get_mut(&p1).unwrap().mana_pool = pool_with(&[(ManaUnit::Colorless, 4)]);
    bridge.equip(p1, eq, c1).expect("equip c1");
    assert_eq!(bridge.effective_stats(c1), Some((5, 4)));
    assert!(
        bridge
            .effective_keywords(c1)
            .contains(&CombatKeyword::Trample)
    );

    // Re-equip to c2
    bridge.equip(p1, eq, c2).expect("re-equip c2");
    assert_eq!(bridge.effective_stats(c1), Some((2, 2)));
    assert_eq!(bridge.effective_stats(c2), Some((4, 3)));

    // Kill c2 -> equipment stays on battlefield unattached (CR 704.5n)
    let _ = bridge.move_permanent_to_zone(c2, ZoneKind::Graveyard);
    assert!(bridge.permanents.contains_key(&eq));
    assert_eq!(bridge.attachments[&eq].attached_to, None);
}

#[test]
fn t28_aura_goes_to_graveyard_on_host_death() {
    let mut bridge = four_player_bridge();
    let p1 = PlayerId(1);
    let c1 = bridge.add_permanent(creature_perm(81, "Host", p1, 2, 2, []));
    let aura = bridge.add_permanent(PermanentRecord {
        object_id: ef_mtg_rules::ObjectId(82),
        name: "Rancor-like".to_owned(),
        owner: p1,
        controller: p1,
        kind: HostKind::Other,
        base_power: 0,
        base_toughness: 0,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: BTreeSet::new(),
    });
    bridge.add_attachment(
        AttachmentState {
            object_id: aura,
            kind: AttachmentKind::Aura,
            controller: p1,
            attached_to: Some(c1),
            equip_cost: None,
        },
        AttachmentBonus {
            power: 2,
            toughness: 0,
            keywords: [CombatKeyword::Trample].into_iter().collect(),
        },
    );
    assert_eq!(bridge.aura_count(), 1);
    let _ = bridge.move_permanent_to_zone(c1, ZoneKind::Graveyard);
    let mut choices = Vec::new();
    let sbas = bridge.run_state_based_actions_loop(&mut choices);
    assert!(sbas.iter().any(
        |e| matches!(e, BridgeSbaEvent::AuraPutInGraveyard { object_id } if *object_id == aura)
    ));
    assert!(!bridge.permanents.contains_key(&aura));
    assert!(bridge.players[&p1].graveyard.contains(&aura));
}

#[test]
fn t29_monarch_and_initiative_transfer_on_combat_damage() {
    let mut bridge = four_player_bridge();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    bridge.monarch.claim(p2);
    let _ = bridge.initiative.take_initiative(p2);
    let atk = bridge.add_permanent(creature_perm(91, "Usurper", p1, 3, 3, []));
    let _ = bridge
        .execute_combat(
            p1,
            &[AttackerDecl {
                attacker: atk,
                defender: p2,
            }],
            &[],
        )
        .expect("combat");
    assert_eq!(bridge.monarch.holder, Some(p1));
    assert_eq!(bridge.initiative.holder, Some(p1));
    assert_eq!(
        bridge.initiative.current_room(p1),
        Some(UndercityRoom::SecretEntrance)
    );
}

#[test]
fn t30_poison_ten_and_empty_library_sba_elimination() {
    let mut bridge = four_player_bridge();
    let (p2, p3) = (PlayerId(2), PlayerId(3));
    bridge.players.get_mut(&p2).unwrap().poison = 10;
    bridge.players.get_mut(&p3).unwrap().drew_from_empty_library = true;
    let mut choices = Vec::new();
    let sbas = bridge.run_state_based_actions_loop(&mut choices);
    assert_eq!(
        bridge.players[&p2].status,
        PlayerStatus::Lost(LossReason::LethalPoison)
    );
    assert_eq!(
        bridge.players[&p3].status,
        PlayerStatus::Lost(LossReason::EmptyLibraryDraw)
    );
    assert!(sbas.iter().any(
        |e| matches!(e, BridgeSbaEvent::PlayerLeftGameCleanup { player, .. } if *player == p2)
    ));
}

#[test]
fn t31_commander_21_damage_sba_and_cr800_4a_cleanup() {
    let mut bridge = four_player_bridge();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut cmdr = creature_perm(101, "Voltron", p1, 11, 11, [CombatKeyword::DoubleStrike]);
    cmdr.is_commander = true;
    let cmdr_id = bridge.add_permanent(cmdr);
    let p2_own = bridge.add_permanent(creature_perm(102, "P2 Rock", p2, 1, 1, []));
    // p2 stole p1's permanent -> should return to p1 on CR 800.4a cleanup
    let mut stolen = creature_perm(103, "Stolen", p1, 2, 2, []);
    stolen.controller = p2;
    let stolen_id = bridge.add_permanent(stolen);
    bridge.monarch.claim(p2);

    // Put a p2 spell on the stack -> must vanish on cleanup
    bridge.players.get_mut(&p2).unwrap().mana_pool =
        pool_with(&[(ManaUnit::Colored(Color::Blue), 1)]);
    let (p2_spell, _) = bridge
        .cast_spell(CastSpellSpec {
            caster: p2,
            card_def_id: CardDefId::new("opt"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{U}").expect("U"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::DrawCards { count: 1 },
        })
        .expect("opt");

    let (_, _, sbas) = bridge
        .execute_combat(
            p1,
            &[AttackerDecl {
                attacker: cmdr_id,
                defender: p2,
            }],
            &[],
        )
        .expect("lethal commander swing");

    assert_eq!(
        bridge.players[&p2].status,
        PlayerStatus::Lost(LossReason::LethalCommanderDamage(cmdr_id))
    );
    assert!(!bridge.permanents.contains_key(&p2_own), "owned removed");
    assert_eq!(
        bridge.permanents[&stolen_id].controller, p1,
        "stolen returned to owner"
    );
    assert!(!bridge.stack.contains(p2_spell), "p2 stack cleared");
    assert!(sbas.iter().any(|e| matches!(
        e,
        BridgeSbaEvent::PlayerLeftGameCleanup {
            player,
            removed_stack_items: 1,
            ..
        } if *player == p2
    )));
}

#[test]
fn t32_table_politics_binding_vs_non_binding_and_threat_chat() {
    let mut bridge = four_player_bridge();
    let (p1, p2, p3) = (PlayerId(1), PlayerId(2), PlayerId(3));
    let atk = bridge.add_permanent(creature_perm(111, "Raider", p1, 3, 3, []));

    let binding = bridge
        .propose_deal(
            p1,
            p2,
            DealTerms::NoAttackUntilTurn { until_turn: 3 },
            DealEnforcement::Binding,
        )
        .expect("propose");
    bridge.accept_deal(binding, p2).expect("accept");
    assert!(matches!(
        bridge.execute_combat(
            p1,
            &[AttackerDecl {
                attacker: atk,
                defender: p2,
            }],
            &[]
        ),
        Err(BridgeError::BindingDealViolation { .. })
    ));

    let handshake = bridge
        .propose_deal(
            p1,
            p3,
            DealTerms::NoAttackUntilTurn { until_turn: 3 },
            DealEnforcement::NonBinding,
        )
        .expect("propose");
    bridge.accept_deal(handshake, p3).expect("accept");
    // Non-binding allows attacking and lets table report breach.
    let _ = bridge
        .execute_combat(
            p1,
            &[AttackerDecl {
                attacker: atk,
                defender: p3,
            }],
            &[],
        )
        .expect("non-binding allows swing");
    bridge
        .politics
        .report_breach(handshake, p1, Some("attacked through handshake".to_owned()))
        .expect("breach");
    assert_eq!(bridge.politics.breach_count(p1), 1);

    bridge.post_chat(p3, "Watch Alice, she breaks truces!", Some(p1));
    assert_eq!(bridge.chat_log.len(), 1);
    assert_eq!(bridge.chat_log[0].threat_target, Some(p1));
}

#[test]
fn t33_showcase_rules_bridge_passes_all_checks() {
    let summary = showcase_rules_bridge();
    assert!(summary.all_ok, "showcase failed: {summary:?}");
    assert_eq!(summary.player_count, 4);
    assert_eq!(summary.commander_tax_after_cast, 4);
    assert!(summary.monarch_transferred);
}

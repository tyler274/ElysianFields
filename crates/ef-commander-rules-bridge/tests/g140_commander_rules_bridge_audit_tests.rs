#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_rules_bridge::{
    ActivateAbilitySpec, AttachmentBonus, AttackerDecl, BlockerOrder, BridgeError, CombatKeyword,
    CombatRuleError, CommanderRulesBridge, CreatureCombatSnapshot, MAX_CHAT_LOG_ENTRIES,
    MAX_FLEX_SOLVER_BRANCHES, ManaCost, ManaSolverError, PermanentRecord, StackEffect, TargetRef,
    resolve_multi_blocker_combat, solve_payment_plan, validate_blocker_orders,
};
use ef_mtg_mechanics::{
    AttachmentKind, AttachmentState, HostKind, LoyaltyAbility, PlaneswalkerState,
};
use ef_mtg_rules::{
    Color, CommanderTracker, LossReason, ManaPool, ManaUnit, ObjectId, PlayerId, TapState, ZoneKind,
};

fn make_pod() -> (CommanderRulesBridge, PlayerId, PlayerId, PlayerId, PlayerId) {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let bridge = CommanderRulesBridge::new(vec![
        (p1, "Alice".to_owned()),
        (p2, "Bob".to_owned()),
        (p3, "Carol".to_owned()),
        (p4, "Dave".to_owned()),
    ])
    .expect("4-player pod initializes");
    (bridge, p1, p2, p3, p4)
}

fn make_creature(
    object_id: ObjectId,
    owner: PlayerId,
    power: i32,
    toughness: i32,
    keywords: impl IntoIterator<Item = CombatKeyword>,
) -> PermanentRecord {
    PermanentRecord {
        object_id,
        name: format!("Creature {}", object_id.0),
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

#[test]
fn mana_solver_global_branch_budget_prevents_exponential_hang() {
    assert_eq!(MAX_FLEX_SOLVER_BRANCHES, 10_000);
    // 24 hybrid symbols with abundant W/U mana would otherwise visit 2^24 states.
    let cost_str = "{W/U}".repeat(24);
    let cost = ManaCost::parse(&cost_str).expect("valid hybrid cost");
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::White), 24);
    pool.add(ManaUnit::Colored(Color::Blue), 24);
    // Require 1 extra generic mana that cannot be met so solver exhausts the branch budget.
    let req = ef_commander_rules_bridge::CastCostRequest {
        base_cost: cost,
        x_value: 0,
        commander_tax: 0,
        modifiers: vec![ef_commander_rules_bridge::CostModifier::GenericIncrease {
            label: "unpayable_tax".to_owned(),
            amount: 30,
        }],
        phyrexian_policy: ef_commander_rules_bridge::PhyrexianPolicy::PreferMana,
    };
    let err = solve_payment_plan(&req, pool, 40).expect_err("must fail cleanly under budget");
    assert!(matches!(err, ManaSolverError::InsufficientPayment { .. }));
}

#[test]
fn ward_cost_returns_highest_tax() {
    let snap = CreatureCombatSnapshot {
        object_id: ObjectId(1),
        controller: PlayerId(1),
        power: 2,
        toughness: 2,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: [
            CombatKeyword::Ward(1),
            CombatKeyword::Ward(4),
            CombatKeyword::Ward(2),
            CombatKeyword::Flying,
        ]
        .into_iter()
        .collect(),
    };
    assert_eq!(snap.ward_cost(), Some(4));
}

#[test]
fn validate_blocker_orders_rejects_duplicate_attacker_menace_bypass() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let atk = ObjectId(10);
    let b1 = ObjectId(20);
    let b2 = ObjectId(21);

    let mut creatures = BTreeMap::new();
    let _ = creatures.insert(
        atk,
        CreatureCombatSnapshot {
            object_id: atk,
            controller: p1,
            power: 4,
            toughness: 4,
            marked_damage: 0,
            tapped: TapState::Untapped,
            summoning_sick: false,
            is_commander: false,
            keywords: [CombatKeyword::Menace].into_iter().collect(),
        },
    );
    for id in [b1, b2] {
        let _ = creatures.insert(
            id,
            CreatureCombatSnapshot {
                object_id: id,
                controller: p2,
                power: 2,
                toughness: 2,
                marked_damage: 0,
                tapped: TapState::Untapped,
                summoning_sick: false,
                is_commander: false,
                keywords: BTreeSet::new(),
            },
        );
    }

    let attackers = [AttackerDecl {
        attacker: atk,
        defender: p2,
    }];
    let orders = [
        BlockerOrder {
            attacker: atk,
            ordered_blockers: vec![b1, b2],
        },
        BlockerOrder {
            attacker: atk,
            ordered_blockers: Vec::new(),
        },
    ];
    assert_eq!(
        validate_blocker_orders(&attackers, &orders, &creatures),
        Err(CombatRuleError::DuplicateAttacker(atk))
    );
}

#[test]
fn combat_damage_life_totals_saturate_on_max_power() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let a1 = ObjectId(10);
    let a2 = ObjectId(11);
    let b1 = ObjectId(20);

    let mut creatures = BTreeMap::new();
    for id in [a1, a2] {
        let _ = creatures.insert(
            id,
            CreatureCombatSnapshot {
                object_id: id,
                controller: p1,
                power: i32::MAX,
                toughness: 10,
                marked_damage: 0,
                tapped: TapState::Untapped,
                summoning_sick: false,
                is_commander: false,
                keywords: [
                    CombatKeyword::DoubleStrike,
                    CombatKeyword::Lifelink,
                    CombatKeyword::Trample,
                    CombatKeyword::Indestructible,
                ]
                .into_iter()
                .collect(),
            },
        );
    }
    let _ = creatures.insert(
        b1,
        CreatureCombatSnapshot {
            object_id: b1,
            controller: p2,
            power: i32::MAX,
            toughness: i32::MAX,
            marked_damage: 0,
            tapped: TapState::Untapped,
            summoning_sick: false,
            is_commander: false,
            keywords: [CombatKeyword::Indestructible, CombatKeyword::DoubleStrike]
                .into_iter()
                .collect(),
        },
    );

    let attackers = [
        AttackerDecl {
            attacker: a1,
            defender: p2,
        },
        AttackerDecl {
            attacker: a2,
            defender: p2,
        },
    ];
    let orders = [BlockerOrder {
        attacker: a1,
        ordered_blockers: vec![b1],
    }];
    let mut tracker = CommanderTracker::new();
    let res = resolve_multi_blocker_combat(&attackers, &orders, &mut creatures, &mut tracker);

    assert_eq!(res.player_life_lost.get(&p2), Some(&u32::MAX));
    assert_eq!(res.player_life_gained.get(&p1), Some(&u32::MAX));
    assert_eq!(res.creature_damage_totals.get(&b1), Some(&2_147_483_647));
    assert_eq!(res.creature_damage_totals.get(&a1), Some(&(u32::MAX - 1)));
}

#[test]
fn inactive_player_rejected_across_actions_and_combat() {
    let (mut bridge, p1, p2, _p3, _p4) = make_pod();
    let src = bridge.alloc_object_id();
    let _ = bridge.add_permanent(make_creature(src, p2, 2, 2, []));
    let pw = bridge.alloc_object_id();
    bridge.add_planeswalker(PlaneswalkerState {
        object_id: pw,
        controller: p2,
        loyalty: 3,
        activated_this_turn: false,
        abilities: vec![LoyaltyAbility {
            ability_index: 0,
            delta: 1,
            effect_label: "draw".to_owned(),
        }],
    });
    let eq = bridge.alloc_object_id();
    bridge.add_attachment(
        AttachmentState {
            object_id: eq,
            kind: AttachmentKind::Equipment,
            controller: p2,
            attached_to: None,
            equip_cost: None,
        },
        AttachmentBonus::default(),
    );

    let _ = bridge.eliminate_player(p2, LossReason::ZeroOrLessLife);

    let act_res = bridge.activate_ability(ActivateAbilitySpec {
        controller: p2,
        source: src,
        mana_cost: ManaCost::default(),
        requires_tap: false,
        sacrifice_source: false,
        targets: Vec::new(),
        effect: StackEffect::GainLife { amount: 1 },
        label: "noop".to_owned(),
    });
    assert_eq!(act_res, Err(BridgeError::InactivePlayer(p2)));

    assert_eq!(
        bridge.activate_planeswalker_loyalty(p2, pw, 0),
        Err(BridgeError::InactivePlayer(p2))
    );
    assert_eq!(
        bridge.equip(p2, eq, src),
        Err(BridgeError::InactivePlayer(p2))
    );
    assert!(matches!(
        bridge.execute_combat(p2, &[], &[]),
        Err(BridgeError::InactivePlayer(id)) if id == p2
    ));
    // Active player can still pass empty combat normally.
    assert!(bridge.execute_combat(p1, &[], &[]).is_ok());
}

#[test]
fn activate_ability_rejects_hexproof_target_without_charging_mana_or_tapping() {
    let (mut bridge, p1, p2, _p3, _p4) = make_pod();
    let src = bridge.alloc_object_id();
    let _ = bridge.add_permanent(make_creature(src, p1, 1, 1, []));
    let hex_target = bridge.alloc_object_id();
    let _ = bridge.add_permanent(make_creature(
        hex_target,
        p2,
        2,
        2,
        [CombatKeyword::Hexproof],
    ));
    if let Some(p) = bridge.players.get_mut(&p1) {
        p.mana_pool.add(ManaUnit::Colorless, 2);
    }

    let res = bridge.activate_ability(ActivateAbilitySpec {
        controller: p1,
        source: src,
        mana_cost: ManaCost::parse("{1}").expect("valid cost"),
        requires_tap: true,
        sacrifice_source: false,
        targets: vec![TargetRef::Permanent(hex_target)],
        effect: StackEffect::DealDamage { amount: 1 },
        label: "ping".to_owned(),
    });
    assert_eq!(res, Err(BridgeError::HexproofBlocked(hex_target)));
    assert_eq!(bridge.players[&p1].mana_pool.colorless, 2);
    assert_eq!(bridge.permanents[&src].tapped, TapState::Untapped);
}

#[test]
fn move_permanent_to_zone_cleans_attachment_bonuses() {
    let (mut bridge, p1, _p2, _p3, _p4) = make_pod();
    let eq = bridge.alloc_object_id();
    let _ = bridge.add_permanent(PermanentRecord {
        object_id: eq,
        name: "Test Blade".to_owned(),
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
            equip_cost: None,
        },
        AttachmentBonus {
            power: 3,
            toughness: 2,
            keywords: [CombatKeyword::Flying].into_iter().collect(),
        },
    );
    assert!(bridge.attachment_bonuses.contains_key(&eq));
    let _ = bridge.move_permanent_to_zone(eq, ZoneKind::Graveyard);
    assert!(!bridge.attachments.contains_key(&eq));
    assert!(!bridge.attachment_bonuses.contains_key(&eq));
}

#[test]
fn chat_log_evicts_oldest_beyond_cap() {
    let (mut bridge, p1, _p2, _p3, _p4) = make_pod();
    for i in 0..(MAX_CHAT_LOG_ENTRIES + 5) {
        bridge.post_chat(p1, format!("msg-{i}"), None);
    }
    assert_eq!(bridge.chat_log.len(), MAX_CHAT_LOG_ENTRIES);
    assert_eq!(bridge.chat_log[0].text, "msg-5");
    assert_eq!(
        bridge.chat_log.last().expect("non-empty chat log").text,
        format!("msg-{}", MAX_CHAT_LOG_ENTRIES + 4)
    );
}

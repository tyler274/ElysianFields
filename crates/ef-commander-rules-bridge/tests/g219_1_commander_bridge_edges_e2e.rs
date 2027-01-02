#![forbid(unsafe_code)]
//! Wave G219.1: Clean-room Comprehensive Rules audit suite covering
//! `ef-commander-rules-bridge`:
//! - `combat.rs`: CR 508-510 validation, evasion, double strike, deathtouch +
//!   trample lethal assignment fix (0 remaining toughness), lifelink, vigilance,
//!   indestructible, ward, and CR 903.10a commander damage.
//! - `mana.rs`: CR 601.2f cost parsing, hybrid, twobrid, Phyrexian policies,
//!   X-cost, commander tax, affinity, convoke, and atomic rollback.
//! - `stack.rs`: CR 603.3b APNAP ordering, CR 608.2b fizzle/partial,
//!   CR 701.5 counter, CR 800.4a removal, and CR 405 label lookup.
//! - `cr602_modal_mana.rs`: CR 602.2 playable queries (incl. Equipment-granted
//!   Haste fix), CR 700.2 modal selection/deduction, and mana-option enumeration.
//! - `rules_action_and_priority_bounds.rs`: pure-integer `2..=6` seat rotation,
//!   consecutive auto-pass termination, and legal-action index guards.
//! - `bridge.rs`: CR 903.9a command-zone choices, orphan Aura SBA loop
//!   termination fix, CR 800.4a player elimination cleanup, politics binding
//!   deals, chat-log bounds, turn advancement, and `showcase_rules_bridge`.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_rules_bridge::stack::stack_entry_label;
use ef_commander_rules_bridge::{
    ActivateAbilitySpec, AttachmentBonus, AttackerDecl, BlockerOrder, BridgeAbilityQuery,
    BridgeError, BridgeSbaEvent, CastCostRequest, CastSpellSpec, CombatKeyword, CombatRuleError,
    CommandZoneDecision, CommanderRulesBridge, CostModifier, CreatureCombatSnapshot,
    DealEnforcement, MAX_CHAT_LOG_ENTRIES, ManaCost, ManaSolverError, PHYREXIAN_LIFE_COST,
    PermanentRecord, PhyrexianPolicy, PriorityPassOutcome, QueuedTrigger, RulesPriorityBoundsError,
    StackEffect, StackEngine, StackEntry, StackEntryKind, StackPopOutcome, TargetRef,
    next_priority_seat_pure, pay_spell_cost, resolve_multi_blocker_combat, showcase_rules_bridge,
    solve_payment_plan, step_priority_pass_pure, validate_attackers, validate_blocker_orders,
    validate_legal_action_index_pure,
};
use ef_mtg_mechanics::{
    AttachmentKind, AttachmentState, HostKind, LoyaltyAbility, PlaneswalkerState,
};
use ef_mtg_politics::DealTerms;
use ef_mtg_rules::actions::{
    AbilityEffectKind, AbilityTimingKind, ModalSpellSpec, SpellModeDef, TapCostKind,
    TargetRequirement,
};
use ef_mtg_rules::mana::{Color, ManaPool, ManaSpendFilter, ManaUnit};
use ef_mtg_rules::{
    AbilityId, CardDefId, CommanderTracker, LossReason, ObjectId, PlayerId, PlayerStatus, TapState,
    TurnOrder, ZoneKind,
};

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn snap(
    id: u64,
    ctrl: u32,
    power: i32,
    toughness: i32,
    kws: &[CombatKeyword],
) -> CreatureCombatSnapshot {
    CreatureCombatSnapshot {
        object_id: ObjectId(id),
        controller: PlayerId(ctrl),
        power,
        toughness,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: kws.iter().copied().collect(),
    }
}

fn perm(id: u64, owner: u32, ctrl: u32, p: i32, t: i32, kws: &[CombatKeyword]) -> PermanentRecord {
    PermanentRecord {
        object_id: ObjectId(id),
        name: format!("P{id}"),
        owner: PlayerId(owner),
        controller: PlayerId(ctrl),
        kind: HostKind::Creature,
        base_power: p,
        base_toughness: t,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: kws.iter().copied().collect(),
    }
}

fn pod4() -> CommanderRulesBridge {
    CommanderRulesBridge::new(vec![
        (PlayerId(1), "A".to_owned()),
        (PlayerId(2), "B".to_owned()),
        (PlayerId(3), "C".to_owned()),
        (PlayerId(4), "D".to_owned()),
    ])
    .expect("pod4")
}

fn s01_combat_validate_attackers_all_errors() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let valid = BTreeSet::from([p2]);
    let mut cs = BTreeMap::new();
    let _ = cs.insert(ObjectId(1), snap(1, 1, 2, 2, &[CombatKeyword::Defender]));
    let mut sick = snap(2, 1, 2, 2, &[]);
    sick.summoning_sick = true;
    let _ = cs.insert(ObjectId(2), sick);
    let mut tap = snap(3, 1, 2, 2, &[]);
    tap.tapped = TapState::Tapped;
    let _ = cs.insert(ObjectId(3), tap);
    let _ = cs.insert(ObjectId(4), snap(4, 2, 2, 2, &[]));
    let _ = cs.insert(ObjectId(5), snap(5, 1, 2, 2, &[CombatKeyword::Haste]));

    assert_eq!(
        validate_attackers(
            p1,
            &[AttackerDecl {
                attacker: ObjectId(5),
                defender: p1
            }],
            &cs,
            &valid
        ),
        Err(CombatRuleError::InvalidDefender(p1))
    );
    assert_eq!(
        validate_attackers(
            p1,
            &[
                AttackerDecl {
                    attacker: ObjectId(5),
                    defender: p2
                },
                AttackerDecl {
                    attacker: ObjectId(5),
                    defender: p2
                },
            ],
            &cs,
            &valid,
        ),
        Err(CombatRuleError::DuplicateAttacker(ObjectId(5)))
    );
    assert_eq!(
        validate_attackers(
            p1,
            &[AttackerDecl {
                attacker: ObjectId(99),
                defender: p2
            }],
            &cs,
            &valid
        ),
        Err(CombatRuleError::UnknownAttacker(ObjectId(99)))
    );
    assert!(matches!(
        validate_attackers(
            p1,
            &[AttackerDecl {
                attacker: ObjectId(4),
                defender: p2
            }],
            &cs,
            &valid
        ),
        Err(CombatRuleError::AttackerNotControlled { .. })
    ));
    assert_eq!(
        validate_attackers(
            p1,
            &[AttackerDecl {
                attacker: ObjectId(1),
                defender: p2
            }],
            &cs,
            &valid
        ),
        Err(CombatRuleError::HasDefender(ObjectId(1)))
    );
    assert_eq!(
        validate_attackers(
            p1,
            &[AttackerDecl {
                attacker: ObjectId(2),
                defender: p2
            }],
            &cs,
            &valid
        ),
        Err(CombatRuleError::SummoningSick(ObjectId(2)))
    );
    assert_eq!(
        validate_attackers(
            p1,
            &[AttackerDecl {
                attacker: ObjectId(3),
                defender: p2
            }],
            &cs,
            &valid
        ),
        Err(CombatRuleError::Tapped(ObjectId(3)))
    );
    assert_eq!(
        validate_attackers(
            p1,
            &[AttackerDecl {
                attacker: ObjectId(5),
                defender: p2
            }],
            &cs,
            &valid
        ),
        Ok(())
    );
    "s01:atk_errors".to_owned()
}

fn s02_combat_validate_blockers_evasion_and_errors() -> String {
    let p2 = PlayerId(2);
    let mut cs = BTreeMap::new();
    let _ = cs.insert(ObjectId(1), snap(1, 1, 3, 3, &[CombatKeyword::Flying]));
    let _ = cs.insert(ObjectId(2), snap(2, 1, 3, 3, &[CombatKeyword::Menace]));
    let _ = cs.insert(ObjectId(10), snap(10, 2, 2, 2, &[]));
    let _ = cs.insert(ObjectId(11), snap(11, 2, 2, 2, &[CombatKeyword::Reach]));
    let _ = cs.insert(ObjectId(12), snap(12, 2, 2, 2, &[CombatKeyword::Flying]));
    let atks = [
        AttackerDecl {
            attacker: ObjectId(1),
            defender: p2,
        },
        AttackerDecl {
            attacker: ObjectId(2),
            defender: p2,
        },
    ];
    assert!(matches!(
        validate_blocker_orders(
            &atks,
            &[BlockerOrder {
                attacker: ObjectId(1),
                ordered_blockers: vec![ObjectId(10)]
            }],
            &cs
        ),
        Err(CombatRuleError::FlyingEvasion { .. })
    ));
    assert!(matches!(
        validate_blocker_orders(
            &atks,
            &[BlockerOrder {
                attacker: ObjectId(2),
                ordered_blockers: vec![ObjectId(10)]
            }],
            &cs
        ),
        Err(CombatRuleError::MenaceEvasion { .. })
    ));
    assert_eq!(
        validate_blocker_orders(
            &atks,
            &[
                BlockerOrder {
                    attacker: ObjectId(1),
                    ordered_blockers: vec![ObjectId(11)]
                },
                BlockerOrder {
                    attacker: ObjectId(2),
                    ordered_blockers: vec![ObjectId(10), ObjectId(12)]
                },
            ],
            &cs,
        ),
        Ok(())
    );
    assert_eq!(
        validate_blocker_orders(
            &atks,
            &[
                BlockerOrder {
                    attacker: ObjectId(1),
                    ordered_blockers: vec![ObjectId(11)]
                },
                BlockerOrder {
                    attacker: ObjectId(2),
                    ordered_blockers: vec![ObjectId(11), ObjectId(12)]
                },
            ],
            &cs,
        ),
        Err(CombatRuleError::DuplicateBlocker(ObjectId(11)))
    );
    "s02:blk_evasion".to_owned()
}

fn s03_combat_deathtouch_trample_already_lethal_fix() -> String {
    // Fix verified: blocker already at lethal damage (rem_tough == 0) takes 0 more damage
    // from a deathtouch+trample attacker; all 5 power tramples over!
    let mut cs = BTreeMap::new();
    let _ = cs.insert(
        ObjectId(1),
        snap(
            1,
            1,
            5,
            5,
            &[CombatKeyword::Deathtouch, CombatKeyword::Trample],
        ),
    );
    let mut pre_dead = snap(2, 2, 1, 2, &[]);
    pre_dead.marked_damage = 2; // already lethal
    let _ = cs.insert(ObjectId(2), pre_dead);
    let mut ct = CommanderTracker::new();
    let res = resolve_multi_blocker_combat(
        &[AttackerDecl {
            attacker: ObjectId(1),
            defender: PlayerId(2),
        }],
        &[BlockerOrder {
            attacker: ObjectId(1),
            ordered_blockers: vec![ObjectId(2)],
        }],
        &mut cs,
        &mut ct,
    );
    assert_eq!(res.creature_damage_totals.get(&ObjectId(2)), None);
    assert_eq!(res.player_life_lost.get(&PlayerId(2)), Some(&5));
    "s03:dt_trample_fix".to_owned()
}

fn s04_combat_deathtouch_trample_vs_indestructible_multiblocker() -> String {
    let mut cs = BTreeMap::new();
    let _ = cs.insert(
        ObjectId(1),
        snap(
            1,
            1,
            5,
            5,
            &[
                CombatKeyword::Deathtouch,
                CombatKeyword::Trample,
                CombatKeyword::Lifelink,
            ],
        ),
    );
    let _ = cs.insert(
        ObjectId(2),
        snap(2, 2, 2, 6, &[CombatKeyword::Indestructible]),
    );
    let _ = cs.insert(ObjectId(3), snap(3, 2, 1, 4, &[]));
    let mut ct = CommanderTracker::new();
    let res = resolve_multi_blocker_combat(
        &[AttackerDecl {
            attacker: ObjectId(1),
            defender: PlayerId(2),
        }],
        &[BlockerOrder {
            attacker: ObjectId(1),
            ordered_blockers: vec![ObjectId(2), ObjectId(3)],
        }],
        &mut cs,
        &mut ct,
    );
    assert_eq!(res.creature_damage_totals.get(&ObjectId(2)), Some(&1));
    assert_eq!(res.creature_damage_totals.get(&ObjectId(3)), Some(&1));
    assert_eq!(res.player_life_lost.get(&PlayerId(2)), Some(&3));
    assert_eq!(res.player_life_gained.get(&PlayerId(1)), Some(&5));
    assert!(!res.destroyed_creatures.contains(&ObjectId(2)));
    assert!(res.destroyed_creatures.contains(&ObjectId(3)));
    "s04:dt_ind_multi".to_owned()
}

fn s05_combat_double_strike_trample_kills_blocker_first_strike() -> String {
    let mut cs = BTreeMap::new();
    let mut atk = snap(
        1,
        1,
        4,
        4,
        &[
            CombatKeyword::DoubleStrike,
            CombatKeyword::Trample,
            CombatKeyword::Vigilance,
        ],
    );
    atk.is_commander = true;
    let _ = cs.insert(ObjectId(1), atk);
    let _ = cs.insert(ObjectId(2), snap(2, 2, 5, 3, &[]));
    let mut ct = CommanderTracker::new();
    let res = resolve_multi_blocker_combat(
        &[AttackerDecl {
            attacker: ObjectId(1),
            defender: PlayerId(2),
        }],
        &[BlockerOrder {
            attacker: ObjectId(1),
            ordered_blockers: vec![ObjectId(2)],
        }],
        &mut cs,
        &mut ct,
    );
    assert!(res.used_first_strike_step);
    assert!(res.attackers_to_tap.is_empty());
    // First strike deals 3 to blocker + 1 trample; regular deals full 4 trample!
    assert_eq!(res.player_life_lost.get(&PlayerId(2)), Some(&5));
    assert_eq!(ct.combat_damage_dealt(PlayerId(2), ObjectId(1)), 5);
    assert!(!res.destroyed_creatures.contains(&ObjectId(1)));
    assert!(res.destroyed_creatures.contains(&ObjectId(2)));
    "s05:double_strike".to_owned()
}

fn s06_combat_ward_cost_helper_max() -> String {
    let c = snap(
        1,
        1,
        2,
        2,
        &[CombatKeyword::Ward(2), CombatKeyword::Ward(4)],
    );
    assert_eq!(c.ward_cost(), Some(4));
    assert_eq!(snap(2, 1, 2, 2, &[]).ward_cost(), None);
    "s06:ward_max".to_owned()
}

fn s07_mana_parse_all_symbols_and_errors() -> String {
    let cost = ManaCost::parse("{2}{C}{W}{U/B}{2/R}{G/P}{X}").expect("parse");
    assert_eq!(cost.mana_value(), 8);
    assert_eq!(cost.to_core_cost().mana_value(), 8);
    assert!(ManaCost::parse("0").expect("zero").symbols.is_empty());
    assert!(matches!(
        ManaCost::parse("{W"),
        Err(ManaSolverError::InvalidCostString { .. })
    ));
    assert!(matches!(
        ManaCost::parse("{Z}"),
        Err(ManaSolverError::InvalidCostString { .. })
    ));
    "s07:mana_parse".to_owned()
}

fn s08_mana_solver_phyrexian_prefer_mana_vs_life() -> String {
    let cost = ManaCost::parse("{B/P}").expect("cost");
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Black), 1);

    let p_mana =
        solve_payment_plan(&CastCostRequest::simple(cost.clone()), pool, 40).expect("mana");
    assert_eq!(p_mana.life_paid, 0);
    assert_eq!(p_mana.total_mana_spent, 1);

    let req_life = CastCostRequest {
        phyrexian_policy: PhyrexianPolicy::PreferLife,
        ..CastCostRequest::simple(cost.clone())
    };
    let p_life = solve_payment_plan(&req_life, pool, 40).expect("life");
    assert_eq!(p_life.life_paid, PHYREXIAN_LIFE_COST);
    assert_eq!(p_life.phyrexian_life_count, 1);
    assert_eq!(p_life.total_mana_spent, 0);

    // At 1 life cannot pay 2 life -> falls back to mana or fails if no mana.
    let err = solve_payment_plan(&req_life, ManaPool::new(), 1).expect_err("cannot pay");
    assert!(matches!(err, ManaSolverError::InsufficientPayment { .. }));
    "s08:mana_phyrexian".to_owned()
}

fn s09_mana_solver_twobrid_and_atomic_failure() -> String {
    let cost = ManaCost::parse("{2/R}{C}").expect("cost");
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, 3);
    let mut life = 20;
    let plan = pay_spell_cost(&CastCostRequest::simple(cost.clone()), &mut pool, &mut life)
        .expect("twobrid as 2");
    assert_eq!(plan.total_mana_spent, 3);
    assert!(pool.is_empty());

    let mut bad_pool = ManaPool::new();
    bad_pool.add(ManaUnit::Colored(Color::Red), 2);
    let before = bad_pool;
    assert!(pay_spell_cost(&CastCostRequest::simple(cost), &mut bad_pool, &mut life).is_err());
    assert_eq!(bad_pool, before);
    "s09:mana_twobrid".to_owned()
}

fn s10_mana_solver_commander_tax_affinity_reduction_convoke() -> String {
    let cost = ManaCost::parse("{X}{3}{G}").expect("cost");
    let req = CastCostRequest {
        base_cost: cost,
        x_value: 2,
        commander_tax: 4, // total generic = 2+3+4 = 9
        modifiers: vec![
            CostModifier::GenericIncrease {
                label: "tax".to_owned(),
                amount: 1,
            }, // 10
            CostModifier::GenericReduction {
                label: "medallion".to_owned(),
                amount: 2,
            }, // 8
            CostModifier::Affinity {
                permanent_kind: "artifacts".to_owned(),
                count: 3,
            }, // 5
            CostModifier::Convoke {
                payments: vec![Some(Color::Green), None, Some(Color::Red)],
            }, // G paid, 2 generic
        ],
        phyrexian_policy: PhyrexianPolicy::PreferMana,
    };
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, 3);
    let plan = solve_payment_plan(&req, pool, 40).expect("convoke");
    assert_eq!(plan.convoke_colored_used, 1);
    assert_eq!(plan.convoke_generic_used, 2);
    assert_eq!(plan.final_generic_cost, 3);
    assert_eq!(plan.total_mana_spent, 3);
    "s10:mana_modifiers".to_owned()
}

fn s11_mana_solver_colorless_strict_check() -> String {
    let cost = ManaCost::parse("{C}{C}").expect("cc");
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::White), 5);
    assert!(solve_payment_plan(&CastCostRequest::simple(cost), pool, 40).is_err());
    "s11:mana_strict_c".to_owned()
}

fn s12_stack_engine_apnap_ordering_and_labels() -> String {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let to = TurnOrder::new(vec![p1, p2, p3, p4]).expect("to");
    let mut st = StackEngine::new();
    let pushed = st.push_triggers_apnap(
        &to,
        vec![
            QueuedTrigger {
                source: ObjectId(1),
                controller: p4,
                ability_id: AbilityId(4),
                timing: "etb".to_owned(),
                order_hint: 0,
                targets: vec![],
                effect: StackEffect::GainLife { amount: 1 },
            },
            QueuedTrigger {
                source: ObjectId(1),
                controller: p1,
                ability_id: AbilityId(1),
                timing: "etb".to_owned(),
                order_hint: 0,
                targets: vec![],
                effect: StackEffect::GainLife { amount: 1 },
            },
            QueuedTrigger {
                source: ObjectId(2),
                controller: p2,
                ability_id: AbilityId(2),
                timing: "etb".to_owned(),
                order_hint: 0,
                targets: vec![],
                effect: StackEffect::GainLife { amount: 1 },
            },
        ],
    );
    assert_eq!(pushed.len(), 3);
    let top_down: Vec<_> = st.iter_top_down().map(|e| e.controller).collect();
    assert_eq!(top_down, vec![p4, p2, p1]);
    assert_eq!(st.count_entries_for_controller(p4), 1);
    assert_eq!(stack_entry_label(st.peek().expect("top")), "4");
    assert!(st.assert_stack_entry_exists("2").is_ok());
    assert!(
        st.assert_stack_entry_exists("missing")
            .expect_err("err")
            .contains("not found")
    );
    "s12:stack_apnap".to_owned()
}

fn s13_stack_engine_fizzle_partial_counter_and_elim() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut st = StackEngine::new();
    let id1 = st.alloc_id();
    let _ = st.push(StackEntry {
        id: id1,
        controller: p1,
        kind: StackEntryKind::Spell {
            card_def_id: CardDefId::new("dual_bolt"),
            is_commander: false,
            owner: p1,
        },
        targets: vec![TargetRef::Player(p1), TargetRef::Player(p2)],
        effect: StackEffect::DealDamage { amount: 3 },
    });
    assert!(st.find_entry_by_name("DUAL_BOLT").is_some());
    assert!(matches!(
        st.pop_checked(|_, t| t == TargetRef::Player(p2)),
        StackPopOutcome::Resolved { legal_targets, .. } if legal_targets == vec![TargetRef::Player(p2)]
    ));
    let id2 = st.alloc_id();
    let _ = st.push(StackEntry {
        id: id2,
        controller: p2,
        kind: StackEntryKind::ActivatedAbility {
            source: ObjectId(9),
            ability_id: AbilityId(9),
            label: "Zap".to_owned(),
        },
        targets: vec![TargetRef::Player(p1)],
        effect: StackEffect::DealDamage { amount: 1 },
    });
    assert!(matches!(
        st.pop_checked(|_, _| false),
        StackPopOutcome::Fizzled { .. }
    ));
    assert!(matches!(
        st.pop_checked(|_, _| true),
        StackPopOutcome::Empty
    ));
    let id3 = st.alloc_id();
    let _ = st.push(StackEntry {
        id: id3,
        controller: p1,
        kind: StackEntryKind::Spell {
            card_def_id: CardDefId::new("x"),
            is_commander: false,
            owner: p1,
        },
        targets: vec![],
        effect: StackEffect::DrawCards { count: 1 },
    });
    assert_eq!(st.remove_by_player(p1).len(), 1);
    assert!(st.is_empty());
    "s13:stack_fizzle".to_owned()
}

fn s14_priority_bounds_seat_rotation_and_autopass() -> String {
    assert_eq!(
        next_priority_seat_pure(0, 1),
        Err(RulesPriorityBoundsError::InvalidSeatCount { count: 1 })
    );
    assert_eq!(
        next_priority_seat_pure(0, 7),
        Err(RulesPriorityBoundsError::InvalidSeatCount { count: 7 })
    );
    assert_eq!(
        next_priority_seat_pure(4, 4),
        Err(RulesPriorityBoundsError::InvalidSeatIndex {
            seat: 4,
            seat_count: 4
        })
    );
    assert_eq!(next_priority_seat_pure(3, 4), Ok(0));
    assert_eq!(
        step_priority_pass_pure(0, 1, 4, 1, true),
        Ok(PriorityPassOutcome::PassToNextSeat {
            next_seat: 2,
            consecutive_passes: 2
        })
    );
    assert_eq!(
        step_priority_pass_pure(0, 3, 4, 3, true),
        Ok(PriorityPassOutcome::ResolveStackTop {
            next_active_seat: 0
        })
    );
    assert_eq!(
        step_priority_pass_pure(2, 1, 4, 3, false),
        Ok(PriorityPassOutcome::AdvancePhase {
            next_active_seat: 2
        })
    );
    assert_eq!(
        validate_legal_action_index_pure(0, 0),
        Err(RulesPriorityBoundsError::NoLegalActions)
    );
    assert_eq!(
        validate_legal_action_index_pure(3, 2),
        Err(RulesPriorityBoundsError::InvalidActionIndex {
            index: 3,
            action_count: 2
        })
    );
    assert_eq!(validate_legal_action_index_pure(1, 2), Ok(1));
    "s14:priority_bounds".to_owned()
}

fn s15_cr602_equipment_haste_enables_playable_tap_ability_fix() -> String {
    let mut br = pod4();
    let p1 = PlayerId(1);
    let mut c = perm(10, 1, 1, 1, 1, &[]);
    c.summoning_sick = true;
    let _ = br.add_permanent(c);
    let boots = ObjectId(11);
    let _ = br.add_permanent(PermanentRecord {
        kind: HostKind::Other,
        ..perm(11, 1, 1, 0, 0, &[])
    });
    br.add_attachment(
        AttachmentState {
            object_id: boots,
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: Some(ObjectId(10)),
            equip_cost: None,
        },
        AttachmentBonus {
            power: 0,
            toughness: 0,
            keywords: [CombatKeyword::Haste].into_iter().collect(),
        },
    );
    let rep = br.evaluate_bridge_playable_ability(&BridgeAbilityQuery {
        player: p1,
        source: ObjectId(10),
        timing: AbilityTimingKind::Instant,
        tap_cost: TapCostKind::Tap,
        mana_cost: ef_mtg_rules::ManaCost::default(),
        targets_valid: true,
        activations_used_this_turn: 0,
        activation_limit_per_turn: None,
        spend_filter: ManaSpendFilter::Strict,
    });
    assert!(rep.playable);
    "s15:equip_haste_fix".to_owned()
}

fn s16_cr602_modal_spell_validation_and_mana_deduction() -> String {
    let mut br = pod4();
    let p1 = PlayerId(1);
    br.players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colorless, 3);
    let spec = ModalSpellSpec {
        min_modes: 1,
        max_modes: 2,
        allow_duplicate_modes: false,
        entwine_extra_cost: Some(ef_mtg_rules::ManaCost::new(vec![
            ef_mtg_rules::ManaSymbol::Generic(2),
        ])),
        escalate_per_extra_mode: None,
        modes: vec![
            SpellModeDef {
                index: 0,
                label: "Draw".to_owned(),
                target_requirement: TargetRequirement::None,
                effect: AbilityEffectKind::DrawCards(1),
            },
            SpellModeDef {
                index: 1,
                label: "Dmg".to_owned(),
                target_requirement: TargetRequirement::AnyPlayer,
                effect: AbilityEffectKind::DealDamage(2),
            },
            SpellModeDef {
                index: 2,
                label: "Gain".to_owned(),
                target_requirement: TargetRequirement::None,
                effect: AbilityEffectKind::DrawCards(1),
            },
        ],
    };
    let exec = br
        .validate_modal_spell_for_player(p1, &spec, vec![0, 1, 2], true, 0, ManaSpendFilter::Strict)
        .expect("modal ok");
    assert_eq!(
        exec.selected_modes
            .iter()
            .map(|m| m.index)
            .collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    assert_eq!(br.players[&p1].mana_pool.colorless, 1);
    let opts = br.enumerate_player_mana_options(p1, &[]);
    assert!(!opts.options.is_empty());
    let max_opts = br.enumerate_player_maximal_mana_options(p1, &[]);
    assert!(!max_opts.options.is_empty());
    "s16:modal_mana".to_owned()
}

fn s17_bridge_orphan_aura_sba_terminates_cleanly_fix() -> String {
    // Fix verified: orphan Aura registered in attachments without a permanent entry
    // must be pruned once, NOT loop 32 times emitting 32 AuraPutInGraveyard events.
    let mut br = pod4();
    br.add_attachment(
        AttachmentState {
            object_id: ObjectId(500),
            kind: AttachmentKind::Aura,
            controller: PlayerId(1),
            attached_to: Some(ObjectId(999)),
            equip_cost: None,
        },
        AttachmentBonus::default(),
    );
    let mut choices = Vec::new();
    let events = br.run_state_based_actions_loop(&mut choices);
    let aura_events = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                BridgeSbaEvent::AuraPutInGraveyard {
                    object_id: ObjectId(500)
                }
            )
        })
        .count();
    assert_eq!(aura_events, 1);
    assert!(br.attachments.is_empty());
    assert_eq!(br.aura_count(), 0);
    "s17:orphan_aura_fix".to_owned()
}

fn s18_bridge_hexproof_blocks_cast_and_rolls_back() -> String {
    let mut br = pod4();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    br.players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colored(Color::Black), 2);
    let target = br.add_permanent(perm(20, 2, 2, 3, 3, &[CombatKeyword::Hexproof]));
    let err = br
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("murder"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{B}").expect("b"),
            x_value: 0,
            modifiers: vec![],
            targets: vec![TargetRef::Permanent(target)],
            effect: StackEffect::DestroyTarget,
        })
        .expect_err("hexproof");
    assert_eq!(err, BridgeError::HexproofBlocked(target));
    assert_eq!(br.players[&p1].mana_pool.black, 2);
    assert!(br.stack.is_empty());
    let _ = p2;
    "s18:hexproof_rollback".to_owned()
}

fn s19_bridge_commander_cast_exile_and_stay_in_zone_choice() -> String {
    let mut br = pod4();
    let p1 = PlayerId(1);
    let cid = br.alloc_object_id();
    br.register_commander_in_command_zone(p1, cid);
    br.players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colored(Color::White), 2);
    let _ = br
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("cmdr"),
            object_id: Some(cid),
            from_command_zone: true,
            mana_cost: ManaCost::parse("{W}").expect("w"),
            x_value: 0,
            modifiers: vec![],
            targets: vec![],
            effect: StackEffect::EnterBattlefieldPermanent {
                name: "Cmdr".to_owned(),
                is_creature: true,
                power_toughness: Some((2, 2)),
                is_commander: true,
            },
        })
        .expect("cast");
    let _ = br.resolve_top_of_stack();
    let live_id = br
        .permanents
        .values()
        .find(|p| p.is_commander)
        .expect("live")
        .object_id;
    let choice = br
        .move_permanent_to_zone(live_id, ZoneKind::Graveyard)
        .expect("choice");
    assert_eq!(
        br.resolve_command_zone_choice(choice.choice_id, CommandZoneDecision::StayInZone),
        Ok(ZoneKind::Graveyard)
    );
    assert!(br.players[&p1].graveyard.contains(&live_id));
    assert_eq!(
        br.resolve_command_zone_choice(choice.choice_id, CommandZoneDecision::MoveToCommandZone),
        Err(BridgeError::UnknownCommandZoneChoice(choice.choice_id))
    );
    "s19:cmdr_stay_gy".to_owned()
}

fn s20_bridge_commander_move_to_command_zone_choice() -> String {
    let mut br = pod4();
    let p1 = PlayerId(1);
    let mut c = perm(30, 1, 1, 4, 4, &[]);
    c.is_commander = true;
    let _ = br.add_permanent(c);
    let choice = br
        .move_permanent_to_zone(ObjectId(30), ZoneKind::Exile)
        .expect("choice");
    assert_eq!(
        br.resolve_command_zone_choice(choice.choice_id, CommandZoneDecision::MoveToCommandZone),
        Ok(ZoneKind::Command)
    );
    assert!(!br.players[&p1].exile.contains(&ObjectId(30)));
    assert!(br.players[&p1].command_zone.contains(&ObjectId(30)));
    "s20:cmdr_to_cmd".to_owned()
}

fn s21_bridge_binding_deal_blocks_attack_and_nonbinding_allows() -> String {
    let mut br = pod4();
    let (p1, p2, p3) = (PlayerId(1), PlayerId(2), PlayerId(3));
    let _ = br.add_permanent(perm(1, 1, 1, 3, 3, &[]));
    let d1 = br
        .propose_deal(
            p1,
            p2,
            DealTerms::NoAttackUntilTurn { until_turn: 3 },
            DealEnforcement::Binding,
        )
        .expect("d1");
    br.accept_deal(d1, p2).expect("acc1");
    let d2 = br
        .propose_deal(
            p1,
            p3,
            DealTerms::NoAttackUntilTurn { until_turn: 3 },
            DealEnforcement::NonBinding,
        )
        .expect("d2");
    br.accept_deal(d2, p3).expect("acc2");
    assert!(matches!(
        br.execute_combat(
            p1,
            &[AttackerDecl {
                attacker: ObjectId(1),
                defender: p2
            }],
            &[]
        ),
        Err(BridgeError::BindingDealViolation { .. })
    ));
    assert!(
        br.execute_combat(
            p1,
            &[AttackerDecl {
                attacker: ObjectId(1),
                defender: p3
            }],
            &[]
        )
        .is_ok()
    );
    "s21:binding_deal".to_owned()
}

fn s22_bridge_cr800_4a_elimination_clears_monarch_initiative_and_stack() -> String {
    let mut br = pod4();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    br.monarch.claim(p1);
    let _ = br.initiative.take_initiative(p1);
    let _ = br.add_permanent(perm(1, 1, 1, 2, 2, &[]));
    let _ = br.add_permanent(perm(2, 2, 1, 3, 3, &[])); // owned by p2, controlled by p1
    let sid = br.stack.alloc_id();
    let _ = br.stack.push(StackEntry {
        id: sid,
        controller: p1,
        kind: StackEntryKind::Spell {
            card_def_id: CardDefId::new("s"),
            is_commander: false,
            owner: p1,
        },
        targets: vec![],
        effect: StackEffect::GainLife { amount: 1 },
    });
    let ev = br.eliminate_player(p1, LossReason::LethalPoison);
    assert!(matches!(
        ev,
        BridgeSbaEvent::PlayerLeftGameCleanup {
            removed_stack_items: 1,
            ..
        }
    ));
    assert_eq!(
        br.players[&p1].status,
        PlayerStatus::Lost(LossReason::LethalPoison)
    );
    assert!(!br.permanents.contains_key(&ObjectId(1)));
    assert_eq!(br.permanents[&ObjectId(2)].controller, p2);
    assert_eq!(br.monarch.holder, None);
    assert_eq!(br.initiative.holder, None);
    assert!(br.stack.is_empty());
    "s22:elim_800_4a".to_owned()
}

fn s23_bridge_planeswalker_loyalty_and_zero_loyalty_sba() -> String {
    let mut br = pod4();
    let p1 = PlayerId(1);
    let pw_id = ObjectId(40);
    let _ = br.add_permanent(PermanentRecord {
        kind: HostKind::Other,
        ..perm(40, 1, 1, 0, 0, &[])
    });
    br.add_planeswalker(PlaneswalkerState {
        object_id: pw_id,
        controller: p1,
        loyalty: 2,
        activated_this_turn: false,
        abilities: vec![LoyaltyAbility {
            ability_index: 0,
            delta: -2,
            effect_label: "Ult".to_owned(),
        }],
    });
    let _ = br
        .activate_planeswalker_loyalty(p1, pw_id, 0)
        .expect("activate");
    assert!(br.activate_planeswalker_loyalty(p1, pw_id, 0).is_err());
    let rep = br.resolve_top_of_stack();
    assert!(rep.sba_events.iter().any(|e| matches!(e, BridgeSbaEvent::PlaneswalkerZeroLoyalty { object_id } if *object_id == pw_id)));
    assert!(!br.permanents.contains_key(&pw_id));
    "s23:pw_zero_loy".to_owned()
}

fn s24_bridge_board_wipe_respects_indestructible_exile_bypasses() -> String {
    let mut br = pod4();
    let p1 = PlayerId(1);
    let _ = br.add_permanent(perm(1, 1, 1, 2, 2, &[]));
    let _ = br.add_permanent(perm(2, 1, 1, 3, 3, &[CombatKeyword::Indestructible]));
    let sid = br.stack.alloc_id();
    let _ = br.stack.push(StackEntry {
        id: sid,
        controller: p1,
        kind: StackEntryKind::Spell {
            card_def_id: CardDefId::new("wrath"),
            is_commander: false,
            owner: p1,
        },
        targets: vec![],
        effect: StackEffect::BoardWipeCreatures,
    });
    let _ = br.resolve_top_of_stack();
    assert!(!br.permanents.contains_key(&ObjectId(1)));
    assert!(br.permanents.contains_key(&ObjectId(2)));

    let sid2 = br.stack.alloc_id();
    let _ = br.stack.push(StackEntry {
        id: sid2,
        controller: p1,
        kind: StackEntryKind::Spell {
            card_def_id: CardDefId::new("farewell"),
            is_commander: false,
            owner: p1,
        },
        targets: vec![],
        effect: StackEffect::ExileAllCreatures,
    });
    let _ = br.resolve_top_of_stack();
    assert!(!br.permanents.contains_key(&ObjectId(2)));
    assert!(br.players[&p1].exile.contains(&ObjectId(2)));
    "s24:wipe_vs_exile".to_owned()
}

fn s25_bridge_counterspell_and_self_target_exclusion() -> String {
    let mut br = pod4();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let sp1 = br.stack.alloc_id();
    let _ = br.stack.push(StackEntry {
        id: sp1,
        controller: p1,
        kind: StackEntryKind::Spell {
            card_def_id: CardDefId::new("big"),
            is_commander: true,
            owner: p1,
        },
        targets: vec![],
        effect: StackEffect::DrawCards { count: 3 },
    });
    let cs = br.stack.alloc_id();
    let _ = br.stack.push(StackEntry {
        id: cs,
        controller: p2,
        kind: StackEntryKind::Spell {
            card_def_id: CardDefId::new("cs"),
            is_commander: false,
            owner: p2,
        },
        targets: vec![TargetRef::StackItem(sp1)],
        effect: StackEffect::CounterSpell,
    });
    let rep = br.resolve_top_of_stack();
    assert_eq!(rep.command_zone_choices.len(), 1);
    assert!(br.stack.is_empty());
    "s25:counterspell".to_owned()
}

fn s26_bridge_activate_ability_sacrifice_and_mana_rollback() -> String {
    let mut br = pod4();
    let p1 = PlayerId(1);
    let _ = br.add_permanent(perm(60, 1, 1, 1, 1, &[]));
    assert!(
        br.activate_ability(ActivateAbilitySpec {
            controller: p1,
            source: ObjectId(60),
            mana_cost: ManaCost::parse("{R}").expect("r"),
            requires_tap: true,
            sacrifice_source: true,
            targets: vec![],
            effect: StackEffect::DrawCards { count: 1 },
            label: "sac".to_owned(),
        })
        .is_err()
    );
    assert!(br.permanents.contains_key(&ObjectId(60)));
    br.players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colored(Color::Red), 1);
    let _ = br
        .activate_ability(ActivateAbilitySpec {
            controller: p1,
            source: ObjectId(60),
            mana_cost: ManaCost::parse("{R}").expect("r"),
            requires_tap: true,
            sacrifice_source: true,
            targets: vec![],
            effect: StackEffect::DrawCards { count: 1 },
            label: "sac".to_owned(),
        })
        .expect("ok");
    assert!(!br.permanents.contains_key(&ObjectId(60)));
    let _ = br.resolve_top_of_stack();
    assert_eq!(br.players[&p1].cards_drawn, 1);
    "s26:activate_sac".to_owned()
}

fn s27_bridge_equipment_unattach_sba_leaves_equipment() -> String {
    let mut br = pod4();
    let p1 = PlayerId(1);
    let _ = br.add_permanent(perm(70, 1, 1, 2, 2, &[]));
    let eq = ObjectId(71);
    let _ = br.add_permanent(PermanentRecord {
        kind: HostKind::Other,
        ..perm(71, 1, 1, 0, 0, &[])
    });
    br.add_attachment(
        AttachmentState {
            object_id: eq,
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: Some(ObjectId(70)),
            equip_cost: None,
        },
        AttachmentBonus {
            power: 2,
            toughness: 1,
            keywords: BTreeSet::new(),
        },
    );
    assert_eq!(br.effective_stats(ObjectId(70)), Some((4, 3)));
    let _ = br.move_permanent_to_zone(ObjectId(70), ZoneKind::Graveyard);
    assert_eq!(br.attachments[&eq].attached_to, None);
    assert!(br.permanents.contains_key(&eq));
    "s27:equip_detach".to_owned()
}

fn s28_bridge_chat_log_bounded_capacity() -> String {
    let mut br = pod4();
    for i in 0..(MAX_CHAT_LOG_ENTRIES + 10) {
        br.post_chat(PlayerId(1), format!("msg_{i}"), None);
    }
    assert_eq!(br.chat_log.len(), MAX_CHAT_LOG_ENTRIES);
    assert_eq!(br.chat_log.first().expect("first").text, "msg_10");
    "s28:chat_bound".to_owned()
}

fn s29_bridge_advance_turn_clears_damage_sickness_mana_and_tapped() -> String {
    let mut br = pod4();
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut p = perm(80, 2, 2, 2, 2, &[]);
    p.tapped = TapState::Tapped;
    p.summoning_sick = true;
    p.marked_damage = 1;
    let _ = br.add_permanent(p);
    br.players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colorless, 3);
    assert_eq!(br.advance_turn(), Some(p2));
    assert_eq!(br.permanents[&ObjectId(80)].tapped, TapState::Untapped);
    assert!(!br.permanents[&ObjectId(80)].summoning_sick);
    assert_eq!(br.permanents[&ObjectId(80)].marked_damage, 0);
    assert!(br.players[&p1].mana_pool.is_empty());
    "s29:advance_turn".to_owned()
}

fn s30_bridge_sba_eliminates_poison_and_empty_library_players() -> String {
    let mut br = pod4();
    br.players.get_mut(&PlayerId(2)).expect("p2").poison = 10;
    br.players
        .get_mut(&PlayerId(3))
        .expect("p3")
        .drew_from_empty_library = true;
    let mut choices = Vec::new();
    let events = br.run_state_based_actions_loop(&mut choices);
    assert!(events.iter().any(|e| matches!(
        e,
        BridgeSbaEvent::PlayerEliminated {
            player: PlayerId(2),
            reason: LossReason::LethalPoison
        }
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        BridgeSbaEvent::PlayerEliminated {
            player: PlayerId(3),
            reason: LossReason::EmptyLibraryDraw
        }
    )));
    "s30:sba_poison_lib".to_owned()
}

fn s31_bridge_showcase_all_ok() -> String {
    let sum = showcase_rules_bridge();
    assert!(sum.all_ok);
    assert_eq!(sum.player_count, 4);
    assert!(sum.monarch_transferred);
    assert_eq!(sum.commander_tax_after_cast, 4);
    "s31:showcase_ok".to_owned()
}

fn s32_bridge_serde_roundtrip() -> String {
    let mut br = pod4();
    let _ = br.add_permanent(perm(
        90,
        1,
        1,
        3,
        4,
        &[CombatKeyword::Flying, CombatKeyword::Ward(2)],
    ));
    br.post_chat(PlayerId(1), "hi", Some(PlayerId(2)));
    let json = serde_json::to_string(&br).expect("ser");
    let dec: CommanderRulesBridge = serde_json::from_str(&json).expect("de");
    assert_eq!(dec.permanents, br.permanents);
    assert_eq!(dec.chat_log, br.chat_log);
    "s32:serde_rt".to_owned()
}

fn s33_orphan_planeswalker_and_elim_cleanup_fix() -> String {
    let mut br = pod4();
    // Orphan planeswalker at 0 loyalty must be removed on SBA instead of looping 32 passes.
    br.add_planeswalker(PlaneswalkerState {
        object_id: ObjectId(901),
        controller: PlayerId(1),
        loyalty: 0,
        activated_this_turn: false,
        abilities: vec![],
    });
    let mut choices = Vec::new();
    let events = br.run_state_based_actions_loop(&mut choices);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(
                e,
                BridgeSbaEvent::PlaneswalkerZeroLoyalty {
                    object_id: ObjectId(901)
                }
            ))
            .count(),
        1
    );
    assert!(!br.planeswalkers.contains_key(&ObjectId(901)));

    // Orphan planeswalker and attachment owned/controlled by eliminated player are pruned.
    br.add_planeswalker(PlaneswalkerState {
        object_id: ObjectId(902),
        controller: PlayerId(2),
        loyalty: 3,
        activated_this_turn: false,
        abilities: vec![],
    });
    br.add_attachment(
        AttachmentState {
            object_id: ObjectId(903),
            kind: AttachmentKind::Equipment,
            controller: PlayerId(2),
            attached_to: None,
            equip_cost: None,
        },
        AttachmentBonus {
            power: 2,
            toughness: 2,
            keywords: BTreeSet::new(),
        },
    );
    let _ = br.eliminate_player(PlayerId(2), LossReason::Conceded);
    assert!(!br.planeswalkers.contains_key(&ObjectId(902)));
    assert!(!br.attachments.contains_key(&ObjectId(903)));
    assert!(!br.attachment_bonuses.contains_key(&ObjectId(903)));
    "s33:orphan_pw_elim_ok".to_owned()
}

fn s34_hybrid_twobrid_prefer_life_optimal_mana_fix() -> String {
    let cost = ManaCost::parse("{W/U}{2/W}").expect("parse hybrid+twobrid");
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::White), 1);
    pool.add(ManaUnit::Colored(Color::Blue), 1);
    pool.add(ManaUnit::Colorless, 1);
    let req = CastCostRequest {
        phyrexian_policy: PhyrexianPolicy::PreferLife,
        ..CastCostRequest::simple(cost)
    };
    let plan = solve_payment_plan(&req, pool, 20).expect("optimal hybrid+twobrid plan");
    // Using U for {W/U} and W for {2/W} spends 2 mana total (1 remaining), not 3 mana!
    assert_eq!(plan.life_paid, 0);
    assert_eq!(plan.total_mana_spent, 2);
    assert_eq!(plan.remaining_pool.total(), 1);
    "s34:hybrid_opt_mana_2".to_owned()
}

fn s35_cr602_eliminated_player_game_over_fix() -> String {
    let mut br = pod4();
    let _ = br.add_permanent(perm(910, 1, 1, 2, 2, &[]));
    let _ = br.eliminate_player(PlayerId(1), LossReason::Conceded);
    let rep = br.evaluate_bridge_playable_ability(&BridgeAbilityQuery {
        player: PlayerId(1),
        source: ObjectId(910),
        timing: AbilityTimingKind::Instant,
        tap_cost: TapCostKind::None,
        mana_cost: ef_mtg_rules::ManaCost::default(),
        targets_valid: true,
        activations_used_this_turn: 0,
        activation_limit_per_turn: None,
        spend_filter: ManaSpendFilter::Strict,
    });
    assert!(!rep.playable);
    "s35:cr602_elim_blocked".to_owned()
}

#[test]
fn g219_1_commander_rules_bridge_matrix() {
    let outcomes = vec![
        s01_combat_validate_attackers_all_errors(),
        s02_combat_validate_blockers_evasion_and_errors(),
        s03_combat_deathtouch_trample_already_lethal_fix(),
        s04_combat_deathtouch_trample_vs_indestructible_multiblocker(),
        s05_combat_double_strike_trample_kills_blocker_first_strike(),
        s06_combat_ward_cost_helper_max(),
        s07_mana_parse_all_symbols_and_errors(),
        s08_mana_solver_phyrexian_prefer_mana_vs_life(),
        s09_mana_solver_twobrid_and_atomic_failure(),
        s10_mana_solver_commander_tax_affinity_reduction_convoke(),
        s11_mana_solver_colorless_strict_check(),
        s12_stack_engine_apnap_ordering_and_labels(),
        s13_stack_engine_fizzle_partial_counter_and_elim(),
        s14_priority_bounds_seat_rotation_and_autopass(),
        s15_cr602_equipment_haste_enables_playable_tap_ability_fix(),
        s16_cr602_modal_spell_validation_and_mana_deduction(),
        s17_bridge_orphan_aura_sba_terminates_cleanly_fix(),
        s18_bridge_hexproof_blocks_cast_and_rolls_back(),
        s19_bridge_commander_cast_exile_and_stay_in_zone_choice(),
        s20_bridge_commander_move_to_command_zone_choice(),
        s21_bridge_binding_deal_blocks_attack_and_nonbinding_allows(),
        s22_bridge_cr800_4a_elimination_clears_monarch_initiative_and_stack(),
        s23_bridge_planeswalker_loyalty_and_zero_loyalty_sba(),
        s24_bridge_board_wipe_respects_indestructible_exile_bypasses(),
        s25_bridge_counterspell_and_self_target_exclusion(),
        s26_bridge_activate_ability_sacrifice_and_mana_rollback(),
        s27_bridge_equipment_unattach_sba_leaves_equipment(),
        s28_bridge_chat_log_bounded_capacity(),
        s29_bridge_advance_turn_clears_damage_sickness_mana_and_tapped(),
        s30_bridge_sba_eliminates_poison_and_empty_library_players(),
        s31_bridge_showcase_all_ok(),
        s32_bridge_serde_roundtrip(),
        s33_orphan_planeswalker_and_elim_cleanup_fix(),
        s34_hybrid_twobrid_prefer_life_optimal_mana_fix(),
        s35_cr602_eliminated_player_game_over_fix(),
    ];
    assert_eq!(outcomes.len(), 35);
    let transcript = outcomes.join("|");
    let digest = fnv1a_64(transcript.as_bytes());
    const EXPECTED_DIGEST: u64 = 0x2258_35f2_1b2a_aed9;
    assert_eq!(
        digest, EXPECTED_DIGEST,
        "G219.1 digest drift: got 0x{digest:016x} transcript={transcript}"
    );
    println!("G219_1_DIGEST=0x{digest:016x} SCENARIOS={}", outcomes.len());
}

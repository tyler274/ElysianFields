//! Judge-level integration tests for CR 727 subgames, CR 613.8 dependencies,
//! CR 614/616 replacement DAGs, and CR 601.2f/605/729 casting pipelines.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    BaseCharacteristics, Color, ColorIdentity, CounterKind, EffectModification, FormatRules,
    GameState, Layer, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId, PlayerId, PtSublayer,
    ZoneContents, ZoneId, ZoneKind,
};
use ef_mtg_subgames::{
    AlternateCost, CastRollbackError, CostModifier, DependentEffect, ManaAbilitySpec, OrderReason,
    PaymentOption, ReplacementChoiceOrder, ReplacementEvent, ReplacementEventKind, ReplacementKind,
    ReplacementPriority, ReplacementRule, SubgameConfig, SubgameError, SubgameLossPenalty,
    SubgameSession, attempt_cast_with_rollback, compute_total_cost, evaluate_with_dependencies,
    resolve_mana_ability, resolve_replacement_chain,
};

fn make_base_creature(object_id: ObjectId, types: &[&str], p: i32, t: i32) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id,
        name: "Test Permanent".to_owned(),
        controller: PlayerId(1),
        types: types.iter().map(|s| (*s).to_owned()).collect(),
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: p,
        toughness: t,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

fn make_commander_state(life_by_player: &[(u32, i32)]) -> GameState {
    let players: Vec<PlayerId> = life_by_player.iter().map(|&(id, _)| PlayerId(id)).collect();
    let mut state = GameState::new_game(FormatRules::Commander, players).expect("valid game");
    for &(id, life) in life_by_player {
        state.players.get_mut(&PlayerId(id)).expect("player").life = life;
    }
    state
}

fn cfg(max_depth: usize, name: &str) -> SubgameConfig {
    SubgameConfig {
        max_depth,
        starting_life: 40,
        penalty: SubgameLossPenalty::HalveLifeRoundedUp,
        source_spell_name: name.to_owned(),
    }
}

#[test]
fn depth_three_nested_shahrazad_unwinds_with_cr_727_4_life_loss_and_libraries() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut parent = make_commander_state(&[(1, 40), (2, 19), (3, 1)]);
    let _ = parent.zones.insert(
        ZoneId(10),
        ZoneContents::new(ZoneId(10), ZoneKind::Library, Some(p1)),
    );

    let mut session = SubgameSession::new();
    assert_eq!(session.current_depth(), 0);

    let libs_d1 = BTreeMap::from([
        (p1, vec![ObjectId(101), ObjectId(102)]),
        (p2, vec![ObjectId(201)]),
        (p3, vec![ObjectId(301)]),
    ]);
    session
        .enter_subgame(cfg(3, "Shahrazad #1"), &parent, libs_d1)
        .expect("enter depth 1");
    assert_eq!(session.current_depth(), 1);

    let mut sub1 = session.active_state().expect("sub1").clone();
    sub1.players.get_mut(&p1).expect("p1").life = 28;
    session
        .enter_subgame(
            cfg(3, "Shahrazad #2"),
            &sub1,
            BTreeMap::from([(p1, vec![ObjectId(103)])]),
        )
        .expect("enter depth 2");
    assert_eq!(session.current_depth(), 2);

    let mut sub2 = session.active_state().expect("sub2").clone();
    sub2.players.get_mut(&p2).expect("p2").life = 17;
    session
        .enter_subgame(
            cfg(3, "Shahrazad #3"),
            &sub2,
            BTreeMap::from([(p2, vec![ObjectId(202), ObjectId(203)])]),
        )
        .expect("enter depth 3");
    assert_eq!(session.current_depth(), 3);

    // Unwind depth 3 -> sub2
    let (restored_sub2, rep3) = session
        .resolve_current_subgame(&[p2])
        .expect("resolve depth 3");
    assert_eq!(rep3.resolved_depth, 3);
    assert_eq!(rep3.life_deltas.get(&p2), Some(&-9)); // (17 + 1) / 2 = 9 lost -> 8 left
    assert_eq!(restored_sub2.players[&p2].life, 8);
    assert_eq!(rep3.returned_library_cards, 2);
    assert_eq!(session.current_depth(), 2);

    // Unwind depth 2 -> sub1
    let (restored_sub1, rep2) = session
        .resolve_current_subgame(&[p1])
        .expect("resolve depth 2");
    assert_eq!(rep2.resolved_depth, 2);
    assert_eq!(rep2.life_deltas.get(&p1), Some(&-14)); // (28 + 1) / 2 = 14 lost -> 14 left
    assert_eq!(restored_sub1.players[&p1].life, 14);
    assert_eq!(rep2.returned_library_cards, 1);
    assert_eq!(session.current_depth(), 1);

    // Unwind depth 1 -> parent (CR 727.4 halving rounded up: 40->20, 19->9 losing 10, 1->0 losing 1)
    let (restored_parent, rep1) = session
        .resolve_current_subgame(&[p1, p2, p3, p2])
        .expect("resolve depth 1");
    assert_eq!(rep1.resolved_depth, 1);
    assert_eq!(rep1.losers, vec![p1, p2, p3]);
    assert_eq!(rep1.life_deltas.get(&p1), Some(&-20));
    assert_eq!(rep1.life_deltas.get(&p2), Some(&-10));
    assert_eq!(rep1.life_deltas.get(&p3), Some(&-1));
    assert_eq!(restored_parent.players[&p1].life, 20);
    assert_eq!(restored_parent.players[&p2].life, 9);
    assert_eq!(restored_parent.players[&p3].life, 0);
    assert_eq!(rep1.returned_library_cards, 4);
    assert_eq!(
        restored_parent.zones[&ZoneId(10)].objects(),
        &[ObjectId(101), ObjectId(102)]
    );
    assert_eq!(session.current_depth(), 0);
}

#[test]
fn subgame_max_depth_exceeded_fails_closed() {
    let parent = make_commander_state(&[(1, 40), (2, 40)]);
    let mut session = SubgameSession::new();

    session
        .enter_subgame(cfg(2, "Outer"), &parent, BTreeMap::new())
        .expect("depth 1 ok");
    let sub1 = session.active_state().expect("sub1").clone();
    session
        .enter_subgame(cfg(2, "Inner"), &sub1, BTreeMap::new())
        .expect("depth 2 ok");
    let sub2 = session.active_state().expect("sub2").clone();

    let err = session
        .enter_subgame(cfg(2, "Too Deep"), &sub2, BTreeMap::new())
        .expect_err("must reject depth 3 when max_depth is 2");
    assert!(matches!(
        err,
        SubgameError::MaxDepthExceeded {
            current_depth: 2,
            max_depth: 2
        }
    ));
    assert_eq!(session.current_depth(), 2);
}

#[test]
fn subgame_session_json_snapshot_round_trips_nested_frames() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let parent = make_commander_state(&[(1, 35), (2, 23)]);
    let mut session = SubgameSession::new();

    session
        .enter_subgame(
            cfg(3, "Shahrazad A"),
            &parent,
            BTreeMap::from([(p1, vec![ObjectId(11), ObjectId(12)])]),
        )
        .expect("depth 1");
    session
        .active_state_mut()
        .expect("active")
        .players
        .get_mut(&p1)
        .expect("p1")
        .life = 13;

    let sub1 = session.active_state().expect("sub1").clone();
    session
        .enter_subgame(
            SubgameConfig {
                max_depth: 3,
                starting_life: 20,
                penalty: SubgameLossPenalty::FixedLifeLoss(5),
                source_spell_name: "Shahrazad B".to_owned(),
            },
            &sub1,
            BTreeMap::from([(p2, vec![ObjectId(22)])]),
        )
        .expect("depth 2");

    let json = session.to_snapshot_json().expect("serialize session");
    let mut restored = SubgameSession::from_snapshot_json(&json).expect("deserialize session");
    assert_eq!(restored, session);
    assert_eq!(restored.current_depth(), 2);

    let (mid, rep2) = restored
        .resolve_current_subgame(&[p1])
        .expect("pop depth 2");
    assert_eq!(rep2.life_deltas.get(&p1), Some(&-5));
    assert_eq!(mid.players[&p1].life, 8);

    let (orig, rep1) = restored
        .resolve_current_subgame(&[p2])
        .expect("pop depth 1");
    assert_eq!(rep1.life_deltas.get(&p2), Some(&-12)); // (23 + 1) / 2 = 12
    assert_eq!(orig.players[&p2].life, 11);
    assert_eq!(rep1.returned_library_cards, 2);
}

#[test]
fn blood_moon_applies_before_urborg_via_dependency_even_with_later_timestamp() {
    let land = ObjectId(77);
    let base = make_base_creature(land, &["Land", "Forest"], 0, 0);

    // Urborg entered earlier (timestamp 1) but depends on Blood Moon (timestamp 2).
    let effects = vec![
        DependentEffect {
            id: 1,
            label: "Urborg, Tomb of Yawgmoth".to_owned(),
            layer: Layer::Type,
            timestamp: 1,
            target: land,
            depends_on: vec![2],
            modification: EffectModification::AddType("Swamp".to_owned()),
        },
        DependentEffect {
            id: 2,
            label: "Blood Moon".to_owned(),
            layer: Layer::Type,
            timestamp: 2,
            target: land,
            depends_on: vec![],
            modification: EffectModification::SetTypes(vec![
                "Land".to_owned(),
                "Mountain".to_owned(),
            ]),
        },
    ];

    let report = evaluate_with_dependencies(base, &effects);
    assert!(report.detected_cycles.is_empty());
    assert_eq!(report.characteristics.applied_effect_ids, vec![2, 1]);
    assert_eq!(
        report.characteristics.types,
        vec!["Land", "Mountain", "Swamp"]
    );
    assert_eq!(report.trace[0].order_reason, OrderReason::LayerOrder);
    assert_eq!(report.trace[1].order_reason, OrderReason::DependencyEdge);
}

#[test]
fn humility_opalescence_cycle_detects_and_breaks_by_timestamp() {
    let humility_obj = ObjectId(88);
    let base = make_base_creature(humility_obj, &["Enchantment", "Creature"], 0, 0);

    // Case A: Humility (ts 1) then Opalescence (ts 2) -> final P/T is 4/4.
    let effects_opalescence_later = vec![
        DependentEffect {
            id: 10,
            label: "Humility".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 1,
            target: humility_obj,
            depends_on: vec![20],
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        DependentEffect {
            id: 20,
            label: "Opalescence".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 2,
            target: humility_obj,
            depends_on: vec![10],
            modification: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
    ];

    let report_a = evaluate_with_dependencies(base.clone(), &effects_opalescence_later);
    assert_eq!(report_a.detected_cycles, vec![vec![10, 20]]);
    assert_eq!(report_a.characteristics.applied_effect_ids, vec![10, 20]);
    assert_eq!(report_a.characteristics.power, 4);
    assert_eq!(report_a.characteristics.toughness, 4);
    assert!(
        report_a
            .trace
            .iter()
            .all(|entry| entry.order_reason == OrderReason::TimestampFallbackCycle)
    );

    // Case B: Opalescence (ts 1) then Humility (ts 2) -> final P/T is 1/1.
    let mut effects_humility_later = effects_opalescence_later;
    effects_humility_later[0].timestamp = 2;
    effects_humility_later[1].timestamp = 1;
    let report_b = evaluate_with_dependencies(base, &effects_humility_later);
    assert_eq!(report_b.detected_cycles, vec![vec![10, 20]]);
    assert_eq!(report_b.characteristics.applied_effect_ids, vec![20, 10]);
    assert_eq!(report_b.characteristics.power, 1);
    assert_eq!(report_b.characteristics.toughness, 1);
}

#[test]
fn doubling_season_and_hardened_scales_produce_four_or_three_counters() {
    let rules = vec![
        ReplacementRule {
            id: 1,
            name: "Doubling Season".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 2,
            name: "Hardened Scales".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        },
    ];

    let max_outcome = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &rules,
        ReplacementChoiceOrder::MaximizeFirst,
    );
    assert_eq!(
        max_outcome.final_event,
        ReplacementEvent::AddCounters { amount: 4 }
    );
    assert_eq!(max_outcome.applied_rule_ids, vec![2, 1]);

    let min_outcome = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &rules,
        ReplacementChoiceOrder::MinimizeFirst,
    );
    assert_eq!(
        min_outcome.final_event,
        ReplacementEvent::AddCounters { amount: 3 }
    );
    assert_eq!(min_outcome.applied_rule_ids, vec![1, 2]);
}

#[test]
fn cr_614_5_duplicate_rule_ids_apply_at_most_once() {
    let rules = vec![
        ReplacementRule {
            id: 42,
            name: "Doubling Season".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 42,
            name: "Doubling Season (duplicate ref)".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
    ];

    let outcome = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 3 },
        &rules,
        ReplacementChoiceOrder::ByRuleId,
    );
    assert_eq!(
        outcome.final_event,
        ReplacementEvent::AddCounters { amount: 6 }
    );
    assert_eq!(outcome.applied_rule_ids, vec![42]);
    assert!(outcome.terminated_single_use);
}

#[test]
fn cr_614_15_self_replacement_runs_before_general() {
    // Self-replacement +1 counter must run before general Doubling Season even under MinimizeFirst.
    let counter_rules = vec![
        ReplacementRule {
            id: 1,
            name: "General Doubling Season".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 2,
            name: "Self Plus One Counter".to_owned(),
            priority: ReplacementPriority::SelfReplacement,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        },
    ];

    let counter_outcome = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &counter_rules,
        ReplacementChoiceOrder::MinimizeFirst,
    );
    assert_eq!(counter_outcome.applied_rule_ids, vec![2, 1]);
    assert_eq!(
        counter_outcome.final_event,
        ReplacementEvent::AddCounters { amount: 4 }
    );

    // Self-replacement redirect to command zone beats general exile-instead-of-graveyard.
    let obj = ObjectId(909);
    let zone_rules = vec![
        ReplacementRule {
            id: 10,
            name: "Rest in Peace".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::ExileInsteadOfGraveyard,
        },
        ReplacementRule {
            id: 20,
            name: "Command Zone Self-Redirect".to_owned(),
            priority: ReplacementPriority::SelfReplacement,
            applies_to: ReplacementEventKind::MoveToGraveyard,
            kind: ReplacementKind::RedirectToCommandZone,
        },
    ];

    let zone_outcome = resolve_replacement_chain(
        ReplacementEvent::MoveToGraveyard { object_id: obj },
        &zone_rules,
        ReplacementChoiceOrder::ByRuleId,
    );
    assert_eq!(zone_outcome.applied_rule_ids, vec![20]);
    assert_eq!(
        zone_outcome.final_event,
        ReplacementEvent::MoveToCommandZone { object_id: obj }
    );
}

#[test]
fn trinisphere_minimum_floor_applies_last_after_reductions() {
    let base = ManaCost::new(vec![
        ManaSymbol::Generic(4),
        ManaSymbol::Colored(Color::Blue),
    ]);
    let modifiers = vec![
        CostModifier::MinimumFloor { floor_generic: 3 },
        CostModifier::Reduction { generic: 4 },
    ];
    let total = compute_total_cost(&base, &AlternateCost::None, &modifiers);
    assert_eq!(total, 3); // (5 - 4) = 1, floored to 3 by Trinisphere regardless of slice order

    let with_additional = vec![
        CostModifier::MinimumFloor { floor_generic: 3 },
        CostModifier::Additional { generic: 2 },
        CostModifier::Reduction { generic: 3 },
    ];
    // (5 + 2 - 3) = 4 >= 3
    assert_eq!(
        compute_total_cost(&base, &AlternateCost::None, &with_additional),
        4
    );

    // Free alternate cost still respects Trinisphere floor.
    let free_total = compute_total_cost(
        &base,
        &AlternateCost::Free,
        &[CostModifier::MinimumFloor { floor_generic: 3 }],
    );
    assert_eq!(free_total, 3);
}

#[test]
fn convoke_delve_phyrexian_payment_and_cr_729_exact_rollback() {
    let mut state = make_commander_state(&[(1, 40), (2, 40)]);
    let mut pool = ManaPool::new();
    let sol_ring = ManaAbilitySpec {
        id: 1,
        produces: vec![],
        produces_colorless: true,
    };
    let steam_vents = ManaAbilitySpec {
        id: 2,
        produces: vec![Color::Blue, Color::Red],
        produces_colorless: false,
    };
    // CR 605 mana abilities resolve straight into pool without touching stack.
    assert_eq!(resolve_mana_ability(&sol_ring, &mut pool), 1);
    assert_eq!(resolve_mana_ability(&steam_vents, &mut pool), 2);
    assert!(state.stack.is_empty());

    let mut life = 40;
    let outcome = attempt_cast_with_rollback(
        &mut state,
        7,
        &mut pool,
        &[
            PaymentOption::Convoke {
                tapped_creatures: 2,
            },
            PaymentOption::Delve { exiled_cards: 2 },
            PaymentOption::PhyrexianLife { life_cost: 2 }, // pays 1 mana
            PaymentOption::ManaPool,                       // pays remaining 2 mana
        ],
        &mut life,
    )
    .expect("valid combined payment");
    assert_eq!(outcome.total_cost, 7);
    assert_eq!(outcome.convoked, 2);
    assert_eq!(outcome.delved, 2);
    assert_eq!(outcome.life_spent, 2);
    assert_eq!(outcome.mana_spent, 2);
    assert_eq!(life, 38);
    assert_eq!(pool.total(), 1);

    // Trigger illegal cast rollback (insufficient mana left after Convoke 1).
    let pre_state = state.clone();
    let pre_pool = pool;
    let pre_life = life;
    let err = attempt_cast_with_rollback(
        &mut state,
        5,
        &mut pool,
        &[
            PaymentOption::Convoke {
                tapped_creatures: 1,
            },
            PaymentOption::PhyrexianLife { life_cost: 2 },
            PaymentOption::ManaPool,
        ],
        &mut life,
    )
    .expect_err("insufficient payment must roll back");
    assert!(matches!(err, CastRollbackError::Mana(_)));
    assert_eq!(state, pre_state);
    assert_eq!(pool, pre_pool);
    assert_eq!(life, pre_life);
}

#[test]
fn odd_phyrexian_life_cost_and_insufficient_life_roll_back_cleanly() {
    let mut state = make_commander_state(&[(1, 1), (2, 40)]);
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Green), 2);
    let mut life = 1;
    let snapshot_state = state.clone();

    let odd_err = attempt_cast_with_rollback(
        &mut state,
        2,
        &mut pool,
        &[PaymentOption::PhyrexianLife { life_cost: 1 }],
        &mut life,
    )
    .expect_err("odd Phyrexian cost must fail");
    assert!(matches!(
        odd_err,
        CastRollbackError::InvalidPhyrexianLifeAmount { life_cost: 1 }
    ));
    assert_eq!(state, snapshot_state);
    assert_eq!(life, 1);

    let life_err = attempt_cast_with_rollback(
        &mut state,
        2,
        &mut pool,
        &[PaymentOption::PhyrexianLife { life_cost: 2 }],
        &mut life,
    )
    .expect_err("insufficient life must fail");
    assert!(matches!(
        life_err,
        CastRollbackError::InsufficientLife {
            life_cost: 2,
            available: 1
        }
    ));
    assert_eq!(state, snapshot_state);
    assert_eq!(life, 1);
    assert_eq!(pool.total(), 2);
}

#[test]
fn damage_prevention_token_doubling_and_layer_counters_behave_cleanly() {
    let rules = vec![
        ReplacementRule {
            id: 1,
            name: "Token Doubler".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::CreateTokens,
            kind: ReplacementKind::DoubleTokens,
        },
        ReplacementRule {
            id: 2,
            name: "Damage Prevention".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::DealDamage,
            kind: ReplacementKind::PreventAllDamage,
        },
    ];
    assert_eq!(
        resolve_replacement_chain(
            ReplacementEvent::CreateTokens { count: 3 },
            &rules,
            ReplacementChoiceOrder::ByRuleId
        )
        .final_event,
        ReplacementEvent::CreateTokens { count: 6 }
    );
    assert_eq!(
        resolve_replacement_chain(
            ReplacementEvent::DealDamage { amount: 12 },
            &rules,
            ReplacementChoiceOrder::ByRuleId
        )
        .final_event,
        ReplacementEvent::DealDamage { amount: 0 }
    );

    // Ensure +1/+1 counters apply after Layer 7b SetBasePt and before Layer 7d SwitchPt.
    let obj = ObjectId(55);
    let mut base = make_base_creature(obj, &["Creature"], 2, 2);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 2);
    let effects = vec![
        DependentEffect {
            id: 1,
            label: "Set 1/3".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            timestamp: 1,
            target: obj,
            depends_on: vec![],
            modification: EffectModification::SetBasePt {
                power: 1,
                toughness: 3,
            },
        },
        DependentEffect {
            id: 2,
            label: "Switch P/T".to_owned(),
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            timestamp: 2,
            target: obj,
            depends_on: vec![],
            modification: EffectModification::SwitchPt,
        },
    ];
    let report = evaluate_with_dependencies(base, &effects);
    // 1/3 + 2/+2 counters = 3/5, then switched -> 5/3.
    assert_eq!(report.characteristics.power, 5);
    assert_eq!(report.characteristics.toughness, 3);
}

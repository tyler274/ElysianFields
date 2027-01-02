#![forbid(unsafe_code)]
//! Deterministic 32-scenario CR audit and edge-case suite covering the core
//! `ef-mtg-rules` modules: `layers`, `stack`, `turn`, `zones`,
//! `random_and_choices`, and `ids`.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::KeywordAbility;
use ef_mtg_rules::ids::{AbilityId, CardDefId, ObjectId, PlayerId, ZoneId};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, LayerDependencyEdge,
    MAX_REPLACEMENT_CHAIN_STEPS, OrderedReplacementEntry, PtSublayer, ReplacementCategory,
    ReplacementDestination, commander_zone_change_replacement, detect_layer_dependencies,
    evaluate_layers, evaluate_layers_with_dependencies, resolve_replacement_chain,
    sort_layer_effects_with_dependencies,
};
use ef_mtg_rules::mana::{Color, ColorIdentity};
use ef_mtg_rules::random_and_choices::{
    ChoiceAmountQueue, DayNightState, DieRollQueue, MAX_QUEUED_OVERRIDES,
};
use ef_mtg_rules::stack::{
    AsThoughCastMetadata, SpellResolutionDestination, Stack, StackItem, StackItemKind,
    resolve_nonpermanent_zone,
};
use ef_mtg_rules::state::CounterKind;
use ef_mtg_rules::turn::{
    BeginningStep, EndingStep, ExtraTurnQueue, MAX_EXTRA_TURNS, MAX_TURN_CONTROLLERS, Phase,
    PriorityOutcome, PriorityState, TurnControlStack, TurnOrder, TurnOrderError,
};
use ef_mtg_rules::zones::{
    AttachmentError, AttachmentKind, AttachmentRegistry, AttachmentUnattachReason, ZoneContents,
    ZoneKind, ZoneSbaError, annihilate_plus_minus_counters, apply_counter_annihilation,
    evaporate_tokens_in_zone, select_legend_rule_survivor,
};

fn fnv1a_update(mut h: u64, s: &str) -> u64 {
    for &b in s.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^= 0xff;
    h.wrapping_mul(0x0000_0100_0000_01b3)
}

fn base_creature(id: u64, name: &str, p: i32, t: i32) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(id),
        name: name.to_owned(),
        controller: PlayerId(1),
        types: vec!["Creature".to_owned(), "Warrior".to_owned()],
        colors: ColorIdentity::from_color(Color::Green),
        keywords: BTreeSet::new(),
        power: p,
        toughness: t,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

fn spell(id: u64, controller: u32, name: &str) -> StackItem {
    StackItem {
        id: ObjectId(id),
        kind: StackItemKind::Spell {
            object_id: ObjectId(id),
            controller: PlayerId(controller),
            card_def_id: CardDefId::new(name),
        },
    }
}

fn repl_entry(
    effect_id: u64,
    category: ReplacementCategory,
    applies_to: Option<ReplacementDestination>,
    replace_with: Option<ReplacementDestination>,
    damage_delta: Option<i32>,
    double_damage: bool,
) -> OrderedReplacementEntry {
    OrderedReplacementEntry {
        effect_id,
        source: ObjectId(100 + effect_id),
        controller: PlayerId(1),
        category,
        applies_to,
        replace_with,
        damage_delta,
        double_damage,
        cr_rule_ref: "CR 614.1".to_owned(),
        label: format!("repl_{effect_id}"),
    }
}

#[test]
fn g218_1_thirty_two_core_rules_scenarios() {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut record = |tag: &str| {
        h = fnv1a_update(h, tag);
    };

    // s01: ids Display formatting and Ord ordering.
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let o10 = ObjectId(10);
    let z5 = ZoneId(5);
    let a9 = AbilityId(9);
    let cdef = CardDefId::new("AlphaBolt");
    assert_eq!(p1.to_string(), "p1");
    assert_eq!(o10.to_string(), "obj#10");
    assert_eq!(z5.to_string(), "zone#5");
    assert_eq!(a9.to_string(), "ability#9");
    assert_eq!(cdef.as_str(), "AlphaBolt");
    assert_eq!(cdef.to_string(), "AlphaBolt");
    assert!(p1 < p2 && p2 < p3);
    record("s01:ids_display_ord");

    // s02: CR 613 layer 1-7 ordering including timestamp tie-break by id.
    let mut cr = base_creature(10, "Base", 2, 2);
    let mut copy_kw = BTreeSet::new();
    let _ = copy_kw.insert(KeywordAbility::Trample);
    let effs = vec![
        ContinuousEffect {
            id: 2,
            source: ObjectId(20),
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            target: ObjectId(10),
            effect: EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: -1,
            },
        },
        ContinuousEffect {
            id: 1,
            source: ObjectId(21),
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(10),
            effect: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
        ContinuousEffect {
            id: 3,
            source: ObjectId(22),
            timestamp: 1,
            layer: Layer::Copy,
            target: ObjectId(10),
            effect: EffectModification::CopyFrom {
                name: "Clone".to_owned(),
                types: vec!["Creature".to_owned(), "Beast".to_owned()],
                colors: ColorIdentity::from_color(Color::Red),
                keywords: copy_kw,
                power: 1,
                toughness: 1,
            },
        },
        ContinuousEffect {
            id: 4,
            source: ObjectId(23),
            timestamp: 2,
            layer: Layer::Control,
            target: ObjectId(10),
            effect: EffectModification::ChangeController(p2),
        },
        ContinuousEffect {
            id: 5,
            source: ObjectId(24),
            timestamp: 3,
            layer: Layer::Text,
            target: ObjectId(10),
            effect: EffectModification::AddTextTag("altered".to_owned()),
        },
        ContinuousEffect {
            id: 6,
            source: ObjectId(25),
            timestamp: 4,
            layer: Layer::Type,
            target: ObjectId(10),
            effect: EffectModification::AddType("Artifact".to_owned()),
        },
        ContinuousEffect {
            id: 7,
            source: ObjectId(26),
            timestamp: 5,
            layer: Layer::Color,
            target: ObjectId(10),
            effect: EffectModification::AddColor(Color::Blue),
        },
        ContinuousEffect {
            id: 8,
            source: ObjectId(27),
            timestamp: 6,
            layer: Layer::Ability,
            target: ObjectId(10),
            effect: EffectModification::GrantKeyword(KeywordAbility::Flying),
        },
    ];
    cr.counters.insert(CounterKind::PlusOnePlusOne, 1);
    let out = evaluate_layers(&cr, &effs);
    assert_eq!(out.name, "Clone");
    assert_eq!(out.controller, p2);
    assert_eq!(out.text_tags, vec!["altered".to_owned()]);
    assert!(out.types.contains(&"Artifact".to_owned()));
    assert!(out.colors.contains(Color::Red) && out.colors.contains(Color::Blue));
    assert!(out.keywords.contains(&KeywordAbility::Trample));
    assert!(out.keywords.contains(&KeywordAbility::Flying));
    assert_eq!((out.power, out.toughness), (7, 4));
    assert_eq!(out.applied_effect_ids, vec![3, 4, 5, 6, 7, 8, 1, 2]);
    record("s02:cr613_full_layers");

    // s03: CR 613.4c/d counters apply after 7b/7c and before 7d switch (double switch cancels).
    let mut sw = base_creature(11, "Switcher", 1, 4);
    sw.counters.insert(CounterKind::PlusOnePlusOne, 2);
    sw.counters.insert(CounterKind::MinusOneMinusOne, 1);
    let sw_effs = vec![
        ContinuousEffect {
            id: 1,
            source: ObjectId(30),
            timestamp: 1,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(11),
            effect: EffectModification::SetBasePt {
                power: 2,
                toughness: 5,
            },
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(31),
            timestamp: 2,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target: ObjectId(11),
            effect: EffectModification::SwitchPt,
        },
    ];
    let sw_out = evaluate_layers(&sw, &sw_effs);
    // Base 2/5 + net +1/+1 => 3/6 => switch => 6/3.
    assert_eq!((sw_out.power, sw_out.toughness), (6, 3));
    let mut sw2 = sw_effs;
    sw2.push(ContinuousEffect {
        id: 3,
        source: ObjectId(32),
        timestamp: 3,
        layer: Layer::PowerToughness(PtSublayer::SwitchPt),
        target: ObjectId(11),
        effect: EffectModification::SwitchPt,
    });
    let sw2_out = evaluate_layers(&sw, &sw2);
    assert_eq!((sw2_out.power, sw2_out.toughness), (3, 6));
    record("s03:cr613_counters_before_switch");

    // s04: Layer 6 RemoveAllKeywords precedes later GrantKeyword by timestamp.
    let mut kw_base = base_creature(12, "Flyer", 2, 2);
    let _ = kw_base.keywords.insert(KeywordAbility::Haste);
    let kw_effs = vec![
        ContinuousEffect {
            id: 10,
            source: ObjectId(40),
            timestamp: 1,
            layer: Layer::Ability,
            target: ObjectId(12),
            effect: EffectModification::RemoveAllKeywords,
        },
        ContinuousEffect {
            id: 11,
            source: ObjectId(41),
            timestamp: 2,
            layer: Layer::Ability,
            target: ObjectId(12),
            effect: EffectModification::GrantKeyword(KeywordAbility::Vigilance),
        },
    ];
    let kw_out = evaluate_layers(&kw_base, &kw_effs);
    assert!(!kw_out.keywords.contains(&KeywordAbility::Haste));
    assert!(kw_out.keywords.contains(&KeywordAbility::Vigilance));
    record("s04:layer6_remove_all_then_grant");

    // s05: Layer 4 SetTypes/RemoveType/AddType & Layer 5 SetColors.
    let tc_base = base_creature(13, "Morph", 2, 2);
    let tc_effs = vec![
        ContinuousEffect {
            id: 1,
            source: ObjectId(50),
            timestamp: 1,
            layer: Layer::Type,
            target: ObjectId(13),
            effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(51),
            timestamp: 2,
            layer: Layer::Type,
            target: ObjectId(13),
            effect: EffectModification::AddType("Swamp".to_owned()),
        },
        ContinuousEffect {
            id: 3,
            source: ObjectId(52),
            timestamp: 3,
            layer: Layer::Type,
            target: ObjectId(13),
            effect: EffectModification::AddType("Swamp".to_owned()),
        },
        ContinuousEffect {
            id: 4,
            source: ObjectId(53),
            timestamp: 4,
            layer: Layer::Type,
            target: ObjectId(13),
            effect: EffectModification::RemoveType("Mountain".to_owned()),
        },
        ContinuousEffect {
            id: 5,
            source: ObjectId(54),
            timestamp: 1,
            layer: Layer::Color,
            target: ObjectId(13),
            effect: EffectModification::SetColors(ColorIdentity::EMPTY),
        },
    ];
    let tc_out = evaluate_layers(&tc_base, &tc_effs);
    assert_eq!(tc_out.types, vec!["Land".to_owned(), "Swamp".to_owned()]);
    assert_eq!(tc_out.colors, ColorIdentity::EMPTY);
    record("s05:layer4_layer5_types_colors");

    // s06: CR 613.8a dependency detection (Blood Moon vs Urborg cross-source suppression).
    let mut land = base_creature(20, "DualLand", 0, 0);
    land.types = vec!["Land".to_owned()];
    let bm = ContinuousEffect {
        id: 2,
        source: ObjectId(90),
        timestamp: 20,
        layer: Layer::Type,
        target: ObjectId(20),
        effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
    };
    let urborg = ContinuousEffect {
        id: 1,
        source: ObjectId(20),
        timestamp: 10,
        layer: Layer::Type,
        target: ObjectId(20),
        effect: EffectModification::AddType("Swamp".to_owned()),
    };
    let urborg_other = ContinuousEffect {
        id: 3,
        source: ObjectId(20),
        timestamp: 11,
        layer: Layer::Type,
        target: ObjectId(21),
        effect: EffectModification::AddType("Swamp".to_owned()),
    };
    let edges = detect_layer_dependencies(&[bm.clone(), urborg.clone(), urborg_other.clone()]);
    assert!(
        edges
            .iter()
            .any(|e| e.dependent_id == 1 && e.dependency_id == 2)
    );
    assert!(
        edges
            .iter()
            .any(|e| e.dependent_id == 3 && e.dependency_id == 2)
    );
    let (bm_out, plan) =
        evaluate_layers_with_dependencies(&land, &[bm, urborg, urborg_other], &[], true);
    assert_eq!(bm_out.types, vec!["Land".to_owned(), "Mountain".to_owned()]);
    assert!(plan.skipped_effect_ids.contains(&1));
    assert!(plan.skipped_effect_ids.contains(&3));
    record("s06:cr613_8a_source_stripped");

    // s07: CR 613.8b dependency cycle falls back deterministically to oldest (timestamp, id).
    let cyc_a = ContinuousEffect {
        id: 10,
        source: ObjectId(1),
        timestamp: 5,
        layer: Layer::PowerToughness(PtSublayer::ModifyPt),
        target: ObjectId(10),
        effect: EffectModification::ModifyPt {
            power_delta: 1,
            toughness_delta: 1,
        },
    };
    let cyc_b = ContinuousEffect {
        id: 11,
        source: ObjectId(2),
        timestamp: 3,
        layer: Layer::PowerToughness(PtSublayer::ModifyPt),
        target: ObjectId(10),
        effect: EffectModification::ModifyPt {
            power_delta: 2,
            toughness_delta: 2,
        },
    };
    let cyc_edges = vec![
        LayerDependencyEdge {
            dependent_id: 10,
            dependency_id: 11,
            reason: "a waits on b".to_owned(),
        },
        LayerDependencyEdge {
            dependent_id: 11,
            dependency_id: 10,
            reason: "b waits on a".to_owned(),
        },
    ];
    let cyc_plan = sort_layer_effects_with_dependencies(&[cyc_a, cyc_b], &cyc_edges);
    assert_eq!(cyc_plan.cycle_breaks.len(), 1);
    assert_eq!(cyc_plan.cycle_breaks[0].chosen_first_id, 11);
    assert_eq!(cyc_plan.ordered_effect_ids, vec![11, 10]);
    record("s07:cr613_8b_cycle_fallback");

    // s08: Self-dependency edge ignored cleanly without bogus cycle break.
    let self_eff = ContinuousEffect {
        id: 55,
        source: ObjectId(55),
        timestamp: 1,
        layer: Layer::Ability,
        target: ObjectId(10),
        effect: EffectModification::GrantKeyword(KeywordAbility::Deathtouch),
    };
    let self_edge = LayerDependencyEdge {
        dependent_id: 55,
        dependency_id: 55,
        reason: "self".to_owned(),
    };
    let self_plan = sort_layer_effects_with_dependencies(&[self_eff], &[self_edge]);
    assert!(self_plan.cycle_breaks.is_empty());
    assert_eq!(self_plan.ordered_effect_ids, vec![55]);
    record("s08:self_dep_ignored");

    // s09: CR 614.15 & CR 616.1 replacement priority tiers + affected-player choice queue.
    let r_std_1 = repl_entry(
        1,
        ReplacementCategory::Standard,
        Some(ReplacementDestination::Graveyard),
        Some(ReplacementDestination::Exile),
        None,
        false,
    );
    let r_self = repl_entry(
        2,
        ReplacementCategory::SelfReplacement,
        Some(ReplacementDestination::Graveyard),
        Some(ReplacementDestination::Library),
        None,
        false,
    );
    let r_out = resolve_replacement_chain(
        p1,
        ReplacementDestination::Graveyard,
        &[r_std_1, r_self],
        &[],
        &BTreeSet::new(),
    );
    assert_eq!(r_out.final_destination, ReplacementDestination::Library);
    assert_eq!(r_out.steps[0].chosen_id, 2);
    record("s09:cr614_15_self_first");

    // s10: CR 616.1 damage add vs double order + clamp negative to 0 + CR 614.5 once-per-event.
    let d_add = repl_entry(1, ReplacementCategory::Standard, None, None, Some(2), false);
    let d_dbl = repl_entry(2, ReplacementCategory::Standard, None, None, None, true);
    let add_then_dbl = resolve_replacement_chain(
        p1,
        ReplacementDestination::Damage(3),
        &[d_add.clone(), d_dbl.clone()],
        &[1, 2],
        &BTreeSet::new(),
    );
    assert_eq!(
        add_then_dbl.final_destination,
        ReplacementDestination::Damage(10)
    );
    let dbl_then_add = resolve_replacement_chain(
        p1,
        ReplacementDestination::Damage(3),
        &[d_add, d_dbl],
        &[2, 1],
        &BTreeSet::new(),
    );
    assert_eq!(
        dbl_then_add.final_destination,
        ReplacementDestination::Damage(8)
    );
    let over_prev = repl_entry(3, ReplacementCategory::Standard, None, None, Some(-9), true);
    let clamped = resolve_replacement_chain(
        p1,
        ReplacementDestination::Damage(3),
        &[over_prev],
        &[],
        &BTreeSet::new(),
    );
    assert_eq!(clamped.final_destination, ReplacementDestination::Damage(0));
    record("s10:cr616_damage_order_and_clamp");

    // s11: Replacement chain MAX_REPLACEMENT_CHAIN_STEPS bound trips deterministically.
    let many: Vec<_> = (0..(MAX_REPLACEMENT_CHAIN_STEPS as u64 + 5))
        .map(|i| repl_entry(i, ReplacementCategory::Standard, None, None, Some(1), false))
        .collect();
    let bounded = resolve_replacement_chain(
        p1,
        ReplacementDestination::Damage(0),
        &many,
        &[],
        &BTreeSet::new(),
    );
    assert!(bounded.step_bound_tripped);
    assert_eq!(bounded.steps.len(), MAX_REPLACEMENT_CHAIN_STEPS);
    assert_eq!(
        bounded.final_destination,
        ReplacementDestination::Damage(MAX_REPLACEMENT_CHAIN_STEPS as i32)
    );
    record("s11:replacement_step_bound");

    // s12: CR 903.9a/b commander zone-change replacement choices.
    let gy_yes = commander_zone_change_replacement(p1, ReplacementDestination::Graveyard, true);
    assert!(gy_yes.redirected_to_command_zone && gy_yes.cr_rule_ref == "CR 903.9a");
    let lib_no = commander_zone_change_replacement(p1, ReplacementDestination::Library, false);
    assert!(!lib_no.redirected_to_command_zone && lib_no.cr_rule_ref == "CR 903.9b");
    let dmg_na = commander_zone_change_replacement(p1, ReplacementDestination::Damage(4), true);
    assert!(!dmg_na.redirected_to_command_zone && dmg_na.cr_rule_ref == "none");
    record("s12:cr903_commander_redirect");

    // s13: Regression fix - high-magnitude +1/+1 vs -1/-1 counter delta in layers.rs.
    let mut big = base_creature(99, "Colossus", 0, 0);
    big.counters.insert(CounterKind::PlusOnePlusOne, u32::MAX);
    big.counters
        .insert(CounterKind::MinusOneMinusOne, u32::MAX - 5);
    let big_out = evaluate_layers(&big, &[]);
    assert_eq!((big_out.power, big_out.toughness), (5, 5));
    let mut big_neg = base_creature(98, "Wither", 0, 0);
    big_neg
        .counters
        .insert(CounterKind::PlusOnePlusOne, u32::MAX - 7);
    big_neg
        .counters
        .insert(CounterKind::MinusOneMinusOne, u32::MAX);
    let big_neg_out = evaluate_layers(&big_neg, &[]);
    assert_eq!((big_neg_out.power, big_neg_out.toughness), (-7, -7));
    record("s13:layers_u32_counter_delta");

    // s14: Stack LIFO push/pop/peek and resolution metadata.
    let mut st = Stack::new();
    st.push_with_metadata(
        spell(1, 1, "Bolt"),
        AsThoughCastMetadata {
            source_zone: Some(ZoneKind::Graveyard),
            exile_instead_of_graveyard: true,
            used_flash_override: false,
            used_any_color_mana: true,
        },
    );
    assert_eq!(
        st.item_metadata(ObjectId(1))
            .unwrap()
            .resolution_destination(),
        SpellResolutionDestination::ExileInsteadOfGraveyard
    );
    assert_eq!(resolve_nonpermanent_zone(true), ZoneKind::Exile);
    assert_eq!(resolve_nonpermanent_zone(false), ZoneKind::Graveyard);
    let (popped, meta) = st.pop_with_metadata().expect("pop");
    assert_eq!(popped.id, ObjectId(1));
    assert!(meta.unwrap().used_any_color_mana);
    assert!(st.item_metadata(ObjectId(1)).is_none());
    record("s14:stack_lifo_meta");

    // s15: Regression fix - Stack::push clears stale metadata on reused ObjectId.
    st.set_exile_instead_of_graveyard(ObjectId(77), true);
    assert!(st.exile_instead_of_graveyard(ObjectId(77)));
    st.push(spell(77, 1, "Fresh"));
    assert!(!st.exile_instead_of_graveyard(ObjectId(77)));
    assert!(st.item_metadata(ObjectId(77)).is_none());
    record("s15:stack_push_clears_stale_meta");

    // s16: Stack remove_where / remove_by_player preserve LIFO order and clean metadata.
    let mut st2 = Stack::new();
    st2.push(spell(1, 1, "A"));
    st2.push_with_metadata(
        spell(2, 2, "B"),
        AsThoughCastMetadata {
            exile_instead_of_graveyard: true,
            ..AsThoughCastMetadata::default()
        },
    );
    st2.push(spell(3, 1, "C"));
    let rem = st2.remove_by_player(p2);
    assert_eq!(rem.len(), 1);
    assert_eq!(rem[0].id, ObjectId(2));
    assert!(st2.item_metadata(ObjectId(2)).is_none());
    let order: Vec<u64> = st2.iter_top_down().map(|i| i.id.0).collect();
    assert_eq!(order, vec![3, 1]);
    record("s16:stack_remove_by_player");

    // s17: Stack find_stack_object_by_name / count / assert_stack_object_exists.
    st2.push(StackItem {
        id: ObjectId(4),
        kind: StackItemKind::TriggeredAbility {
            source: ObjectId(10),
            controller: p1,
            ability_id: AbilityId(42),
        },
    });
    assert_eq!(st2.count_stack_objects_for_controller(p1), 3);
    assert_eq!(
        st2.find_stack_object_by_name("  c ").unwrap().id,
        ObjectId(3)
    );
    assert_eq!(st2.find_stack_object_by_name("42").unwrap().id, ObjectId(4));
    assert!(st2.find_stack_object_by_name("").is_none());
    assert!(st2.assert_stack_object_exists("a", Some(p1)).found);
    assert!(!st2.assert_stack_object_exists("a", Some(p2)).found);
    assert!(!st2.assert_stack_object_exists("", None).found);
    record("s17:stack_query_assert");

    // s18: Phase ALL_IN_ORDER transitions & normal priority gates (CR 502.4 / CR 514.3).
    let mut cur = Phase::ALL_IN_ORDER[0];
    let mut turns_wrapped = 0;
    for (idx, expected) in Phase::ALL_IN_ORDER.iter().copied().enumerate() {
        assert_eq!(cur, expected);
        let expect_prio = !matches!(
            cur,
            Phase::Beginning(BeginningStep::Untap) | Phase::Ending(EndingStep::Cleanup)
        );
        assert_eq!(cur.grants_normal_priority(), expect_prio);
        let (next, wrapped) = cur.next_step();
        if idx + 1 == Phase::ALL_IN_ORDER.len() {
            assert!(wrapped);
            assert_eq!(next, Phase::ALL_IN_ORDER[0]);
            turns_wrapped += 1;
        } else {
            assert!(!wrapped);
        }
        cur = next;
    }
    assert_eq!(turns_wrapped, 1);
    record("s18:phase_12_steps");

    // s19: TurnOrder validation errors.
    assert_eq!(
        TurnOrder::new(vec![p1]),
        Err(TurnOrderError::TooFewPlayers { count: 1 })
    );
    assert_eq!(
        TurnOrder::new(vec![p1, p2, p1]),
        Err(TurnOrderError::DuplicatePlayer { player: p1 })
    );
    record("s19:turn_order_errors");

    // s20: TurnOrder APNAP rotation, elimination skip, and total elimination None.
    let mut to = TurnOrder::new(vec![p1, p2, p3]).expect("turn order");
    assert_eq!(to.active_player(), p1);
    assert_eq!(to.turn_number(), 1);
    assert_eq!(to.apnap_order(), vec![p1, p2, p3]);
    to.mark_eliminated(p2);
    assert!(to.is_eliminated(p2));
    assert_eq!(to.apnap_order(), vec![p1, p3]);
    assert_eq!(to.advance_turn(), Some(p3));
    assert_eq!(to.turn_number(), 2);
    assert_eq!(to.apnap_order(), vec![p3, p1]);
    to.mark_eliminated(p1);
    to.mark_eliminated(p3);
    assert_eq!(to.advance_turn(), None);
    assert_eq!(to.turn_number(), 2);
    record("s20:turn_order_elim");

    // s21: PriorityState action reset & consecutive pass resolution.
    let mut pr = PriorityState::new();
    let apnap = vec![p1, p2, p3];
    pr.grant_to_active(p1);
    assert_eq!(pr.pass_priority(&apnap), PriorityOutcome::NextPlayer(p2));
    assert_eq!(pr.pass_priority(&apnap), PriorityOutcome::NextPlayer(p3));
    pr.record_action();
    assert_eq!(pr.consecutive_passes(), 0);
    assert_eq!(pr.pass_priority(&apnap), PriorityOutcome::NextPlayer(p1));
    assert_eq!(pr.pass_priority(&apnap), PriorityOutcome::NextPlayer(p2));
    assert_eq!(
        pr.pass_priority(&apnap),
        PriorityOutcome::ResolveTopOrAdvanceStep
    );
    assert_eq!(pr.holder(), None);
    assert_eq!(
        pr.pass_priority(&[]),
        PriorityOutcome::ResolveTopOrAdvanceStep
    );
    record("s21:priority_pass_reset");

    // s22: ExtraTurnQueue LIFO order, cap, and player removal.
    let mut etq = ExtraTurnQueue::new();
    assert!(etq.schedule_extra_turn(p2));
    assert!(etq.schedule_extra_turn(p3));
    assert_eq!(etq.next_turn_player(p1), p3);
    assert_eq!(etq.next_turn_player(p1), p2);
    assert_eq!(etq.next_turn_player(p1), p1);
    etq.clear();
    for _ in 0..MAX_EXTRA_TURNS {
        assert!(etq.schedule_extra_turn(p2));
    }
    assert!(!etq.schedule_extra_turn(p2));
    etq.remove_player(p2);
    assert_eq!(etq.pending_count(), 0);
    record("s22:extra_turn_lifo_cap");

    // s23: TurnControlStack nested overrides, cap, EOT cleanup, elimination.
    let mut tcs = TurnControlStack::new();
    assert!(tcs.is_empty());
    assert_eq!(tcs.effective_controller(p1), p1);
    assert!(tcs.push_turn_controller(p1, p2));
    assert!(tcs.push_turn_controller(p1, p3));
    assert_eq!(tcs.effective_controller(p1), p3);
    tcs.remove_player(p3);
    assert_eq!(tcs.effective_controller(p1), p2);
    tcs.end_turn_cleanup(p1);
    assert_eq!(tcs.effective_controller(p1), p1);
    for _ in 0..MAX_TURN_CONTROLLERS {
        assert!(tcs.push_turn_controller(p1, p2));
    }
    assert!(!tcs.push_turn_controller(p1, p2));
    record("s23:turn_control_stack");

    // s24: ZoneContents push_top/pop_top/push_bottom/remove/iter_top_down & Display.
    let mut z = ZoneContents::new(ZoneId(1), ZoneKind::Library, Some(p1));
    assert_eq!(z.kind().to_string(), "library");
    z.push_top(ObjectId(1));
    z.push_top(ObjectId(2));
    z.push_bottom(ObjectId(0));
    assert_eq!(z.objects(), &[ObjectId(0), ObjectId(1), ObjectId(2)]);
    let td: Vec<u64> = z.iter_top_down().map(|o| o.0).collect();
    assert_eq!(td, vec![2, 1, 0]);
    assert_eq!(z.remove(ObjectId(1)), Some(ObjectId(1)));
    assert_eq!(z.pop_top(), Some(ObjectId(2)));
    assert_eq!(z.len(), 1);
    assert!(z.contains(ObjectId(0)));
    record("s24:zone_contents_ops");

    // s25: CR 704.5d token evaporation preserves battlefield, strips all other zones.
    let tokens: BTreeSet<ObjectId> = [ObjectId(10), ObjectId(30)].into_iter().collect();
    let mut bf = ZoneContents::new(ZoneId(2), ZoneKind::Battlefield, None);
    bf.push_top(ObjectId(10));
    bf.push_top(ObjectId(20));
    let bf_out = evaporate_tokens_in_zone(&mut bf, &tokens);
    assert!(bf_out.evaporated.is_empty());
    assert_eq!(bf_out.preserved_on_battlefield, vec![ObjectId(10)]);
    for kind in [
        ZoneKind::Library,
        ZoneKind::Hand,
        ZoneKind::Graveyard,
        ZoneKind::Stack,
        ZoneKind::Exile,
        ZoneKind::Command,
    ] {
        let mut nz = ZoneContents::new(ZoneId(3), kind, Some(p1));
        nz.push_top(ObjectId(10));
        nz.push_top(ObjectId(20));
        nz.push_top(ObjectId(30));
        let nz_out = evaporate_tokens_in_zone(&mut nz, &tokens);
        assert_eq!(nz_out.evaporated, vec![ObjectId(10), ObjectId(30)]);
        assert_eq!(nz.objects(), &[ObjectId(20)]);
    }
    record("s25:cr704_5d_evaporate");

    // s26: CR 704.5j legend rule survivor selection & error paths.
    assert_eq!(
        select_legend_rule_survivor(p1, "Hero", &[], ObjectId(1)),
        Err(ZoneSbaError::EmptyLegendGroup)
    );
    assert!(matches!(
        select_legend_rule_survivor(p1, "Hero", &[ObjectId(1), ObjectId(2)], ObjectId(9)),
        Err(ZoneSbaError::InvalidLegendSurvivor { .. })
    ));
    let leg = select_legend_rule_survivor(
        p1,
        "Hero",
        &[ObjectId(5), ObjectId(2), ObjectId(5), ObjectId(9)],
        ObjectId(5),
    )
    .expect("legend rule ok");
    assert_eq!(leg.kept_survivor, ObjectId(5));
    assert_eq!(leg.sent_to_graveyard, vec![ObjectId(2), ObjectId(9)]);
    record("s26:cr704_5j_legend");

    // s27: CR 704.5q counter annihilation overflow safety & map key cleanup.
    let ann_max = annihilate_plus_minus_counters(u32::MAX, u32::MAX);
    assert_eq!(
        (
            ann_max.remaining_plus_one,
            ann_max.remaining_minus_one,
            ann_max.annihilated_pairs
        ),
        (0, 0, u32::MAX)
    );
    let mut cmap = BTreeMap::new();
    cmap.insert(CounterKind::PlusOnePlusOne, 3);
    cmap.insert(CounterKind::MinusOneMinusOne, 5);
    let ann_map = apply_counter_annihilation(&mut cmap);
    assert_eq!(ann_map.annihilated_pairs, 3);
    assert!(!cmap.contains_key(&CounterKind::PlusOnePlusOne));
    assert_eq!(cmap.get(&CounterKind::MinusOneMinusOne), Some(&2));
    record("s27:cr704_5q_annihilate");

    // s28: AttachmentRegistry self-attach rejection & Aura vs Equipment SBA cleanup.
    let mut reg = AttachmentRegistry::new();
    assert_eq!(
        reg.attach(ObjectId(5), ObjectId(5), AttachmentKind::Aura),
        Err(AttachmentError::SelfAttachment {
            object_id: ObjectId(5)
        })
    );
    reg.attach(ObjectId(50), ObjectId(60), AttachmentKind::Aura)
        .expect("aura");
    reg.attach(ObjectId(51), ObjectId(60), AttachmentKind::Equipment)
        .expect("equip");
    reg.attach(ObjectId(52), ObjectId(61), AttachmentKind::Aura)
        .expect("aura2");
    assert_eq!(
        reg.attachments_on(ObjectId(60)),
        vec![ObjectId(50), ObjectId(51)]
    );
    assert!(reg.is_attached_to(ObjectId(50), ObjectId(60)));
    let present: BTreeSet<_> = [ObjectId(50), ObjectId(51), ObjectId(52)]
        .into_iter()
        .collect();
    let valid_hosts: BTreeSet<_> = [ObjectId(60), ObjectId(61)].into_iter().collect();
    let creatures: BTreeSet<_> = BTreeSet::new();
    let phased: BTreeSet<_> = [ObjectId(61)].into_iter().collect();
    let protected: BTreeSet<_> = [ObjectId(50)].into_iter().collect();
    let sbas =
        reg.check_illegal_attachments(&present, &valid_hosts, &creatures, &phased, &protected);
    assert_eq!(sbas.len(), 3);
    assert_eq!(sbas[0].reason, AttachmentUnattachReason::HostHasProtection);
    assert!(sbas[0].move_aura_to_graveyard);
    assert_eq!(sbas[1].reason, AttachmentUnattachReason::HostNotCreature);
    assert!(!sbas[1].move_aura_to_graveyard);
    assert_eq!(sbas[2].reason, AttachmentUnattachReason::HostPhasedOut);
    assert!(!sbas[2].move_aura_to_graveyard);
    let gy_auras = reg.apply_unattach_sbas(&sbas);
    assert_eq!(gy_auras, vec![ObjectId(50)]);
    assert!(reg.is_empty());
    record("s28:attachment_registry_sbas");

    // s29: DieRollQueue overrides clamping, sides == 0, u32::MAX, and SplitMix64 determinism.
    let mut dq1 = DieRollQueue::new(12345);
    let mut dq2 = DieRollQueue::new(12345);
    assert_eq!(dq1.roll_die(0), 1);
    assert_eq!(dq1.set_die_roll_results([0, 99, 7]), 3);
    assert_eq!(dq1.roll_d6(), 1);
    assert_eq!(dq1.roll_d6(), 6);
    assert_eq!(dq1.roll_d20(), 7);
    let _ = dq2.roll_die(u32::MAX);
    assert!(dq2.rolls_made() == 1);
    dq1.clear_overrides();
    let s_a = DieRollQueue::new(777);
    let s_b = DieRollQueue::new(777);
    assert_eq!(s_a.seed_state(), s_b.seed_state());
    let mut r_a = s_a;
    let mut r_b = s_b;
    assert_eq!(r_a.roll_d20(), r_b.roll_d20());
    record("s29:die_roll_queue");

    // s30: DieRollQueue coin flip override (0 -> false, nonzero -> true) & cap.
    let mut coin = DieRollQueue::new(42);
    assert_eq!(coin.set_die_roll_results([0, 5]), 2);
    assert!(!coin.flip_coin());
    assert!(coin.flip_coin());
    for i in 0..MAX_QUEUED_OVERRIDES {
        assert!(coin.set_die_roll_result(i as u32));
    }
    assert!(!coin.set_die_roll_result(999));
    assert_eq!(coin.queued_len(), MAX_QUEUED_OVERRIDES);
    record("s30:coin_flip_and_cap");

    // s31: ChoiceAmountQueue FIFO, clamped swapped bounds, peek, and cap.
    let mut cq = ChoiceAmountQueue::new();
    assert_eq!(cq.set_choice_amounts([10, 2]), 2);
    assert_eq!(cq.peek(), Some(10));
    assert_eq!(cq.take_choice_amount_clamped(5, 1, 0), 5);
    assert_eq!(cq.take_choice_amount_clamped(1, 5, 0), 2);
    assert_eq!(cq.take_choice_amount_or(9), 9);
    assert_eq!(cq.choices_consumed(), 2);
    for _ in 0..MAX_QUEUED_OVERRIDES {
        assert!(cq.set_choice_amount(1));
    }
    assert!(!cq.set_choice_amount(1));
    cq.clear();
    assert_eq!(cq.queued_len(), 0);
    record("s31:choice_amount_queue");

    // s32: DayNightState CR 730 flips.
    assert_eq!(DayNightState::default(), DayNightState::Neither);
    assert_eq!(DayNightState::Neither.flip(), DayNightState::Neither);
    assert_eq!(DayNightState::Day.flip(), DayNightState::Night);
    assert_eq!(DayNightState::Night.flip(), DayNightState::Day);
    record("s32:day_night_flip");

    println!("G218_1_DIGEST=0x{h:016x} SCENARIOS=32");
    assert_eq!(h, 0xc783_119c_6b0b_63bf);
}

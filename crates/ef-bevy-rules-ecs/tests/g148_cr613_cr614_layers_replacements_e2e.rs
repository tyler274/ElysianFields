#![forbid(unsafe_code)]
//! Clean-room E2E tests verifying the ECS CR 613.8 dependency-aware layer evaluator
//! and CR 614-616 replacement ordering bridge in `ef-bevy-rules-ecs`.

use std::collections::{BTreeMap, BTreeSet};

use ef_bevy_rules_ecs::layers::{evaluate_ecs_layer_plan, resolve_ecs_replacement_event};
use ef_mtg_rules::ColorIdentity;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, LayerDependencyEdge,
    OrderedReplacementEntry, PtSublayer, ReplacementCategory, ReplacementDestination,
};

#[test]
fn ecs_layer_plan_resolves_dependencies_and_breaks_cycles() {
    let base = BaseCharacteristics {
        object_id: ObjectId(42),
        name: "Test Relic".to_owned(),
        controller: PlayerId(1),
        types: vec!["Land".to_owned(), "Forest".to_owned()],
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::new(),
        power: 0,
        toughness: 0,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    let effects = vec![
        ContinuousEffect {
            id: 1,
            source: ObjectId(100),
            timestamp: 1,
            layer: Layer::Type,
            target: ObjectId(42),
            effect: EffectModification::AddType("Swamp".to_owned()),
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(101),
            timestamp: 5,
            layer: Layer::Type,
            target: ObjectId(42),
            effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
        },
        ContinuousEffect {
            id: 3,
            source: ObjectId(102),
            timestamp: 2,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(42),
            effect: EffectModification::SetBasePt {
                power: 2,
                toughness: 2,
            },
        },
        ContinuousEffect {
            id: 4,
            source: ObjectId(103),
            timestamp: 8,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(42),
            effect: EffectModification::SetBasePt {
                power: 3,
                toughness: 3,
            },
        },
    ];
    let edges = vec![
        LayerDependencyEdge {
            dependent_id: 3,
            dependency_id: 4,
            reason: "cycle a".to_owned(),
        },
        LayerDependencyEdge {
            dependent_id: 4,
            dependency_id: 3,
            reason: "cycle b".to_owned(),
        },
    ];

    let (solved, plan) = evaluate_ecs_layer_plan(&base, &effects, &edges, false);
    assert_eq!(plan.ordered_effect_ids, vec![2, 1, 3, 4]);
    assert_eq!(plan.cycle_breaks.len(), 1);
    assert_eq!(plan.cycle_breaks[0].chosen_first_id, 3);
    assert_eq!(
        solved.types,
        vec!["Land".to_owned(), "Mountain".to_owned(), "Swamp".to_owned()]
    );
    assert_eq!((solved.power, solved.toughness), (3, 3));
}

#[test]
fn ecs_replacement_bridge_enforces_priority_and_once_per_event_guard() {
    let std_add = OrderedReplacementEntry {
        effect_id: 10,
        source: ObjectId(1),
        controller: PlayerId(1),
        category: ReplacementCategory::Standard,
        applies_to: None,
        replace_with: None,
        damage_delta: Some(2),
        double_damage: false,
        cr_rule_ref: "CR 616.1".to_owned(),
        label: "+2".to_owned(),
    };
    let std_double = OrderedReplacementEntry {
        effect_id: 20,
        source: ObjectId(2),
        controller: PlayerId(2),
        category: ReplacementCategory::Standard,
        applies_to: None,
        replace_with: None,
        damage_delta: None,
        double_damage: true,
        cr_rule_ref: "CR 616.1".to_owned(),
        label: "x2".to_owned(),
    };
    let self_mod = OrderedReplacementEntry {
        effect_id: 30,
        source: ObjectId(3),
        controller: PlayerId(1),
        category: ReplacementCategory::SelfReplacement,
        applies_to: None,
        replace_with: None,
        damage_delta: Some(1),
        double_damage: false,
        cr_rule_ref: "CR 614.15".to_owned(),
        label: "self +1".to_owned(),
    };

    let outcome = resolve_ecs_replacement_event(
        PlayerId(2),
        ReplacementDestination::Damage(4),
        &[std_add.clone(), std_double.clone(), self_mod],
        &[20, 10],
        &BTreeSet::new(),
    );
    // (4 + 1) * 2 + 2 = 12
    assert_eq!(
        outcome.final_destination,
        ReplacementDestination::Damage(12)
    );
    assert_eq!(outcome.steps[0].chosen_id, 30);
    assert_eq!(outcome.steps[1].chosen_id, 20);
    assert_eq!(outcome.steps[2].chosen_id, 10);

    // Re-running with already_applied preserves CR 614.5 idempotence.
    let re_run = resolve_ecs_replacement_event(
        PlayerId(2),
        ReplacementDestination::Damage(4),
        &[std_add, std_double],
        &[20, 10],
        &BTreeSet::from([10, 20]),
    );
    assert_eq!(re_run.final_destination, ReplacementDestination::Damage(4));
    assert!(re_run.steps.is_empty());
}

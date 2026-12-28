#![forbid(unsafe_code)]
//! Clean-room E2E tests for CR 613.8 layer dependency graph sorting (with CR 613.8b
//! cycle-fallback timestamp ordering) and CR 614-616 / CR 903.9a/b replacement effect
//! ordering in `ef-mtg-rules`.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, LayerDependencyEdge,
    MAX_REPLACEMENT_CHAIN_STEPS, OrderedReplacementEntry, PtSublayer, ReplacementCategory,
    ReplacementDestination, commander_zone_change_replacement, detect_layer_dependencies,
    evaluate_layers_with_dependencies, resolve_replacement_chain,
    sort_layer_effects_with_dependencies,
};
use ef_mtg_rules::{ColorIdentity, KeywordAbility};

fn base_permanent(id: u64, name: &str, types: &[&str], pt: (i32, i32)) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(id),
        name: name.to_owned(),
        controller: PlayerId(1),
        types: types.iter().map(|s| (*s).to_owned()).collect(),
        colors: ColorIdentity::EMPTY,
        keywords: BTreeSet::from([KeywordAbility::Flying]),
        power: pt.0,
        toughness: pt.1,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

#[test]
fn layer4_subtype_grant_depends_on_set_types_regardless_of_timestamp() {
    let land = base_permanent(10, "Vault Land", &["Land", "Plains"], (0, 0));
    let eff_add_swamp = ContinuousEffect {
        id: 1,
        source: ObjectId(20),
        timestamp: 1, // older timestamp
        layer: Layer::Type,
        target: ObjectId(10),
        effect: EffectModification::AddType("Swamp".to_owned()),
    };
    let eff_set_mountain = ContinuousEffect {
        id: 2,
        source: ObjectId(30),
        timestamp: 5, // newer timestamp
        layer: Layer::Type,
        target: ObjectId(10),
        effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
    };

    let edges = detect_layer_dependencies(&[eff_add_swamp.clone(), eff_set_mountain.clone()]);
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].dependent_id, 1);
    assert_eq!(edges[0].dependency_id, 2);

    let (eff, plan) =
        evaluate_layers_with_dependencies(&land, &[eff_add_swamp, eff_set_mountain], &[], false);
    assert_eq!(plan.ordered_effect_ids, vec![2, 1]);
    assert!(plan.cycle_breaks.is_empty());
    assert_eq!(
        eff.types,
        vec!["Land".to_owned(), "Mountain".to_owned(), "Swamp".to_owned()]
    );
}

#[test]
fn layer4_cross_source_rewrite_suppresses_stripped_source_effect() {
    // Nonbasic land-type grantor (source 20) rewritten by a different source (30).
    let target_land = base_permanent(10, "Relic Land", &["Land"], (0, 0));
    let rewrite_source = ContinuousEffect {
        id: 10,
        source: ObjectId(30),
        timestamp: 20,
        layer: Layer::Type,
        target: ObjectId(20),
        effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
    };
    let grant_swamp = ContinuousEffect {
        id: 11,
        source: ObjectId(20),
        timestamp: 5, // older timestamp, yet depends on effect 10
        layer: Layer::Type,
        target: ObjectId(10),
        effect: EffectModification::AddType("Swamp".to_owned()),
    };

    let (eff, plan) =
        evaluate_layers_with_dependencies(&target_land, &[grant_swamp, rewrite_source], &[], true);
    assert_eq!(plan.ordered_effect_ids, vec![10, 11]);
    assert_eq!(plan.skipped_effect_ids, vec![11]);
    assert_eq!(eff.types, vec!["Land".to_owned()]);
}

#[test]
fn animate_enchantment_and_remove_abilities_set_pt_follow_cr613_layers_and_timestamps() {
    let ench = base_permanent(50, "Aether Anthem", &["Enchantment"], (0, 0));
    let effects = vec![
        // Layer 4: turn enchantment into Creature
        ContinuousEffect {
            id: 1,
            source: ObjectId(60),
            timestamp: 10,
            layer: Layer::Type,
            target: ObjectId(50),
            effect: EffectModification::AddType("Creature".to_owned()),
        },
        // Layer 6: lose all abilities
        ContinuousEffect {
            id: 2,
            source: ObjectId(70),
            timestamp: 2,
            layer: Layer::Ability,
            target: ObjectId(50),
            effect: EffectModification::RemoveAllKeywords,
        },
        // Layer 6: older keyword grant waits on RemoveAllKeywords via CR 613.8a
        ContinuousEffect {
            id: 3,
            source: ObjectId(80),
            timestamp: 1,
            layer: Layer::Ability,
            target: ObjectId(50),
            effect: EffectModification::GrantKeyword(KeywordAbility::Vigilance),
        },
        // Layer 7b: older set base 1/1
        ContinuousEffect {
            id: 4,
            source: ObjectId(70),
            timestamp: 2,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(50),
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        // Layer 7b: newer set base 4/4 wins timestamp order
        ContinuousEffect {
            id: 5,
            source: ObjectId(60),
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(50),
            effect: EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        },
    ];

    let (eff, plan) = evaluate_layers_with_dependencies(&ench, &effects, &[], false);
    assert_eq!(plan.ordered_effect_ids, vec![1, 2, 3, 4, 5]);
    assert!(eff.types.contains(&"Creature".to_owned()));
    assert!(!eff.keywords.contains(&KeywordAbility::Flying));
    assert!(eff.keywords.contains(&KeywordAbility::Vigilance));
    assert_eq!((eff.power, eff.toughness), (4, 4));
}

#[test]
fn dependency_cycle_falls_back_to_oldest_timestamp_deterministically() {
    let eff_old = ContinuousEffect {
        id: 101,
        source: ObjectId(1),
        timestamp: 3,
        layer: Layer::PowerToughness(PtSublayer::SetBasePt),
        target: ObjectId(99),
        effect: EffectModification::SetBasePt {
            power: 2,
            toughness: 2,
        },
    };
    let eff_new = ContinuousEffect {
        id: 102,
        source: ObjectId(2),
        timestamp: 9,
        layer: Layer::PowerToughness(PtSublayer::SetBasePt),
        target: ObjectId(99),
        effect: EffectModification::SetBasePt {
            power: 5,
            toughness: 5,
        },
    };
    let cycle_edges = vec![
        LayerDependencyEdge {
            dependent_id: 101,
            dependency_id: 102,
            reason: "synthetic cycle edge a".to_owned(),
        },
        LayerDependencyEdge {
            dependent_id: 102,
            dependency_id: 101,
            reason: "synthetic cycle edge b".to_owned(),
        },
    ];

    let plan = sort_layer_effects_with_dependencies(&[eff_new, eff_old], &cycle_edges);
    assert_eq!(plan.ordered_effect_ids, vec![101, 102]);
    assert_eq!(plan.cycle_breaks.len(), 1);
    assert_eq!(plan.cycle_breaks[0].chosen_first_id, 101);
    assert_eq!(plan.cycle_breaks[0].cycle_effect_ids, vec![101, 102]);
}

#[test]
fn cr614_616_self_replacement_once_guard_and_affected_player_choice_order() {
    let plus_two = OrderedReplacementEntry {
        effect_id: 1,
        source: ObjectId(10),
        controller: PlayerId(1),
        category: ReplacementCategory::Standard,
        applies_to: None,
        replace_with: None,
        damage_delta: Some(2),
        double_damage: false,
        cr_rule_ref: "CR 616.1".to_owned(),
        label: "add 2 damage".to_owned(),
    };
    let double = OrderedReplacementEntry {
        effect_id: 2,
        source: ObjectId(11),
        controller: PlayerId(2),
        category: ReplacementCategory::Standard,
        applies_to: None,
        replace_with: None,
        damage_delta: None,
        double_damage: true,
        cr_rule_ref: "CR 616.1".to_owned(),
        label: "double damage".to_owned(),
    };
    let self_rep = OrderedReplacementEntry {
        effect_id: 9,
        source: ObjectId(12),
        controller: PlayerId(1),
        category: ReplacementCategory::SelfReplacement,
        applies_to: None,
        replace_with: None,
        damage_delta: Some(1),
        double_damage: false,
        cr_rule_ref: "CR 614.15".to_owned(),
        label: "self-replacement +1".to_owned(),
    };

    // Order A: self (+1 -> 4), then affected player chooses +2 (-> 6), then double (-> 12).
    let out_add_first = resolve_replacement_chain(
        PlayerId(3),
        ReplacementDestination::Damage(3),
        &[plus_two.clone(), double.clone(), self_rep.clone()],
        &[1, 2],
        &BTreeSet::new(),
    );
    assert_eq!(
        out_add_first.final_destination,
        ReplacementDestination::Damage(12)
    );
    assert_eq!(out_add_first.steps[0].chosen_id, 9);
    assert_eq!(out_add_first.steps[1].chosen_id, 1);
    assert_eq!(out_add_first.steps[2].chosen_id, 2);
    assert!(!out_add_first.step_bound_tripped);

    // Order B: self (+1 -> 4), then affected player chooses double (-> 8), then +2 (-> 10).
    let out_double_first = resolve_replacement_chain(
        PlayerId(3),
        ReplacementDestination::Damage(3),
        &[plus_two.clone(), double.clone(), self_rep],
        &[2, 1],
        &BTreeSet::new(),
    );
    assert_eq!(
        out_double_first.final_destination,
        ReplacementDestination::Damage(10)
    );

    // CR 614.5: effect IDs already applied to the same event cannot apply again.
    let pre_applied = BTreeSet::from([2]);
    let guarded = resolve_replacement_chain(
        PlayerId(3),
        ReplacementDestination::Damage(3),
        &[plus_two, double],
        &[2, 1],
        &pre_applied,
    );
    assert_eq!(guarded.final_destination, ReplacementDestination::Damage(5));
    assert_eq!(guarded.steps.len(), 1);
    assert_eq!(guarded.steps[0].chosen_id, 1);
}

#[test]
fn cr903_9a_b_commander_redirects_and_step_bound_guard() {
    let gy_redirect =
        commander_zone_change_replacement(PlayerId(1), ReplacementDestination::Graveyard, true);
    assert!(gy_redirect.redirected_to_command_zone);
    assert_eq!(
        gy_redirect.final_destination,
        ReplacementDestination::CommandZone
    );
    assert_eq!(gy_redirect.cr_rule_ref, "CR 903.9a");

    let exile_decline =
        commander_zone_change_replacement(PlayerId(1), ReplacementDestination::Exile, false);
    assert!(!exile_decline.redirected_to_command_zone);
    assert_eq!(
        exile_decline.final_destination,
        ReplacementDestination::Exile
    );
    assert_eq!(exile_decline.cr_rule_ref, "CR 903.9a");

    let hand_redirect =
        commander_zone_change_replacement(PlayerId(2), ReplacementDestination::Hand, true);
    assert!(hand_redirect.redirected_to_command_zone);
    assert_eq!(hand_redirect.cr_rule_ref, "CR 903.9b");

    let lib_redirect =
        commander_zone_change_replacement(PlayerId(2), ReplacementDestination::Library, true);
    assert!(lib_redirect.redirected_to_command_zone);
    assert_eq!(lib_redirect.cr_rule_ref, "CR 903.9b");

    let bf_ineligible =
        commander_zone_change_replacement(PlayerId(2), ReplacementDestination::Battlefield, true);
    assert!(!bf_ineligible.redirected_to_command_zone);
    assert_eq!(bf_ineligible.cr_rule_ref, "none");

    // Step bound caps excessive chained replacements cleanly.
    let many: Vec<OrderedReplacementEntry> = (0..(MAX_REPLACEMENT_CHAIN_STEPS as u64 + 6))
        .map(|id| OrderedReplacementEntry {
            effect_id: id,
            source: ObjectId(100 + id),
            controller: PlayerId(1),
            category: ReplacementCategory::Standard,
            applies_to: None,
            replace_with: None,
            damage_delta: Some(1),
            double_damage: false,
            cr_rule_ref: "CR 614".to_owned(),
            label: format!("rep {id}"),
        })
        .collect();
    let bounded = resolve_replacement_chain(
        PlayerId(1),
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
}

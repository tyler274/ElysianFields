#![forbid(unsafe_code)]
//! Multi-player Commander E2E tests verifying CR 613.8 layer dependency sorting,
//! CR 613.8b cycle fallback, source-suppression (*Blood Moon*/*Urborg*, *Humility*),
//! CR 614-616 replacement effect ordering, and CR 903.9a/b commander zone-change routing
//! integrated through `CommanderRulesBridge`.

use std::collections::BTreeSet;

use ef_commander_rules_bridge::{
    CombatKeyword, CommandZoneDecision, CommanderRulesBridge, LayerDependencyEdge,
    OrderedReplacementEntry, PermanentRecord, ReplacementCategory, ReplacementDestination,
};
use ef_mtg_mechanics::HostKind;
use ef_mtg_rules::layers::{ContinuousEffect, EffectModification, Layer, PtSublayer};
use ef_mtg_rules::{KeywordAbility, ObjectId, PlayerId, TapState, ZoneKind};

fn four_player_bridge() -> CommanderRulesBridge {
    CommanderRulesBridge::new(vec![
        (PlayerId(1), "Alice".to_owned()),
        (PlayerId(2), "Bob".to_owned()),
        (PlayerId(3), "Carol".to_owned()),
        (PlayerId(4), "Dave".to_owned()),
    ])
    .expect("4p bridge initializes")
}

fn add_perm(
    bridge: &mut CommanderRulesBridge,
    owner: PlayerId,
    name: &str,
    kind: HostKind,
    pt: (i32, i32),
    is_commander: bool,
    keywords: &[CombatKeyword],
) -> ObjectId {
    let id = bridge.alloc_object_id();
    let _ = bridge.add_permanent(PermanentRecord {
        object_id: id,
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        base_power: pt.0,
        base_toughness: pt.1,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander,
        keywords: keywords.iter().copied().collect(),
    });
    id
}

#[test]
fn bridge_cr613_blood_moon_urborg_and_cycle_fallback() {
    let mut bridge = four_player_bridge();
    let land = add_perm(
        &mut bridge,
        PlayerId(1),
        "Relic Land",
        HostKind::Land,
        (0, 0),
        false,
        &[],
    );
    let urborg = add_perm(
        &mut bridge,
        PlayerId(2),
        "Tomb Land",
        HostKind::Land,
        (0, 0),
        false,
        &[],
    );
    let blood_moon = add_perm(
        &mut bridge,
        PlayerId(3),
        "Red Moon",
        HostKind::Other,
        (0, 0),
        false,
        &[],
    );

    // Older Tomb Land subtype grant depends on newer Red Moon SetTypes rewriting Tomb Land.
    let grant_swamp = ContinuousEffect {
        id: 1,
        source: urborg,
        timestamp: 2,
        layer: Layer::Type,
        target: land,
        effect: EffectModification::AddType("Swamp".to_owned()),
    };
    let rewrite_urborg = ContinuousEffect {
        id: 2,
        source: blood_moon,
        timestamp: 10,
        layer: Layer::Type,
        target: urborg,
        effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
    };

    let (eff, plan) = bridge
        .evaluate_permanent_layers_cr613(land, &[grant_swamp, rewrite_urborg], &[], true)
        .expect("layer eval succeeds");
    assert_eq!(plan.ordered_effect_ids, vec![2, 1]);
    assert_eq!(plan.skipped_effect_ids, vec![1]);
    assert_eq!(eff.types, vec!["Land".to_owned()]);

    // Same-target SetTypes + AddType orders SetTypes first regardless of timestamp.
    let eff_add = ContinuousEffect {
        id: 10,
        source: blood_moon,
        timestamp: 1,
        layer: Layer::Type,
        target: land,
        effect: EffectModification::AddType("Swamp".to_owned()),
    };
    let eff_set = ContinuousEffect {
        id: 11,
        source: urborg,
        timestamp: 5,
        layer: Layer::Type,
        target: land,
        effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
    };
    let (eff_same, plan_same) = bridge
        .evaluate_permanent_layers_cr613(land, &[eff_add, eff_set], &[], false)
        .expect("same-target layer eval");
    assert_eq!(plan_same.ordered_effect_ids, vec![11, 10]);
    assert_eq!(
        eff_same.types,
        vec!["Land".to_owned(), "Mountain".to_owned(), "Swamp".to_owned()]
    );

    // CR 613.8b cycle fallback selects oldest (timestamp, id) deterministically.
    let e_a = ContinuousEffect {
        id: 50,
        source: blood_moon,
        timestamp: 4,
        layer: Layer::PowerToughness(PtSublayer::SetBasePt),
        target: land,
        effect: EffectModification::SetBasePt {
            power: 2,
            toughness: 2,
        },
    };
    let e_b = ContinuousEffect {
        id: 51,
        source: urborg,
        timestamp: 9,
        layer: Layer::PowerToughness(PtSublayer::SetBasePt),
        target: land,
        effect: EffectModification::SetBasePt {
            power: 4,
            toughness: 4,
        },
    };
    let cycle_plan = CommanderRulesBridge::sort_layer_effects_cr613(
        &[e_b, e_a],
        &[
            LayerDependencyEdge {
                dependent_id: 50,
                dependency_id: 51,
                reason: "cycle a".to_owned(),
            },
            LayerDependencyEdge {
                dependent_id: 51,
                dependency_id: 50,
                reason: "cycle b".to_owned(),
            },
        ],
    );
    assert_eq!(cycle_plan.ordered_effect_ids, vec![50, 51]);
    assert_eq!(cycle_plan.cycle_breaks.len(), 1);
    assert_eq!(cycle_plan.cycle_breaks[0].chosen_first_id, 50);
}

#[test]
fn bridge_cr613_humility_source_suppression_in_layer6_and_7() {
    let mut bridge = four_player_bridge();
    let target_crea = add_perm(
        &mut bridge,
        PlayerId(1),
        "Vanguard Knight",
        HostKind::Creature,
        (3, 3),
        false,
        &[CombatKeyword::Flying],
    );
    let lord = add_perm(
        &mut bridge,
        PlayerId(1),
        "Keyword Lord",
        HostKind::Creature,
        (2, 2),
        false,
        &[],
    );
    let humility = add_perm(
        &mut bridge,
        PlayerId(2),
        "Humble Field",
        HostKind::Other,
        (0, 0),
        false,
        &[],
    );

    let effects = vec![
        ContinuousEffect {
            id: 1,
            source: humility,
            timestamp: 10,
            layer: Layer::Ability,
            target: lord,
            effect: EffectModification::RemoveAllKeywords,
        },
        ContinuousEffect {
            id: 2,
            source: humility,
            timestamp: 10,
            layer: Layer::Ability,
            target: target_crea,
            effect: EffectModification::RemoveAllKeywords,
        },
        // Stripped lord's older keyword grant depends on Humble Field removing lord's abilities.
        ContinuousEffect {
            id: 3,
            source: lord,
            timestamp: 1,
            layer: Layer::Ability,
            target: target_crea,
            effect: EffectModification::GrantKeyword(KeywordAbility::Vigilance),
        },
        ContinuousEffect {
            id: 4,
            source: humility,
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: target_crea,
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
    ];

    let (eff, plan) = bridge
        .evaluate_permanent_layers_cr613(target_crea, &effects, &[], true)
        .expect("humility eval");
    assert!(plan.skipped_effect_ids.contains(&3));
    assert!(eff.keywords.is_empty());
    assert_eq!((eff.power, eff.toughness), (1, 1));
}

#[test]
fn bridge_cr614_616_replacement_ordering_and_cr903_9a_b_commander_routing() {
    let mut bridge = four_player_bridge();
    let cmdr = add_perm(
        &mut bridge,
        PlayerId(1),
        "Star Marshal",
        HostKind::Creature,
        (4, 4),
        true,
        &[],
    );

    // Self-replacement (CR 614.15) runs first; affected player orders Standard effects (CR 616.1).
    let candidates = vec![
        OrderedReplacementEntry {
            effect_id: 1,
            source: cmdr,
            controller: PlayerId(2),
            category: ReplacementCategory::Standard,
            applies_to: None,
            replace_with: None,
            damage_delta: Some(2),
            double_damage: false,
            cr_rule_ref: "CR 616.1".to_owned(),
            label: "+2 damage".to_owned(),
        },
        OrderedReplacementEntry {
            effect_id: 2,
            source: cmdr,
            controller: PlayerId(3),
            category: ReplacementCategory::Standard,
            applies_to: None,
            replace_with: None,
            damage_delta: None,
            double_damage: true,
            cr_rule_ref: "CR 616.1".to_owned(),
            label: "double damage".to_owned(),
        },
        OrderedReplacementEntry {
            effect_id: 3,
            source: cmdr,
            controller: PlayerId(1),
            category: ReplacementCategory::SelfReplacement,
            applies_to: None,
            replace_with: None,
            damage_delta: Some(1),
            double_damage: false,
            cr_rule_ref: "CR 614.15".to_owned(),
            label: "self +1".to_owned(),
        },
    ];
    let out = bridge.resolve_replacement_chain_cr614_616(
        PlayerId(4),
        ReplacementDestination::Damage(3),
        &candidates,
        &[2, 1],
        &BTreeSet::new(),
    );
    // (3 + 1) * 2 + 2 = 10
    assert_eq!(out.final_destination, ReplacementDestination::Damage(10));
    assert_eq!(out.steps[0].chosen_id, 3);
    assert_eq!(out.steps[1].chosen_id, 2);
    assert_eq!(out.steps[2].chosen_id, 1);

    // Once-per-event guard (CR 614.5).
    let guarded = bridge.resolve_replacement_chain_cr614_616(
        PlayerId(4),
        ReplacementDestination::Damage(3),
        &candidates,
        &[2, 1],
        &BTreeSet::from([2]),
    );
    // (3 + 1) + 2 = 6 (effect 2 skipped)
    assert_eq!(guarded.final_destination, ReplacementDestination::Damage(6));
    assert_eq!(guarded.steps.len(), 2);

    // CR 903.9a (graveyard/exile) and CR 903.9b (hand/library) routing checks.
    for (zone, expected_ref) in [
        (ZoneKind::Graveyard, "CR 903.9a"),
        (ZoneKind::Exile, "CR 903.9a"),
        (ZoneKind::Hand, "CR 903.9b"),
        (ZoneKind::Library, "CR 903.9b"),
    ] {
        let accept = bridge
            .evaluate_commander_zone_replacement(cmdr, zone, true)
            .expect("commander eligible");
        assert!(accept.redirected_to_command_zone);
        assert_eq!(accept.cr_rule_ref, expected_ref);

        let decline = bridge
            .evaluate_commander_zone_replacement(cmdr, zone, false)
            .expect("commander eligible");
        assert!(!decline.redirected_to_command_zone);
        assert_eq!(decline.cr_rule_ref, expected_ref);
    }

    // Live bridge move_permanent_to_zone + resolve_command_zone_choice uses the same SSOT.
    let prompt = bridge
        .move_permanent_to_zone(cmdr, ZoneKind::Library)
        .expect("library move prompts CR 903.9b");
    let final_zone = bridge
        .resolve_command_zone_choice(prompt.choice_id, CommandZoneDecision::MoveToCommandZone)
        .expect("resolve choice");
    assert_eq!(final_zone, ZoneKind::Command);
    assert!(bridge.players[&PlayerId(1)].command_zone.contains(&cmdr));
    assert!(!bridge.players[&PlayerId(1)].library.contains(&cmdr));
}

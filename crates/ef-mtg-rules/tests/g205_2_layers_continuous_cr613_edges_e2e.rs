//! Wave G205.2 clean-room CR 613 / 611 / 612 / 614 / 616 Layers & Continuous Effects audit suite.
//!
//! Exercises 32 deterministic scenarios across 4 clusters:
//! 1. CR 613.1/613.4 seven-layer ordering, sublayers 7a-7d, counter placement before 7d SwitchPt,
//!    timestamps, and deterministic ID tie-breaking.
//! 2. CR 613.8a/b dependency topological sorting, cycle-loop timestamp fallback, Blood Moon /
//!    Urborg / Dryad / Painter's Servant, Humility / Opalescence, and source stripping.
//! 3. Layer 6/7 ordered traces, Protection (DEBT), Hexproof, Shroud, Ward vs uncounterable,
//!    Indestructible removal matrix, and Urza's Saga under Blood Moon.
//! 4. CR 614-616 replacement chain ordering, CR 613.8b per-layer cycle fallback fix (preserving
//!    acyclic dependencies in other layers), once-per-event guard, CR 903.9a/b Commander redirects,
//!    and planeswalker damage redirection.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::KeywordAbility;
use ef_mtg_rules::g157_layers_flashback_sagas::{
    LayerDependencyEdge as LegacyLayerEdge,
    evaluate_layers_with_dependencies as legacy_eval_layers, is_layer_7b_set_pt,
};
use ef_mtg_rules::g158_morph_mutate_classes_split::{
    DebtVerdict, HexproofFilter, ProtectionDomain, WardOutcome,
};
use ef_mtg_rules::g172_vehicles_time_layers_split::{
    blood_moon_effect, dryad_all_basic_types_effects, evaluate_layer4_layer5,
    painters_servant_effect, urborg_swamp_effect,
};
use ef_mtg_rules::g176_targets_layers67_protection_planeswalker::{
    CombatRedirectOutcome, IndestructibleRemovalKind, IndestructibleVerdict, SagaBloodMoonVerdict,
    ShroudVerdict, apply_layer7c_counters, apply_layer7d_switch, check_hexproof_wave_u,
    check_protection_debt_wave_u, check_ward_wave_u, evaluate_indestructible_removal,
    evaluate_saga_under_blood_moon, evaluate_wave_u_layers67, redirect_combat_damage_to_pw,
    shroud_blocks_targeting,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, LayerDependencyEdge,
    MAX_REPLACEMENT_CHAIN_STEPS, OrderedReplacementEntry, PtSublayer, ReplacementCategory,
    ReplacementDestination, commander_zone_change_replacement, detect_layer_dependencies,
    evaluate_layers, evaluate_layers_with_dependencies, resolve_replacement_chain,
    sort_layer_effects_with_dependencies,
};
use ef_mtg_rules::mana::{Color, ColorIdentity};
use ef_mtg_rules::state::CounterKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn base_creature(id: u64, ctrl: u32, p: i32, t: i32, types: &[&str]) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(id),
        name: "Base".to_owned(),
        controller: PlayerId(ctrl),
        types: types.iter().map(|s| (*s).to_owned()).collect(),
        colors: ColorIdentity::from_color(Color::Green),
        keywords: BTreeSet::new(),
        power: p,
        toughness: t,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

fn eff(
    id: u64,
    source: u64,
    target: u64,
    timestamp: u64,
    layer: Layer,
    effect: EffectModification,
) -> ContinuousEffect {
    ContinuousEffect {
        id,
        source: ObjectId(source),
        timestamp,
        layer,
        target: ObjectId(target),
        effect,
    }
}

fn rep_dmg(
    id: u64,
    cat: ReplacementCategory,
    delta: Option<i32>,
    double: bool,
) -> OrderedReplacementEntry {
    OrderedReplacementEntry {
        effect_id: id,
        source: ObjectId(id),
        controller: PlayerId(1),
        category: cat,
        applies_to: None,
        replace_with: None,
        damage_delta: delta,
        double_damage: double,
        cr_rule_ref: "CR 616.1".to_owned(),
        label: format!("rep_{id}"),
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: CR 613.1/613.4 Seven Layers & Timestamps
// ---------------------------------------------------------------------------

fn ly01_full_layers_1_through_7d_evaluation_order() -> String {
    let mut base = base_creature(1, 1, 2, 2, &["Creature", "Bear"]);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 2);
    let effects = vec![
        eff(
            8,
            10,
            1,
            1,
            Layer::PowerToughness(PtSublayer::SwitchPt),
            EffectModification::SwitchPt,
        ),
        eff(
            7,
            10,
            1,
            2,
            Layer::PowerToughness(PtSublayer::ModifyPt),
            EffectModification::ModifyPt {
                power_delta: 3,
                toughness_delta: 0,
            },
        ),
        eff(
            6,
            10,
            1,
            3,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        ),
        eff(
            5,
            10,
            1,
            4,
            Layer::PowerToughness(PtSublayer::CharacteristicDefining),
            EffectModification::SetCharacteristicDefiningPt {
                power: 5,
                toughness: 5,
            },
        ),
        eff(
            4,
            10,
            1,
            5,
            Layer::Ability,
            EffectModification::GrantKeyword(KeywordAbility::Flying),
        ),
        eff(
            3,
            10,
            1,
            6,
            Layer::Color,
            EffectModification::SetColors(ColorIdentity::from_color(Color::Blue)),
        ),
        eff(
            2,
            10,
            1,
            7,
            Layer::Type,
            EffectModification::AddType("Wizard".to_owned()),
        ),
        eff(
            1,
            10,
            1,
            8,
            Layer::Control,
            EffectModification::ChangeController(PlayerId(2)),
        ),
        eff(
            0,
            10,
            1,
            9,
            Layer::Copy,
            EffectModification::CopyFrom {
                name: "Clone".to_owned(),
                types: vec!["Creature".to_owned()],
                colors: ColorIdentity::from_color(Color::Red),
                keywords: BTreeSet::new(),
                power: 9,
                toughness: 9,
            },
        ),
    ];
    let out = evaluate_layers(&base, &effects);
    assert_eq!(out.name, "Clone");
    assert_eq!(out.controller, PlayerId(2));
    assert_eq!(out.types, vec!["Creature", "Wizard"]);
    assert_eq!(out.colors, ColorIdentity::from_color(Color::Blue));
    assert!(out.keywords.contains(&KeywordAbility::Flying));
    // 7a(5/5) -> 7b(1/1) -> 7c(+3/+0 => 4/1) -> +2/+2 counters (6/3) -> 7d switch (3/6).
    assert_eq!((out.power, out.toughness), (3, 6));
    assert_eq!(out.applied_effect_ids, vec![0, 1, 2, 3, 4, 5, 6, 7, 8]);
    "c613:layers_1_7d".to_owned()
}

fn ly02_humility_vs_opalescence_timestamp_order_in_layer_7b() -> String {
    let base = base_creature(1, 1, 4, 4, &["Enchantment", "Creature"]);
    // Humility older (t=1) sets 1/1, Opalescence newer (t=2) sets 4/4 -> 4/4.
    let e_hum_old = vec![
        eff(
            1,
            10,
            1,
            1,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        ),
        eff(
            2,
            11,
            1,
            2,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        ),
    ];
    let out1 = evaluate_layers(&base, &e_hum_old);
    assert_eq!((out1.power, out1.toughness), (4, 4));
    // Opalescence older (t=1), Humility newer (t=2) -> 1/1.
    let e_opa_old = vec![
        eff(
            1,
            10,
            1,
            2,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        ),
        eff(
            2,
            11,
            1,
            1,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 4,
                toughness: 4,
            },
        ),
    ];
    let out2 = evaluate_layers(&base, &e_opa_old);
    assert_eq!((out2.power, out2.toughness), (1, 1));
    "c613:hum_opa".to_owned()
}

fn ly03_same_timestamp_tie_breaks_by_effect_id() -> String {
    let base = base_creature(1, 1, 2, 2, &["Creature"]);
    let effects = vec![
        eff(
            20,
            10,
            1,
            5,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 7,
                toughness: 7,
            },
        ),
        eff(
            10,
            11,
            1,
            5,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        ),
    ];
    let out = evaluate_layers(&base, &effects);
    assert_eq!((out.power, out.toughness), (7, 7));
    assert_eq!(out.applied_effect_ids, vec![10, 20]);
    "c613:tie_id".to_owned()
}

fn ly04_effects_targeting_other_objects_are_ignored() -> String {
    let base = base_creature(1, 1, 2, 3, &["Creature"]);
    let effects = vec![eff(
        1,
        10,
        2,
        1,
        Layer::PowerToughness(PtSublayer::SetBasePt),
        EffectModification::SetBasePt {
            power: 9,
            toughness: 9,
        },
    )];
    let out = evaluate_layers(&base, &effects);
    assert_eq!((out.power, out.toughness), (2, 3));
    assert!(out.applied_effect_ids.is_empty());
    "c613:other_tgt".to_owned()
}

fn ly05_counters_survive_layer_7b_and_combine_with_minus_counters() -> String {
    let mut base = base_creature(1, 1, 4, 4, &["Creature"]);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 3);
    let _ = base.counters.insert(CounterKind::MinusOneMinusOne, 1);
    let effects = vec![eff(
        1,
        10,
        1,
        1,
        Layer::PowerToughness(PtSublayer::SetBasePt),
        EffectModification::SetBasePt {
            power: 1,
            toughness: 1,
        },
    )];
    let out = evaluate_layers(&base, &effects);
    // 7b sets 1/1; net +2/+2 counters => 3/3.
    assert_eq!((out.power, out.toughness), (3, 3));
    "c613:cnt_7b".to_owned()
}

fn ly06_text_tag_and_color_add_compose_in_order() -> String {
    let base = base_creature(1, 1, 2, 2, &["Creature"]);
    let effects = vec![
        eff(
            1,
            10,
            1,
            1,
            Layer::Text,
            EffectModification::AddTextTag("hack_blue".to_owned()),
        ),
        eff(
            2,
            11,
            1,
            2,
            Layer::Color,
            EffectModification::AddColor(Color::Red),
        ),
    ];
    let out = evaluate_layers(&base, &effects);
    assert_eq!(out.text_tags, vec!["hack_blue"]);
    assert!(out.colors.contains(Color::Green));
    assert!(out.colors.contains(Color::Red));
    "c612:txt_col".to_owned()
}

fn ly07_remove_type_and_add_type_do_not_duplicate() -> String {
    let base = base_creature(1, 1, 2, 2, &["Creature", "Elf"]);
    let effects = vec![
        eff(
            1,
            10,
            1,
            1,
            Layer::Type,
            EffectModification::AddType("Elf".to_owned()),
        ),
        eff(
            2,
            11,
            1,
            2,
            Layer::Type,
            EffectModification::RemoveType("Elf".to_owned()),
        ),
        eff(
            3,
            12,
            1,
            3,
            Layer::Type,
            EffectModification::AddType("Warrior".to_owned()),
        ),
    ];
    let out = evaluate_layers(&base, &effects);
    assert_eq!(out.types, vec!["Creature", "Warrior"]);
    "c613:types".to_owned()
}

fn ly08_layer7b_helper_identifies_only_set_base_pt() -> String {
    assert!(is_layer_7b_set_pt(Layer::PowerToughness(
        PtSublayer::SetBasePt
    )));
    assert!(!is_layer_7b_set_pt(Layer::PowerToughness(
        PtSublayer::ModifyPt
    )));
    assert!(!is_layer_7b_set_pt(Layer::PowerToughness(
        PtSublayer::SwitchPt
    )));
    assert!(!is_layer_7b_set_pt(Layer::Ability));
    "c613:is_7b".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: CR 613.8a/b Dependencies, Cycle Breaking & Source Stripping
// ---------------------------------------------------------------------------

fn ly09_blood_moon_overrides_urborg_via_dependency_and_stripping() -> String {
    let island = base_creature(3, 1, 0, 0, &["Land", "Island"]);
    // Urborg (source=2, older t=1) adds Swamp; Blood Moon (source=1, newer t=2) sets Land Mountain.
    let effects = vec![
        urborg_swamp_effect(10, ObjectId(2), ObjectId(3), 1),
        blood_moon_effect(20, ObjectId(1), ObjectId(2), 2),
        blood_moon_effect(21, ObjectId(1), ObjectId(3), 2),
    ];
    let (out, plan) = evaluate_layers_with_dependencies(&island, &effects, &[], true);
    assert!(plan.skipped_effect_ids.contains(&10));
    assert_eq!(out.types, vec!["Land", "Mountain"]);
    "c613:bm_urborg".to_owned()
}

fn ly10_dryad_and_blood_moon_same_target_dependency_adds_all_basics() -> String {
    let nonbasic = base_creature(3, 1, 0, 0, &["Land"]);
    let mut effects = dryad_all_basic_types_effects(10, ObjectId(2), ObjectId(3), 1);
    effects.push(blood_moon_effect(99, ObjectId(1), ObjectId(3), 2));
    // Without stripping Dryad (creature enchantment), Dryad depends on Blood Moon SetTypes!
    let (out, plan) = evaluate_layer4_layer5(&nonbasic, &effects, &[]);
    assert!(!plan.dependency_edges.is_empty());
    assert_eq!(
        out.types,
        vec!["Land", "Mountain", "Plains", "Island", "Swamp", "Forest"]
    );
    "c613:dryad_bm".to_owned()
}

fn ly11_painters_servant_adds_color_in_layer_5() -> String {
    let base = base_creature(5, 1, 2, 2, &["Creature"]);
    let effects = vec![painters_servant_effect(
        1,
        ObjectId(9),
        ObjectId(5),
        1,
        Color::Blue,
    )];
    let (out, _) = evaluate_layer4_layer5(&base, &effects, &[]);
    assert!(out.colors.contains(Color::Green));
    assert!(out.colors.contains(Color::Blue));
    "c613:painter".to_owned()
}

fn ly12_layer6_remove_all_keywords_precedes_later_keyword_grant_via_dependency() -> String {
    let mut base = base_creature(1, 1, 2, 2, &["Creature"]);
    let _ = base.keywords.insert(KeywordAbility::Trample);
    let effects = vec![
        eff(
            1,
            10,
            1,
            1,
            Layer::Ability,
            EffectModification::GrantKeyword(KeywordAbility::Flying),
        ),
        eff(
            2,
            11,
            1,
            2,
            Layer::Ability,
            EffectModification::RemoveAllKeywords,
        ),
    ];
    let (out, plan) = evaluate_layers_with_dependencies(&base, &effects, &[], false);
    assert!(!plan.dependency_edges.is_empty());
    // GrantKeyword depends on RemoveAllKeywords -> wipe runs first, Flying granted after!
    assert_eq!(out.keywords, BTreeSet::from([KeywordAbility::Flying]));
    assert_eq!(out.applied_effect_ids, vec![2, 1]);
    "c613:l6_dep".to_owned()
}

fn ly13_cr613_8b_two_node_cycle_breaks_by_oldest_timestamp() -> String {
    let effects = vec![
        eff(
            1,
            10,
            1,
            5,
            Layer::Type,
            EffectModification::AddType("A".to_owned()),
        ),
        eff(
            2,
            11,
            1,
            2,
            Layer::Type,
            EffectModification::AddType("B".to_owned()),
        ),
    ];
    let edges = vec![
        LayerDependencyEdge {
            dependent_id: 1,
            dependency_id: 2,
            reason: "cycle a->b".to_owned(),
        },
        LayerDependencyEdge {
            dependent_id: 2,
            dependency_id: 1,
            reason: "cycle b->a".to_owned(),
        },
    ];
    let plan = sort_layer_effects_with_dependencies(&effects, &edges);
    assert_eq!(plan.cycle_breaks.len(), 1);
    assert_eq!(plan.cycle_breaks[0].chosen_first_id, 2);
    assert_eq!(plan.ordered_effect_ids, vec![2, 1]);
    "c613:cycle_2".to_owned()
}

fn ly14_cr613_8b_three_node_cycle_breaks_deterministically() -> String {
    let effects = vec![
        eff(
            1,
            10,
            1,
            3,
            Layer::Color,
            EffectModification::AddColor(Color::White),
        ),
        eff(
            2,
            11,
            1,
            1,
            Layer::Color,
            EffectModification::AddColor(Color::Blue),
        ),
        eff(
            3,
            12,
            1,
            2,
            Layer::Color,
            EffectModification::AddColor(Color::Black),
        ),
    ];
    let edges = vec![
        LayerDependencyEdge {
            dependent_id: 1,
            dependency_id: 2,
            reason: "1->2".to_owned(),
        },
        LayerDependencyEdge {
            dependent_id: 2,
            dependency_id: 3,
            reason: "2->3".to_owned(),
        },
        LayerDependencyEdge {
            dependent_id: 3,
            dependency_id: 1,
            reason: "3->1".to_owned(),
        },
    ];
    let plan = sort_layer_effects_with_dependencies(&effects, &edges);
    assert_eq!(plan.cycle_breaks.len(), 1);
    assert_eq!(plan.cycle_breaks[0].chosen_first_id, 2);
    "c613:cycle_3".to_owned()
}

fn ly15_legacy_g157_dependency_sort_and_cycle_fallback() -> String {
    let base = base_creature(1, 1, 2, 2, &["Creature"]);
    let effects = vec![
        eff(
            1,
            10,
            1,
            1,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 5,
                toughness: 5,
            },
        ),
        eff(
            2,
            11,
            1,
            2,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        ),
    ];
    let dep = legacy_eval_layers(
        &base,
        &effects,
        &[LegacyLayerEdge {
            prerequisite_id: 2,
            dependent_id: 1,
        }],
    );
    assert!(!dep.cycle_detected_fallback_timestamp);
    assert_eq!(
        (dep.characteristics.power, dep.characteristics.toughness),
        (5, 5)
    );

    let cyc = legacy_eval_layers(
        &base,
        &effects,
        &[
            LegacyLayerEdge {
                prerequisite_id: 1,
                dependent_id: 2,
            },
            LegacyLayerEdge {
                prerequisite_id: 2,
                dependent_id: 1,
            },
        ],
    );
    assert!(cyc.cycle_detected_fallback_timestamp);
    assert_eq!(
        (cyc.characteristics.power, cyc.characteristics.toughness),
        (1, 1)
    );
    "c613:g157_dep".to_owned()
}

fn ly16_detect_layer_dependencies_ignores_cross_layer_pairs() -> String {
    let effects = vec![
        eff(
            1,
            10,
            1,
            1,
            Layer::Ability,
            EffectModification::RemoveAllKeywords,
        ),
        eff(
            2,
            11,
            1,
            2,
            Layer::Type,
            EffectModification::AddType("Artifact".to_owned()),
        ),
    ];
    assert!(detect_layer_dependencies(&effects).is_empty());
    "c613:no_cross".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: Layer 6/7 Traces, Protection/Hexproof/Shroud/Ward/Indestructible
// ---------------------------------------------------------------------------

fn ly17_layer6_layer7_trace_buckets_all_sublayers() -> String {
    let base = base_creature(1, 1, 2, 2, &["Creature"]);
    let effects = vec![
        eff(
            1,
            10,
            1,
            1,
            Layer::Ability,
            EffectModification::GrantKeyword(KeywordAbility::Haste),
        ),
        eff(
            2,
            10,
            1,
            2,
            Layer::PowerToughness(PtSublayer::CharacteristicDefining),
            EffectModification::SetCharacteristicDefiningPt {
                power: 4,
                toughness: 4,
            },
        ),
        eff(
            3,
            10,
            1,
            3,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 3,
                toughness: 1,
            },
        ),
        eff(
            4,
            10,
            1,
            4,
            Layer::PowerToughness(PtSublayer::ModifyPt),
            EffectModification::ModifyPt {
                power_delta: 0,
                toughness_delta: 2,
            },
        ),
        eff(
            5,
            10,
            1,
            5,
            Layer::PowerToughness(PtSublayer::SwitchPt),
            EffectModification::SwitchPt,
        ),
    ];
    let trace = evaluate_wave_u_layers67(&base, &effects, &[], false);
    assert_eq!(trace.layer6_ids, vec![1]);
    assert_eq!(trace.layer7a_ids, vec![2]);
    assert_eq!(trace.layer7b_ids, vec![3]);
    assert_eq!(trace.layer7c_ids, vec![4]);
    assert_eq!(trace.layer7d_ids, vec![5]);
    assert_eq!((trace.effective.power, trace.effective.toughness), (3, 3));
    "c613:trace_67".to_owned()
}

fn ly18_layer7c_counters_and_layer7d_switch_helpers() -> String {
    let after_c = apply_layer7c_counters((1, 4), 3, 1);
    assert_eq!(after_c, (3, 6));
    assert_eq!(apply_layer7d_switch(after_c), (6, 3));
    "c613:7cd_help".to_owned()
}

fn ly19_protection_debt_blocks_damage_enchant_block_target() -> String {
    for (domain, expected) in [
        (ProtectionDomain::Damage, DebtVerdict::DamagePrevented),
        (
            ProtectionDomain::EnchantOrEquip,
            DebtVerdict::AttachmentDetached,
        ),
        (ProtectionDomain::Block, DebtVerdict::IllegalBlock),
        (ProtectionDomain::Target, DebtVerdict::IllegalTarget),
    ] {
        assert_eq!(check_protection_debt_wave_u(true, domain), expected);
        assert_eq!(
            check_protection_debt_wave_u(false, domain),
            DebtVerdict::Allowed
        );
    }
    "c702:debt".to_owned()
}

fn ly20_hexproof_from_color_allows_controller_blocks_matching_opponent() -> String {
    let filter = HexproofFilter::Color(Color::Black);
    assert!(!check_hexproof_wave_u(
        &filter,
        false,
        ColorIdentity::from_color(Color::Black),
        &[]
    ));
    assert!(check_hexproof_wave_u(
        &filter,
        true,
        ColorIdentity::from_color(Color::Black),
        &[]
    ));
    assert!(!check_hexproof_wave_u(
        &filter,
        true,
        ColorIdentity::from_color(Color::Red),
        &[]
    ));
    "c702:hexproof".to_owned()
}

fn ly21_shroud_blocks_all_targeting() -> String {
    assert_eq!(
        shroud_blocks_targeting(true),
        ShroudVerdict::BlockedByShroud
    );
    assert_eq!(shroud_blocks_targeting(false), ShroudVerdict::Allowed);
    "c702:shroud".to_owned()
}

fn ly22_ward_paid_unpaid_and_uncounterable() -> String {
    assert_eq!(check_ward_wave_u(true, false), WardOutcome::ResolvedPaid);
    assert_eq!(
        check_ward_wave_u(false, false),
        WardOutcome::CounteredUnpaid
    );
    assert_eq!(
        check_ward_wave_u(false, true),
        WardOutcome::BypassedUncounterable
    );
    "c702:ward".to_owned()
}

fn ly23_indestructible_removal_matrix_cr702_12() -> String {
    assert_eq!(
        evaluate_indestructible_removal(true, IndestructibleRemovalKind::Destroy),
        IndestructibleVerdict::Survives
    );
    assert_eq!(
        evaluate_indestructible_removal(true, IndestructibleRemovalKind::LethalDamage),
        IndestructibleVerdict::Survives
    );
    assert_eq!(
        evaluate_indestructible_removal(true, IndestructibleRemovalKind::Exile),
        IndestructibleVerdict::LeavesBattlefield
    );
    assert_eq!(
        evaluate_indestructible_removal(true, IndestructibleRemovalKind::Sacrifice),
        IndestructibleVerdict::LeavesBattlefield
    );
    assert_eq!(
        evaluate_indestructible_removal(true, IndestructibleRemovalKind::MinusToughnessToZero),
        IndestructibleVerdict::LeavesBattlefield
    );
    "c702:ind_mat".to_owned()
}

fn ly24_urzas_saga_sacrificed_under_blood_moon() -> String {
    assert_eq!(
        evaluate_saga_under_blood_moon(true, true, true),
        SagaBloodMoonVerdict::SacrificedZeroFinalChapter
    );
    assert_eq!(
        evaluate_saga_under_blood_moon(true, true, false),
        SagaBloodMoonVerdict::RemainsOnBattlefield
    );
    assert_eq!(
        evaluate_saga_under_blood_moon(false, true, true),
        SagaBloodMoonVerdict::RemainsOnBattlefield
    );
    "c714:saga_bm".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: CR 614-616 Replacement Chain, Per-Layer Cycle Fix & Redirects
// ---------------------------------------------------------------------------

fn ly25_g157_cycle_in_color_layer_preserves_other_layer_dependency_fix() -> String {
    let base = base_creature(1, 1, 2, 2, &["Creature"]);
    let effects = vec![
        // Layer::Color has a cycle between 10 <-> 20 (breaks by timestamp: 10 then 20 => Blue).
        eff(
            10,
            5,
            1,
            1,
            Layer::Color,
            EffectModification::SetColors(ColorIdentity::from_color(Color::Red)),
        ),
        eff(
            20,
            6,
            1,
            2,
            Layer::Color,
            EffectModification::SetColors(ColorIdentity::from_color(Color::Blue)),
        ),
        // Layer 7b has an acyclic dependency: 1 (older) depends on 2 (newer) => 5/5 wins!
        eff(
            1,
            7,
            1,
            3,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 5,
                toughness: 5,
            },
        ),
        eff(
            2,
            8,
            1,
            4,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        ),
    ];
    let out = legacy_eval_layers(
        &base,
        &effects,
        &[
            LegacyLayerEdge {
                prerequisite_id: 10,
                dependent_id: 20,
            },
            LegacyLayerEdge {
                prerequisite_id: 20,
                dependent_id: 10,
            },
            LegacyLayerEdge {
                prerequisite_id: 2,
                dependent_id: 1,
            },
        ],
    );
    assert!(out.cycle_detected_fallback_timestamp);
    assert_eq!(
        out.characteristics.colors,
        ColorIdentity::from_color(Color::Blue)
    );
    assert_eq!(
        (out.characteristics.power, out.characteristics.toughness),
        (5, 5)
    );
    "fix:per_layer_cyc".to_owned()
}

fn ly26_cr616_1_affected_player_choice_order_add_vs_double() -> String {
    let cands = vec![
        rep_dmg(1, ReplacementCategory::Standard, Some(2), false),
        rep_dmg(2, ReplacementCategory::Standard, None, true),
    ];
    let add_first = resolve_replacement_chain(
        PlayerId(2),
        ReplacementDestination::Damage(3),
        &cands,
        &[1, 2],
        &BTreeSet::new(),
    );
    assert_eq!(
        add_first.final_destination,
        ReplacementDestination::Damage(10)
    );

    let double_first = resolve_replacement_chain(
        PlayerId(2),
        ReplacementDestination::Damage(3),
        &cands,
        &[2, 1],
        &BTreeSet::new(),
    );
    assert_eq!(
        double_first.final_destination,
        ReplacementDestination::Damage(8)
    );
    "c616:add_vs_dbl".to_owned()
}

fn ly27_cr614_15_category_priority_order() -> String {
    let cands = vec![
        rep_dmg(40, ReplacementCategory::Standard, Some(1), false),
        rep_dmg(20, ReplacementCategory::ControlOrCopy, Some(1), false),
        rep_dmg(10, ReplacementCategory::SelfReplacement, Some(1), false),
        rep_dmg(30, ReplacementCategory::CommanderZoneChange, Some(1), false),
    ];
    let out = resolve_replacement_chain(
        PlayerId(1),
        ReplacementDestination::Damage(1),
        &cands,
        &[40, 30, 20, 10],
        &BTreeSet::new(),
    );
    let order: Vec<u64> = out.steps.iter().map(|s| s.chosen_id).collect();
    assert_eq!(order, vec![10, 20, 30, 40]);
    assert_eq!(out.final_destination, ReplacementDestination::Damage(5));
    "c614:cat_order".to_owned()
}

fn ly28_cr614_5_once_per_event_guard() -> String {
    let cands = vec![rep_dmg(1, ReplacementCategory::Standard, None, true)];
    let already = BTreeSet::from([1]);
    let out = resolve_replacement_chain(
        PlayerId(1),
        ReplacementDestination::Damage(4),
        &cands,
        &[],
        &already,
    );
    assert_eq!(out.final_destination, ReplacementDestination::Damage(4));
    assert!(out.steps.is_empty());
    "c614:once".to_owned()
}

fn ly29_cr903_9ab_commander_zone_change_redirects() -> String {
    let gy =
        commander_zone_change_replacement(PlayerId(1), ReplacementDestination::Graveyard, true);
    assert_eq!(gy.final_destination, ReplacementDestination::CommandZone);
    assert_eq!(gy.cr_rule_ref, "CR 903.9a");

    let lib = commander_zone_change_replacement(PlayerId(1), ReplacementDestination::Library, true);
    assert_eq!(lib.final_destination, ReplacementDestination::CommandZone);
    assert_eq!(lib.cr_rule_ref, "CR 903.9b");

    let decline =
        commander_zone_change_replacement(PlayerId(1), ReplacementDestination::Exile, false);
    assert_eq!(decline.final_destination, ReplacementDestination::Exile);
    assert!(!decline.redirected_to_command_zone);
    "c903:redir".to_owned()
}

fn ly30_replacement_chain_step_bound_trips_safely() -> String {
    let cands: Vec<OrderedReplacementEntry> = (1..=(MAX_REPLACEMENT_CHAIN_STEPS as u64 + 5))
        .map(|id| rep_dmg(id, ReplacementCategory::Standard, Some(1), false))
        .collect();
    let out = resolve_replacement_chain(
        PlayerId(1),
        ReplacementDestination::Damage(1),
        &cands,
        &[],
        &BTreeSet::new(),
    );
    assert!(out.step_bound_tripped);
    assert_eq!(out.steps.len(), MAX_REPLACEMENT_CHAIN_STEPS);
    "c614:bounded".to_owned()
}

fn ly31_combat_damage_redirect_to_planeswalker() -> String {
    assert_eq!(
        redirect_combat_damage_to_pw(5, 3, true),
        CombatRedirectOutcome::RedirectedToPlaneswalker {
            pw_damage: 3,
            player_damage: 2,
        }
    );
    assert_eq!(
        redirect_combat_damage_to_pw(5, 3, false),
        CombatRedirectOutcome::DealtToPlayer { player_damage: 5 }
    );
    assert_eq!(
        redirect_combat_damage_to_pw(5, 0, true),
        CombatRedirectOutcome::DealtToPlayer { player_damage: 5 }
    );
    "c510:pw_redir".to_owned()
}

fn ly32_humility_strips_creature_source_effect_in_layer_7c() -> String {
    let base = base_creature(1, 1, 2, 2, &["Creature"]);
    let effects = vec![
        eff(
            1,
            99,
            1,
            1,
            Layer::Ability,
            EffectModification::RemoveAllKeywords,
        ),
        eff(
            2,
            1,
            1,
            2,
            Layer::PowerToughness(PtSublayer::ModifyPt),
            EffectModification::ModifyPt {
                power_delta: 4,
                toughness_delta: 4,
            },
        ),
    ];
    let (out, plan) = evaluate_layers_with_dependencies(&base, &effects, &[], true);
    assert_eq!(plan.skipped_effect_ids, vec![2]);
    assert_eq!((out.power, out.toughness), (2, 2));
    "c613:hum_strip".to_owned()
}

#[test]
fn wave_g205_2_layers_continuous_cr613_edges_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        ("ly01", ly01_full_layers_1_through_7d_evaluation_order),
        (
            "ly02",
            ly02_humility_vs_opalescence_timestamp_order_in_layer_7b,
        ),
        ("ly03", ly03_same_timestamp_tie_breaks_by_effect_id),
        ("ly04", ly04_effects_targeting_other_objects_are_ignored),
        (
            "ly05",
            ly05_counters_survive_layer_7b_and_combine_with_minus_counters,
        ),
        ("ly06", ly06_text_tag_and_color_add_compose_in_order),
        ("ly07", ly07_remove_type_and_add_type_do_not_duplicate),
        ("ly08", ly08_layer7b_helper_identifies_only_set_base_pt),
        (
            "ly09",
            ly09_blood_moon_overrides_urborg_via_dependency_and_stripping,
        ),
        (
            "ly10",
            ly10_dryad_and_blood_moon_same_target_dependency_adds_all_basics,
        ),
        ("ly11", ly11_painters_servant_adds_color_in_layer_5),
        (
            "ly12",
            ly12_layer6_remove_all_keywords_precedes_later_keyword_grant_via_dependency,
        ),
        (
            "ly13",
            ly13_cr613_8b_two_node_cycle_breaks_by_oldest_timestamp,
        ),
        (
            "ly14",
            ly14_cr613_8b_three_node_cycle_breaks_deterministically,
        ),
        ("ly15", ly15_legacy_g157_dependency_sort_and_cycle_fallback),
        (
            "ly16",
            ly16_detect_layer_dependencies_ignores_cross_layer_pairs,
        ),
        ("ly17", ly17_layer6_layer7_trace_buckets_all_sublayers),
        ("ly18", ly18_layer7c_counters_and_layer7d_switch_helpers),
        (
            "ly19",
            ly19_protection_debt_blocks_damage_enchant_block_target,
        ),
        (
            "ly20",
            ly20_hexproof_from_color_allows_controller_blocks_matching_opponent,
        ),
        ("ly21", ly21_shroud_blocks_all_targeting),
        ("ly22", ly22_ward_paid_unpaid_and_uncounterable),
        ("ly23", ly23_indestructible_removal_matrix_cr702_12),
        ("ly24", ly24_urzas_saga_sacrificed_under_blood_moon),
        (
            "ly25",
            ly25_g157_cycle_in_color_layer_preserves_other_layer_dependency_fix,
        ),
        (
            "ly26",
            ly26_cr616_1_affected_player_choice_order_add_vs_double,
        ),
        ("ly27", ly27_cr614_15_category_priority_order),
        ("ly28", ly28_cr614_5_once_per_event_guard),
        ("ly29", ly29_cr903_9ab_commander_zone_change_redirects),
        ("ly30", ly30_replacement_chain_step_bound_trips_safely),
        ("ly31", ly31_combat_damage_redirect_to_planeswalker),
        (
            "ly32",
            ly32_humility_strips_creature_source_effect_in_layer_7c,
        ),
    ];

    let fold = |hash: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *hash ^= u64::from(b);
            *hash = hash.wrapping_mul(FNV_PRIME);
        }
    };

    let mut digest = FNV_OFFSET;
    for &(label, run) in scenarios {
        let token = run();
        assert!(!token.is_empty(), "empty token for {label}");
        fold(&mut digest, label.as_bytes());
        fold(&mut digest, b":");
        fold(&mut digest, token.as_bytes());
        fold(&mut digest, b";");
    }
    assert_eq!(scenarios.len(), 32);
    assert_ne!(digest, FNV_OFFSET);
}

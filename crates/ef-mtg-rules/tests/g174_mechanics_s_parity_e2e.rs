//! Wave G174.2 (`Wave S`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Replacement & Prevention Effects Ordering / Self-Replacement / Damage Doublers (CR 614-616)
//! 2. Copy Effects & Layer 1 / Mutate-on-Clone / Transform-Copy / Legend Bypass (CR 707, 712)
//! 3. Mana Abilities, Spend Tracking, Convoke/Delve/Improvise, Phyrexian/Snow (CR 605, 106, 107)
//! 4. Multiplayer Range, Extra Turns LIFO, Control-Change Cleanup & Phasing (CR 800.4a, 500.7, 801)

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::combat::KeywordAbility;
use ef_mtg_rules::g159_mutate_copy_mana_combat::{
    CopiableObject, CopyException, MergedPermanent, MutateComponent,
};
use ef_mtg_rules::g161_planeswalkers_triggers_mana_crew::{
    ManaPersistence, ManaSpendRestriction, SpellCategory,
};
use ef_mtg_rules::g162_battles_storm_evasion_turns::{
    ExtraTurnScheduler, PreventionShieldLedger, ShieldTarget,
};
use ef_mtg_rules::g174_replacement_copy_mana_multiplayer::{
    AlternateCostPayment, CloneLegendVerdict, DamageModifierEffect, DamageModifierError,
    DamageModifierKind, ManaAbilityCandidateKind, ManaAbilityTimingVerdict, PermanentControlRecord,
    RangeDirection, TrackedManaPool, TrackedSpellCost, WaveSManaPaymentError,
    apply_shielded_replaced_damage, check_mana_ability_cr605, cleanup_player_leave_cr800_4a,
    clone_of_clone_preserves_chain, copy_merged_permanent, copy_transforming_dfc,
    evaluate_clone_legend_rule, legal_attack_defenders, phased_out_blocks_action,
    resolve_damage_replacements_cr616, resolve_mana_ability_under_split_second,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::mana::{Color, ColorIdentity, ManaUnit};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn eff(id: u64, kind: DamageModifierKind, is_self: bool, label: &str) -> DamageModifierEffect {
    DamageModifierEffect {
        id,
        kind,
        is_self_replacement: is_self,
        label: label.to_owned(),
    }
}

fn copiable(name: &str, types: &[&str], p: i32, t: i32, legendary: bool) -> CopiableObject {
    CopiableObject {
        name: name.to_owned(),
        types: types.iter().map(|s| (*s).to_owned()).collect(),
        colors: ColorIdentity::from_color(Color::Blue),
        keywords: BTreeSet::new(),
        power: p,
        toughness: t,
        is_legendary: legendary,
        is_token: false,
    }
}

// ---------------------------------------------------------------------------
// Pillar 1: Replacement & Prevention Effects Ordering (CR 614, 615, 616)
// ---------------------------------------------------------------------------

fn s01_add_then_double_vs_double_then_add() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::FlatAdd(2), false, "torbran"),
        eff(2, DamageModifierKind::Multiply(2), false, "furnace"),
    ];
    let add_first = resolve_damage_replacements_cr616(3, false, &effects, &[1, 2]).unwrap();
    let double_first = resolve_damage_replacements_cr616(3, false, &effects, &[2, 1]).unwrap();
    assert_eq!(add_first.final_damage, 10);
    assert_eq!(double_first.final_damage, 8);
    format!("{}:{}", add_first.final_damage, double_first.final_damage)
}

fn s02_self_replacement_applies_first() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::Multiply(2), false, "doubler"),
        eff(2, DamageModifierKind::FlatAdd(3), true, "self_add"),
    ];
    let res = resolve_damage_replacements_cr616(2, false, &effects, &[]).unwrap();
    assert_eq!(res.applied_order, vec![2, 1]);
    assert_eq!(res.final_damage, 10);
    format!("self_first:{}", res.final_damage)
}

fn s03_self_replacement_out_of_order_rejected() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::Multiply(2), false, "doubler"),
        eff(2, DamageModifierKind::FlatAdd(1), true, "self_add"),
    ];
    let err = resolve_damage_replacements_cr616(2, false, &effects, &[1, 2]).unwrap_err();
    assert_eq!(
        err,
        DamageModifierError::SelfReplacementOutOfOrder { id: 2 }
    );
    "err:self_order".to_owned()
}

fn s04_duplicate_modifier_id_rejected() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::FlatAdd(1), false, "a"),
        eff(1, DamageModifierKind::Multiply(2), false, "b"),
    ];
    assert_eq!(
        resolve_damage_replacements_cr616(2, false, &effects, &[]).unwrap_err(),
        DamageModifierError::DuplicateModifierId { id: 1 }
    );
    "err:dup_id".to_owned()
}

fn s05_duplicate_id_in_order_rejected() -> String {
    let effects = vec![eff(1, DamageModifierKind::Multiply(2), false, "doubler")];
    assert_eq!(
        resolve_damage_replacements_cr616(2, false, &effects, &[1, 1]).unwrap_err(),
        DamageModifierError::DuplicateModifierId { id: 1 }
    );
    "err:dup_order".to_owned()
}

fn s06_missing_id_in_order_rejected() -> String {
    let effects = vec![eff(1, DamageModifierKind::FlatAdd(2), false, "add")];
    assert_eq!(
        resolve_damage_replacements_cr616(2, false, &effects, &[99]).unwrap_err(),
        DamageModifierError::MissingModifierId { id: 99 }
    );
    "err:missing_id".to_owned()
}

fn s07_fog_prevents_all_damage() -> String {
    let effects = vec![eff(1, DamageModifierKind::PreventAll, false, "fog")];
    let res = resolve_damage_replacements_cr616(7, false, &effects, &[]).unwrap();
    assert_eq!(res.final_damage, 0);
    assert_eq!(res.prevented_damage, 7);
    "fog:0".to_owned()
}

fn s08_unpreventable_ignores_fog_and_shield() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::PreventAll, false, "fog"),
        eff(2, DamageModifierKind::PreventUpTo(5), false, "healing"),
    ];
    let mut ledger = PreventionShieldLedger::new();
    ledger.add_prevention_shield(ShieldTarget::Player(PlayerId(1)), 10, true);
    let (res, shield) = apply_shielded_replaced_damage(
        6,
        true,
        &effects,
        &[],
        &mut ledger,
        ShieldTarget::Player(PlayerId(1)),
    )
    .unwrap();
    assert_eq!(res.final_damage, 6);
    assert_eq!(res.prevented_damage, 0);
    assert!(shield.is_none());
    "unpreventable:6".to_owned()
}

fn s09_partial_prevention_before_double() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::PreventUpTo(2), false, "shield"),
        eff(2, DamageModifierKind::Multiply(2), false, "doubler"),
    ];
    let res = resolve_damage_replacements_cr616(5, false, &effects, &[1, 2]).unwrap();
    assert_eq!(res.final_damage, 6);
    assert_eq!(res.prevented_damage, 2);
    format!("prev_first:{}", res.final_damage)
}

fn s10_double_before_partial_prevention() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::PreventUpTo(2), false, "shield"),
        eff(2, DamageModifierKind::Multiply(2), false, "doubler"),
    ];
    let res = resolve_damage_replacements_cr616(5, false, &effects, &[2, 1]).unwrap();
    assert_eq!(res.final_damage, 8);
    assert_eq!(res.prevented_damage, 2);
    format!("double_first:{}", res.final_damage)
}

fn s11_set_to_replaces_damage() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::SetTo(4), true, "override"),
        eff(2, DamageModifierKind::Multiply(3), false, "tripler"),
    ];
    let res = resolve_damage_replacements_cr616(1, false, &effects, &[]).unwrap();
    assert_eq!(res.final_damage, 12);
    "set_to:12".to_owned()
}

fn s12_zero_damage_skips_multiply_and_prevent() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::PreventAll, false, "fog"),
        eff(2, DamageModifierKind::Multiply(2), false, "doubler"),
    ];
    let res = resolve_damage_replacements_cr616(4, false, &effects, &[1, 2]).unwrap();
    assert_eq!(res.final_damage, 0);
    assert_eq!(res.applied_order, vec![1]);
    "zero_skip:1".to_owned()
}

fn s13_multiple_doublers_stack_multiplicatively() -> String {
    let effects = vec![
        eff(1, DamageModifierKind::Multiply(2), false, "d1"),
        eff(2, DamageModifierKind::Multiply(3), false, "d2"),
    ];
    let res = resolve_damage_replacements_cr616(2, false, &effects, &[1, 2]).unwrap();
    assert_eq!(res.final_damage, 12);
    "stack_mult:12".to_owned()
}

fn s14_shield_ledger_consumes_after_replacement() -> String {
    let effects = vec![eff(1, DamageModifierKind::Multiply(2), false, "doubler")];
    let mut ledger = PreventionShieldLedger::new();
    ledger.add_prevention_shield(ShieldTarget::Player(PlayerId(2)), 5, true);
    let (rep, sh) = apply_shielded_replaced_damage(
        4,
        false,
        &effects,
        &[],
        &mut ledger,
        ShieldTarget::Player(PlayerId(2)),
    )
    .unwrap();
    let s = sh.unwrap();
    assert_eq!(rep.final_damage, 8);
    assert_eq!(s.prevented_damage, 5);
    assert_eq!(s.final_damage, 3);
    format!("shield_after:{}", s.final_damage)
}

fn s15_redirection_shield_after_replacement() -> String {
    let mut ledger = PreventionShieldLedger::new();
    ledger.add_redirection_shield(
        ShieldTarget::Player(PlayerId(1)),
        3,
        ShieldTarget::Permanent(ObjectId(50)),
        true,
    );
    let (_rep, sh) = apply_shielded_replaced_damage(
        5,
        false,
        &[],
        &[],
        &mut ledger,
        ShieldTarget::Player(PlayerId(1)),
    )
    .unwrap();
    let s = sh.unwrap();
    assert_eq!(s.final_damage, 2);
    assert_eq!(
        s.redirected,
        vec![(ShieldTarget::Permanent(ObjectId(50)), 3)]
    );
    "redirect:2".to_owned()
}

fn s16_empty_effect_list_passthrough() -> String {
    let res = resolve_damage_replacements_cr616(9, false, &[], &[]).unwrap();
    assert_eq!(res.final_damage, 9);
    assert!(res.applied_order.is_empty());
    "passthrough:9".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Copy Effects & Layer 1 (CR 707.2, 707.9, 712.14)
// ---------------------------------------------------------------------------

fn s17_basic_clone_copies_characteristics() -> String {
    let src = copiable("Serra Angel", &["Creature", "Angel"], 4, 4, false);
    let out = clone_of_clone_preserves_chain(
        ObjectId(10),
        ObjectId(11),
        PlayerId(1),
        &src,
        &CopyException::default(),
        &CopyException::default(),
    );
    assert_eq!(out.characteristics.name, "Serra Angel");
    assert_eq!(
        (out.characteristics.power, out.characteristics.toughness),
        (4, 4)
    );
    assert_eq!(out.copied_counters, 0);
    "clone:serra".to_owned()
}

fn s18_spark_double_not_legendary_bypasses_rule() -> String {
    let src = copiable("Niv-Mizzet", &["Creature", "Dragon"], 5, 5, true);
    let exc = CopyException {
        not_legendary: true,
        ..CopyException::default()
    };
    assert_eq!(
        evaluate_clone_legend_rule(&src, &exc, true),
        CloneLegendVerdict::BothSurvive
    );
    "legend:bypass_not_legend".to_owned()
}

fn s19_sakashima_override_name_bypasses_rule() -> String {
    let src = copiable("Urza", &["Creature", "Human"], 1, 4, true);
    let exc = CopyException {
        override_name: Some("Sakashima".to_owned()),
        ..CopyException::default()
    };
    assert_eq!(
        evaluate_clone_legend_rule(&src, &exc, true),
        CloneLegendVerdict::BothSurvive
    );
    "legend:bypass_rename".to_owned()
}

fn s20_same_controller_same_name_legend_rule_applies() -> String {
    let src = copiable("Urza", &["Creature", "Human"], 1, 4, true);
    assert_eq!(
        evaluate_clone_legend_rule(&src, &CopyException::default(), true),
        CloneLegendVerdict::LegendRuleApplies {
            owner_keeps_one: true
        }
    );
    "legend:applies".to_owned()
}

fn s21_different_controllers_survive_legend_rule() -> String {
    let src = copiable("Urza", &["Creature", "Human"], 1, 4, true);
    assert_eq!(
        evaluate_clone_legend_rule(&src, &CopyException::default(), false),
        CloneLegendVerdict::BothSurvive
    );
    "legend:diff_ctrl".to_owned()
}

fn s22_clone_of_non_legendary_clone_stays_non_legendary() -> String {
    let src = copiable("Kraum", &["Creature", "Zombie"], 4, 4, true);
    let first = CopyException {
        not_legendary: true,
        ..CopyException::default()
    };
    let out = clone_of_clone_preserves_chain(
        ObjectId(20),
        ObjectId(21),
        PlayerId(1),
        &src,
        &first,
        &CopyException::default(),
    );
    assert!(!out.is_legendary);
    "chain:non_legend".to_owned()
}

fn s23_clone_of_artifact_clone_keeps_artifact_type() -> String {
    let src = copiable("Bear", &["Creature", "Bear"], 2, 2, false);
    let first = CopyException {
        add_types: vec!["Artifact".to_owned()],
        ..CopyException::default()
    };
    let out = clone_of_clone_preserves_chain(
        ObjectId(22),
        ObjectId(23),
        PlayerId(1),
        &src,
        &first,
        &CopyException::default(),
    );
    assert!(out.characteristics.types.contains(&"Artifact".to_owned()));
    "chain:artifact".to_owned()
}

fn s24_clone_of_clone_combines_second_exception_keyword() -> String {
    let src = copiable("Elf", &["Creature", "Elf"], 1, 1, false);
    let mut kw1 = BTreeSet::new();
    kw1.insert(KeywordAbility::Haste);
    let mut kw2 = BTreeSet::new();
    kw2.insert(KeywordAbility::Flying);
    let first = CopyException {
        add_keywords: kw1,
        ..CopyException::default()
    };
    let second = CopyException {
        add_keywords: kw2,
        ..CopyException::default()
    };
    let out = clone_of_clone_preserves_chain(
        ObjectId(24),
        ObjectId(25),
        PlayerId(1),
        &src,
        &first,
        &second,
    );
    assert!(
        out.characteristics
            .keywords
            .contains(&KeywordAbility::Haste)
    );
    assert!(
        out.characteristics
            .keywords
            .contains(&KeywordAbility::Flying)
    );
    "chain:kw_union".to_owned()
}

fn s25_copy_merged_permanent_uses_top_stats_and_union_keywords() -> String {
    let top = MutateComponent {
        object_id: ObjectId(30),
        name: "Illuna".to_owned(),
        power: 6,
        toughness: 6,
        subtypes: vec!["Beast".to_owned(), "Dinosaur".to_owned()],
        abilities: vec!["Flying".to_owned(), "Trample".to_owned()],
    };
    let under = MutateComponent {
        object_id: ObjectId(31),
        name: "Pollywog".to_owned(),
        power: 1,
        toughness: 3,
        subtypes: vec!["Frog".to_owned()],
        abilities: vec!["Menace".to_owned()],
    };
    let mut merged = MergedPermanent::new(top);
    merged.components.push(under);
    let out = copy_merged_permanent(
        ObjectId(32),
        PlayerId(1),
        &merged,
        ColorIdentity::from_color(Color::Green),
        &["Creature".to_owned()],
        true,
        &CopyException::default(),
    );
    assert_eq!(out.characteristics.name, "Illuna");
    assert_eq!(
        (out.characteristics.power, out.characteristics.toughness),
        (6, 6)
    );
    assert!(
        out.characteristics
            .keywords
            .contains(&KeywordAbility::Flying)
    );
    assert!(
        out.characteristics
            .keywords
            .contains(&KeywordAbility::Menace)
    );
    assert!(!out.characteristics.types.contains(&"Frog".to_owned()));
    "mutate_copy:illuna".to_owned()
}

fn s26_copy_merged_permanent_with_not_legendary() -> String {
    let top = MutateComponent {
        object_id: ObjectId(33),
        name: "Vadrok".to_owned(),
        power: 3,
        toughness: 3,
        subtypes: vec!["Elemental".to_owned()],
        abilities: vec!["Flying".to_owned()],
    };
    let merged = MergedPermanent::new(top);
    let exc = CopyException {
        not_legendary: true,
        ..CopyException::default()
    };
    let out = copy_merged_permanent(
        ObjectId(34),
        PlayerId(1),
        &merged,
        ColorIdentity::from_color(Color::Red),
        &["Creature".to_owned()],
        true,
        &exc,
    );
    assert!(!out.is_legendary);
    "mutate_copy:non_legend".to_owned()
}

fn s27_copy_tdfc_front_face() -> String {
    let front = copiable("Delver", &["Creature", "Human"], 1, 1, false);
    let back = copiable("Insectile", &["Creature", "Insect"], 3, 2, false);
    let out = copy_transforming_dfc(&front, &back, false, false);
    assert!(!out.copied_back_face);
    assert_eq!(out.characteristics.name, "Delver");
    assert!(!out.can_transform);
    "tdfc:front".to_owned()
}

fn s28_copy_tdfc_back_face_cannot_transform() -> String {
    let front = copiable("Delver", &["Creature", "Human"], 1, 1, false);
    let back = copiable("Insectile", &["Creature", "Insect"], 3, 2, false);
    let out = copy_transforming_dfc(&front, &back, true, false);
    assert!(out.copied_back_face);
    assert_eq!(out.characteristics.name, "Insectile");
    assert!(!out.can_transform);
    "tdfc:back_static".to_owned()
}

fn s29_copy_tdfc_token_can_transform() -> String {
    let front = copiable("Delver", &["Creature", "Human"], 1, 1, false);
    let back = copiable("Insectile", &["Creature", "Insect"], 3, 2, false);
    let out = copy_transforming_dfc(&front, &back, true, true);
    assert!(out.copied_back_face);
    assert!(out.can_transform);
    "tdfc:token_transforms".to_owned()
}

fn s30_copy_non_legendary_same_name_always_survives() -> String {
    let src = copiable("Runeclaw Bear", &["Creature", "Bear"], 2, 2, false);
    assert_eq!(
        evaluate_clone_legend_rule(&src, &CopyException::default(), true),
        CloneLegendVerdict::BothSurvive
    );
    "legend:non_legend_ok".to_owned()
}

fn s31_copy_same_override_name_still_triggers_legend_rule() -> String {
    let src = copiable("Urza", &["Creature", "Human"], 1, 4, true);
    let exc = CopyException {
        override_name: Some("Urza".to_owned()),
        ..CopyException::default()
    };
    assert_eq!(
        evaluate_clone_legend_rule(&src, &exc, true),
        CloneLegendVerdict::LegendRuleApplies {
            owner_keeps_one: true
        }
    );
    "legend:same_rename".to_owned()
}

fn s32_copy_never_copies_counters_damage_or_attachments() -> String {
    let src = copiable("Hydra", &["Creature", "Hydra"], 0, 0, false);
    let out = clone_of_clone_preserves_chain(
        ObjectId(35),
        ObjectId(36),
        PlayerId(2),
        &src,
        &CopyException::default(),
        &CopyException::default(),
    );
    assert_eq!(out.copied_counters, 0);
    assert_eq!(out.copied_damage, 0);
    assert_eq!(out.copied_attachments, 0);
    "copy:clean_state".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Mana Abilities, Spend Tracking & Alt Costs (CR 605, 106.6, 107.4)
// ---------------------------------------------------------------------------

fn s33_mana_ability_cr605_criteria() -> String {
    assert!(check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        false,
        false,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        true,
        false,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        false,
        true,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Triggered,
        false,
        false,
        true
    ));
    assert!(!check_mana_ability_cr605(
        ManaAbilityCandidateKind::Activated,
        false,
        false,
        false
    ));
    "cr605:verified".to_owned()
}

fn s34_mana_ability_bypasses_split_second() -> String {
    assert_eq!(
        resolve_mana_ability_under_split_second(true, true),
        ManaAbilityTimingVerdict::ResolvesImmediately
    );
    assert_eq!(
        resolve_mana_ability_under_split_second(false, true),
        ManaAbilityTimingVerdict::BlockedBySplitSecond
    );
    "split_second:mana_ok".to_owned()
}

fn s35_normal_ability_resolves_without_split_second() -> String {
    assert_eq!(
        resolve_mana_ability_under_split_second(false, false),
        ManaAbilityTimingVerdict::ResolvesImmediately
    );
    "split_second:off".to_owned()
}

fn s36_converge_tracks_distinct_colors_spent() -> String {
    let mut pool = TrackedManaPool::new();
    for c in [Color::White, Color::Blue, Color::Red] {
        pool.add_tracked(
            ManaUnit::Colored(c),
            1,
            false,
            ManaSpendRestriction::Unrestricted,
            ManaPersistence::EmptiesAtStepEnd,
        );
    }
    let (rec, life) = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::InstantOrSorcery],
                generic_required: 0,
                colored_required: &[
                    ManaUnit::Colored(Color::White),
                    ManaUnit::Colored(Color::Blue),
                    ManaUnit::Colored(Color::Red),
                ],
                snow_required: 0,
                hybrid_choices: &[],
            },
            &AlternateCostPayment::default(),
            20,
        )
        .unwrap();
    assert_eq!(rec.colors_spent.len(), 3);
    assert_eq!(rec.total_mana_spent, 3);
    assert_eq!(life, 20);
    "converge:3".to_owned()
}

fn s37_convoke_reduces_colored_and_generic() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::White),
        1,
        false,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let alt = AlternateCostPayment {
        convoke_colors: vec![Color::Green],
        convoke_generic: 2,
        ..AlternateCostPayment::default()
    };
    let (rec, _) = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::Creature],
                generic_required: 2,
                colored_required: &[
                    ManaUnit::Colored(Color::Green),
                    ManaUnit::Colored(Color::White),
                ],
                snow_required: 0,
                hybrid_choices: &[],
            },
            &alt,
            20,
        )
        .unwrap();
    assert_eq!(rec.total_mana_spent, 1);
    assert_eq!(rec.alt_generic_reduction, 2);
    "convoke:1_spent".to_owned()
}

fn s38_delve_and_improvise_stack_generic_reduction() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::Blue),
        1,
        false,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let alt = AlternateCostPayment {
        delve_exiled: 3,
        improvise_artifacts: 2,
        ..AlternateCostPayment::default()
    };
    let (rec, _) = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::Artifact],
                generic_required: 5,
                colored_required: &[ManaUnit::Colored(Color::Blue)],
                snow_required: 0,
                hybrid_choices: &[],
            },
            &alt,
            20,
        )
        .unwrap();
    assert_eq!(rec.alt_generic_reduction, 5);
    assert_eq!(rec.total_mana_spent, 1);
    "delve_improvise:5".to_owned()
}

fn s39_excess_alternative_reduction_rejected() -> String {
    let mut pool = TrackedManaPool::new();
    let alt = AlternateCostPayment {
        delve_exiled: 4,
        ..AlternateCostPayment::default()
    };
    assert_eq!(
        pool.pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[],
                generic_required: 2,
                colored_required: &[],
                snow_required: 0,
                hybrid_choices: &[],
            },
            &alt,
            20,
        )
        .unwrap_err(),
        WaveSManaPaymentError::ExcessAlternativeReduction {
            reduction: 4,
            generic_required: 2
        }
    );
    "err:excess_alt".to_owned()
}

fn s40_phyrexian_life_payment_deducts_two_per_symbol() -> String {
    let mut pool = TrackedManaPool::new();
    let alt = AlternateCostPayment {
        phyrexian_life_paid: 2,
        ..AlternateCostPayment::default()
    };
    let (_rec, life) = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::Creature],
                generic_required: 0,
                colored_required: &[],
                snow_required: 0,
                hybrid_choices: &[],
            },
            &alt,
            20,
        )
        .unwrap();
    assert_eq!(life, 16);
    "phyrexian:16".to_owned()
}

fn s41_phyrexian_insufficient_life_rejected() -> String {
    let mut pool = TrackedManaPool::new();
    let alt = AlternateCostPayment {
        phyrexian_life_paid: 2,
        ..AlternateCostPayment::default()
    };
    assert_eq!(
        pool.pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::Creature],
                generic_required: 0,
                colored_required: &[],
                snow_required: 0,
                hybrid_choices: &[],
            },
            &alt,
            3,
        )
        .unwrap_err(),
        WaveSManaPaymentError::InsufficientLife {
            required: 4,
            available: 3
        }
    );
    "err:low_life".to_owned()
}

fn s42_snow_mana_paid_and_tracked() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::Green),
        2,
        true,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let (rec, _) = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::Creature],
                generic_required: 0,
                colored_required: &[
                    ManaUnit::Colored(Color::Green),
                    ManaUnit::Colored(Color::Green),
                ],
                snow_required: 2,
                hybrid_choices: &[],
            },
            &AlternateCostPayment::default(),
            20,
        )
        .unwrap();
    assert_eq!(rec.snow_spent, 2);
    assert_eq!(pool.total_snow(), 0);
    "snow:2".to_owned()
}

fn s43_insufficient_snow_mana_rejected() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::Green),
        1,
        false,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    assert_eq!(
        pool.pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::Creature],
                generic_required: 0,
                colored_required: &[ManaUnit::Colored(Color::Green)],
                snow_required: 1,
                hybrid_choices: &[],
            },
            &AlternateCostPayment::default(),
            20,
        )
        .unwrap_err(),
        WaveSManaPaymentError::InsufficientSnow {
            required: 1,
            available: 0
        }
    );
    "err:no_snow".to_owned()
}

fn s44_restricted_mana_accepted_for_matching_spell() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::Red),
        1,
        false,
        ManaSpendRestriction::CreaturesOnly,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let (rec, _) = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::Creature],
                generic_required: 0,
                colored_required: &[ManaUnit::Colored(Color::Red)],
                snow_required: 0,
                hybrid_choices: &[],
            },
            &AlternateCostPayment::default(),
            20,
        )
        .unwrap();
    assert_eq!(rec.restricted_spent, 1);
    assert_eq!(pool.total_restricted(), 0);
    "restricted:ok".to_owned()
}

fn s45_restricted_mana_rejected_for_non_matching_spell() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::Red),
        1,
        false,
        ManaSpendRestriction::CreaturesOnly,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let res = pool.pay_spell_with_tracking(
        &TrackedSpellCost {
            spell_categories: &[SpellCategory::InstantOrSorcery],
            generic_required: 0,
            colored_required: &[ManaUnit::Colored(Color::Red)],
            snow_required: 0,
            hybrid_choices: &[],
        },
        &AlternateCostPayment::default(),
        20,
    );
    assert!(matches!(res, Err(WaveSManaPaymentError::PoolError(_))));
    "restricted:blocked".to_owned()
}

fn s46_hybrid_choice_pays_selected_color() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::Black),
        1,
        false,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let (rec, _) = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::InstantOrSorcery],
                generic_required: 0,
                colored_required: &[],
                snow_required: 0,
                hybrid_choices: &[ManaUnit::Colored(Color::Black)],
            },
            &AlternateCostPayment::default(),
            20,
        )
        .unwrap();
    assert!(rec.colors_spent.contains(&Color::Black));
    assert_eq!(rec.total_mana_spent, 1);
    "hybrid:B".to_owned()
}

fn s47_colorless_spent_tracked() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colorless,
        2,
        false,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let (rec, _) = pool
        .pay_spell_with_tracking(
            &TrackedSpellCost {
                spell_categories: &[SpellCategory::ColorlessSpell],
                generic_required: 0,
                colored_required: &[ManaUnit::Colorless, ManaUnit::Colorless],
                snow_required: 0,
                hybrid_choices: &[],
            },
            &AlternateCostPayment::default(),
            20,
        )
        .unwrap();
    assert_eq!(rec.colorless_spent, 2);
    assert!(rec.colors_spent.is_empty());
    "colorless:2".to_owned()
}

fn s48_failed_payment_leaves_pool_intact() -> String {
    let mut pool = TrackedManaPool::new();
    pool.add_tracked(
        ManaUnit::Colored(Color::Blue),
        1,
        true,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    let err = pool.pay_spell_with_tracking(
        &TrackedSpellCost {
            spell_categories: &[SpellCategory::InstantOrSorcery],
            generic_required: 0,
            colored_required: &[ManaUnit::Colored(Color::White)],
            snow_required: 0,
            hybrid_choices: &[],
        },
        &AlternateCostPayment::default(),
        20,
    );
    assert!(err.is_err());
    assert_eq!(pool.inner.total(), 1);
    assert_eq!(pool.total_snow(), 1);
    "atomic:intact".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Multiplayer Range, Cleanup & Phasing (CR 800.4a, 500.7, 801)
// ---------------------------------------------------------------------------

fn s49_attack_left_selects_next_seat() -> String {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    assert_eq!(
        legal_attack_defenders(PlayerId(1), &seats, RangeDirection::AttackLeft),
        vec![PlayerId(2)]
    );
    assert_eq!(
        legal_attack_defenders(PlayerId(4), &seats, RangeDirection::AttackLeft),
        vec![PlayerId(1)]
    );
    "range:left".to_owned()
}

fn s50_attack_right_selects_prev_seat() -> String {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    assert_eq!(
        legal_attack_defenders(PlayerId(1), &seats, RangeDirection::AttackRight),
        vec![PlayerId(4)]
    );
    assert_eq!(
        legal_attack_defenders(PlayerId(3), &seats, RangeDirection::AttackRight),
        vec![PlayerId(2)]
    );
    "range:right".to_owned()
}

fn s51_free_for_all_excludes_self() -> String {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    assert_eq!(
        legal_attack_defenders(PlayerId(2), &seats, RangeDirection::FreeForAll),
        vec![PlayerId(1), PlayerId(3), PlayerId(4)]
    );
    "range:ffa".to_owned()
}

fn s52_single_or_missing_seat_has_no_defenders() -> String {
    let seats = vec![PlayerId(1)];
    assert!(legal_attack_defenders(PlayerId(1), &seats, RangeDirection::FreeForAll).is_empty());
    assert!(legal_attack_defenders(PlayerId(9), &seats, RangeDirection::AttackLeft).is_empty());
    "range:empty".to_owned()
}

fn s53_extra_turns_resolve_lifo() -> String {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut sched = ExtraTurnScheduler::new();
    assert!(sched.schedule_extra_turn(PlayerId(2)));
    assert!(sched.schedule_extra_turn(PlayerId(3)));
    let first = sched.advance_turn(&seats, 1);
    let second = sched.advance_turn(&seats, 1);
    assert_eq!(first.next_player, PlayerId(3));
    assert!(first.was_extra_turn);
    assert_eq!(second.next_player, PlayerId(2));
    assert!(second.was_extra_turn);
    "extra_lifo:3_2".to_owned()
}

fn s54_player_leave_clears_their_extra_turns() -> String {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut sched = ExtraTurnScheduler::new();
    sched.schedule_extra_turn(PlayerId(2));
    sched.schedule_extra_turn(PlayerId(3));
    let mut perms = Vec::new();
    let out = cleanup_player_leave_cr800_4a(PlayerId(3), &seats, &mut sched, &mut perms);
    assert!(out.removed_from_turn_order);
    let next = sched.advance_turn(&out.remaining_seats, 0);
    assert_eq!(next.next_player, PlayerId(2));
    "leave:extra_cleared".to_owned()
}

fn s55_player_leave_exiles_owned_permanents() -> String {
    let seats = vec![PlayerId(1), PlayerId(2)];
    let mut sched = ExtraTurnScheduler::new();
    let mut perms = vec![
        PermanentControlRecord {
            object_id: ObjectId(101),
            owner: PlayerId(2),
            controller: PlayerId(2),
            control_effects: Vec::new(),
            entered_via_stolen_cast: false,
            phased_out: false,
        },
        PermanentControlRecord {
            object_id: ObjectId(102),
            owner: PlayerId(1),
            controller: PlayerId(1),
            control_effects: Vec::new(),
            entered_via_stolen_cast: false,
            phased_out: false,
        },
    ];
    let out = cleanup_player_leave_cr800_4a(PlayerId(2), &seats, &mut sched, &mut perms);
    assert_eq!(out.exiled_owned, vec![ObjectId(101)]);
    assert_eq!(perms.len(), 1);
    assert_eq!(perms[0].object_id, ObjectId(102));
    "leave:owned_exiled".to_owned()
}

fn s56_player_leave_exiles_even_phased_out_owned() -> String {
    let seats = vec![PlayerId(1), PlayerId(2)];
    let mut sched = ExtraTurnScheduler::new();
    let mut perms = vec![PermanentControlRecord {
        object_id: ObjectId(103),
        owner: PlayerId(2),
        controller: PlayerId(2),
        control_effects: Vec::new(),
        entered_via_stolen_cast: false,
        phased_out: true,
    }];
    let out = cleanup_player_leave_cr800_4a(PlayerId(2), &seats, &mut sched, &mut perms);
    assert_eq!(out.exiled_owned, vec![ObjectId(103)]);
    assert!(perms.is_empty());
    "leave:phased_owned_exiled".to_owned()
}

fn s57_player_leave_reverts_control_to_owner() -> String {
    let seats = vec![PlayerId(1), PlayerId(2)];
    let mut sched = ExtraTurnScheduler::new();
    let mut perms = vec![PermanentControlRecord {
        object_id: ObjectId(104),
        owner: PlayerId(1),
        controller: PlayerId(2),
        control_effects: vec![(1, PlayerId(2))],
        entered_via_stolen_cast: false,
        phased_out: false,
    }];
    let out = cleanup_player_leave_cr800_4a(PlayerId(2), &seats, &mut sched, &mut perms);
    assert_eq!(out.reverted_control, vec![(ObjectId(104), PlayerId(1))]);
    assert_eq!(perms[0].controller, PlayerId(1));
    "leave:reverted_owner".to_owned()
}

fn s58_player_leave_reverts_to_previous_control_effect() -> String {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut sched = ExtraTurnScheduler::new();
    let mut perms = vec![PermanentControlRecord {
        object_id: ObjectId(105),
        owner: PlayerId(1),
        controller: PlayerId(3),
        control_effects: vec![(1, PlayerId(2)), (2, PlayerId(3))],
        entered_via_stolen_cast: false,
        phased_out: false,
    }];
    let out = cleanup_player_leave_cr800_4a(PlayerId(3), &seats, &mut sched, &mut perms);
    assert_eq!(out.reverted_control, vec![(ObjectId(105), PlayerId(2))]);
    assert_eq!(perms[0].controller, PlayerId(2));
    "leave:reverted_p2".to_owned()
}

fn s59_player_leave_exiles_stolen_cast_entry() -> String {
    let seats = vec![PlayerId(1), PlayerId(2)];
    let mut sched = ExtraTurnScheduler::new();
    let mut perms = vec![PermanentControlRecord {
        object_id: ObjectId(106),
        owner: PlayerId(1),
        controller: PlayerId(2),
        control_effects: Vec::new(),
        entered_via_stolen_cast: true,
        phased_out: false,
    }];
    let out = cleanup_player_leave_cr800_4a(PlayerId(2), &seats, &mut sched, &mut perms);
    assert_eq!(out.exiled_unrevertable, vec![ObjectId(106)]);
    assert!(perms.is_empty());
    "leave:stolen_exiled".to_owned()
}

fn s60_phased_out_blocks_targeting_and_sweeps() -> String {
    assert!(phased_out_blocks_action(true, false, false));
    assert!(phased_out_blocks_action(true, true, false));
    "phased:blocks".to_owned()
}

fn s61_phased_out_does_not_block_owner_leave() -> String {
    assert!(!phased_out_blocks_action(true, false, true));
    assert!(!phased_out_blocks_action(true, true, true));
    "phased:owner_leaves".to_owned()
}

fn s62_phased_in_never_blocks_actions() -> String {
    assert!(!phased_out_blocks_action(false, false, false));
    assert!(!phased_out_blocks_action(false, true, false));
    "phased:in_ok".to_owned()
}

fn s63_player_leave_preserves_other_seats_in_order() -> String {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut sched = ExtraTurnScheduler::new();
    let mut perms = Vec::new();
    let out = cleanup_player_leave_cr800_4a(PlayerId(2), &seats, &mut sched, &mut perms);
    assert_eq!(
        out.remaining_seats,
        vec![PlayerId(1), PlayerId(3), PlayerId(4)]
    );
    "leave:seat_order".to_owned()
}

fn s64_player_leave_strips_departing_middle_control_effect() -> String {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut sched = ExtraTurnScheduler::new();
    let mut perms = vec![PermanentControlRecord {
        object_id: ObjectId(107),
        owner: PlayerId(1),
        controller: PlayerId(3),
        control_effects: vec![(1, PlayerId(2)), (2, PlayerId(3))],
        entered_via_stolen_cast: false,
        phased_out: false,
    }];
    let _ = cleanup_player_leave_cr800_4a(PlayerId(2), &seats, &mut sched, &mut perms);
    assert_eq!(perms[0].controller, PlayerId(3));
    assert_eq!(perms[0].control_effects, vec![(2, PlayerId(3))]);
    "leave:mid_stripped".to_owned()
}

#[test]
fn wave_s_64_scenarios_deterministic_parity() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        (
            "s01_add_then_double_vs_double_then_add",
            s01_add_then_double_vs_double_then_add,
        ),
        (
            "s02_self_replacement_applies_first",
            s02_self_replacement_applies_first,
        ),
        (
            "s03_self_replacement_out_of_order_rejected",
            s03_self_replacement_out_of_order_rejected,
        ),
        (
            "s04_duplicate_modifier_id_rejected",
            s04_duplicate_modifier_id_rejected,
        ),
        (
            "s05_duplicate_id_in_order_rejected",
            s05_duplicate_id_in_order_rejected,
        ),
        (
            "s06_missing_id_in_order_rejected",
            s06_missing_id_in_order_rejected,
        ),
        ("s07_fog_prevents_all_damage", s07_fog_prevents_all_damage),
        (
            "s08_unpreventable_ignores_fog_and_shield",
            s08_unpreventable_ignores_fog_and_shield,
        ),
        (
            "s09_partial_prevention_before_double",
            s09_partial_prevention_before_double,
        ),
        (
            "s10_double_before_partial_prevention",
            s10_double_before_partial_prevention,
        ),
        ("s11_set_to_replaces_damage", s11_set_to_replaces_damage),
        (
            "s12_zero_damage_skips_multiply_and_prevent",
            s12_zero_damage_skips_multiply_and_prevent,
        ),
        (
            "s13_multiple_doublers_stack_multiplicatively",
            s13_multiple_doublers_stack_multiplicatively,
        ),
        (
            "s14_shield_ledger_consumes_after_replacement",
            s14_shield_ledger_consumes_after_replacement,
        ),
        (
            "s15_redirection_shield_after_replacement",
            s15_redirection_shield_after_replacement,
        ),
        (
            "s16_empty_effect_list_passthrough",
            s16_empty_effect_list_passthrough,
        ),
        (
            "s17_basic_clone_copies_characteristics",
            s17_basic_clone_copies_characteristics,
        ),
        (
            "s18_spark_double_not_legendary_bypasses_rule",
            s18_spark_double_not_legendary_bypasses_rule,
        ),
        (
            "s19_sakashima_override_name_bypasses_rule",
            s19_sakashima_override_name_bypasses_rule,
        ),
        (
            "s20_same_controller_same_name_legend_rule_applies",
            s20_same_controller_same_name_legend_rule_applies,
        ),
        (
            "s21_different_controllers_survive_legend_rule",
            s21_different_controllers_survive_legend_rule,
        ),
        (
            "s22_clone_of_non_legendary_clone_stays_non_legendary",
            s22_clone_of_non_legendary_clone_stays_non_legendary,
        ),
        (
            "s23_clone_of_artifact_clone_keeps_artifact_type",
            s23_clone_of_artifact_clone_keeps_artifact_type,
        ),
        (
            "s24_clone_of_clone_combines_second_exception_keyword",
            s24_clone_of_clone_combines_second_exception_keyword,
        ),
        (
            "s25_copy_merged_permanent_uses_top_stats_and_union_keywords",
            s25_copy_merged_permanent_uses_top_stats_and_union_keywords,
        ),
        (
            "s26_copy_merged_permanent_with_not_legendary",
            s26_copy_merged_permanent_with_not_legendary,
        ),
        ("s27_copy_tdfc_front_face", s27_copy_tdfc_front_face),
        (
            "s28_copy_tdfc_back_face_cannot_transform",
            s28_copy_tdfc_back_face_cannot_transform,
        ),
        (
            "s29_copy_tdfc_token_can_transform",
            s29_copy_tdfc_token_can_transform,
        ),
        (
            "s30_copy_non_legendary_same_name_always_survives",
            s30_copy_non_legendary_same_name_always_survives,
        ),
        (
            "s31_copy_same_override_name_still_triggers_legend_rule",
            s31_copy_same_override_name_still_triggers_legend_rule,
        ),
        (
            "s32_copy_never_copies_counters_damage_or_attachments",
            s32_copy_never_copies_counters_damage_or_attachments,
        ),
        (
            "s33_mana_ability_cr605_criteria",
            s33_mana_ability_cr605_criteria,
        ),
        (
            "s34_mana_ability_bypasses_split_second",
            s34_mana_ability_bypasses_split_second,
        ),
        (
            "s35_normal_ability_resolves_without_split_second",
            s35_normal_ability_resolves_without_split_second,
        ),
        (
            "s36_converge_tracks_distinct_colors_spent",
            s36_converge_tracks_distinct_colors_spent,
        ),
        (
            "s37_convoke_reduces_colored_and_generic",
            s37_convoke_reduces_colored_and_generic,
        ),
        (
            "s38_delve_and_improvise_stack_generic_reduction",
            s38_delve_and_improvise_stack_generic_reduction,
        ),
        (
            "s39_excess_alternative_reduction_rejected",
            s39_excess_alternative_reduction_rejected,
        ),
        (
            "s40_phyrexian_life_payment_deducts_two_per_symbol",
            s40_phyrexian_life_payment_deducts_two_per_symbol,
        ),
        (
            "s41_phyrexian_insufficient_life_rejected",
            s41_phyrexian_insufficient_life_rejected,
        ),
        (
            "s42_snow_mana_paid_and_tracked",
            s42_snow_mana_paid_and_tracked,
        ),
        (
            "s43_insufficient_snow_mana_rejected",
            s43_insufficient_snow_mana_rejected,
        ),
        (
            "s44_restricted_mana_accepted_for_matching_spell",
            s44_restricted_mana_accepted_for_matching_spell,
        ),
        (
            "s45_restricted_mana_rejected_for_non_matching_spell",
            s45_restricted_mana_rejected_for_non_matching_spell,
        ),
        (
            "s46_hybrid_choice_pays_selected_color",
            s46_hybrid_choice_pays_selected_color,
        ),
        ("s47_colorless_spent_tracked", s47_colorless_spent_tracked),
        (
            "s48_failed_payment_leaves_pool_intact",
            s48_failed_payment_leaves_pool_intact,
        ),
        (
            "s49_attack_left_selects_next_seat",
            s49_attack_left_selects_next_seat,
        ),
        (
            "s50_attack_right_selects_prev_seat",
            s50_attack_right_selects_prev_seat,
        ),
        (
            "s51_free_for_all_excludes_self",
            s51_free_for_all_excludes_self,
        ),
        (
            "s52_single_or_missing_seat_has_no_defenders",
            s52_single_or_missing_seat_has_no_defenders,
        ),
        ("s53_extra_turns_resolve_lifo", s53_extra_turns_resolve_lifo),
        (
            "s54_player_leave_clears_their_extra_turns",
            s54_player_leave_clears_their_extra_turns,
        ),
        (
            "s55_player_leave_exiles_owned_permanents",
            s55_player_leave_exiles_owned_permanents,
        ),
        (
            "s56_player_leave_exiles_even_phased_out_owned",
            s56_player_leave_exiles_even_phased_out_owned,
        ),
        (
            "s57_player_leave_reverts_control_to_owner",
            s57_player_leave_reverts_control_to_owner,
        ),
        (
            "s58_player_leave_reverts_to_previous_control_effect",
            s58_player_leave_reverts_to_previous_control_effect,
        ),
        (
            "s59_player_leave_exiles_stolen_cast_entry",
            s59_player_leave_exiles_stolen_cast_entry,
        ),
        (
            "s60_phased_out_blocks_targeting_and_sweeps",
            s60_phased_out_blocks_targeting_and_sweeps,
        ),
        (
            "s61_phased_out_does_not_block_owner_leave",
            s61_phased_out_does_not_block_owner_leave,
        ),
        (
            "s62_phased_in_never_blocks_actions",
            s62_phased_in_never_blocks_actions,
        ),
        (
            "s63_player_leave_preserves_other_seats_in_order",
            s63_player_leave_preserves_other_seats_in_order,
        ),
        (
            "s64_player_leave_strips_departing_middle_control_effect",
            s64_player_leave_strips_departing_middle_control_effect,
        ),
    ];

    let mut hash = FNV_OFFSET;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    };

    let mut passed = 0_usize;
    for (name, func) in scenarios {
        let out = func();
        mix(name.as_bytes());
        mix(b"=");
        mix(out.as_bytes());
        mix(b"\n");
        passed += 1;
    }

    assert_eq!(passed, 64);
    println!("G174_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}

//! Wave G180.2 (`Wave Y`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Combat Attackers, Combat Counters & Combat Modifier Actions (CR 508-510)
//! 2. Dice Rolling (Farideh), 14+ Creature Types / Changeling & Payment Finalization (CR 706, 205.3m)
//! 3. Return-From-Any-Zone, Continuous Effect Injection & Postcombat Main (CR 400.7, 611, 505)
//! 4. Rule Presence, Set-Inclusion, AI Handover & Multi-Target Options (CR 100, 115, 718)

#![forbid(unsafe_code)]

use ef_mtg_rules::g180_combat_dice_types_effects::{
    AiControlHandover, CombatAttackerSpec, CombatCounterState, CombatModifierKind,
    InjectedEffectRegistry, RuleTagSet, TurnProgressionStep, advance_to_postcombat_main,
    choose_ai_resolve_option, collect_legal_attackers, daxos_boost_pt,
    enumerate_target_combinations, evaluate_creature_type_count, evaluate_farideh_die_roll,
    finalize_spell_payment, resolve_combat_modifier, return_from_any_zone_to_hand,
    set_fully_includes,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

// ---------------------------------------------------------------------------
// Pillar 1: Combat Attackers, Combat Counters & Modifiers (CR 508-510)
// ---------------------------------------------------------------------------

fn y01_collect_legal_attackers_filters_invalid() -> String {
    let specs = [
        CombatAttackerSpec {
            object_id: ObjectId(1),
            power: 3,
            tapped: false,
            has_defender: false,
            sick_without_haste: false,
        },
        CombatAttackerSpec {
            object_id: ObjectId(2),
            power: 2,
            tapped: true,
            has_defender: false,
            sick_without_haste: false,
        },
        CombatAttackerSpec {
            object_id: ObjectId(3),
            power: 0,
            tapped: false,
            has_defender: true,
            sick_without_haste: false,
        },
        CombatAttackerSpec {
            object_id: ObjectId(4),
            power: 4,
            tapped: false,
            has_defender: false,
            sick_without_haste: true,
        },
    ];
    assert_eq!(collect_legal_attackers(&specs), vec![ObjectId(1)]);
    "atk:1".to_owned()
}

fn y02_collect_legal_attackers_empty() -> String {
    assert!(collect_legal_attackers(&[]).is_empty());
    "atk:empty".to_owned()
}

fn y03_collect_legal_attackers_multiple_valid() -> String {
    let specs = [
        CombatAttackerSpec {
            object_id: ObjectId(10),
            power: 2,
            tapped: false,
            has_defender: false,
            sick_without_haste: false,
        },
        CombatAttackerSpec {
            object_id: ObjectId(11),
            power: 5,
            tapped: false,
            has_defender: false,
            sick_without_haste: false,
        },
    ];
    assert_eq!(
        collect_legal_attackers(&specs),
        vec![ObjectId(10), ObjectId(11)]
    );
    "atk:2".to_owned()
}

fn y04_combat_counter_starts_zero() -> String {
    let c = CombatCounterState::new();
    assert_eq!(c.attackers_declared, 0);
    assert_eq!(c.combat_phases, 0);
    assert_eq!(c.total_combat_damage, 0);
    "cc:0".to_owned()
}

fn y05_combat_counter_accumulates_batches() -> String {
    let mut c = CombatCounterState::new();
    c.record_combat(2, 5);
    c.record_combat(3, 7);
    assert_eq!(c.combat_phases, 2);
    assert_eq!(c.attackers_declared, 5);
    assert_eq!(c.total_combat_damage, 12);
    "cc:12".to_owned()
}

fn y06_combat_counter_saturates_overflow() -> String {
    let mut c = CombatCounterState::new();
    c.record_combat(u32::MAX, u32::MAX);
    c.record_combat(5, 5);
    assert_eq!(c.attackers_declared, u32::MAX);
    assert_eq!(c.total_combat_damage, u32::MAX);
    "cc:sat".to_owned()
}

fn y07_prowler_hit_draws_card() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::ProwlerHit, 2, true);
    assert_eq!(out.cards_drawn, 1);
    assert_eq!(out.bonus_damage, 0);
    "mod:prowler_hit".to_owned()
}

fn y08_prowler_blocked_draws_nothing() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::ProwlerHit, 2, false);
    assert_eq!(out.cards_drawn, 0);
    "mod:prowler_miss".to_owned()
}

fn y09_bolg_sacrifice_deals_power_damage() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::SacrificeForPowerDamage, 5, true);
    assert_eq!(out.bonus_damage, 5);
    "mod:bolg_5".to_owned()
}

fn y10_bolg_untriggered_deals_zero() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::SacrificeForPowerDamage, 5, false);
    assert_eq!(out.bonus_damage, 0);
    "mod:bolg_0".to_owned()
}

fn y11_bolg_negative_power_clamps_zero() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::SacrificeForPowerDamage, -3, true);
    assert_eq!(out.bonus_damage, 0);
    "mod:bolg_neg".to_owned()
}

fn y12_manticore_sacrifice_adds_counters() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::SacrificeForCounters, 4, true);
    assert_eq!(out.counters_added, 4);
    "mod:manticore_4".to_owned()
}

fn y13_manticore_untriggered_adds_zero() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::SacrificeForCounters, 4, false);
    assert_eq!(out.counters_added, 0);
    "mod:manticore_0".to_owned()
}

fn y14_coyote_grants_haste_and_bonus() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::CoyoteHasteBoost, 2, true);
    assert!(out.granted_haste);
    assert_eq!(out.bonus_damage, 1);
    "mod:coyote_on".to_owned()
}

fn y15_coyote_untriggered_noop() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::CoyoteHasteBoost, 2, false);
    assert!(!out.granted_haste);
    assert_eq!(out.bonus_damage, 0);
    "mod:coyote_off".to_owned()
}

fn y16_manticore_zero_power_adds_zero() -> String {
    let out = resolve_combat_modifier(CombatModifierKind::SacrificeForCounters, 0, true);
    assert_eq!(out.counters_added, 0);
    "mod:manticore_z".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Dice Rolling (Farideh), Typal/Changeling & Payment Finalization
// ---------------------------------------------------------------------------

fn y17_farideh_roll_1_grants_evasion_no_draw() -> String {
    let out = evaluate_farideh_die_roll(1);
    assert_eq!(out.roll, 1);
    assert!(out.gains_flying_and_menace);
    assert!(!out.draws_card);
    "die:1".to_owned()
}

fn y18_farideh_roll_9_no_draw() -> String {
    let out = evaluate_farideh_die_roll(9);
    assert!(out.gains_flying_and_menace);
    assert!(!out.draws_card);
    "die:9".to_owned()
}

fn y19_farideh_roll_10_draws_card() -> String {
    let out = evaluate_farideh_die_roll(10);
    assert!(out.gains_flying_and_menace && out.draws_card);
    "die:10".to_owned()
}

fn y20_farideh_roll_20_draws_card() -> String {
    let out = evaluate_farideh_die_roll(20);
    assert_eq!(out.roll, 20);
    assert!(out.draws_card);
    "die:20".to_owned()
}

fn y21_farideh_roll_clamps_bounds() -> String {
    assert_eq!(evaluate_farideh_die_roll(0).roll, 1);
    assert_eq!(evaluate_farideh_die_roll(99).roll, 20);
    "die:clamped".to_owned()
}

fn y22_fourteen_creature_types_counted() -> String {
    let types = [
        "Human", "Elf", "Goblin", "Wizard", "Warrior", "Soldier", "Knight", "Rogue", "Cleric",
        "Dragon", "Angel", "Demon", "Beast", "Zombie",
    ];
    let out = evaluate_creature_type_count(&types, false);
    assert_eq!(out.explicit_count, 14);
    assert!(!out.is_changeling);
    "type:14".to_owned()
}

fn y23_duplicate_creature_types_deduped() -> String {
    let out = evaluate_creature_type_count(&["Elf", "elf", "ELF", "Druid"], false);
    assert_eq!(out.explicit_count, 2);
    "type:dedup".to_owned()
}

fn y24_changeling_matches_all_types() -> String {
    let out = evaluate_creature_type_count(&["Shapeshifter"], true);
    assert!(out.is_changeling && out.matches_any_type);
    "type:changeling".to_owned()
}

fn y25_empty_subtypes_not_changeling() -> String {
    let out = evaluate_creature_type_count(&[], false);
    assert_eq!(out.explicit_count, 0);
    assert!(!out.matches_any_type);
    "type:empty".to_owned()
}

fn y26_payment_base_plus_tax_minus_discount() -> String {
    let out = finalize_spell_payment(4, 2, 1, 5);
    assert_eq!(out.final_generic, 5);
    assert!(out.paid_ok);
    "pay:5_ok".to_owned()
}

fn y27_payment_insufficient_generic_fails() -> String {
    let out = finalize_spell_payment(3, 2, 0, 4);
    assert_eq!(out.final_generic, 5);
    assert!(!out.paid_ok);
    "pay:short".to_owned()
}

fn y28_payment_discount_floors_at_zero() -> String {
    let out = finalize_spell_payment(2, 0, 5, 0);
    assert_eq!(out.final_generic, 0);
    assert!(out.paid_ok);
    "pay:floor0".to_owned()
}

fn y29_payment_tax_offsets_discount() -> String {
    let out = finalize_spell_payment(1, 3, 2, 2);
    assert_eq!(out.final_generic, 2);
    assert!(out.paid_ok);
    "pay:offset".to_owned()
}

fn y30_payment_exact_zero_cost() -> String {
    let out = finalize_spell_payment(0, 0, 0, 0);
    assert_eq!(out.final_generic, 0);
    assert!(out.paid_ok);
    "pay:zero".to_owned()
}

fn y31_payment_saturating_tax_safe() -> String {
    let out = finalize_spell_payment(u32::MAX, 10, 0, u32::MAX);
    assert_eq!(out.final_generic, u32::MAX);
    assert!(out.paid_ok);
    "pay:sat".to_owned()
}

fn y32_farideh_roll_5_vs_15() -> String {
    assert!(!evaluate_farideh_die_roll(5).draws_card);
    assert!(evaluate_farideh_die_roll(15).draws_card);
    "die:5_15".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Return-From-Any-Zone, Effect Injection & Postcombat Main
// ---------------------------------------------------------------------------

fn y33_return_from_battlefield_to_hand() -> String {
    let out = return_from_any_zone_to_hand(ObjectId(1), ZoneKind::Battlefield);
    assert_eq!(out.to_zone, ZoneKind::Hand);
    assert!(out.zone_changed);
    "ret:bf".to_owned()
}

fn y34_return_from_graveyard_to_hand() -> String {
    let out = return_from_any_zone_to_hand(ObjectId(2), ZoneKind::Graveyard);
    assert!(out.zone_changed);
    "ret:gy".to_owned()
}

fn y35_return_from_exile_to_hand() -> String {
    let out = return_from_any_zone_to_hand(ObjectId(3), ZoneKind::Exile);
    assert!(out.zone_changed);
    "ret:exile".to_owned()
}

fn y36_return_from_library_to_hand() -> String {
    let out = return_from_any_zone_to_hand(ObjectId(4), ZoneKind::Library);
    assert!(out.zone_changed);
    "ret:lib".to_owned()
}

fn y37_return_from_hand_is_no_change() -> String {
    let out = return_from_any_zone_to_hand(ObjectId(5), ZoneKind::Hand);
    assert!(!out.zone_changed);
    "ret:hand_noop".to_owned()
}

fn y38_injected_effect_starts_empty() -> String {
    let reg = InjectedEffectRegistry::new();
    assert_eq!(reg.effect_count(), 0);
    assert!(!reg.has_effect(1));
    "eff:empty".to_owned()
}

fn y39_injected_effect_register_and_query() -> String {
    let mut reg = InjectedEffectRegistry::new();
    reg.register_effect(10, 6, "grant_flying");
    assert!(reg.has_effect(10));
    assert_eq!(reg.effect_count(), 1);
    "eff:reg".to_owned()
}

fn y40_injected_effect_overwrite_same_id() -> String {
    let mut reg = InjectedEffectRegistry::new();
    reg.register_effect(10, 6, "a");
    reg.register_effect(10, 7, "b");
    assert_eq!(reg.effect_count(), 1);
    "eff:overwrite".to_owned()
}

fn y41_injected_effect_clear_all() -> String {
    let mut reg = InjectedEffectRegistry::new();
    reg.register_effect(1, 4, "x");
    reg.register_effect(2, 5, "y");
    reg.clear_all();
    assert_eq!(reg.effect_count(), 0);
    "eff:cleared".to_owned()
}

fn y42_advance_from_untap_visits_all_six() -> String {
    let steps = advance_to_postcombat_main(TurnProgressionStep::Untap);
    assert_eq!(steps.len(), 6);
    assert_eq!(
        steps.last().copied(),
        Some(TurnProgressionStep::PostcombatMain)
    );
    "step:6".to_owned()
}

fn y43_advance_from_precombat_main() -> String {
    let steps = advance_to_postcombat_main(TurnProgressionStep::PrecombatMain);
    assert_eq!(
        steps,
        vec![
            TurnProgressionStep::PrecombatMain,
            TurnProgressionStep::Combat,
            TurnProgressionStep::PostcombatMain,
        ]
    );
    "step:pre".to_owned()
}

fn y44_advance_from_combat() -> String {
    let steps = advance_to_postcombat_main(TurnProgressionStep::Combat);
    assert_eq!(
        steps,
        vec![
            TurnProgressionStep::Combat,
            TurnProgressionStep::PostcombatMain,
        ]
    );
    "step:combat".to_owned()
}

fn y45_advance_at_postcombat_returns_singleton() -> String {
    let steps = advance_to_postcombat_main(TurnProgressionStep::PostcombatMain);
    assert_eq!(steps, vec![TurnProgressionStep::PostcombatMain]);
    "step:post".to_owned()
}

fn y46_advance_from_ending_returns_empty() -> String {
    assert!(advance_to_postcombat_main(TurnProgressionStep::Ending).is_empty());
    "step:ending".to_owned()
}

fn y47_return_from_command_zone() -> String {
    let out = return_from_any_zone_to_hand(ObjectId(6), ZoneKind::Command);
    assert!(out.zone_changed);
    "ret:cmd".to_owned()
}

fn y48_return_from_stack() -> String {
    let out = return_from_any_zone_to_hand(ObjectId(7), ZoneKind::Stack);
    assert!(out.zone_changed);
    "ret:stack".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Rule Presence, Set-Inclusion, AI Handover & Multi-Target Options
// ---------------------------------------------------------------------------

fn y49_rule_registry_add_and_check_icase() -> String {
    let mut rules = RuleTagSet::new();
    rules.add_rule("NoMaxHandSize");
    assert!(rules.has_rule("nomaxhandsize"));
    assert!(!rules.has_rule("other"));
    "rule:found".to_owned()
}

fn y50_rule_registry_empty() -> String {
    let rules = RuleTagSet::new();
    assert!(!rules.has_rule("anything"));
    "rule:empty".to_owned()
}

fn y51_set_fully_includes_true() -> String {
    assert!(set_fully_includes(
        &["Red", "Blue", "Green"],
        &["green", "RED"]
    ));
    "set:ok".to_owned()
}

fn y52_set_fully_includes_false() -> String {
    assert!(!set_fully_includes(&["Red", "Blue"], &["Red", "White"]));
    "set:miss".to_owned()
}

fn y53_set_fully_includes_empty_subset() -> String {
    assert!(set_fully_includes(&["Red"], &[]));
    "set:empty".to_owned()
}

fn y54_ai_handover_toggle() -> String {
    let mut h = AiControlHandover::new(PlayerId(1));
    assert!(!h.ai_controlled);
    h.set_ai_control(true);
    assert!(h.ai_controlled);
    "ai:on".to_owned()
}

fn y55_ai_handover_queues_actions_in_order() -> String {
    let mut h = AiControlHandover::new(PlayerId(2));
    h.enqueue_action("cast_bolt");
    h.enqueue_action("pass");
    assert_eq!(h.queued_actions, vec!["cast_bolt", "pass"]);
    "ai:q2".to_owned()
}

fn y56_enumerate_target_combos_4_choose_2() -> String {
    let pool = [ObjectId(1), ObjectId(2), ObjectId(3), ObjectId(4)];
    let combos = enumerate_target_combinations(&pool, 2);
    assert_eq!(combos.len(), 6);
    assert_eq!(combos[0], vec![ObjectId(1), ObjectId(2)]);
    "comb:6".to_owned()
}

fn y57_enumerate_target_combos_choose_zero() -> String {
    let pool = [ObjectId(1), ObjectId(2)];
    let combos = enumerate_target_combinations(&pool, 0);
    assert_eq!(combos, vec![Vec::<ObjectId>::new()]);
    "comb:0".to_owned()
}

fn y58_enumerate_target_combos_exceeds_pool() -> String {
    let pool = [ObjectId(1)];
    assert!(enumerate_target_combinations(&pool, 3).is_empty());
    "comb:none".to_owned()
}

fn y59_enumerate_target_combos_capped_at_64() -> String {
    let pool: Vec<ObjectId> = (1..=12).map(ObjectId).collect();
    let combos = enumerate_target_combinations(&pool, 4);
    assert_eq!(combos.len(), 64);
    "comb:cap64".to_owned()
}

fn y60_ai_choose_option_picks_highest() -> String {
    assert_eq!(choose_ai_resolve_option(&[1, 7, 3]), Some(1));
    "opt:1".to_owned()
}

fn y61_ai_choose_option_first_wins_tie() -> String {
    assert_eq!(choose_ai_resolve_option(&[4, 9, 9]), Some(1));
    "opt:tie".to_owned()
}

fn y62_ai_choose_option_empty_none() -> String {
    assert!(choose_ai_resolve_option(&[]).is_none());
    "opt:empty".to_owned()
}

fn y63_daxos_boost_adds_counters() -> String {
    assert_eq!(daxos_boost_pt((2, 2), 3), (5, 5));
    "daxos:5_5".to_owned()
}

fn y64_daxos_boost_zero_noop() -> String {
    assert_eq!(daxos_boost_pt((1, 4), 0), (1, 4));
    "daxos:1_4".to_owned()
}

#[test]
fn wave_y_64_scenarios_deterministic_parity() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        (
            "y01_collect_legal_attackers_filters_invalid",
            y01_collect_legal_attackers_filters_invalid,
        ),
        (
            "y02_collect_legal_attackers_empty",
            y02_collect_legal_attackers_empty,
        ),
        (
            "y03_collect_legal_attackers_multiple_valid",
            y03_collect_legal_attackers_multiple_valid,
        ),
        (
            "y04_combat_counter_starts_zero",
            y04_combat_counter_starts_zero,
        ),
        (
            "y05_combat_counter_accumulates_batches",
            y05_combat_counter_accumulates_batches,
        ),
        (
            "y06_combat_counter_saturates_overflow",
            y06_combat_counter_saturates_overflow,
        ),
        ("y07_prowler_hit_draws_card", y07_prowler_hit_draws_card),
        (
            "y08_prowler_blocked_draws_nothing",
            y08_prowler_blocked_draws_nothing,
        ),
        (
            "y09_bolg_sacrifice_deals_power_damage",
            y09_bolg_sacrifice_deals_power_damage,
        ),
        (
            "y10_bolg_untriggered_deals_zero",
            y10_bolg_untriggered_deals_zero,
        ),
        (
            "y11_bolg_negative_power_clamps_zero",
            y11_bolg_negative_power_clamps_zero,
        ),
        (
            "y12_manticore_sacrifice_adds_counters",
            y12_manticore_sacrifice_adds_counters,
        ),
        (
            "y13_manticore_untriggered_adds_zero",
            y13_manticore_untriggered_adds_zero,
        ),
        (
            "y14_coyote_grants_haste_and_bonus",
            y14_coyote_grants_haste_and_bonus,
        ),
        ("y15_coyote_untriggered_noop", y15_coyote_untriggered_noop),
        (
            "y16_manticore_zero_power_adds_zero",
            y16_manticore_zero_power_adds_zero,
        ),
        (
            "y17_farideh_roll_1_grants_evasion_no_draw",
            y17_farideh_roll_1_grants_evasion_no_draw,
        ),
        ("y18_farideh_roll_9_no_draw", y18_farideh_roll_9_no_draw),
        (
            "y19_farideh_roll_10_draws_card",
            y19_farideh_roll_10_draws_card,
        ),
        (
            "y20_farideh_roll_20_draws_card",
            y20_farideh_roll_20_draws_card,
        ),
        (
            "y21_farideh_roll_clamps_bounds",
            y21_farideh_roll_clamps_bounds,
        ),
        (
            "y22_fourteen_creature_types_counted",
            y22_fourteen_creature_types_counted,
        ),
        (
            "y23_duplicate_creature_types_deduped",
            y23_duplicate_creature_types_deduped,
        ),
        (
            "y24_changeling_matches_all_types",
            y24_changeling_matches_all_types,
        ),
        (
            "y25_empty_subtypes_not_changeling",
            y25_empty_subtypes_not_changeling,
        ),
        (
            "y26_payment_base_plus_tax_minus_discount",
            y26_payment_base_plus_tax_minus_discount,
        ),
        (
            "y27_payment_insufficient_generic_fails",
            y27_payment_insufficient_generic_fails,
        ),
        (
            "y28_payment_discount_floors_at_zero",
            y28_payment_discount_floors_at_zero,
        ),
        (
            "y29_payment_tax_offsets_discount",
            y29_payment_tax_offsets_discount,
        ),
        ("y30_payment_exact_zero_cost", y30_payment_exact_zero_cost),
        (
            "y31_payment_saturating_tax_safe",
            y31_payment_saturating_tax_safe,
        ),
        ("y32_farideh_roll_5_vs_15", y32_farideh_roll_5_vs_15),
        (
            "y33_return_from_battlefield_to_hand",
            y33_return_from_battlefield_to_hand,
        ),
        (
            "y34_return_from_graveyard_to_hand",
            y34_return_from_graveyard_to_hand,
        ),
        (
            "y35_return_from_exile_to_hand",
            y35_return_from_exile_to_hand,
        ),
        (
            "y36_return_from_library_to_hand",
            y36_return_from_library_to_hand,
        ),
        (
            "y37_return_from_hand_is_no_change",
            y37_return_from_hand_is_no_change,
        ),
        (
            "y38_injected_effect_starts_empty",
            y38_injected_effect_starts_empty,
        ),
        (
            "y39_injected_effect_register_and_query",
            y39_injected_effect_register_and_query,
        ),
        (
            "y40_injected_effect_overwrite_same_id",
            y40_injected_effect_overwrite_same_id,
        ),
        (
            "y41_injected_effect_clear_all",
            y41_injected_effect_clear_all,
        ),
        (
            "y42_advance_from_untap_visits_all_six",
            y42_advance_from_untap_visits_all_six,
        ),
        (
            "y43_advance_from_precombat_main",
            y43_advance_from_precombat_main,
        ),
        ("y44_advance_from_combat", y44_advance_from_combat),
        (
            "y45_advance_at_postcombat_returns_singleton",
            y45_advance_at_postcombat_returns_singleton,
        ),
        (
            "y46_advance_from_ending_returns_empty",
            y46_advance_from_ending_returns_empty,
        ),
        ("y47_return_from_command_zone", y47_return_from_command_zone),
        ("y48_return_from_stack", y48_return_from_stack),
        (
            "y49_rule_registry_add_and_check_icase",
            y49_rule_registry_add_and_check_icase,
        ),
        ("y50_rule_registry_empty", y50_rule_registry_empty),
        ("y51_set_fully_includes_true", y51_set_fully_includes_true),
        ("y52_set_fully_includes_false", y52_set_fully_includes_false),
        (
            "y53_set_fully_includes_empty_subset",
            y53_set_fully_includes_empty_subset,
        ),
        ("y54_ai_handover_toggle", y54_ai_handover_toggle),
        (
            "y55_ai_handover_queues_actions_in_order",
            y55_ai_handover_queues_actions_in_order,
        ),
        (
            "y56_enumerate_target_combos_4_choose_2",
            y56_enumerate_target_combos_4_choose_2,
        ),
        (
            "y57_enumerate_target_combos_choose_zero",
            y57_enumerate_target_combos_choose_zero,
        ),
        (
            "y58_enumerate_target_combos_exceeds_pool",
            y58_enumerate_target_combos_exceeds_pool,
        ),
        (
            "y59_enumerate_target_combos_capped_at_64",
            y59_enumerate_target_combos_capped_at_64,
        ),
        (
            "y60_ai_choose_option_picks_highest",
            y60_ai_choose_option_picks_highest,
        ),
        (
            "y61_ai_choose_option_first_wins_tie",
            y61_ai_choose_option_first_wins_tie,
        ),
        (
            "y62_ai_choose_option_empty_none",
            y62_ai_choose_option_empty_none,
        ),
        (
            "y63_daxos_boost_adds_counters",
            y63_daxos_boost_adds_counters,
        ),
        ("y64_daxos_boost_zero_noop", y64_daxos_boost_zero_noop),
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
    println!("G180_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}

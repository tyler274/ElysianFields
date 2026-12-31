//! Wave G173.2 (`Wave R`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Storm / Cascade / Replicate / Gravestorm / Copy-Spell Stack Ordering (CR 702.40/85/56/69, 707.10)
//! 2. Triggers: Intervening-If, Delayed, Reflexive, LTB Snapshot & Doublers (CR 603.4/7/12/10)
//! 3. Casting Restrictions, Flash, Alternative vs Additional Costs & X-Cost (CR 601.2f, 118.9, 107.3)
//! 4. State-Based Actions Edge Cases (CR 704.5, 702.12, 702.19, 702.2)

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::g159_mutate_copy_mana_combat::StackSpellToCopy;
use ef_mtg_rules::g162_battles_storm_evasion_turns::{CascadeCard, TurnSpellCastTracker};
use ef_mtg_rules::g173_triggers_copies_casting_sba::{
    CastTimingKind, CastingRuleError, CreatureSbaVerdict, DelayedTrigger, InterveningIfVerdict,
    LegendRuleError, PlayerLossCheckInput, ReflexiveTriggerVerdict, apply_trigger_doublers,
    assign_trample_deathtouch_damage, cascade_from_library, compute_cr601_2f_total_generic,
    compute_gravestorm_copies, evaluate_creature_sba, evaluate_intervening_if,
    evaluate_simultaneous_losses, fire_delayed_triggers, lifo_spell_resolution_order,
    record_cast_and_storm_count, resolve_free_cast_x, resolve_legend_rule_multi_copy,
    resolve_reflexive_trigger, resolve_replicate_stack, validate_alternative_cost_count,
    validate_cast_timing,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::state::LossReason;
use ef_mtg_rules::zones::{AttachmentKind, AttachmentRegistry};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn spell_to_copy(id: u64, x_value: u32, targets: &[u64]) -> StackSpellToCopy {
    StackSpellToCopy {
        original_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("spell_{id}")),
        x_value,
        targets: targets.iter().map(|&t| ObjectId(t)).collect(),
    }
}

fn ccard(id: u64, mv: u32, is_land: bool) -> CascadeCard {
    CascadeCard {
        object_id: ObjectId(id),
        mana_value: mv,
        is_land,
        name: format!("Card {id}"),
    }
}

// ---------------------------------------------------------------------------
// Pillar 1: Storm / Cascade / Replicate / Gravestorm / Copy-Spell Stack
// ---------------------------------------------------------------------------

fn r01_storm_zero_prior_casts() -> String {
    let mut tr = TurnSpellCastTracker::new();
    let prior = record_cast_and_storm_count(&mut tr, PlayerId(1));
    let out = tr.resolve_storm(ObjectId(1), prior, 100);
    assert_eq!(out.copies_created, 0);
    assert!(out.copy_ids.is_empty());
    "storm:0".to_owned()
}

fn r02_storm_counts_both_players_casts() -> String {
    let mut tr = TurnSpellCastTracker::new();
    let _ = record_cast_and_storm_count(&mut tr, PlayerId(1));
    let _ = record_cast_and_storm_count(&mut tr, PlayerId(2));
    let prior = record_cast_and_storm_count(&mut tr, PlayerId(1));
    let out = tr.resolve_storm(ObjectId(10), prior, 200);
    assert_eq!(out.copies_created, 2);
    assert_eq!(out.copy_ids, vec![ObjectId(200), ObjectId(201)]);
    "storm:2_cross_player".to_owned()
}

fn r03_storm_resets_between_turns() -> String {
    let mut tr = TurnSpellCastTracker::new();
    let _ = record_cast_and_storm_count(&mut tr, PlayerId(1));
    let _ = record_cast_and_storm_count(&mut tr, PlayerId(1));
    tr.reset_turn();
    assert_eq!(record_cast_and_storm_count(&mut tr, PlayerId(1)), 0);
    "storm:reset".to_owned()
}

fn r04_storm_lifo_copies_resolve_before_original() -> String {
    let order =
        lifo_spell_resolution_order(ObjectId(1), &[ObjectId(10), ObjectId(11), ObjectId(12)]);
    assert_eq!(
        order,
        vec![ObjectId(12), ObjectId(11), ObjectId(10), ObjectId(1)]
    );
    "lifo:12_11_10_1".to_owned()
}

fn r05_cascade_skips_lands_and_equal_mv() -> String {
    let lib = [
        ccard(1, 0, true),
        ccard(2, 4, false),
        ccard(3, 3, false),
        ccard(4, 1, false),
    ];
    let out = cascade_from_library(4, &lib, 7);
    assert_eq!(out.hit_card, Some(ObjectId(3)));
    assert!(out.may_cast_free);
    assert_eq!(out.remaining_library, vec![ObjectId(4)]);
    "cascade:hit_3".to_owned()
}

fn r06_cascade_miss_bottoms_all() -> String {
    let lib = [ccard(1, 0, true), ccard(2, 5, false)];
    let out = cascade_from_library(3, &lib, 7);
    assert_eq!(out.hit_card, None);
    assert!(!out.may_cast_free);
    assert_eq!(out.bottom_cards.len(), 2);
    "cascade:miss".to_owned()
}

fn r07_cascade_zero_mv_always_misses() -> String {
    let lib = [ccard(1, 0, false), ccard(2, 1, false)];
    let out = cascade_from_library(0, &lib, 7);
    assert_eq!(out.hit_card, None);
    "cascade:mv0_miss".to_owned()
}

fn r08_replicate_zero_copies() -> String {
    let orig = spell_to_copy(5, 2, &[9]);
    let mut next_id = 50;
    let out = resolve_replicate_stack(&orig, 0, &mut next_id, &[]);
    assert!(out.copies.is_empty());
    assert_eq!(next_id, 50);
    "replicate:0".to_owned()
}

fn r09_replicate_preserves_x_and_no_on_cast_trigger() -> String {
    let orig = spell_to_copy(6, 5, &[9]);
    let mut next_id = 60;
    let out = resolve_replicate_stack(&orig, 2, &mut next_id, &[None, None]);
    assert_eq!(out.copies.len(), 2);
    for copy in &out.copies {
        assert_eq!(copy.x_value, 5);
        assert!(!copy.triggered_on_cast);
        assert!(copy.is_copy);
    }
    "replicate:x5_no_cast".to_owned()
}

fn r10_replicate_retargets_per_copy() -> String {
    let orig = spell_to_copy(7, 0, &[10]);
    let mut next_id = 70;
    let out = resolve_replicate_stack(
        &orig,
        2,
        &mut next_id,
        &[Some(vec![ObjectId(20)]), Some(vec![ObjectId(30)])],
    );
    assert_eq!(out.copies[0].targets, vec![ObjectId(20)]);
    assert_eq!(out.copies[1].targets, vec![ObjectId(30)]);
    "replicate:retargeted".to_owned()
}

fn r11_replicate_keeps_original_targets_when_omitted() -> String {
    let orig = spell_to_copy(8, 0, &[11, 12]);
    let mut next_id = 80;
    let out = resolve_replicate_stack(&orig, 1, &mut next_id, &[]);
    assert_eq!(out.copies[0].targets, vec![ObjectId(11), ObjectId(12)]);
    "replicate:kept_targets".to_owned()
}

fn r12_replicate_lifo_order() -> String {
    let orig = spell_to_copy(9, 0, &[1]);
    let mut next_id = 90;
    let out = resolve_replicate_stack(&orig, 2, &mut next_id, &[]);
    let copy_ids: Vec<ObjectId> = out.copies.iter().map(|c| c.copy_id).collect();
    assert_eq!(
        lifo_spell_resolution_order(out.original_id, &copy_ids),
        vec![ObjectId(91), ObjectId(90), ObjectId(9)]
    );
    "replicate:lifo".to_owned()
}

fn r13_gravestorm_zero() -> String {
    assert_eq!(compute_gravestorm_copies(0), 0);
    "gravestorm:0".to_owned()
}

fn r14_gravestorm_counts_permanents_to_graveyard() -> String {
    assert_eq!(compute_gravestorm_copies(4), 4);
    "gravestorm:4".to_owned()
}

fn r15_cascade_deterministic_under_same_seed() -> String {
    let lib = [ccard(1, 5, false), ccard(2, 6, false), ccard(3, 1, false)];
    let a = cascade_from_library(4, &lib, 42);
    let b = cascade_from_library(4, &lib, 42);
    assert_eq!(a, b);
    "cascade:deterministic".to_owned()
}

fn r16_cascade_preserves_remaining_library() -> String {
    let lib = [ccard(1, 2, false), ccard(2, 1, false), ccard(3, 3, false)];
    let out = cascade_from_library(3, &lib, 99);
    assert_eq!(out.hit_card, Some(ObjectId(1)));
    assert_eq!(out.remaining_library, vec![ObjectId(2), ObjectId(3)]);
    "cascade:tail_kept".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Triggers (Intervening-If, Delayed, Reflexive, Doublers)
// ---------------------------------------------------------------------------

fn r17_intervening_if_false_at_trigger_skips() -> String {
    assert_eq!(
        evaluate_intervening_if(false, true),
        InterveningIfVerdict::DidNotTrigger
    );
    "if:did_not_trigger".to_owned()
}

fn r18_intervening_if_false_at_trigger_and_res_skips() -> String {
    assert_eq!(
        evaluate_intervening_if(false, false),
        InterveningIfVerdict::DidNotTrigger
    );
    "if:both_false".to_owned()
}

fn r19_intervening_if_becomes_false_fizzles() -> String {
    assert_eq!(
        evaluate_intervening_if(true, false),
        InterveningIfVerdict::FizzledOnResolution
    );
    "if:fizzled".to_owned()
}

fn r20_intervening_if_holds_resolves() -> String {
    assert_eq!(
        evaluate_intervening_if(true, true),
        InterveningIfVerdict::Resolved
    );
    "if:resolved".to_owned()
}

fn r21_delayed_trigger_fires_on_matching_turn() -> String {
    let mut trigs = [DelayedTrigger {
        id: 1,
        fires_on_turn: 4,
        consumed: false,
    }];
    assert_eq!(fire_delayed_triggers(&mut trigs, 4), vec![1]);
    assert!(trigs[0].consumed);
    "delayed:fired_t4".to_owned()
}

fn r22_delayed_trigger_does_not_fire_early() -> String {
    let mut trigs = [DelayedTrigger {
        id: 2,
        fires_on_turn: 5,
        consumed: false,
    }];
    assert!(fire_delayed_triggers(&mut trigs, 4).is_empty());
    assert!(!trigs[0].consumed);
    "delayed:waits".to_owned()
}

fn r23_delayed_trigger_does_not_refire() -> String {
    let mut trigs = [DelayedTrigger {
        id: 3,
        fires_on_turn: 4,
        consumed: false,
    }];
    let _ = fire_delayed_triggers(&mut trigs, 4);
    assert!(fire_delayed_triggers(&mut trigs, 4).is_empty());
    "delayed:once".to_owned()
}

fn r24_delayed_triggers_batch_mixed_turns() -> String {
    let mut trigs = [
        DelayedTrigger {
            id: 10,
            fires_on_turn: 3,
            consumed: false,
        },
        DelayedTrigger {
            id: 11,
            fires_on_turn: 4,
            consumed: false,
        },
        DelayedTrigger {
            id: 12,
            fires_on_turn: 3,
            consumed: false,
        },
    ];
    assert_eq!(fire_delayed_triggers(&mut trigs, 3), vec![10, 12]);
    assert_eq!(fire_delayed_triggers(&mut trigs, 4), vec![11]);
    "delayed:batch_3_4".to_owned()
}

fn r25_reflexive_trigger_paid_fires() -> String {
    assert_eq!(
        resolve_reflexive_trigger(true),
        ReflexiveTriggerVerdict::TriggeredOnStack
    );
    "reflexive:fired".to_owned()
}

fn r26_reflexive_trigger_declined_skips() -> String {
    assert_eq!(
        resolve_reflexive_trigger(false),
        ReflexiveTriggerVerdict::DeclinedCost
    );
    "reflexive:declined".to_owned()
}

fn r27_doubler_zero_keeps_base() -> String {
    assert_eq!(apply_trigger_doublers(1, 0), 1);
    "doubler:1x".to_owned()
}

fn r28_doubler_one_doubles() -> String {
    assert_eq!(apply_trigger_doublers(1, 1), 2);
    "doubler:2x".to_owned()
}

fn r29_doubler_two_is_additive_three_not_four() -> String {
    assert_eq!(apply_trigger_doublers(1, 2), 3);
    "doubler:3x_additive".to_owned()
}

fn r30_doubler_multiplies_base_triggers() -> String {
    assert_eq!(apply_trigger_doublers(3, 2), 9);
    "doubler:3_times_3=9".to_owned()
}

fn r31_doubler_zero_base_stays_zero() -> String {
    assert_eq!(apply_trigger_doublers(0, 5), 0);
    "doubler:0".to_owned()
}

fn r32_doubler_saturates_on_u32_max() -> String {
    assert_eq!(apply_trigger_doublers(u32::MAX, 2), u32::MAX);
    "doubler:saturated".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Casting Restrictions, Flash, Alt vs Add Costs & X-Cost
// ---------------------------------------------------------------------------

fn r33_instant_allowed_any_window() -> String {
    assert!(validate_cast_timing(CastTimingKind::Instant, false, false, false).is_ok());
    "cast:instant_ok".to_owned()
}

fn r34_sorcery_allowed_main_empty_stack() -> String {
    assert!(validate_cast_timing(CastTimingKind::Sorcery, true, false, false).is_ok());
    "cast:sorcery_main".to_owned()
}

fn r35_sorcery_blocked_without_flash() -> String {
    assert_eq!(
        validate_cast_timing(CastTimingKind::Sorcery, false, false, false).unwrap_err(),
        CastingRuleError::RequiresSorcerySpeed
    );
    "cast:sorcery_blocked".to_owned()
}

fn r36_sorcery_with_flash_allowed_instant_speed() -> String {
    assert!(validate_cast_timing(CastTimingKind::Sorcery, false, true, false).is_ok());
    "cast:flash_ok".to_owned()
}

fn r37_casting_prohibited_blocks_instant_and_flash() -> String {
    assert_eq!(
        validate_cast_timing(CastTimingKind::Instant, true, true, true).unwrap_err(),
        CastingRuleError::CastingProhibited
    );
    "cast:silence_blocks".to_owned()
}

fn r38_zero_alt_cost_allowed() -> String {
    assert!(validate_alternative_cost_count(0).is_ok());
    "alt:0_ok".to_owned()
}

fn r39_single_alt_cost_allowed() -> String {
    assert!(validate_alternative_cost_count(1).is_ok());
    "alt:1_ok".to_owned()
}

fn r40_two_alt_costs_rejected() -> String {
    assert_eq!(
        validate_alternative_cost_count(2).unwrap_err(),
        CastingRuleError::MultipleAlternativeCosts { count: 2 }
    );
    "alt:2_rejected".to_owned()
}

fn r41_free_cast_forces_x_zero() -> String {
    assert_eq!(resolve_free_cast_x(true, 7), 0);
    "free_x:0".to_owned()
}

fn r42_normal_cast_keeps_chosen_x() -> String {
    assert_eq!(resolve_free_cast_x(false, 7), 7);
    "normal_x:7".to_owned()
}

fn r43_cost_order_add_then_reduce() -> String {
    assert_eq!(compute_cr601_2f_total_generic(2, 3, 4, 1, false), 1);
    "cost:2+3-4=1".to_owned()
}

fn r44_cost_reduction_floors_at_zero() -> String {
    assert_eq!(compute_cr601_2f_total_generic(2, 1, 10, 1, false), 0);
    "cost:floor_0".to_owned()
}

fn r45_trinisphere_raises_free_spell_to_three() -> String {
    assert_eq!(compute_cr601_2f_total_generic(0, 0, 0, 0, true), 3);
    "cost:trini_3".to_owned()
}

fn r46_trinisphere_accounts_for_colored_pips() -> String {
    assert_eq!(compute_cr601_2f_total_generic(0, 0, 2, 1, true), 2);
    "cost:trini_2_plus_1c".to_owned()
}

fn r47_trinisphere_leaves_cost_three_or_more_alone() -> String {
    assert_eq!(compute_cr601_2f_total_generic(2, 0, 0, 2, true), 2);
    "cost:trini_noop_4".to_owned()
}

fn r48_trinisphere_applies_after_reduction() -> String {
    assert_eq!(compute_cr601_2f_total_generic(4, 0, 4, 1, true), 2);
    "cost:trini_after_red".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: State-Based Actions Edge Cases
// ---------------------------------------------------------------------------

fn r49_creature_survives_below_lethal() -> String {
    assert_eq!(
        evaluate_creature_sba(4, 3, false, false),
        CreatureSbaVerdict::Survives
    );
    "sba:survives".to_owned()
}

fn r50_creature_destroyed_at_lethal_damage() -> String {
    assert_eq!(
        evaluate_creature_sba(4, 4, false, false),
        CreatureSbaVerdict::DestroyedByDamage
    );
    "sba:lethal".to_owned()
}

fn r51_creature_destroyed_by_one_deathtouch_damage() -> String {
    assert_eq!(
        evaluate_creature_sba(8, 1, false, true),
        CreatureSbaVerdict::DestroyedByDamage
    );
    "sba:dt_1".to_owned()
}

fn r52_zero_deathtouch_damage_does_not_destroy() -> String {
    assert_eq!(
        evaluate_creature_sba(3, 0, false, true),
        CreatureSbaVerdict::Survives
    );
    "sba:dt_0".to_owned()
}

fn r53_indestructible_survives_lethal_and_deathtouch() -> String {
    assert_eq!(
        evaluate_creature_sba(3, 10, true, true),
        CreatureSbaVerdict::Survives
    );
    "sba:indestr_ok".to_owned()
}

fn r54_zero_toughness_kills_indestructible() -> String {
    assert_eq!(
        evaluate_creature_sba(0, 0, true, false),
        CreatureSbaVerdict::ZeroToughnessGraveyard
    );
    assert_eq!(
        evaluate_creature_sba(-2, 0, true, false),
        CreatureSbaVerdict::ZeroToughnessGraveyard
    );
    "sba:0t_kills_indestr".to_owned()
}

fn r55_trample_without_deathtouch() -> String {
    assert_eq!(assign_trample_deathtouch_damage(6, 4, false, true), (4, 2));
    "trample:4_2".to_owned()
}

fn r56_trample_with_deathtouch_assigns_one() -> String {
    assert_eq!(assign_trample_deathtouch_damage(6, 4, true, true), (1, 5));
    "trample_dt:1_5".to_owned()
}

fn r57_no_trample_puts_all_on_blocker() -> String {
    assert_eq!(assign_trample_deathtouch_damage(6, 2, true, false), (6, 0));
    "no_trample:6_0".to_owned()
}

fn r58_trample_short_power_assigns_all_to_blocker() -> String {
    assert_eq!(assign_trample_deathtouch_damage(2, 5, false, true), (2, 0));
    "trample:short_2_0".to_owned()
}

fn r59_legend_rule_keeps_one_of_three() -> String {
    let ids = [ObjectId(1), ObjectId(2), ObjectId(3)];
    let sent = resolve_legend_rule_multi_copy(&ids, ObjectId(2)).unwrap();
    assert_eq!(sent, vec![ObjectId(1), ObjectId(3)]);
    "legend:keep_2".to_owned()
}

fn r60_legend_rule_rejects_invalid_survivor() -> String {
    let ids = [ObjectId(1), ObjectId(2)];
    assert_eq!(
        resolve_legend_rule_multi_copy(&ids, ObjectId(9)).unwrap_err(),
        LegendRuleError::InvalidSurvivor {
            survivor: ObjectId(9)
        }
    );
    "legend:bad_survivor".to_owned()
}

fn r61_aura_unattach_moves_to_gy_while_equipment_stays() -> String {
    let mut reg = AttachmentRegistry::new();
    reg.attach(ObjectId(10), ObjectId(1), AttachmentKind::Aura)
        .unwrap();
    reg.attach(ObjectId(11), ObjectId(1), AttachmentKind::Equipment)
        .unwrap();
    let present = BTreeSet::from([ObjectId(10), ObjectId(11)]);
    let valid_hosts = BTreeSet::new();
    let sbas = reg.check_illegal_attachments(
        &present,
        &valid_hosts,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let auras_gy = reg.apply_unattach_sbas(&sbas);
    assert_eq!(auras_gy, vec![ObjectId(10)]);
    assert!(reg.is_empty());
    "sba:aura_gy_equip_stays".to_owned()
}

fn r62_simultaneous_life_and_poison_loss() -> String {
    let losses = evaluate_simultaneous_losses(&[
        PlayerLossCheckInput {
            player: PlayerId(1),
            life: 0,
            poison_counters: 0,
            drew_from_empty_library: false,
        },
        PlayerLossCheckInput {
            player: PlayerId(2),
            life: 15,
            poison_counters: 10,
            drew_from_empty_library: false,
        },
        PlayerLossCheckInput {
            player: PlayerId(3),
            life: 20,
            poison_counters: 9,
            drew_from_empty_library: false,
        },
    ]);
    assert_eq!(
        losses,
        vec![
            (PlayerId(1), LossReason::ZeroOrLessLife),
            (PlayerId(2), LossReason::LethalPoison)
        ]
    );
    "sba:simul_life_poison".to_owned()
}

fn r63_simultaneous_empty_library_loss() -> String {
    let losses = evaluate_simultaneous_losses(&[PlayerLossCheckInput {
        player: PlayerId(4),
        life: 40,
        poison_counters: 0,
        drew_from_empty_library: true,
    }]);
    assert_eq!(losses, vec![(PlayerId(4), LossReason::EmptyLibraryDraw)]);
    "sba:empty_lib".to_owned()
}

fn r64_all_players_alive_emits_empty() -> String {
    let losses = evaluate_simultaneous_losses(&[PlayerLossCheckInput {
        player: PlayerId(1),
        life: 1,
        poison_counters: 9,
        drew_from_empty_library: false,
    }]);
    assert!(losses.is_empty());
    "sba:all_alive".to_owned()
}

#[test]
fn g173_wave_r_64_scenarios_parity_and_digest() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        ("r01", r01_storm_zero_prior_casts),
        ("r02", r02_storm_counts_both_players_casts),
        ("r03", r03_storm_resets_between_turns),
        ("r04", r04_storm_lifo_copies_resolve_before_original),
        ("r05", r05_cascade_skips_lands_and_equal_mv),
        ("r06", r06_cascade_miss_bottoms_all),
        ("r07", r07_cascade_zero_mv_always_misses),
        ("r08", r08_replicate_zero_copies),
        ("r09", r09_replicate_preserves_x_and_no_on_cast_trigger),
        ("r10", r10_replicate_retargets_per_copy),
        ("r11", r11_replicate_keeps_original_targets_when_omitted),
        ("r12", r12_replicate_lifo_order),
        ("r13", r13_gravestorm_zero),
        ("r14", r14_gravestorm_counts_permanents_to_graveyard),
        ("r15", r15_cascade_deterministic_under_same_seed),
        ("r16", r16_cascade_preserves_remaining_library),
        ("r17", r17_intervening_if_false_at_trigger_skips),
        ("r18", r18_intervening_if_false_at_trigger_and_res_skips),
        ("r19", r19_intervening_if_becomes_false_fizzles),
        ("r20", r20_intervening_if_holds_resolves),
        ("r21", r21_delayed_trigger_fires_on_matching_turn),
        ("r22", r22_delayed_trigger_does_not_fire_early),
        ("r23", r23_delayed_trigger_does_not_refire),
        ("r24", r24_delayed_triggers_batch_mixed_turns),
        ("r25", r25_reflexive_trigger_paid_fires),
        ("r26", r26_reflexive_trigger_declined_skips),
        ("r27", r27_doubler_zero_keeps_base),
        ("r28", r28_doubler_one_doubles),
        ("r29", r29_doubler_two_is_additive_three_not_four),
        ("r30", r30_doubler_multiplies_base_triggers),
        ("r31", r31_doubler_zero_base_stays_zero),
        ("r32", r32_doubler_saturates_on_u32_max),
        ("r33", r33_instant_allowed_any_window),
        ("r34", r34_sorcery_allowed_main_empty_stack),
        ("r35", r35_sorcery_blocked_without_flash),
        ("r36", r36_sorcery_with_flash_allowed_instant_speed),
        ("r37", r37_casting_prohibited_blocks_instant_and_flash),
        ("r38", r38_zero_alt_cost_allowed),
        ("r39", r39_single_alt_cost_allowed),
        ("r40", r40_two_alt_costs_rejected),
        ("r41", r41_free_cast_forces_x_zero),
        ("r42", r42_normal_cast_keeps_chosen_x),
        ("r43", r43_cost_order_add_then_reduce),
        ("r44", r44_cost_reduction_floors_at_zero),
        ("r45", r45_trinisphere_raises_free_spell_to_three),
        ("r46", r46_trinisphere_accounts_for_colored_pips),
        ("r47", r47_trinisphere_leaves_cost_three_or_more_alone),
        ("r48", r48_trinisphere_applies_after_reduction),
        ("r49", r49_creature_survives_below_lethal),
        ("r50", r50_creature_destroyed_at_lethal_damage),
        ("r51", r51_creature_destroyed_by_one_deathtouch_damage),
        ("r52", r52_zero_deathtouch_damage_does_not_destroy),
        ("r53", r53_indestructible_survives_lethal_and_deathtouch),
        ("r54", r54_zero_toughness_kills_indestructible),
        ("r55", r55_trample_without_deathtouch),
        ("r56", r56_trample_with_deathtouch_assigns_one),
        ("r57", r57_no_trample_puts_all_on_blocker),
        ("r58", r58_trample_short_power_assigns_all_to_blocker),
        ("r59", r59_legend_rule_keeps_one_of_three),
        ("r60", r60_legend_rule_rejects_invalid_survivor),
        ("r61", r61_aura_unattach_moves_to_gy_while_equipment_stays),
        ("r62", r62_simultaneous_life_and_poison_loss),
        ("r63", r63_simultaneous_empty_library_loss),
        ("r64", r64_all_players_alive_emits_empty),
    ];

    let mut hash = FNV_OFFSET;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    };
    let mut passed = 0usize;
    for (id, run) in scenarios {
        let sig = run();
        mix(id.as_bytes());
        mix(b"=");
        mix(sig.as_bytes());
        mix(b"\n");
        passed += 1;
    }

    assert_eq!(passed, 64);
    println!(
        "G173_2_STATS total={} passed={} failed=0 digest={hash:016x}",
        scenarios.len(),
        passed
    );
}

//! Wave G182.2 (`Wave AA`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Whirlwind Cost-Reduction, Variable Cost Reduction & Custom Spell Factory (CR 601.2f)
//! 2. Token-Batch Prep/Assert & Delayed Dies-Return Contracts (CR 111.10, 603.7, 702.128)
//! 3. Energy `{E}` & Rad Player Counters (CR 122.1, 725)
//! 4. Possible-Set Combinatorics, Pair Check & Runner Diagnostics (CR 115, 601.2c)

#![forbid(unsafe_code)]

use ef_mtg_rules::g179_aliases_targets_decks_triggers::TokenBatchKind;
use ef_mtg_rules::g182_remaining_ledger_mechanics_aa::{
    EnergyError, ExpectedFailVerdict, PlayerEnergyRadState, TokenContractVerdict,
    WaveAAPlayerCounterKind, assert_possible_sets_equal, assert_token_contract, check_pair_equal,
    compute_whirlwind_cost, create_custom_spell_in_hand, prepare_token_contract,
    resolve_this_town_bounce, run_brood_of_cockroaches_contract, summarize_runner_results,
    verify_expected_failure,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

// ---------------------------------------------------------------------------
// Pillar 1: Whirlwind Cost-Reduction & Custom Spell Factory (CR 601.2f)
// ---------------------------------------------------------------------------

fn aa01_whirlwind_basic_reduction() -> String {
    let out = compute_whirlwind_cost(5, 2, 0);
    assert_eq!(out.final_generic, 3);
    "whirl:3".to_owned()
}

fn aa02_whirlwind_floors_at_zero() -> String {
    let out = compute_whirlwind_cost(2, 5, 0);
    assert_eq!(out.final_generic, 0);
    "whirl:0".to_owned()
}

fn aa03_whirlwind_tax_then_reduction() -> String {
    let out = compute_whirlwind_cost(3, 2, 4);
    assert_eq!(out.final_generic, 5);
    "whirl:5".to_owned()
}

fn aa04_whirlwind_zero_inputs() -> String {
    let out = compute_whirlwind_cost(0, 0, 0);
    assert_eq!(out.final_generic, 0);
    "whirl:zero".to_owned()
}

fn aa05_whirlwind_saturating_tax() -> String {
    let out = compute_whirlwind_cost(u32::MAX, 0, 10);
    assert_eq!(out.final_generic, u32::MAX);
    "whirl:sat".to_owned()
}

fn aa06_this_town_discounted_self_bounce() -> String {
    let out = resolve_this_town_bounce(4, 3, true, 2);
    assert!(out.targets_valid);
    assert_eq!(out.final_generic, 1);
    assert_eq!(out.bounced_count, 2);
    "town:disc2".to_owned()
}

fn aa07_this_town_full_cost_no_self_bounce() -> String {
    let out = resolve_this_town_bounce(4, 3, false, 2);
    assert!(out.targets_valid);
    assert_eq!(out.final_generic, 4);
    "town:full2".to_owned()
}

fn aa08_this_town_single_target_valid() -> String {
    let out = resolve_this_town_bounce(4, 3, true, 1);
    assert!(out.targets_valid);
    assert_eq!(out.bounced_count, 1);
    "town:one".to_owned()
}

fn aa09_this_town_zero_targets_invalid() -> String {
    let out = resolve_this_town_bounce(4, 3, false, 0);
    assert!(!out.targets_valid);
    assert_eq!(out.bounced_count, 0);
    "town:zero_inv".to_owned()
}

fn aa10_this_town_three_targets_invalid() -> String {
    let out = resolve_this_town_bounce(4, 3, true, 3);
    assert!(!out.targets_valid);
    "town:three_inv".to_owned()
}

fn aa11_this_town_excess_discount_floors_zero() -> String {
    let out = resolve_this_town_bounce(2, 5, true, 1);
    assert_eq!(out.final_generic, 0);
    "town:floor0".to_owned()
}

fn aa12_custom_spell_instant_in_hand() -> String {
    let sp = create_custom_spell_in_hand("Flash Test", 2, true);
    assert_eq!(sp.zone, ZoneKind::Hand);
    assert!(sp.is_instant);
    assert_eq!(sp.mana_value, 2);
    "spell:inst".to_owned()
}

fn aa13_custom_spell_sorcery_in_hand() -> String {
    let sp = create_custom_spell_in_hand("Slow Test", 4, false);
    assert!(!sp.is_instant);
    assert_eq!(sp.mana_value, 4);
    "spell:sorc".to_owned()
}

fn aa14_custom_spell_name_preserved() -> String {
    let sp = create_custom_spell_in_hand("Arcane Echo", 3, true);
    assert_eq!(sp.name, "Arcane Echo");
    "spell:name".to_owned()
}

fn aa15_custom_spell_zero_mv() -> String {
    let sp = create_custom_spell_in_hand("Pact Test", 0, true);
    assert_eq!(sp.mana_value, 0);
    "spell:mv0".to_owned()
}

fn aa16_whirlwind_reduction_equals_base() -> String {
    let out = compute_whirlwind_cost(4, 4, 0);
    assert_eq!(out.final_generic, 0);
    "whirl:eq0".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Token-Batch Prep/Assert & Delayed Dies-Return Contracts
// ---------------------------------------------------------------------------

fn aa17_memorial_prep_uses_battlefield() -> String {
    let p = prepare_token_contract(TokenBatchKind::MemorialToGlory, 4);
    assert_eq!(p.source_zone, ZoneKind::Battlefield);
    "prep:memorial".to_owned()
}

fn aa18_memorial_assert_passes() -> String {
    let p = prepare_token_contract(TokenBatchKind::MemorialToGlory, 4);
    assert!(matches!(
        assert_token_contract(&p, 2, "white_soldier"),
        TokenContractVerdict::Passed(_)
    ));
    "assert:memorial_ok".to_owned()
}

fn aa19_memorial_assert_insufficient_mana() -> String {
    let p = prepare_token_contract(TokenBatchKind::MemorialToGlory, 3);
    assert_eq!(
        assert_token_contract(&p, 2, "white_soldier"),
        TokenContractVerdict::InsufficientMana
    );
    "assert:memorial_mana".to_owned()
}

fn aa20_memorial_assert_wrong_zone() -> String {
    let mut p = prepare_token_contract(TokenBatchKind::MemorialToGlory, 4);
    p.source_zone = ZoneKind::Graveyard;
    assert!(matches!(
        assert_token_contract(&p, 2, "white_soldier"),
        TokenContractVerdict::WrongZone { .. }
    ));
    "assert:memorial_zone".to_owned()
}

fn aa21_memorial_assert_output_mismatch() -> String {
    let p = prepare_token_contract(TokenBatchKind::MemorialToGlory, 4);
    assert_eq!(
        assert_token_contract(&p, 1, "white_soldier"),
        TokenContractVerdict::OutputMismatch
    );
    "assert:memorial_mismatch".to_owned()
}

fn aa22_hive_prep_uses_battlefield() -> String {
    let p = prepare_token_contract(TokenBatchKind::TheHive, 5);
    assert_eq!(p.source_zone, ZoneKind::Battlefield);
    "prep:hive".to_owned()
}

fn aa23_hive_assert_passes() -> String {
    let p = prepare_token_contract(TokenBatchKind::TheHive, 5);
    assert!(matches!(
        assert_token_contract(&p, 1, "flying_wasp"),
        TokenContractVerdict::Passed(_)
    ));
    "assert:hive_ok".to_owned()
}

fn aa24_hive_assert_insufficient_mana() -> String {
    let p = prepare_token_contract(TokenBatchKind::TheHive, 4);
    assert_eq!(
        assert_token_contract(&p, 1, "flying_wasp"),
        TokenContractVerdict::InsufficientMana
    );
    "assert:hive_mana".to_owned()
}

fn aa25_hive_assert_wrong_tag() -> String {
    let p = prepare_token_contract(TokenBatchKind::TheHive, 5);
    assert_eq!(
        assert_token_contract(&p, 1, "wrong_tag"),
        TokenContractVerdict::OutputMismatch
    );
    "assert:hive_tag".to_owned()
}

fn aa26_sacred_cat_prep_uses_graveyard() -> String {
    let p = prepare_token_contract(TokenBatchKind::SacredCatEmbalm, 1);
    assert_eq!(p.source_zone, ZoneKind::Graveyard);
    "prep:cat".to_owned()
}

fn aa27_sacred_cat_assert_passes() -> String {
    let p = prepare_token_contract(TokenBatchKind::SacredCatEmbalm, 1);
    assert!(matches!(
        assert_token_contract(&p, 1, "lifelink_zombie_cat"),
        TokenContractVerdict::Passed(_)
    ));
    "assert:cat_ok".to_owned()
}

fn aa28_sacred_cat_wrong_zone_battlefield() -> String {
    let mut p = prepare_token_contract(TokenBatchKind::SacredCatEmbalm, 1);
    p.source_zone = ZoneKind::Battlefield;
    assert!(matches!(
        assert_token_contract(&p, 1, "lifelink_zombie_cat"),
        TokenContractVerdict::WrongZone { .. }
    ));
    "assert:cat_zone".to_owned()
}

fn aa29_sacred_cat_insufficient_mana() -> String {
    let p = prepare_token_contract(TokenBatchKind::SacredCatEmbalm, 0);
    assert_eq!(
        assert_token_contract(&p, 1, "lifelink_zombie_cat"),
        TokenContractVerdict::InsufficientMana
    );
    "assert:cat_mana".to_owned()
}

fn aa30_brood_returns_and_loses_one_life() -> String {
    let out = run_brood_of_cockroaches_contract(PlayerId(1), ObjectId(55), 20);
    assert_eq!(out.returned_count, 1);
    assert_eq!(out.owner_life_after, 19);
    assert!(out.queue_empty_after);
    "brood:19".to_owned()
}

fn aa31_brood_from_commander_life() -> String {
    let out = run_brood_of_cockroaches_contract(PlayerId(2), ObjectId(56), 40);
    assert_eq!(out.owner_life_after, 39);
    "brood:39".to_owned()
}

fn aa32_brood_from_one_life_hits_zero() -> String {
    let out = run_brood_of_cockroaches_contract(PlayerId(1), ObjectId(57), 1);
    assert_eq!(out.owner_life_after, 0);
    "brood:0".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Energy {E} & Rad Player Counters (CR 122.1, 725)
// ---------------------------------------------------------------------------

fn aa33_energy_starts_zero() -> String {
    let st = PlayerEnergyRadState::new();
    assert_eq!(st.energy, 0);
    assert_eq!(st.rad, 0);
    "e:0".to_owned()
}

fn aa34_energy_add_accumulates() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Energy, 2);
    st.add_counters(WaveAAPlayerCounterKind::Energy, 3);
    assert_eq!(st.energy, 5);
    "e:5".to_owned()
}

fn aa35_energy_spend_succeeds() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Energy, 4);
    assert_eq!(st.spend_energy(3).unwrap(), 1);
    assert_eq!(st.energy, 1);
    "e:rem1".to_owned()
}

fn aa36_energy_spend_exact_to_zero() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Energy, 2);
    assert_eq!(st.spend_energy(2).unwrap(), 0);
    "e:rem0".to_owned()
}

fn aa37_energy_spend_insufficient_fails_closed() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Energy, 1);
    assert_eq!(
        st.spend_energy(3).unwrap_err(),
        EnergyError::InsufficientEnergy {
            required: 3,
            available: 1
        }
    );
    assert_eq!(st.energy, 1);
    "e:err".to_owned()
}

fn aa38_energy_spend_zero_noop() -> String {
    let mut st = PlayerEnergyRadState::new();
    assert_eq!(st.spend_energy(0).unwrap(), 0);
    "e:spend0".to_owned()
}

fn aa39_rad_add_accumulates() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Rad, 3);
    st.add_counters(WaveAAPlayerCounterKind::Rad, 2);
    assert_eq!(st.rad, 5);
    "rad:5".to_owned()
}

fn aa40_rad_all_nonlands_mill_and_remove() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Rad, 3);
    let (res, life) = st.resolve_rad_precombat_main(&[false, false, false], 20);
    assert_eq!(res.milled_cards, 3);
    assert_eq!(res.nonland_milled, 3);
    assert_eq!(res.life_lost, 3);
    assert_eq!(res.remaining_rad, 0);
    assert_eq!(life, 17);
    "rad:all_nl".to_owned()
}

fn aa41_rad_all_lands_no_loss_keeps_rad() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Rad, 2);
    let (res, life) = st.resolve_rad_precombat_main(&[true, true], 20);
    assert_eq!(res.milled_cards, 2);
    assert_eq!(res.nonland_milled, 0);
    assert_eq!(res.life_lost, 0);
    assert_eq!(res.remaining_rad, 2);
    assert_eq!(life, 20);
    "rad:all_land".to_owned()
}

fn aa42_rad_mixed_lands_and_nonlands() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Rad, 4);
    let (res, life) = st.resolve_rad_precombat_main(&[true, false, true, false], 20);
    assert_eq!(res.nonland_milled, 2);
    assert_eq!(res.rad_removed, 2);
    assert_eq!(res.remaining_rad, 2);
    assert_eq!(life, 18);
    "rad:mix".to_owned()
}

fn aa43_rad_capped_by_library_size() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Rad, 5);
    let (res, life) = st.resolve_rad_precombat_main(&[false, true], 20);
    assert_eq!(res.milled_cards, 2);
    assert_eq!(res.nonland_milled, 1);
    assert_eq!(res.remaining_rad, 4);
    assert_eq!(life, 19);
    "rad:lib_cap".to_owned()
}

fn aa44_rad_empty_library_noop() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Rad, 3);
    let (res, life) = st.resolve_rad_precombat_main(&[], 20);
    assert_eq!(res.milled_cards, 0);
    assert_eq!(res.remaining_rad, 3);
    assert_eq!(life, 20);
    "rad:empty_lib".to_owned()
}

fn aa45_rad_zero_counters_noop() -> String {
    let mut st = PlayerEnergyRadState::new();
    let (res, life) = st.resolve_rad_precombat_main(&[false, false], 20);
    assert_eq!(res.milled_cards, 0);
    assert_eq!(life, 20);
    "rad:zero".to_owned()
}

fn aa46_energy_saturates_overflow() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Energy, u32::MAX);
    st.add_counters(WaveAAPlayerCounterKind::Energy, 5);
    assert_eq!(st.energy, u32::MAX);
    "e:sat".to_owned()
}

fn aa47_rad_saturates_overflow() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Rad, u32::MAX);
    st.add_counters(WaveAAPlayerCounterKind::Rad, 5);
    assert_eq!(st.rad, u32::MAX);
    "rad:sat".to_owned()
}

fn aa48_energy_and_rad_independent() -> String {
    let mut st = PlayerEnergyRadState::new();
    st.add_counters(WaveAAPlayerCounterKind::Energy, 3);
    st.add_counters(WaveAAPlayerCounterKind::Rad, 2);
    let _ = st.spend_energy(2).unwrap();
    assert_eq!((st.energy, st.rad), (1, 2));
    "e_rad:indep".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Possible-Set Combinatorics, Pair Check & Runner Diagnostics
// ---------------------------------------------------------------------------

fn aa49_possible_sets_order_insensitive_match() -> String {
    let exp: &[&[&str]] = &[&["a", "b"], &["c"]];
    let act: &[&[&str]] = &[&["C"], &["B", "A"]];
    assert!(assert_possible_sets_equal(exp, act));
    "sets:match".to_owned()
}

fn aa50_possible_sets_mismatch_false() -> String {
    let exp: &[&[&str]] = &[&["a", "b"]];
    let act: &[&[&str]] = &[&["a", "c"]];
    assert!(!assert_possible_sets_equal(exp, act));
    "sets:diff".to_owned()
}

fn aa51_possible_sets_empty_equal() -> String {
    assert!(assert_possible_sets_equal(&[], &[]));
    "sets:empty".to_owned()
}

fn aa52_possible_sets_different_cardinality() -> String {
    let exp: &[&[&str]] = &[&["a"]];
    let act: &[&[&str]] = &[&["a"], &["b"]];
    assert!(!assert_possible_sets_equal(exp, act));
    "sets:card".to_owned()
}

fn aa53_check_pair_exact_match() -> String {
    assert!(check_pair_equal("Alpha", "Alpha"));
    "pair:exact".to_owned()
}

fn aa54_check_pair_trimmed_icase() -> String {
    assert!(check_pair_equal("  bolt ", "BOLT"));
    "pair:trim".to_owned()
}

fn aa55_check_pair_mismatch() -> String {
    assert!(!check_pair_equal("Island", "Mountain"));
    "pair:diff".to_owned()
}

fn aa56_check_pair_empty_equal() -> String {
    assert!(check_pair_equal("", "   "));
    "pair:empty".to_owned()
}

fn aa57_runner_summary_all_pass() -> String {
    let s = summarize_runner_results(&[true, true, true]);
    assert_eq!(s.total_cases, 3);
    assert_eq!(s.passed, 3);
    assert_eq!(s.failed, 0);
    assert!(s.all_passed);
    "run:all_ok".to_owned()
}

fn aa58_runner_summary_with_failure() -> String {
    let s = summarize_runner_results(&[true, false, true]);
    assert_eq!(s.passed, 2);
    assert_eq!(s.failed, 1);
    assert!(!s.all_passed);
    "run:1_fail".to_owned()
}

fn aa59_runner_summary_all_fail() -> String {
    let s = summarize_runner_results(&[false, false]);
    assert_eq!(s.passed, 0);
    assert_eq!(s.failed, 2);
    assert!(!s.all_passed);
    "run:all_fail".to_owned()
}

fn aa60_runner_summary_empty() -> String {
    let s = summarize_runner_results(&[]);
    assert_eq!(s.total_cases, 0);
    assert!(s.all_passed);
    "run:empty".to_owned()
}

fn aa61_expected_fail_rejected() -> String {
    assert_eq!(
        verify_expected_failure(true),
        ExpectedFailVerdict::RejectedAsExpected
    );
    "fail:ok".to_owned()
}

fn aa62_expected_fail_unexpected_success() -> String {
    assert_eq!(
        verify_expected_failure(false),
        ExpectedFailVerdict::UnexpectedSuccess
    );
    "fail:bad".to_owned()
}

fn aa63_possible_sets_dedups_within_set() -> String {
    let exp: &[&[&str]] = &[&["x", "x", "y"]];
    let act: &[&[&str]] = &[&["y", "x"]];
    assert!(assert_possible_sets_equal(exp, act));
    "sets:dedup".to_owned()
}

fn aa64_this_town_max_discount_keeps_valid() -> String {
    let out = resolve_this_town_bounce(3, 3, true, 2);
    assert_eq!(out.final_generic, 0);
    assert!(out.targets_valid);
    "town:0".to_owned()
}

#[test]
fn wave_aa_64_scenarios_deterministic_parity() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        (
            "aa01_whirlwind_basic_reduction",
            aa01_whirlwind_basic_reduction,
        ),
        (
            "aa02_whirlwind_floors_at_zero",
            aa02_whirlwind_floors_at_zero,
        ),
        (
            "aa03_whirlwind_tax_then_reduction",
            aa03_whirlwind_tax_then_reduction,
        ),
        ("aa04_whirlwind_zero_inputs", aa04_whirlwind_zero_inputs),
        (
            "aa05_whirlwind_saturating_tax",
            aa05_whirlwind_saturating_tax,
        ),
        (
            "aa06_this_town_discounted_self_bounce",
            aa06_this_town_discounted_self_bounce,
        ),
        (
            "aa07_this_town_full_cost_no_self_bounce",
            aa07_this_town_full_cost_no_self_bounce,
        ),
        (
            "aa08_this_town_single_target_valid",
            aa08_this_town_single_target_valid,
        ),
        (
            "aa09_this_town_zero_targets_invalid",
            aa09_this_town_zero_targets_invalid,
        ),
        (
            "aa10_this_town_three_targets_invalid",
            aa10_this_town_three_targets_invalid,
        ),
        (
            "aa11_this_town_excess_discount_floors_zero",
            aa11_this_town_excess_discount_floors_zero,
        ),
        (
            "aa12_custom_spell_instant_in_hand",
            aa12_custom_spell_instant_in_hand,
        ),
        (
            "aa13_custom_spell_sorcery_in_hand",
            aa13_custom_spell_sorcery_in_hand,
        ),
        (
            "aa14_custom_spell_name_preserved",
            aa14_custom_spell_name_preserved,
        ),
        ("aa15_custom_spell_zero_mv", aa15_custom_spell_zero_mv),
        (
            "aa16_whirlwind_reduction_equals_base",
            aa16_whirlwind_reduction_equals_base,
        ),
        (
            "aa17_memorial_prep_uses_battlefield",
            aa17_memorial_prep_uses_battlefield,
        ),
        ("aa18_memorial_assert_passes", aa18_memorial_assert_passes),
        (
            "aa19_memorial_assert_insufficient_mana",
            aa19_memorial_assert_insufficient_mana,
        ),
        (
            "aa20_memorial_assert_wrong_zone",
            aa20_memorial_assert_wrong_zone,
        ),
        (
            "aa21_memorial_assert_output_mismatch",
            aa21_memorial_assert_output_mismatch,
        ),
        (
            "aa22_hive_prep_uses_battlefield",
            aa22_hive_prep_uses_battlefield,
        ),
        ("aa23_hive_assert_passes", aa23_hive_assert_passes),
        (
            "aa24_hive_assert_insufficient_mana",
            aa24_hive_assert_insufficient_mana,
        ),
        ("aa25_hive_assert_wrong_tag", aa25_hive_assert_wrong_tag),
        (
            "aa26_sacred_cat_prep_uses_graveyard",
            aa26_sacred_cat_prep_uses_graveyard,
        ),
        (
            "aa27_sacred_cat_assert_passes",
            aa27_sacred_cat_assert_passes,
        ),
        (
            "aa28_sacred_cat_wrong_zone_battlefield",
            aa28_sacred_cat_wrong_zone_battlefield,
        ),
        (
            "aa29_sacred_cat_insufficient_mana",
            aa29_sacred_cat_insufficient_mana,
        ),
        (
            "aa30_brood_returns_and_loses_one_life",
            aa30_brood_returns_and_loses_one_life,
        ),
        (
            "aa31_brood_from_commander_life",
            aa31_brood_from_commander_life,
        ),
        (
            "aa32_brood_from_one_life_hits_zero",
            aa32_brood_from_one_life_hits_zero,
        ),
        ("aa33_energy_starts_zero", aa33_energy_starts_zero),
        ("aa34_energy_add_accumulates", aa34_energy_add_accumulates),
        ("aa35_energy_spend_succeeds", aa35_energy_spend_succeeds),
        (
            "aa36_energy_spend_exact_to_zero",
            aa36_energy_spend_exact_to_zero,
        ),
        (
            "aa37_energy_spend_insufficient_fails_closed",
            aa37_energy_spend_insufficient_fails_closed,
        ),
        ("aa38_energy_spend_zero_noop", aa38_energy_spend_zero_noop),
        ("aa39_rad_add_accumulates", aa39_rad_add_accumulates),
        (
            "aa40_rad_all_nonlands_mill_and_remove",
            aa40_rad_all_nonlands_mill_and_remove,
        ),
        (
            "aa41_rad_all_lands_no_loss_keeps_rad",
            aa41_rad_all_lands_no_loss_keeps_rad,
        ),
        (
            "aa42_rad_mixed_lands_and_nonlands",
            aa42_rad_mixed_lands_and_nonlands,
        ),
        (
            "aa43_rad_capped_by_library_size",
            aa43_rad_capped_by_library_size,
        ),
        ("aa44_rad_empty_library_noop", aa44_rad_empty_library_noop),
        ("aa45_rad_zero_counters_noop", aa45_rad_zero_counters_noop),
        (
            "aa46_energy_saturates_overflow",
            aa46_energy_saturates_overflow,
        ),
        ("aa47_rad_saturates_overflow", aa47_rad_saturates_overflow),
        (
            "aa48_energy_and_rad_independent",
            aa48_energy_and_rad_independent,
        ),
        (
            "aa49_possible_sets_order_insensitive_match",
            aa49_possible_sets_order_insensitive_match,
        ),
        (
            "aa50_possible_sets_mismatch_false",
            aa50_possible_sets_mismatch_false,
        ),
        (
            "aa51_possible_sets_empty_equal",
            aa51_possible_sets_empty_equal,
        ),
        (
            "aa52_possible_sets_different_cardinality",
            aa52_possible_sets_different_cardinality,
        ),
        ("aa53_check_pair_exact_match", aa53_check_pair_exact_match),
        (
            "aa54_check_pair_trimmed_icase",
            aa54_check_pair_trimmed_icase,
        ),
        ("aa55_check_pair_mismatch", aa55_check_pair_mismatch),
        ("aa56_check_pair_empty_equal", aa56_check_pair_empty_equal),
        ("aa57_runner_summary_all_pass", aa57_runner_summary_all_pass),
        (
            "aa58_runner_summary_with_failure",
            aa58_runner_summary_with_failure,
        ),
        ("aa59_runner_summary_all_fail", aa59_runner_summary_all_fail),
        ("aa60_runner_summary_empty", aa60_runner_summary_empty),
        ("aa61_expected_fail_rejected", aa61_expected_fail_rejected),
        (
            "aa62_expected_fail_unexpected_success",
            aa62_expected_fail_unexpected_success,
        ),
        (
            "aa63_possible_sets_dedups_within_set",
            aa63_possible_sets_dedups_within_set,
        ),
        (
            "aa64_this_town_max_discount_keeps_valid",
            aa64_this_town_max_discount_keeps_valid,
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
    println!("G182_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}

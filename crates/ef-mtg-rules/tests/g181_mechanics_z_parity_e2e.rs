//! Wave G181.2 (`Wave Z`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Custom Card/Permanent Factories, Deck Loading & Setup State (CR 100, 103, 110)
//! 2. Token/Card Image Numbers, Error-Ability Guard & State Verification (CR 111, 704, 104)
//! 3. Pain/Shock Life-Damage & Multi-Step Tribal/Combo Triggers (CR 118, 120, 603)
//! 4. Parameterized Scenario Lifecycle & Batch Execution Contracts (CR 601, 608)

#![forbid(unsafe_code)]

use ef_mtg_rules::g181_factories_combos_state_lifecycle::{
    ErrorAbilityGuard, ErrorAbilityVerdict, FactorySetupState, ImageNumberRecord, LifecycleError,
    LifecyclePhase, ScenarioLifecycleHarness, StateCheckSnapshot, evaluate_ruffian_smasher_combat,
    resolve_daxos_and_vampire_gain, resolve_dragon_tribal_count, resolve_goblin_combo_count,
    resolve_pain_then_shock, resolve_triplets_lock, resolve_witness_recursion, run_lifecycle_batch,
    verify_image_number, verify_state_snapshot,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn img(set: &str, num: u32, is_token: bool) -> ImageNumberRecord {
    ImageNumberRecord {
        card_name: "Sample".to_owned(),
        set_code: set.to_owned(),
        collector_number: num,
        is_token,
    }
}

fn snap(life_a: i32, life_b: i32, turn: u32, battlefield_count: usize) -> StateCheckSnapshot {
    StateCheckSnapshot {
        life_a,
        life_b,
        turn,
        battlefield_count,
    }
}

// ---------------------------------------------------------------------------
// Pillar 1: Custom Card/Permanent Factories, Deck Loading & Setup State
// ---------------------------------------------------------------------------

fn z01_factory_starts_uninitialized() -> String {
    let f = FactorySetupState::new();
    assert!(!f.initialized);
    assert!(f.deck_a.is_none());
    assert!(f.cards.is_empty());
    "fac:init0".to_owned()
}

fn z02_factory_init_game_marks_ready() -> String {
    let mut f = FactorySetupState::new();
    f.init_game();
    assert!(f.initialized);
    "fac:ready".to_owned()
}

fn z03_factory_set_deck_player_a() -> String {
    let mut f = FactorySetupState::new();
    f.set_deck_player_a("Izzet Control", 60);
    let d = f.deck_a.unwrap();
    assert_eq!(d.player, PlayerId(1));
    assert_eq!(d.deck_name, "Izzet Control");
    assert_eq!(d.card_count, 60);
    "fac:deck60".to_owned()
}

fn z04_factory_deck_overwrite() -> String {
    let mut f = FactorySetupState::new();
    f.set_deck_player_a("Old", 60);
    f.set_deck_player_a("Commander", 100);
    assert_eq!(f.deck_a.unwrap().card_count, 100);
    "fac:deck100".to_owned()
}

fn z05_factory_prepare_custom_card_in_hand() -> String {
    let mut f = FactorySetupState::new();
    f.prepare_custom_card_in_hand("Test Bolt", 1);
    assert_eq!(f.cards.len(), 1);
    assert_eq!(f.cards[0].zone, ZoneKind::Hand);
    assert!(!f.cards[0].is_creature);
    "fac:hand_card".to_owned()
}

fn z06_factory_prepare_custom_creature() -> String {
    let mut f = FactorySetupState::new();
    f.prepare_custom_permanent("Bear", 2, 2, 2, true);
    assert_eq!(f.battlefield_creature_count(), 1);
    assert_eq!((f.cards[0].power, f.cards[0].toughness), (2, 2));
    "fac:bf_creature".to_owned()
}

fn z07_factory_prepare_custom_noncreature_permanent() -> String {
    let mut f = FactorySetupState::new();
    f.prepare_custom_permanent("Relic", 3, 0, 0, false);
    assert_eq!(f.battlefield_creature_count(), 0);
    assert_eq!(f.cards[0].zone, ZoneKind::Battlefield);
    "fac:bf_artifact".to_owned()
}

fn z08_factory_multiple_creatures_counted() -> String {
    let mut f = FactorySetupState::new();
    f.prepare_custom_permanent("C1", 1, 1, 1, true);
    f.prepare_custom_permanent("C2", 2, 2, 2, true);
    f.prepare_custom_card_in_hand("Spell", 1);
    assert_eq!(f.battlefield_creature_count(), 2);
    "fac:2_creatures".to_owned()
}

fn z09_factory_set_library_player_a() -> String {
    let mut f = FactorySetupState::new();
    f.set_library(PlayerId(1), &["Island", "Bolt"]);
    assert_eq!(f.libraries[&1], vec!["Island", "Bolt"]);
    "fac:lib_a".to_owned()
}

fn z10_factory_set_library_multiple_players() -> String {
    let mut f = FactorySetupState::new();
    f.set_library(PlayerId(1), &["Island"]);
    f.set_library(PlayerId(2), &["Swamp", "Mountain"]);
    assert_eq!(f.libraries.len(), 2);
    assert_eq!(f.libraries[&2].len(), 2);
    "fac:lib_ab".to_owned()
}

fn z11_factory_library_overwrite() -> String {
    let mut f = FactorySetupState::new();
    f.set_library(PlayerId(1), &["A", "B"]);
    f.set_library(PlayerId(1), &["C"]);
    assert_eq!(f.libraries[&1], vec!["C"]);
    "fac:lib_overwrite".to_owned()
}

fn z12_factory_empty_library_stored() -> String {
    let mut f = FactorySetupState::new();
    f.set_library(PlayerId(3), &[]);
    assert!(f.libraries[&3].is_empty());
    "fac:lib_empty".to_owned()
}

fn z13_factory_custom_card_mana_value_preserved() -> String {
    let mut f = FactorySetupState::new();
    f.prepare_custom_card_in_hand("Apex", 7);
    assert_eq!(f.cards[0].mana_value, 7);
    "fac:mv7".to_owned()
}

fn z14_factory_negative_power_creature_supported() -> String {
    let mut f = FactorySetupState::new();
    f.prepare_custom_permanent("Weak", 1, -1, 3, true);
    assert_eq!((f.cards[0].power, f.cards[0].toughness), (-1, 3));
    "fac:neg_p".to_owned()
}

fn z15_factory_full_setup_sequence() -> String {
    let mut f = FactorySetupState::new();
    f.init_game();
    f.set_deck_player_a("TestDeck", 40);
    f.set_library(PlayerId(1), &["Plains"]);
    f.prepare_custom_card_in_hand("Sword", 1);
    f.prepare_custom_permanent("Knight", 2, 2, 2, true);
    assert!(f.initialized && f.cards.len() == 2 && f.libraries.len() == 1);
    "fac:full".to_owned()
}

fn z16_factory_non_creature_not_counted_as_creature() -> String {
    let mut f = FactorySetupState::new();
    f.prepare_custom_permanent("Enchant", 3, 0, 0, false);
    assert_eq!(f.battlefield_creature_count(), 0);
    "fac:no_cr".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Image Numbers, Error-Ability Guard & State Verification
// ---------------------------------------------------------------------------

fn z17_image_number_exact_match() -> String {
    assert!(verify_image_number(&img("MH3", 123, false), "MH3", 123));
    "img:exact".to_owned()
}

fn z18_image_number_case_insensitive_set() -> String {
    assert!(verify_image_number(&img("mh3", 45, true), "MH3", 45));
    "img:icase".to_owned()
}

fn z19_image_number_wrong_set_fails() -> String {
    assert!(!verify_image_number(&img("MH2", 123, false), "MH3", 123));
    "img:bad_set".to_owned()
}

fn z20_image_number_wrong_collector_fails() -> String {
    assert!(!verify_image_number(&img("MH3", 124, false), "MH3", 123));
    "img:bad_num".to_owned()
}

fn z21_error_guard_starts_empty() -> String {
    let g = ErrorAbilityGuard::new();
    assert_eq!(g.check_ability("boom"), ErrorAbilityVerdict::NotFlagged);
    "errg:empty".to_owned()
}

fn z22_error_guard_flags_and_rejects() -> String {
    let mut g = ErrorAbilityGuard::new();
    g.flag_error_ability("IllegalCost");
    assert_eq!(
        g.check_ability("illegalcost"),
        ErrorAbilityVerdict::RejectedAsExpected
    );
    "errg:rejected".to_owned()
}

fn z23_error_guard_unrelated_not_flagged() -> String {
    let mut g = ErrorAbilityGuard::new();
    g.flag_error_ability("A");
    assert_eq!(g.check_ability("B"), ErrorAbilityVerdict::NotFlagged);
    "errg:other".to_owned()
}

fn z24_error_guard_multiple_entries() -> String {
    let mut g = ErrorAbilityGuard::new();
    g.flag_error_ability("A");
    g.flag_error_ability("B");
    assert_eq!(
        g.check_ability("A"),
        ErrorAbilityVerdict::RejectedAsExpected
    );
    assert_eq!(
        g.check_ability("B"),
        ErrorAbilityVerdict::RejectedAsExpected
    );
    "errg:multi".to_owned()
}

fn z25_state_snapshot_exact_match() -> String {
    assert!(verify_state_snapshot(
        snap(20, 17, 2, 4),
        snap(20, 17, 2, 4)
    ));
    "snap:match".to_owned()
}

fn z26_state_snapshot_life_mismatch() -> String {
    assert!(!verify_state_snapshot(
        snap(20, 17, 2, 4),
        snap(20, 18, 2, 4)
    ));
    "snap:life_diff".to_owned()
}

fn z27_state_snapshot_turn_mismatch() -> String {
    assert!(!verify_state_snapshot(
        snap(20, 20, 1, 2),
        snap(20, 20, 2, 2)
    ));
    "snap:turn_diff".to_owned()
}

fn z28_state_snapshot_battlefield_mismatch() -> String {
    assert!(!verify_state_snapshot(
        snap(20, 20, 1, 2),
        snap(20, 20, 1, 3)
    ));
    "snap:bf_diff".to_owned()
}

fn z29_ruffian_trample_spills_over() -> String {
    assert_eq!(evaluate_ruffian_smasher_combat(6, true, 2), (4, true));
    "ruf:4_lethal".to_owned()
}

fn z30_ruffian_no_trample_zero_spill() -> String {
    assert_eq!(evaluate_ruffian_smasher_combat(6, false, 2), (0, true));
    "ruf:0_lethal".to_owned()
}

fn z31_ruffian_blocked_survives_when_under_toughness() -> String {
    assert_eq!(evaluate_ruffian_smasher_combat(3, true, 5), (0, false));
    "ruf:alive".to_owned()
}

fn z32_ruffian_exact_lethal_no_spill() -> String {
    assert_eq!(evaluate_ruffian_smasher_combat(4, true, 4), (0, true));
    "ruf:exact".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Pain/Shock Life-Damage & Multi-Step Tribal/Combo Triggers
// ---------------------------------------------------------------------------

fn z33_pain_then_shock_reduces_life() -> String {
    assert_eq!(resolve_pain_then_shock(20, 1, 2), 17);
    "ps:17".to_owned()
}

fn z34_pain_then_shock_zero_damage() -> String {
    assert_eq!(resolve_pain_then_shock(20, 0, 0), 20);
    "ps:20".to_owned()
}

fn z35_pain_then_shock_can_go_negative() -> String {
    assert_eq!(resolve_pain_then_shock(2, 1, 2), -1);
    "ps:neg1".to_owned()
}

fn z36_pain_then_shock_only_shock() -> String {
    assert_eq!(resolve_pain_then_shock(40, 0, 2), 38);
    "ps:38".to_owned()
}

fn z37_triplets_lock_active_on_own_turn() -> String {
    assert!(resolve_triplets_lock(true, true));
    "trip:on".to_owned()
}

fn z38_triplets_lock_inactive_off_turn() -> String {
    assert!(!resolve_triplets_lock(false, true));
    "trip:off_turn".to_owned()
}

fn z39_triplets_lock_inactive_no_spells() -> String {
    assert!(!resolve_triplets_lock(true, false));
    "trip:no_spells".to_owned()
}

fn z40_dragon_tribal_combines_hand_and_bf() -> String {
    assert_eq!(resolve_dragon_tribal_count(2, 3), 5);
    "drag:5".to_owned()
}

fn z41_dragon_tribal_zero_count() -> String {
    assert_eq!(resolve_dragon_tribal_count(0, 0), 0);
    "drag:0".to_owned()
}

fn z42_goblin_combo_multiplies() -> String {
    assert_eq!(resolve_goblin_combo_count(4, 3), 12);
    "gob:12".to_owned()
}

fn z43_goblin_combo_saturates() -> String {
    assert_eq!(resolve_goblin_combo_count(u32::MAX, 2), u32::MAX);
    "gob:sat".to_owned()
}

fn z44_daxos_and_vampire_gain_and_exp() -> String {
    assert_eq!(resolve_daxos_and_vampire_gain(20, 4), (24, 4));
    "dax:24_4".to_owned()
}

fn z45_daxos_and_vampire_zero_casts() -> String {
    assert_eq!(resolve_daxos_and_vampire_gain(20, 0), (20, 0));
    "dax:20_0".to_owned()
}

fn z46_witness_recursion_preserves_order() -> String {
    let out = resolve_witness_recursion(&[ObjectId(3), ObjectId(1), ObjectId(2)]);
    assert_eq!(out, vec![ObjectId(3), ObjectId(1), ObjectId(2)]);
    "wit:order".to_owned()
}

fn z47_witness_recursion_dedups() -> String {
    let out = resolve_witness_recursion(&[ObjectId(5), ObjectId(5), ObjectId(6)]);
    assert_eq!(out, vec![ObjectId(5), ObjectId(6)]);
    "wit:dedup".to_owned()
}

fn z48_witness_recursion_empty() -> String {
    assert!(resolve_witness_recursion(&[]).is_empty());
    "wit:empty".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Parameterized Scenario Lifecycle & Batch Execution Contracts
// ---------------------------------------------------------------------------

fn z49_make_tester_starts_created() -> String {
    let h = ScenarioLifecycleHarness::make_tester("case_1").unwrap();
    assert_eq!(h.phase, LifecyclePhase::Created);
    assert_eq!(h.runs, 0);
    "lc:created".to_owned()
}

fn z50_make_tester_empty_name_rejected() -> String {
    assert_eq!(
        ScenarioLifecycleHarness::make_tester("   ").unwrap_err(),
        LifecycleError::MissingCaseName
    );
    "lc:empty_err".to_owned()
}

fn z51_prepare_transitions_to_prepared() -> String {
    let mut h = ScenarioLifecycleHarness::make_tester("case_2").unwrap();
    h.prepare().unwrap();
    assert_eq!(h.phase, LifecyclePhase::Prepared);
    "lc:prepared".to_owned()
}

fn z52_double_prepare_rejected() -> String {
    let mut h = ScenarioLifecycleHarness::make_tester("case_3").unwrap();
    h.prepare().unwrap();
    assert_eq!(
        h.prepare().unwrap_err(),
        LifecycleError::InvalidTransition {
            from: LifecyclePhase::Prepared,
            to: LifecyclePhase::Prepared
        }
    );
    "lc:dbl_prep".to_owned()
}

fn z53_execute_before_prepare_rejected() -> String {
    let mut h = ScenarioLifecycleHarness::make_tester("case_4").unwrap();
    assert_eq!(
        h.execute_single().unwrap_err(),
        LifecycleError::InvalidTransition {
            from: LifecyclePhase::Created,
            to: LifecyclePhase::Executed
        }
    );
    "lc:exec_early".to_owned()
}

fn z54_execute_increments_runs() -> String {
    let mut h = ScenarioLifecycleHarness::make_tester("case_5").unwrap();
    h.prepare().unwrap();
    assert_eq!(h.execute_single().unwrap(), 1);
    assert_eq!(h.execute_single().unwrap(), 2);
    assert_eq!(h.phase, LifecyclePhase::Executed);
    "lc:exec2".to_owned()
}

fn z55_finish_transitions_to_finished() -> String {
    let mut h = ScenarioLifecycleHarness::make_tester("case_6").unwrap();
    h.prepare().unwrap();
    let _ = h.execute_single().unwrap();
    assert_eq!(h.finish().unwrap(), LifecyclePhase::Finished);
    "lc:finished".to_owned()
}

fn z56_finish_before_execute_rejected() -> String {
    let mut h = ScenarioLifecycleHarness::make_tester("case_7").unwrap();
    h.prepare().unwrap();
    assert_eq!(
        h.finish().unwrap_err(),
        LifecycleError::InvalidTransition {
            from: LifecyclePhase::Prepared,
            to: LifecyclePhase::Finished
        }
    );
    "lc:fin_early".to_owned()
}

fn z57_finish_from_created_rejected() -> String {
    let mut h = ScenarioLifecycleHarness::make_tester("case_8").unwrap();
    assert_eq!(
        h.finish().unwrap_err(),
        LifecycleError::InvalidTransition {
            from: LifecyclePhase::Created,
            to: LifecyclePhase::Finished
        }
    );
    "lc:fin_created".to_owned()
}

fn z58_execute_after_finish_rejected() -> String {
    let mut h = ScenarioLifecycleHarness::make_tester("case_9").unwrap();
    h.prepare().unwrap();
    let _ = h.execute_single().unwrap();
    let _ = h.finish().unwrap();
    assert_eq!(
        h.execute_single().unwrap_err(),
        LifecycleError::InvalidTransition {
            from: LifecyclePhase::Finished,
            to: LifecyclePhase::Executed
        }
    );
    "lc:exec_done".to_owned()
}

fn z59_double_finish_rejected() -> String {
    let mut h = ScenarioLifecycleHarness::make_tester("case_10").unwrap();
    h.prepare().unwrap();
    let _ = h.execute_single().unwrap();
    let _ = h.finish().unwrap();
    assert_eq!(
        h.finish().unwrap_err(),
        LifecycleError::InvalidTransition {
            from: LifecyclePhase::Finished,
            to: LifecyclePhase::Finished
        }
    );
    "lc:dbl_fin".to_owned()
}

fn z60_batch_empty_succeeds_zero() -> String {
    assert_eq!(run_lifecycle_batch(&[]).unwrap(), 0);
    "batch:0".to_owned()
}

fn z61_batch_single_succeeds() -> String {
    assert_eq!(run_lifecycle_batch(&["one"]).unwrap(), 1);
    "batch:1".to_owned()
}

fn z62_batch_multiple_succeeds() -> String {
    assert_eq!(run_lifecycle_batch(&["a", "b", "c"]).unwrap(), 3);
    "batch:3".to_owned()
}

fn z63_batch_rejects_empty_entry() -> String {
    assert_eq!(
        run_lifecycle_batch(&["ok", ""]).unwrap_err(),
        LifecycleError::MissingCaseName
    );
    "batch:err".to_owned()
}

fn z64_tester_preserves_case_name() -> String {
    let h = ScenarioLifecycleHarness::make_tester("bolt_vs_bear").unwrap();
    assert_eq!(h.case_name, "bolt_vs_bear");
    "lc:name".to_owned()
}

#[test]
fn wave_z_64_scenarios_deterministic_parity() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        (
            "z01_factory_starts_uninitialized",
            z01_factory_starts_uninitialized,
        ),
        (
            "z02_factory_init_game_marks_ready",
            z02_factory_init_game_marks_ready,
        ),
        (
            "z03_factory_set_deck_player_a",
            z03_factory_set_deck_player_a,
        ),
        ("z04_factory_deck_overwrite", z04_factory_deck_overwrite),
        (
            "z05_factory_prepare_custom_card_in_hand",
            z05_factory_prepare_custom_card_in_hand,
        ),
        (
            "z06_factory_prepare_custom_creature",
            z06_factory_prepare_custom_creature,
        ),
        (
            "z07_factory_prepare_custom_noncreature_permanent",
            z07_factory_prepare_custom_noncreature_permanent,
        ),
        (
            "z08_factory_multiple_creatures_counted",
            z08_factory_multiple_creatures_counted,
        ),
        (
            "z09_factory_set_library_player_a",
            z09_factory_set_library_player_a,
        ),
        (
            "z10_factory_set_library_multiple_players",
            z10_factory_set_library_multiple_players,
        ),
        (
            "z11_factory_library_overwrite",
            z11_factory_library_overwrite,
        ),
        (
            "z12_factory_empty_library_stored",
            z12_factory_empty_library_stored,
        ),
        (
            "z13_factory_custom_card_mana_value_preserved",
            z13_factory_custom_card_mana_value_preserved,
        ),
        (
            "z14_factory_negative_power_creature_supported",
            z14_factory_negative_power_creature_supported,
        ),
        (
            "z15_factory_full_setup_sequence",
            z15_factory_full_setup_sequence,
        ),
        (
            "z16_factory_non_creature_not_counted_as_creature",
            z16_factory_non_creature_not_counted_as_creature,
        ),
        ("z17_image_number_exact_match", z17_image_number_exact_match),
        (
            "z18_image_number_case_insensitive_set",
            z18_image_number_case_insensitive_set,
        ),
        (
            "z19_image_number_wrong_set_fails",
            z19_image_number_wrong_set_fails,
        ),
        (
            "z20_image_number_wrong_collector_fails",
            z20_image_number_wrong_collector_fails,
        ),
        ("z21_error_guard_starts_empty", z21_error_guard_starts_empty),
        (
            "z22_error_guard_flags_and_rejects",
            z22_error_guard_flags_and_rejects,
        ),
        (
            "z23_error_guard_unrelated_not_flagged",
            z23_error_guard_unrelated_not_flagged,
        ),
        (
            "z24_error_guard_multiple_entries",
            z24_error_guard_multiple_entries,
        ),
        (
            "z25_state_snapshot_exact_match",
            z25_state_snapshot_exact_match,
        ),
        (
            "z26_state_snapshot_life_mismatch",
            z26_state_snapshot_life_mismatch,
        ),
        (
            "z27_state_snapshot_turn_mismatch",
            z27_state_snapshot_turn_mismatch,
        ),
        (
            "z28_state_snapshot_battlefield_mismatch",
            z28_state_snapshot_battlefield_mismatch,
        ),
        (
            "z29_ruffian_trample_spills_over",
            z29_ruffian_trample_spills_over,
        ),
        (
            "z30_ruffian_no_trample_zero_spill",
            z30_ruffian_no_trample_zero_spill,
        ),
        (
            "z31_ruffian_blocked_survives_when_under_toughness",
            z31_ruffian_blocked_survives_when_under_toughness,
        ),
        (
            "z32_ruffian_exact_lethal_no_spill",
            z32_ruffian_exact_lethal_no_spill,
        ),
        (
            "z33_pain_then_shock_reduces_life",
            z33_pain_then_shock_reduces_life,
        ),
        (
            "z34_pain_then_shock_zero_damage",
            z34_pain_then_shock_zero_damage,
        ),
        (
            "z35_pain_then_shock_can_go_negative",
            z35_pain_then_shock_can_go_negative,
        ),
        (
            "z36_pain_then_shock_only_shock",
            z36_pain_then_shock_only_shock,
        ),
        (
            "z37_triplets_lock_active_on_own_turn",
            z37_triplets_lock_active_on_own_turn,
        ),
        (
            "z38_triplets_lock_inactive_off_turn",
            z38_triplets_lock_inactive_off_turn,
        ),
        (
            "z39_triplets_lock_inactive_no_spells",
            z39_triplets_lock_inactive_no_spells,
        ),
        (
            "z40_dragon_tribal_combines_hand_and_bf",
            z40_dragon_tribal_combines_hand_and_bf,
        ),
        ("z41_dragon_tribal_zero_count", z41_dragon_tribal_zero_count),
        ("z42_goblin_combo_multiplies", z42_goblin_combo_multiplies),
        ("z43_goblin_combo_saturates", z43_goblin_combo_saturates),
        (
            "z44_daxos_and_vampire_gain_and_exp",
            z44_daxos_and_vampire_gain_and_exp,
        ),
        (
            "z45_daxos_and_vampire_zero_casts",
            z45_daxos_and_vampire_zero_casts,
        ),
        (
            "z46_witness_recursion_preserves_order",
            z46_witness_recursion_preserves_order,
        ),
        ("z47_witness_recursion_dedups", z47_witness_recursion_dedups),
        ("z48_witness_recursion_empty", z48_witness_recursion_empty),
        (
            "z49_make_tester_starts_created",
            z49_make_tester_starts_created,
        ),
        (
            "z50_make_tester_empty_name_rejected",
            z50_make_tester_empty_name_rejected,
        ),
        (
            "z51_prepare_transitions_to_prepared",
            z51_prepare_transitions_to_prepared,
        ),
        ("z52_double_prepare_rejected", z52_double_prepare_rejected),
        (
            "z53_execute_before_prepare_rejected",
            z53_execute_before_prepare_rejected,
        ),
        ("z54_execute_increments_runs", z54_execute_increments_runs),
        (
            "z55_finish_transitions_to_finished",
            z55_finish_transitions_to_finished,
        ),
        (
            "z56_finish_before_execute_rejected",
            z56_finish_before_execute_rejected,
        ),
        (
            "z57_finish_from_created_rejected",
            z57_finish_from_created_rejected,
        ),
        (
            "z58_execute_after_finish_rejected",
            z58_execute_after_finish_rejected,
        ),
        ("z59_double_finish_rejected", z59_double_finish_rejected),
        (
            "z60_batch_empty_succeeds_zero",
            z60_batch_empty_succeeds_zero,
        ),
        ("z61_batch_single_succeeds", z61_batch_single_succeeds),
        ("z62_batch_multiple_succeeds", z62_batch_multiple_succeeds),
        (
            "z63_batch_rejects_empty_entry",
            z63_batch_rejects_empty_entry,
        ),
        (
            "z64_tester_preserves_case_name",
            z64_tester_preserves_case_name,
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
    println!("G181_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}

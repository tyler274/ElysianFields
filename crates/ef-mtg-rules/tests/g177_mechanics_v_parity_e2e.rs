//! Wave G177.2 (`Wave V`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. The Ring Tempts You (CR 701.52): tiers 1-4, bearer selection/re-selection, skulk,
//!    loot, blocker sacrifice, 3-life loss
//! 2. Counterspell Legality & Stack Counter State (CR 701.5): target validation,
//!    uncounterable, Ward-vs-uncounterable, exile replacement
//! 3. Mutate Leave-Battlefield Interactions (CR 727.3c): Persist, Undying, Broodmoth,
//!    Mimic Vat/Imprint, Symbiote redirect, conditional return
//! 4. Freeze, Stun Stacking, Triggered Animation & Modal Validation (CR 611.2b, 700.2)

#![forbid(unsafe_code)]

use ef_mtg_rules::g158_morph_mutate_classes_split::WardOutcome;
use ef_mtg_rules::g172_vehicles_time_layers_split::ModalCastError;
use ef_mtg_rules::g177_ring_counterspell_mutate_freeze::{
    CounterspellOutcome, CounterspellTargetKind, FreezeAndStunState, MutateComponentRecord,
    MutateLtbContext, MutateLtbEffectKind, TriggeredAnimationState, WaveVRingTracker,
    check_counterspell_ward_interaction, evaluate_counterspell_cr701_5,
    is_counterspell_target_valid, resolve_mutate_ltb_cr727_3c, validate_choose_two_mode_cast,
    validate_multi_mode_cast, validate_single_mode_cast,
};
use ef_mtg_rules::ids::ObjectId;
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn stack_pair() -> [MutateComponentRecord; 2] {
    [
        MutateComponentRecord {
            object_id: ObjectId(10),
            is_token: false,
        },
        MutateComponentRecord {
            object_id: ObjectId(11),
            is_token: false,
        },
    ]
}

fn default_ctx() -> MutateLtbContext {
    MutateLtbContext {
        plus_one_counters: 0,
        minus_one_counters: 0,
        had_flying: false,
        condition_met: false,
    }
}

// ---------------------------------------------------------------------------
// Pillar 1: The Ring Tempts You (CR 701.52)
// ---------------------------------------------------------------------------

fn v01_ring_starts_untempted() -> String {
    let r = WaveVRingTracker::new();
    let s = r.snapshot();
    assert_eq!(s.unlocked_tier, 0);
    assert!(s.ring_bearer.is_none());
    assert!(!s.bearer_is_legendary);
    "ring:t0".to_owned()
}

fn v02_ring_tier1_makes_bearer_legendary() -> String {
    let mut r = WaveVRingTracker::new();
    let s = r.tempt(Some(ObjectId(1)));
    assert_eq!(s.unlocked_tier, 1);
    assert!(s.bearer_is_legendary);
    assert!(!s.attack_loot_unlocked);
    "ring:t1_legend".to_owned()
}

fn v03_ring_tier1_skulk_blocking_rule() -> String {
    let mut r = WaveVRingTracker::new();
    r.tempt(Some(ObjectId(1)));
    assert!(r.can_block_bearer(2, 2));
    assert!(r.can_block_bearer(1, 2));
    assert!(!r.can_block_bearer(3, 2));
    "ring:t1_skulk".to_owned()
}

fn v04_ring_tier2_unlocks_attack_loot() -> String {
    let mut r = WaveVRingTracker::new();
    r.tempt(Some(ObjectId(1)));
    let s = r.tempt(Some(ObjectId(1)));
    assert_eq!(s.unlocked_tier, 2);
    assert!(s.attack_loot_unlocked);
    assert!(r.on_bearer_attacks(ObjectId(1)));
    assert!(!r.on_bearer_attacks(ObjectId(9)));
    "ring:t2_loot".to_owned()
}

fn v05_ring_tier3_unlocks_block_sacrifice() -> String {
    let mut r = WaveVRingTracker::new();
    for _ in 0..3 {
        r.tempt(Some(ObjectId(1)));
    }
    assert!(r.on_bearer_becomes_blocked(ObjectId(1)));
    assert!(!r.on_bearer_becomes_blocked(ObjectId(2)));
    "ring:t3_sac".to_owned()
}

fn v06_ring_tier4_deals_3_life_loss() -> String {
    let mut r = WaveVRingTracker::new();
    for _ in 0..4 {
        r.tempt(Some(ObjectId(1)));
    }
    assert_eq!(r.on_bearer_combat_damage_player(ObjectId(1)), 3);
    assert_eq!(r.on_bearer_combat_damage_player(ObjectId(2)), 0);
    "ring:t4_loss3".to_owned()
}

fn v07_ring_tier_caps_at_4() -> String {
    let mut r = WaveVRingTracker::new();
    for _ in 0..7 {
        r.tempt(Some(ObjectId(1)));
    }
    assert_eq!(r.snapshot().unlocked_tier, 4);
    assert_eq!(r.inner.tempt_count, 7);
    "ring:cap4".to_owned()
}

fn v08_ring_reselect_bearer_moves_designation() -> String {
    let mut r = WaveVRingTracker::new();
    r.tempt(Some(ObjectId(1)));
    r.tempt(Some(ObjectId(2)));
    assert_eq!(r.snapshot().ring_bearer, Some(ObjectId(2)));
    assert!(!r.on_bearer_attacks(ObjectId(1)));
    assert!(r.on_bearer_attacks(ObjectId(2)));
    "ring:reselect".to_owned()
}

fn v09_ring_tempt_without_bearer_still_advances_tier() -> String {
    let mut r = WaveVRingTracker::new();
    let s = r.tempt(None);
    assert_eq!(s.unlocked_tier, 1);
    assert!(!s.bearer_is_legendary);
    assert!(!s.attack_loot_unlocked);
    "ring:no_bearer".to_owned()
}

fn v10_ring_clear_bearer_matching_id() -> String {
    let mut r = WaveVRingTracker::new();
    r.tempt(Some(ObjectId(5)));
    assert!(r.clear_bearer_if_matches(ObjectId(5)));
    assert!(r.snapshot().ring_bearer.is_none());
    "ring:cleared".to_owned()
}

fn v11_ring_clear_bearer_nonmatching_id_noop() -> String {
    let mut r = WaveVRingTracker::new();
    r.tempt(Some(ObjectId(5)));
    assert!(!r.clear_bearer_if_matches(ObjectId(9)));
    assert_eq!(r.snapshot().ring_bearer, Some(ObjectId(5)));
    "ring:noop".to_owned()
}

fn v12_ring_untempted_blocks_ignore_skulk() -> String {
    let r = WaveVRingTracker::new();
    assert!(r.can_block_bearer(99, 1));
    "ring:no_skulk".to_owned()
}

fn v13_ring_tier2_no_block_sacrifice_yet() -> String {
    let mut r = WaveVRingTracker::new();
    r.tempt(Some(ObjectId(1)));
    r.tempt(Some(ObjectId(1)));
    assert!(!r.on_bearer_becomes_blocked(ObjectId(1)));
    "ring:t2_no_sac".to_owned()
}

fn v14_ring_tier3_no_life_loss_yet() -> String {
    let mut r = WaveVRingTracker::new();
    for _ in 0..3 {
        r.tempt(Some(ObjectId(1)));
    }
    assert_eq!(r.on_bearer_combat_damage_player(ObjectId(1)), 0);
    "ring:t3_no_loss".to_owned()
}

fn v15_ring_cleared_bearer_keeps_unlocked_tier() -> String {
    let mut r = WaveVRingTracker::new();
    for _ in 0..4 {
        r.tempt(Some(ObjectId(1)));
    }
    assert!(r.clear_bearer_if_matches(ObjectId(1)));
    assert_eq!(r.snapshot().unlocked_tier, 4);
    assert_eq!(r.on_bearer_combat_damage_player(ObjectId(1)), 0);
    "ring:keeps_tier".to_owned()
}

fn v16_ring_new_bearer_inherits_tier4_immediately() -> String {
    let mut r = WaveVRingTracker::new();
    for _ in 0..4 {
        r.tempt(Some(ObjectId(1)));
    }
    r.tempt(Some(ObjectId(8)));
    assert_eq!(r.on_bearer_combat_damage_player(ObjectId(8)), 3);
    "ring:inherit_t4".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Counterspell Legality & Stack Counter State (CR 701.5)
// ---------------------------------------------------------------------------

fn v17_counter_spell_on_stack_to_graveyard() -> String {
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::SpellOnStack, false, false),
        CounterspellOutcome::CounteredToGraveyard
    );
    "ctr:spell_gy".to_owned()
}

fn v18_counter_ability_on_stack_to_graveyard() -> String {
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::AbilityOnStack, false, false),
        CounterspellOutcome::CounteredToGraveyard
    );
    "ctr:ability_gy".to_owned()
}

fn v19_counter_spell_with_exile_replacement() -> String {
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::SpellOnStack, false, true),
        CounterspellOutcome::CounteredToExile
    );
    "ctr:spell_exile".to_owned()
}

fn v20_counter_uncounterable_spell_bypasses() -> String {
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::SpellOnStack, true, false),
        CounterspellOutcome::BypassedUncounterable
    );
    "ctr:uncounterable".to_owned()
}

fn v21_counter_uncounterable_with_exile_still_bypasses() -> String {
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::SpellOnStack, true, true),
        CounterspellOutcome::BypassedUncounterable
    );
    "ctr:uncounterable_exile".to_owned()
}

fn v22_counter_permanent_on_battlefield_fizzles() -> String {
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::PermanentOnBattlefield, false, false),
        CounterspellOutcome::FizzledIllegalTarget
    );
    "ctr:perm_fizzle".to_owned()
}

fn v23_counter_missing_target_fizzles() -> String {
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::Missing, false, false),
        CounterspellOutcome::FizzledIllegalTarget
    );
    "ctr:missing_fizzle".to_owned()
}

fn v24_valid_target_predicate_spell() -> String {
    assert!(is_counterspell_target_valid(
        CounterspellTargetKind::SpellOnStack
    ));
    "ctr:valid_spell".to_owned()
}

fn v25_valid_target_predicate_ability() -> String {
    assert!(is_counterspell_target_valid(
        CounterspellTargetKind::AbilityOnStack
    ));
    "ctr:valid_ability".to_owned()
}

fn v26_invalid_target_predicate_permanent() -> String {
    assert!(!is_counterspell_target_valid(
        CounterspellTargetKind::PermanentOnBattlefield
    ));
    "ctr:invalid_perm".to_owned()
}

fn v27_invalid_target_predicate_missing() -> String {
    assert!(!is_counterspell_target_valid(
        CounterspellTargetKind::Missing
    ));
    "ctr:invalid_missing".to_owned()
}

fn v28_ward_paid_does_not_counter() -> String {
    assert_eq!(
        check_counterspell_ward_interaction(true, false),
        WardOutcome::ResolvedPaid
    );
    "ctr:ward_paid".to_owned()
}

fn v29_ward_unpaid_counters_spell() -> String {
    assert_eq!(
        check_counterspell_ward_interaction(false, false),
        WardOutcome::CounteredUnpaid
    );
    "ctr:ward_countered".to_owned()
}

fn v30_ward_unpaid_uncounterable_bypasses() -> String {
    assert_eq!(
        check_counterspell_ward_interaction(false, true),
        WardOutcome::BypassedUncounterable
    );
    "ctr:ward_bypass".to_owned()
}

fn v31_ward_paid_uncounterable_resolves() -> String {
    assert_eq!(
        check_counterspell_ward_interaction(true, true),
        WardOutcome::ResolvedPaid
    );
    "ctr:ward_paid_unc".to_owned()
}

fn v32_counter_ability_with_exile_replacement() -> String {
    assert_eq!(
        evaluate_counterspell_cr701_5(CounterspellTargetKind::AbilityOnStack, false, true),
        CounterspellOutcome::CounteredToExile
    );
    "ctr:ability_exile".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Mutate Leave-Battlefield Interactions (CR 727.3c)
// ---------------------------------------------------------------------------

fn v33_mutate_normal_death_moves_all_separately() -> String {
    let out = resolve_mutate_ltb_cr727_3c(
        &stack_pair(),
        MutateLtbEffectKind::NormalGraveyard,
        default_ctx(),
    );
    assert_eq!(out.destination, ZoneKind::Graveyard);
    assert_eq!(out.separate_component_count, 2);
    "mut:normal_2".to_owned()
}

fn v34_mutate_persist_returns_all_with_minus_one() -> String {
    let out =
        resolve_mutate_ltb_cr727_3c(&stack_pair(), MutateLtbEffectKind::Persist, default_ctx());
    assert_eq!(out.destination, ZoneKind::Battlefield);
    assert_eq!(out.added_minus_one_counters, 1);
    assert_eq!(out.components_moved.len(), 2);
    "mut:persist_ok".to_owned()
}

fn v35_mutate_persist_blocked_by_minus_one_counter() -> String {
    let mut ctx = default_ctx();
    ctx.minus_one_counters = 1;
    let out = resolve_mutate_ltb_cr727_3c(&stack_pair(), MutateLtbEffectKind::Persist, ctx);
    assert_eq!(out.destination, ZoneKind::Graveyard);
    assert_eq!(out.added_minus_one_counters, 0);
    "mut:persist_blocked".to_owned()
}

fn v36_mutate_undying_returns_all_with_plus_one() -> String {
    let out =
        resolve_mutate_ltb_cr727_3c(&stack_pair(), MutateLtbEffectKind::Undying, default_ctx());
    assert_eq!(out.destination, ZoneKind::Battlefield);
    assert_eq!(out.added_plus_one_counters, 1);
    assert_eq!(out.components_moved.len(), 2);
    "mut:undying_ok".to_owned()
}

fn v37_mutate_undying_blocked_by_plus_one_counter() -> String {
    let mut ctx = default_ctx();
    ctx.plus_one_counters = 1;
    let out = resolve_mutate_ltb_cr727_3c(&stack_pair(), MutateLtbEffectKind::Undying, ctx);
    assert_eq!(out.destination, ZoneKind::Graveyard);
    assert_eq!(out.added_plus_one_counters, 0);
    "mut:undying_blocked".to_owned()
}

fn v38_mutate_broodmoth_returns_all_with_flying() -> String {
    let out = resolve_mutate_ltb_cr727_3c(
        &stack_pair(),
        MutateLtbEffectKind::LuminousBroodmoth,
        default_ctx(),
    );
    assert_eq!(out.destination, ZoneKind::Battlefield);
    assert!(out.granted_flying);
    assert_eq!(out.components_moved.len(), 2);
    "mut:broodmoth_ok".to_owned()
}

fn v39_mutate_broodmoth_blocked_by_flying() -> String {
    let mut ctx = default_ctx();
    ctx.had_flying = true;
    let out =
        resolve_mutate_ltb_cr727_3c(&stack_pair(), MutateLtbEffectKind::LuminousBroodmoth, ctx);
    assert_eq!(out.destination, ZoneKind::Graveyard);
    assert!(!out.granted_flying);
    "mut:broodmoth_blocked".to_owned()
}

fn v40_mutate_mimic_vat_imprints_all_nontokens() -> String {
    let out = resolve_mutate_ltb_cr727_3c(
        &stack_pair(),
        MutateLtbEffectKind::MimicVatImprint,
        default_ctx(),
    );
    assert_eq!(out.destination, ZoneKind::Exile);
    assert_eq!(out.imprinted_cards, vec![ObjectId(10), ObjectId(11)]);
    "mut:imprint_2".to_owned()
}

fn v41_mutate_symbiote_returns_all_to_hand() -> String {
    let out = resolve_mutate_ltb_cr727_3c(
        &stack_pair(),
        MutateLtbEffectKind::SymbioteToHand,
        default_ctx(),
    );
    assert_eq!(out.destination, ZoneKind::Hand);
    assert_eq!(out.separate_component_count, 2);
    "mut:symbiote_hand".to_owned()
}

fn v42_mutate_conditional_true_returns_to_bf() -> String {
    let mut ctx = default_ctx();
    ctx.condition_met = true;
    let out =
        resolve_mutate_ltb_cr727_3c(&stack_pair(), MutateLtbEffectKind::ConditionalReturn, ctx);
    assert_eq!(out.destination, ZoneKind::Battlefield);
    "mut:cond_true".to_owned()
}

fn v43_mutate_conditional_false_stays_in_gy() -> String {
    let out = resolve_mutate_ltb_cr727_3c(
        &stack_pair(),
        MutateLtbEffectKind::ConditionalReturn,
        default_ctx(),
    );
    assert_eq!(out.destination, ZoneKind::Graveyard);
    "mut:cond_false".to_owned()
}

fn v44_mutate_filters_out_tokens_on_persist() -> String {
    let comps = [
        MutateComponentRecord {
            object_id: ObjectId(20),
            is_token: true,
        },
        MutateComponentRecord {
            object_id: ObjectId(21),
            is_token: false,
        },
    ];
    let out = resolve_mutate_ltb_cr727_3c(&comps, MutateLtbEffectKind::Persist, default_ctx());
    assert_eq!(out.components_moved, vec![ObjectId(21)]);
    assert_eq!(out.separate_component_count, 1);
    "mut:token_filtered".to_owned()
}

fn v45_mutate_filters_out_tokens_on_imprint() -> String {
    let comps = [
        MutateComponentRecord {
            object_id: ObjectId(22),
            is_token: true,
        },
        MutateComponentRecord {
            object_id: ObjectId(23),
            is_token: false,
        },
    ];
    let out =
        resolve_mutate_ltb_cr727_3c(&comps, MutateLtbEffectKind::MimicVatImprint, default_ctx());
    assert_eq!(out.imprinted_cards, vec![ObjectId(23)]);
    "mut:imprint_no_token".to_owned()
}

fn v46_mutate_persist_ignores_plus_one_counter() -> String {
    let mut ctx = default_ctx();
    ctx.plus_one_counters = 1;
    let out = resolve_mutate_ltb_cr727_3c(&stack_pair(), MutateLtbEffectKind::Persist, ctx);
    assert_eq!(out.destination, ZoneKind::Battlefield);
    assert_eq!(out.added_minus_one_counters, 1);
    "mut:persist_plus_ok".to_owned()
}

fn v47_mutate_undying_ignores_minus_one_counter() -> String {
    let mut ctx = default_ctx();
    ctx.minus_one_counters = 1;
    let out = resolve_mutate_ltb_cr727_3c(&stack_pair(), MutateLtbEffectKind::Undying, ctx);
    assert_eq!(out.destination, ZoneKind::Battlefield);
    assert_eq!(out.added_plus_one_counters, 1);
    "mut:undying_minus_ok".to_owned()
}

fn v48_mutate_empty_component_list_noop() -> String {
    let out = resolve_mutate_ltb_cr727_3c(&[], MutateLtbEffectKind::NormalGraveyard, default_ctx());
    assert!(out.components_moved.is_empty());
    assert_eq!(out.separate_component_count, 0);
    "mut:empty".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Freeze, Stun, Triggered Animation & Modal Validation
// ---------------------------------------------------------------------------

fn v49_freeze_skips_one_untap_step() -> String {
    let mut f = FreezeAndStunState::new(true);
    f.add_freeze(1);
    assert!(!f.process_untap_step());
    assert!(f.tapped);
    assert!(f.process_untap_step());
    assert!(!f.tapped);
    "freeze:1".to_owned()
}

fn v50_freeze_stacks_multiple_turns() -> String {
    let mut f = FreezeAndStunState::new(true);
    f.add_freeze(2);
    assert!(!f.process_untap_step());
    assert!(!f.process_untap_step());
    assert!(f.process_untap_step());
    "freeze:2".to_owned()
}

fn v51_stun_counter_replaces_untap_and_decrements() -> String {
    let mut f = FreezeAndStunState::new(true);
    f.add_stun(2);
    assert!(!f.process_untap_step());
    assert_eq!(f.stun_counters, 1);
    assert!(!f.process_untap_step());
    assert_eq!(f.stun_counters, 0);
    assert!(f.process_untap_step());
    "stun:2".to_owned()
}

fn v52_freeze_prevents_untap_before_consuming_stun() -> String {
    let mut f = FreezeAndStunState::new(true);
    f.add_freeze(1);
    f.add_stun(1);
    assert!(!f.process_untap_step());
    assert_eq!(f.freeze_turns, 0);
    assert_eq!(f.stun_counters, 1);
    assert!(!f.process_untap_step());
    assert_eq!(f.stun_counters, 0);
    assert!(f.process_untap_step());
    "freeze_stun:ordered".to_owned()
}

fn v53_untapped_permanent_consumes_freeze_only() -> String {
    let mut f = FreezeAndStunState::new(false);
    f.add_freeze(1);
    f.add_stun(1);
    assert!(!f.process_untap_step());
    assert_eq!(f.freeze_turns, 0);
    assert_eq!(f.stun_counters, 1);
    "freeze:untapped".to_owned()
}

fn v54_no_freeze_no_stun_untaps_normally() -> String {
    let mut f = FreezeAndStunState::new(true);
    assert!(f.process_untap_step());
    assert!(!f.tapped);
    "freeze:none".to_owned()
}

fn v55_animation_starts_inanimate() -> String {
    let a = TriggeredAnimationState::new();
    assert!(!a.is_creature);
    assert!(!a.has_trample_and_haste);
    "anim:off".to_owned()
}

fn v56_animation_activates_5_4_trample_haste() -> String {
    let mut a = TriggeredAnimationState::new();
    a.trigger_animate(5, 4);
    assert!(a.is_creature);
    assert_eq!((a.power, a.toughness), (5, 4));
    assert!(a.has_trample_and_haste);
    "anim:5_4".to_owned()
}

fn v57_animation_cleans_up_at_end_of_turn() -> String {
    let mut a = TriggeredAnimationState::new();
    a.trigger_animate(5, 4);
    a.cleanup_end_of_turn();
    assert!(!a.is_creature);
    assert_eq!((a.power, a.toughness), (0, 0));
    "anim:cleaned".to_owned()
}

fn v58_single_mode_valid_selection() -> String {
    let out = validate_single_mode_cast(3, 1, &[true, true, true]).unwrap();
    assert_eq!(out.chosen_modes, vec![1]);
    "mode:single_ok".to_owned()
}

fn v59_single_mode_illegal_target_rejected() -> String {
    assert_eq!(
        validate_single_mode_cast(3, 1, &[true, false, true]).unwrap_err(),
        ModalCastError::IllegalModeTarget { index: 1 }
    );
    "mode:single_err".to_owned()
}

fn v60_multi_mode_distinct_valid() -> String {
    let out = validate_multi_mode_cast(3, &[0, 2], false, &[true, true, true]).unwrap();
    assert_eq!(out.chosen_modes, vec![0, 2]);
    "mode:multi_ok".to_owned()
}

fn v61_multi_mode_rejects_duplicate_when_disallowed() -> String {
    assert_eq!(
        validate_multi_mode_cast(3, &[1, 1], false, &[true, true, true]).unwrap_err(),
        ModalCastError::DuplicateModeNotAllowed { index: 1 }
    );
    "mode:multi_nodup".to_owned()
}

fn v62_multi_mode_allows_duplicate_when_permitted() -> String {
    let out = validate_multi_mode_cast(3, &[1, 1], true, &[true, true, true]).unwrap();
    assert_eq!(out.chosen_modes, vec![1, 1]);
    "mode:multi_dup_ok".to_owned()
}

fn v63_choose_two_mode_accepts_two_valid() -> String {
    let out = validate_choose_two_mode_cast(4, &[0, 3], false, &[true, true, true, true]).unwrap();
    assert_eq!(out.chosen_modes, vec![0, 3]);
    "mode:choose2_ok".to_owned()
}

fn v64_choose_two_mode_rejects_only_one_chosen() -> String {
    assert_eq!(
        validate_choose_two_mode_cast(4, &[0], false, &[true, true, true, true]).unwrap_err(),
        ModalCastError::InvalidModeCount {
            min: 2,
            max: 2,
            chosen: 1
        }
    );
    "mode:choose2_err".to_owned()
}

#[test]
fn wave_v_64_scenarios_deterministic_parity() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        ("v01_ring_starts_untempted", v01_ring_starts_untempted),
        (
            "v02_ring_tier1_makes_bearer_legendary",
            v02_ring_tier1_makes_bearer_legendary,
        ),
        (
            "v03_ring_tier1_skulk_blocking_rule",
            v03_ring_tier1_skulk_blocking_rule,
        ),
        (
            "v04_ring_tier2_unlocks_attack_loot",
            v04_ring_tier2_unlocks_attack_loot,
        ),
        (
            "v05_ring_tier3_unlocks_block_sacrifice",
            v05_ring_tier3_unlocks_block_sacrifice,
        ),
        (
            "v06_ring_tier4_deals_3_life_loss",
            v06_ring_tier4_deals_3_life_loss,
        ),
        ("v07_ring_tier_caps_at_4", v07_ring_tier_caps_at_4),
        (
            "v08_ring_reselect_bearer_moves_designation",
            v08_ring_reselect_bearer_moves_designation,
        ),
        (
            "v09_ring_tempt_without_bearer_still_advances_tier",
            v09_ring_tempt_without_bearer_still_advances_tier,
        ),
        (
            "v10_ring_clear_bearer_matching_id",
            v10_ring_clear_bearer_matching_id,
        ),
        (
            "v11_ring_clear_bearer_nonmatching_id_noop",
            v11_ring_clear_bearer_nonmatching_id_noop,
        ),
        (
            "v12_ring_untempted_blocks_ignore_skulk",
            v12_ring_untempted_blocks_ignore_skulk,
        ),
        (
            "v13_ring_tier2_no_block_sacrifice_yet",
            v13_ring_tier2_no_block_sacrifice_yet,
        ),
        (
            "v14_ring_tier3_no_life_loss_yet",
            v14_ring_tier3_no_life_loss_yet,
        ),
        (
            "v15_ring_cleared_bearer_keeps_unlocked_tier",
            v15_ring_cleared_bearer_keeps_unlocked_tier,
        ),
        (
            "v16_ring_new_bearer_inherits_tier4_immediately",
            v16_ring_new_bearer_inherits_tier4_immediately,
        ),
        (
            "v17_counter_spell_on_stack_to_graveyard",
            v17_counter_spell_on_stack_to_graveyard,
        ),
        (
            "v18_counter_ability_on_stack_to_graveyard",
            v18_counter_ability_on_stack_to_graveyard,
        ),
        (
            "v19_counter_spell_with_exile_replacement",
            v19_counter_spell_with_exile_replacement,
        ),
        (
            "v20_counter_uncounterable_spell_bypasses",
            v20_counter_uncounterable_spell_bypasses,
        ),
        (
            "v21_counter_uncounterable_with_exile_still_bypasses",
            v21_counter_uncounterable_with_exile_still_bypasses,
        ),
        (
            "v22_counter_permanent_on_battlefield_fizzles",
            v22_counter_permanent_on_battlefield_fizzles,
        ),
        (
            "v23_counter_missing_target_fizzles",
            v23_counter_missing_target_fizzles,
        ),
        (
            "v24_valid_target_predicate_spell",
            v24_valid_target_predicate_spell,
        ),
        (
            "v25_valid_target_predicate_ability",
            v25_valid_target_predicate_ability,
        ),
        (
            "v26_invalid_target_predicate_permanent",
            v26_invalid_target_predicate_permanent,
        ),
        (
            "v27_invalid_target_predicate_missing",
            v27_invalid_target_predicate_missing,
        ),
        (
            "v28_ward_paid_does_not_counter",
            v28_ward_paid_does_not_counter,
        ),
        (
            "v29_ward_unpaid_counters_spell",
            v29_ward_unpaid_counters_spell,
        ),
        (
            "v30_ward_unpaid_uncounterable_bypasses",
            v30_ward_unpaid_uncounterable_bypasses,
        ),
        (
            "v31_ward_paid_uncounterable_resolves",
            v31_ward_paid_uncounterable_resolves,
        ),
        (
            "v32_counter_ability_with_exile_replacement",
            v32_counter_ability_with_exile_replacement,
        ),
        (
            "v33_mutate_normal_death_moves_all_separately",
            v33_mutate_normal_death_moves_all_separately,
        ),
        (
            "v34_mutate_persist_returns_all_with_minus_one",
            v34_mutate_persist_returns_all_with_minus_one,
        ),
        (
            "v35_mutate_persist_blocked_by_minus_one_counter",
            v35_mutate_persist_blocked_by_minus_one_counter,
        ),
        (
            "v36_mutate_undying_returns_all_with_plus_one",
            v36_mutate_undying_returns_all_with_plus_one,
        ),
        (
            "v37_mutate_undying_blocked_by_plus_one_counter",
            v37_mutate_undying_blocked_by_plus_one_counter,
        ),
        (
            "v38_mutate_broodmoth_returns_all_with_flying",
            v38_mutate_broodmoth_returns_all_with_flying,
        ),
        (
            "v39_mutate_broodmoth_blocked_by_flying",
            v39_mutate_broodmoth_blocked_by_flying,
        ),
        (
            "v40_mutate_mimic_vat_imprints_all_nontokens",
            v40_mutate_mimic_vat_imprints_all_nontokens,
        ),
        (
            "v41_mutate_symbiote_returns_all_to_hand",
            v41_mutate_symbiote_returns_all_to_hand,
        ),
        (
            "v42_mutate_conditional_true_returns_to_bf",
            v42_mutate_conditional_true_returns_to_bf,
        ),
        (
            "v43_mutate_conditional_false_stays_in_gy",
            v43_mutate_conditional_false_stays_in_gy,
        ),
        (
            "v44_mutate_filters_out_tokens_on_persist",
            v44_mutate_filters_out_tokens_on_persist,
        ),
        (
            "v45_mutate_filters_out_tokens_on_imprint",
            v45_mutate_filters_out_tokens_on_imprint,
        ),
        (
            "v46_mutate_persist_ignores_plus_one_counter",
            v46_mutate_persist_ignores_plus_one_counter,
        ),
        (
            "v47_mutate_undying_ignores_minus_one_counter",
            v47_mutate_undying_ignores_minus_one_counter,
        ),
        (
            "v48_mutate_empty_component_list_noop",
            v48_mutate_empty_component_list_noop,
        ),
        (
            "v49_freeze_skips_one_untap_step",
            v49_freeze_skips_one_untap_step,
        ),
        (
            "v50_freeze_stacks_multiple_turns",
            v50_freeze_stacks_multiple_turns,
        ),
        (
            "v51_stun_counter_replaces_untap_and_decrements",
            v51_stun_counter_replaces_untap_and_decrements,
        ),
        (
            "v52_freeze_prevents_untap_before_consuming_stun",
            v52_freeze_prevents_untap_before_consuming_stun,
        ),
        (
            "v53_untapped_permanent_consumes_freeze_only",
            v53_untapped_permanent_consumes_freeze_only,
        ),
        (
            "v54_no_freeze_no_stun_untaps_normally",
            v54_no_freeze_no_stun_untaps_normally,
        ),
        (
            "v55_animation_starts_inanimate",
            v55_animation_starts_inanimate,
        ),
        (
            "v56_animation_activates_5_4_trample_haste",
            v56_animation_activates_5_4_trample_haste,
        ),
        (
            "v57_animation_cleans_up_at_end_of_turn",
            v57_animation_cleans_up_at_end_of_turn,
        ),
        (
            "v58_single_mode_valid_selection",
            v58_single_mode_valid_selection,
        ),
        (
            "v59_single_mode_illegal_target_rejected",
            v59_single_mode_illegal_target_rejected,
        ),
        (
            "v60_multi_mode_distinct_valid",
            v60_multi_mode_distinct_valid,
        ),
        (
            "v61_multi_mode_rejects_duplicate_when_disallowed",
            v61_multi_mode_rejects_duplicate_when_disallowed,
        ),
        (
            "v62_multi_mode_allows_duplicate_when_permitted",
            v62_multi_mode_allows_duplicate_when_permitted,
        ),
        (
            "v63_choose_two_mode_accepts_two_valid",
            v63_choose_two_mode_accepts_two_valid,
        ),
        (
            "v64_choose_two_mode_rejects_only_one_chosen",
            v64_choose_two_mode_rejects_only_one_chosen,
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
    println!("G177_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}

//! Clean-room edge-case and CR-conformance E2E suite for `g180` through `g183`.
//!
//! Covers 36 deterministic scenarios (`s01`-`s36`) across combat/dice/types/effects
//! (`g180`), factories/combos/lifecycle (`g181`), cost reduction/energy/rad (`g182`),
//! and face-down/ZCC/partner/views (`g183`), pinned by an inline FNV-1a 64-bit digest.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::g158_morph_mutate_classes_split::{
    FaceDownCardKind, FaceDownMethod, FaceDownPermanentState,
};
use ef_mtg_rules::g179_aliases_targets_decks_triggers::TokenBatchKind;
use ef_mtg_rules::g180_combat_dice_types_effects::{
    AiControlHandover, CombatAttackerSpec, CombatCounterState, CombatModifierKind,
    InjectedEffectRegistry, RuleTagSet, TurnProgressionStep, advance_to_postcombat_main,
    choose_ai_resolve_option, collect_legal_attackers, daxos_boost_pt,
    enumerate_target_combinations, evaluate_creature_type_count, evaluate_farideh_die_roll,
    finalize_spell_payment, resolve_combat_modifier, return_from_any_zone_to_hand,
    set_fully_includes,
};
use ef_mtg_rules::g181_factories_combos_state_lifecycle::{
    ErrorAbilityGuard, ErrorAbilityVerdict, FactorySetupState, ImageNumberRecord, LifecycleError,
    LifecyclePhase, ScenarioLifecycleHarness, StateCheckSnapshot, evaluate_ruffian_smasher_combat,
    resolve_daxos_and_vampire_gain, resolve_dragon_tribal_count, resolve_goblin_combo_count,
    resolve_pain_then_shock, resolve_triplets_lock, resolve_witness_recursion, run_lifecycle_batch,
    verify_image_number, verify_state_snapshot,
};
use ef_mtg_rules::g182_remaining_ledger_mechanics_aa::{
    EnergyError, ExpectedFailVerdict, PlayerEnergyRadState, TokenContractVerdict,
    WaveAAPlayerCounterKind, assert_possible_sets_equal, assert_token_contract, check_pair_equal,
    compute_whirlwind_cost, create_custom_spell_in_hand, prepare_token_contract,
    resolve_this_town_bounce, run_brood_of_cockroaches_contract, summarize_runner_results,
    verify_expected_failure,
};
use ef_mtg_rules::g183_facedown_zcc_partners_views::{
    CaseyCastMode, CaseyCastSpec, DrawUntapComboState, GameViewSnapshot, OriginalCardData,
    PartnerPairSpec, PlayableAbilityEntry, PlayableAbilityFilter, PsychatogActivationError,
    PsychatogState, TournamentMatchResult, activate_draw_card_and_untap,
    assert_face_down_characteristics, assert_face_down_manifest,
    assert_face_down_morph_image_number, assert_not_equals, assert_original_data,
    assert_playable_abilities, assert_psychatog_valid, assert_public_only_for_other_viewer,
    assert_token_or_card_image_number_from_list, cast_casey, check_game_view,
    check_one_partner_boost, inspect_face_down_characteristics, prepare_cards,
    prepare_zone_and_zcc, project_card_view, simulate_tournament,
};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId, ZoneKind};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv_u64(hash: &mut u64, val: u64) {
    for b in val.to_le_bytes() {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

fn fnv_i32(hash: &mut u64, val: i32) {
    fnv_u64(hash, val as u32 as u64);
}

fn fnv_bool(hash: &mut u64, val: bool) {
    fnv_u64(hash, u64::from(val));
}

fn fnv_str(hash: &mut u64, s: &str) {
    for b in s.bytes() {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
    fnv_u64(hash, 0xff);
}

fn make_face_down_perm(
    object_id: u64,
    owner: u32,
    controller: u32,
    method: FaceDownMethod,
    card_kind: FaceDownCardKind,
    is_face_down: bool,
) -> FaceDownPermanentState {
    FaceDownPermanentState {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new("hidden-agent"),
        owner: PlayerId(owner),
        controller: PlayerId(controller),
        is_face_down,
        method,
        card_kind,
        plus_one_counters: 0,
    }
}

#[test]
fn g217_1_g180_g183_thirty_six_scenarios_and_digest() {
    let mut h = FNV_OFFSET;
    let mut scenarios = 0_u32;

    // --- g180 (s01..s09) ---
    // s01: collect_legal_attackers filters tapped, defender, summoning-sick.
    let attackers = collect_legal_attackers(&[
        CombatAttackerSpec {
            object_id: ObjectId(1),
            power: 3,
            tapped: false,
            has_defender: false,
            sick_without_haste: false,
        },
        CombatAttackerSpec {
            object_id: ObjectId(2),
            power: 4,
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
            power: 2,
            tapped: false,
            has_defender: false,
            sick_without_haste: true,
        },
    ]);
    assert_eq!(attackers, vec![ObjectId(1)]);
    fnv_u64(&mut h, attackers.len() as u64);
    scenarios += 1;

    // s02: CombatCounterState accumulates phases, attackers, and damage.
    let mut ccs = CombatCounterState::new();
    ccs.record_combat(2, 7);
    ccs.record_combat(u32::MAX, u32::MAX);
    assert_eq!(ccs.combat_phases, 2);
    assert_eq!(ccs.attackers_declared, u32::MAX);
    assert_eq!(ccs.total_combat_damage, u32::MAX);
    fnv_u64(&mut h, u64::from(ccs.combat_phases));
    scenarios += 1;

    // s03: resolve_combat_modifier handles negative power and untriggered cases.
    let m1 = resolve_combat_modifier(CombatModifierKind::ProwlerHit, 2, true);
    let m2 = resolve_combat_modifier(CombatModifierKind::SacrificeForPowerDamage, -3, true);
    let m3 = resolve_combat_modifier(CombatModifierKind::SacrificeForCounters, 5, false);
    let m4 = resolve_combat_modifier(CombatModifierKind::CoyoteHasteBoost, 2, true);
    assert_eq!(m1.cards_drawn, 1);
    assert_eq!(m2.bonus_damage, 0);
    assert_eq!(m3.counters_added, 0);
    assert!(m4.granted_haste && m4.bonus_damage == 1);
    fnv_u64(&mut h, u64::from(m1.cards_drawn + m4.bonus_damage));
    scenarios += 1;

    // s04: evaluate_farideh_die_roll clamps 0 -> 1 and 99 -> 20 with threshold 10.
    let r0 = evaluate_farideh_die_roll(0);
    let r9 = evaluate_farideh_die_roll(9);
    let r10 = evaluate_farideh_die_roll(10);
    let r99 = evaluate_farideh_die_roll(99);
    assert_eq!(r0.roll, 1);
    assert!(!r9.draws_card);
    assert!(r10.draws_card && r10.gains_flying_and_menace);
    assert_eq!(r99.roll, 20);
    fnv_u64(&mut h, u64::from(r0.roll) + u64::from(r99.roll));
    scenarios += 1;

    // s05: evaluate_creature_type_count dedupes case-insensitively and checks changeling.
    let tc = evaluate_creature_type_count(&["Elf", "elf", "Warrior"], true);
    assert_eq!(tc.explicit_count, 2);
    assert!(tc.is_changeling && tc.matches_any_type);
    fnv_u64(&mut h, tc.explicit_count as u64);
    scenarios += 1;

    // s06: finalize_spell_payment saturates discounts at 0 and checks affordability.
    let pf = finalize_spell_payment(3, 1, 10, 0);
    assert_eq!(pf.final_generic, 0);
    assert!(pf.paid_ok);
    let pf2 = finalize_spell_payment(2, 3, 1, 3);
    assert_eq!(pf2.final_generic, 4);
    assert!(!pf2.paid_ok);
    fnv_bool(&mut h, pf.paid_ok && !pf2.paid_ok);
    scenarios += 1;

    // s07: return_from_any_zone_to_hand tracks zone_changed accurately.
    let rt1 = return_from_any_zone_to_hand(ObjectId(9), ZoneKind::Hand);
    let rt2 = return_from_any_zone_to_hand(ObjectId(9), ZoneKind::Graveyard);
    assert!(!rt1.zone_changed && rt2.zone_changed);
    fnv_bool(&mut h, rt2.zone_changed);
    scenarios += 1;

    // s08: InjectedEffectRegistry + advance_to_postcombat_main.
    let mut reg = InjectedEffectRegistry::new();
    reg.register_effect(1, 6, "grant_flying");
    assert!(reg.has_effect(1) && reg.effect_count() == 1);
    reg.clear_all();
    assert_eq!(reg.effect_count(), 0);
    assert_eq!(
        advance_to_postcombat_main(TurnProgressionStep::Combat),
        vec![
            TurnProgressionStep::Combat,
            TurnProgressionStep::PostcombatMain
        ]
    );
    assert!(advance_to_postcombat_main(TurnProgressionStep::Ending).is_empty());
    fnv_u64(&mut h, 2);
    scenarios += 1;

    // s09: RuleTagSet, set_fully_includes, AiControlHandover, target combos, ties, daxos_boost.
    let mut tags = RuleTagSet::new();
    tags.add_rule("Commander");
    assert!(tags.has_rule("commander"));
    assert!(set_fully_includes(&["Alpha", "Beta"], &["beta"]));
    let mut ho = AiControlHandover::new(PlayerId(2));
    ho.set_ai_control(true);
    ho.enqueue_action("pass");
    assert!(ho.ai_controlled && ho.queued_actions.len() == 1);
    let combos = enumerate_target_combinations(&[ObjectId(1), ObjectId(2), ObjectId(3)], 2);
    assert_eq!(combos.len(), 3);
    assert_eq!(enumerate_target_combinations(&[ObjectId(1)], 3).len(), 0);
    assert_eq!(enumerate_target_combinations(&[ObjectId(1)], 0).len(), 1);
    assert_eq!(choose_ai_resolve_option(&[i32::MIN, 5, 5]), Some(1));
    assert_eq!(choose_ai_resolve_option(&[]), None);
    assert_eq!(daxos_boost_pt((2, 2), 3), (5, 5));
    fnv_u64(&mut h, combos.len() as u64);
    scenarios += 1;

    // --- g181 (s10..s18) ---
    // s10: FactorySetupState initializes, stages cards/library, and counts creatures.
    let mut fs = FactorySetupState::new();
    fs.init_game();
    fs.set_deck_player_a("control", 60);
    fs.prepare_custom_card_in_hand("Bolt", 1);
    fs.prepare_custom_permanent("Bear", 2, 2, 2, true);
    fs.prepare_custom_permanent("Relic", 2, 0, 0, false);
    fs.set_library(PlayerId(1), &["Island", "Swamp"]);
    assert!(fs.initialized && fs.battlefield_creature_count() == 1);
    fnv_u64(&mut h, fs.cards.len() as u64);
    scenarios += 1;

    // s11: verify_image_number checks set code case-insensitively.
    let img = ImageNumberRecord {
        card_name: "Sol Ring".to_owned(),
        set_code: "CMD".to_owned(),
        collector_number: 1,
        is_token: false,
    };
    assert!(verify_image_number(&img, "cmd", 1));
    assert!(!verify_image_number(&img, "cmd", 2));
    fnv_bool(&mut h, verify_image_number(&img, "cmd", 1));
    scenarios += 1;

    // s12: ErrorAbilityGuard flags and rejects case-insensitively.
    let mut guard = ErrorAbilityGuard::new();
    guard.flag_error_ability("BadActivated");
    assert_eq!(
        guard.check_ability("badactivated"),
        ErrorAbilityVerdict::RejectedAsExpected
    );
    assert_eq!(guard.check_ability("ok"), ErrorAbilityVerdict::NotFlagged);
    fnv_u64(&mut h, 1);
    scenarios += 1;

    // s13: verify_state_snapshot detects exact equality and field mismatch.
    let snap = StateCheckSnapshot {
        life_a: 20,
        life_b: 17,
        turn: 3,
        battlefield_count: 5,
    };
    assert!(verify_state_snapshot(snap, snap));
    let mut snap2 = snap;
    snap2.life_b = 18;
    assert!(!verify_state_snapshot(snap, snap2));
    fnv_i32(&mut h, snap.life_b);
    scenarios += 1;

    // s14: Regression CR 510.1 / 702.19b - negative power never deals negative trample spillover.
    assert_eq!(evaluate_ruffian_smasher_combat(-1, true, -2), (0, false));
    assert_eq!(evaluate_ruffian_smasher_combat(0, true, -1), (0, false));
    assert_eq!(evaluate_ruffian_smasher_combat(6, true, 2), (4, true));
    fnv_i32(&mut h, evaluate_ruffian_smasher_combat(-1, true, -2).0);
    scenarios += 1;

    // s15: Regression CR 118 / 120 - resolve_pain_then_shock clamps > i32::MAX without wrapping.
    assert_eq!(resolve_pain_then_shock(20, 1, 2), 17);
    assert_eq!(resolve_pain_then_shock(20, u32::MAX, 0), 20 - i32::MAX);
    assert_eq!(resolve_pain_then_shock(20, 0, u32::MAX), 20 - i32::MAX);
    fnv_i32(&mut h, resolve_pain_then_shock(20, u32::MAX, 0));
    scenarios += 1;

    // s16: Regression CR 118 - resolve_daxos_and_vampire_gain clamps > i32::MAX without wrapping.
    assert_eq!(resolve_daxos_and_vampire_gain(20, 3), (23, 3));
    assert_eq!(
        resolve_daxos_and_vampire_gain(20, u32::MAX),
        (i32::MAX, u32::MAX)
    );
    fnv_i32(&mut h, resolve_daxos_and_vampire_gain(20, u32::MAX).0);
    scenarios += 1;

    // s17: triplets lock, dragon tribal, goblin combo, witness recursion dedup.
    assert!(resolve_triplets_lock(true, true));
    assert!(!resolve_triplets_lock(false, true));
    assert_eq!(resolve_dragon_tribal_count(2, 3), 5);
    assert_eq!(resolve_goblin_combo_count(4, 3), 12);
    assert_eq!(
        resolve_witness_recursion(&[ObjectId(5), ObjectId(2), ObjectId(5), ObjectId(9)]),
        vec![ObjectId(5), ObjectId(2), ObjectId(9)]
    );
    fnv_u64(&mut h, u64::from(resolve_goblin_combo_count(4, 3)));
    scenarios += 1;

    // s18: ScenarioLifecycleHarness transitions, errors, and batch execution.
    assert_eq!(
        ScenarioLifecycleHarness::make_tester("  "),
        Err(LifecycleError::MissingCaseName)
    );
    let mut lh = ScenarioLifecycleHarness::make_tester("case_a").unwrap();
    assert_eq!(
        lh.execute_single(),
        Err(LifecycleError::InvalidTransition {
            from: LifecyclePhase::Created,
            to: LifecyclePhase::Executed
        })
    );
    lh.prepare().unwrap();
    assert_eq!(lh.execute_single().unwrap(), 1);
    assert_eq!(lh.execute_single().unwrap(), 2);
    assert_eq!(lh.finish().unwrap(), LifecyclePhase::Finished);
    assert_eq!(run_lifecycle_batch(&["a", "b", "c"]).unwrap(), 3);
    fnv_u64(&mut h, u64::from(lh.runs));
    scenarios += 1;

    // --- g182 (s19..s27) ---
    // s19: compute_whirlwind_cost floors at zero and adds taxes.
    let wc = compute_whirlwind_cost(4, 10, 2);
    assert_eq!(wc.final_generic, 0);
    let wc2 = compute_whirlwind_cost(3, 1, 2);
    assert_eq!(wc2.final_generic, 4);
    fnv_u64(&mut h, u64::from(wc2.final_generic));
    scenarios += 1;

    // s20: resolve_this_town_bounce enforces 1..=2 targets and optional self-bounce discount.
    let b0 = resolve_this_town_bounce(4, 2, true, 0);
    let b2 = resolve_this_town_bounce(4, 2, true, 2);
    let b3 = resolve_this_town_bounce(4, 2, false, 3);
    assert!(!b0.targets_valid && b0.bounced_count == 0);
    assert!(b2.targets_valid && b2.final_generic == 2 && b2.bounced_count == 2);
    assert!(!b3.targets_valid && b3.final_generic == 4);
    fnv_u64(&mut h, u64::from(b2.final_generic));
    scenarios += 1;

    // s21: create_custom_spell_in_hand stages spells in Hand.
    let cs = create_custom_spell_in_hand("Counterspell", 2, true);
    assert!(cs.zone == ZoneKind::Hand && cs.is_instant && cs.mana_value == 2);
    fnv_str(&mut h, &cs.name);
    scenarios += 1;

    // s22: token contract checks zone, mana, and expected output.
    let mut prep = prepare_token_contract(TokenBatchKind::SacredCatEmbalm, 1);
    assert_eq!(prep.source_zone, ZoneKind::Graveyard);
    assert!(matches!(
        assert_token_contract(&prep, 1, "lifelink_zombie_cat"),
        TokenContractVerdict::Passed(_)
    ));
    prep.source_zone = ZoneKind::Battlefield;
    assert!(matches!(
        assert_token_contract(&prep, 1, "lifelink_zombie_cat"),
        TokenContractVerdict::WrongZone { .. }
    ));
    fnv_bool(&mut h, true);
    scenarios += 1;

    // s23: run_brood_of_cockroaches_contract returns card and loses 1 life.
    let brood = run_brood_of_cockroaches_contract(PlayerId(1), ObjectId(77), 20);
    assert!(brood.returned_count == 1 && brood.owner_life_after == 19 && brood.queue_empty_after);
    fnv_i32(&mut h, brood.owner_life_after);
    scenarios += 1;

    // s24: Energy atomic spend and insufficient error.
    let mut er = PlayerEnergyRadState::new();
    er.add_counters(WaveAAPlayerCounterKind::Energy, 3);
    assert_eq!(er.spend_energy(2).unwrap(), 1);
    assert_eq!(
        er.spend_energy(5),
        Err(EnergyError::InsufficientEnergy {
            required: 5,
            available: 1
        })
    );
    assert_eq!(er.energy, 1);
    fnv_u64(&mut h, u64::from(er.energy));
    scenarios += 1;

    // s25: Rad counter precombat main trigger (CR 725).
    er.add_counters(WaveAAPlayerCounterKind::Rad, 4);
    let (rad_res, life_after) = er.resolve_rad_precombat_main(&[true, false, false], 20);
    assert_eq!(rad_res.milled_cards, 3);
    assert_eq!(rad_res.nonland_milled, 2);
    assert_eq!(rad_res.life_lost, 2);
    assert_eq!(rad_res.rad_removed, 2);
    assert_eq!(rad_res.remaining_rad, 2);
    assert_eq!(life_after, 18);
    fnv_u64(&mut h, u64::from(rad_res.remaining_rad));
    scenarios += 1;

    // s26: assert_possible_sets_equal and check_pair_equal ignore case/order/whitespace.
    assert!(assert_possible_sets_equal(
        &[&["a", "b"], &["C"]],
        &[&["c"], &["B", "A"]]
    ));
    assert!(check_pair_equal("  Foo ", "foo"));
    assert!(!check_pair_equal("foo", "bar"));
    fnv_bool(&mut h, true);
    scenarios += 1;

    // s27: summarize_runner_results and verify_expected_failure.
    let sum = summarize_runner_results(&[true, false, true]);
    assert!(sum.total_cases == 3 && sum.passed == 2 && sum.failed == 1 && !sum.all_passed);
    assert_eq!(
        verify_expected_failure(true),
        ExpectedFailVerdict::RejectedAsExpected
    );
    assert_eq!(
        verify_expected_failure(false),
        ExpectedFailVerdict::UnexpectedSuccess
    );
    fnv_u64(&mut h, sum.passed as u64);
    scenarios += 1;

    // --- g183 (s28..s36) ---
    // s28: cast_casey covers modes and invalid target counts.
    let cc_std = cast_casey(&CaseyCastSpec {
        spell_name: "Casey".to_owned(),
        base_mv: 4,
        mode: CaseyCastMode::Standard,
        target_count: 1,
    });
    let cc_copy = cast_casey(&CaseyCastSpec {
        spell_name: "Casey".to_owned(),
        base_mv: 4,
        mode: CaseyCastMode::WithTriggerCopy,
        target_count: 2,
    });
    let cc_red = cast_casey(&CaseyCastSpec {
        spell_name: "Casey".to_owned(),
        base_mv: 1,
        mode: CaseyCastMode::ReducedAlternative,
        target_count: 1,
    });
    let cc_bad = cast_casey(&CaseyCastSpec {
        spell_name: "Casey".to_owned(),
        base_mv: 4,
        mode: CaseyCastMode::FlashTiming,
        target_count: 0,
    });
    assert_eq!(cc_std.stack_entries, 2);
    assert_eq!(cc_copy.triggers_queued, 2);
    assert_eq!(cc_red.effective_mv, 0);
    assert!(!cc_bad.targets_valid && cc_bad.stack_entries == 0);
    fnv_u64(&mut h, cc_copy.stack_entries as u64);
    scenarios += 1;

    // s29: PsychatogState discard/exile activations and error guards.
    let mut pt = PsychatogState::new(2, 5);
    assert_eq!(pt.activate_discard(2).unwrap(), (3, 4));
    assert_eq!(
        pt.activate_discard(1),
        Err(PsychatogActivationError::InsufficientHandCards {
            requested: 1,
            available: 0
        })
    );
    assert_eq!(
        pt.activate_exile_graveyard(3),
        Err(PsychatogActivationError::OddGraveyardExileCount { count: 3 })
    );
    assert_eq!(pt.activate_exile_graveyard(6).unwrap(), (6, 7));
    assert!(assert_psychatog_valid(&pt, 6, 7, 0, 1));
    fnv_i32(&mut h, pt.power);
    scenarios += 1;

    // s30: activate_draw_card_and_untap handles non-empty and empty library.
    let mut du = DrawUntapComboState {
        library: vec!["Card1".to_owned()],
        hand: Vec::new(),
        tapped: true,
        activations: 0,
    };
    let d1 = activate_draw_card_and_untap(&mut du);
    let d2 = activate_draw_card_and_untap(&mut du);
    assert_eq!(d1.drew_card.as_deref(), Some("Card1"));
    assert!(d2.drew_card.is_none() && d2.untapped && d2.activations == 2);
    fnv_u64(&mut h, u64::from(d2.activations));
    scenarios += 1;

    // s31: face-down characteristics, manifest, and morph image rules (CR 708.2a / 701.34).
    let morph = make_face_down_perm(
        10,
        1,
        1,
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 5,
            toughness: 5,
        },
        true,
    );
    let cloak = make_face_down_perm(
        11,
        1,
        1,
        FaceDownMethod::Cloak,
        FaceDownCardKind::NonCreaturePermanent,
        true,
    );
    let man = make_face_down_perm(
        12,
        1,
        1,
        FaceDownMethod::Manifest,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 4,
        },
        true,
    );
    assert!(assert_face_down_characteristics(&morph, 2, 2, false));
    assert!(assert_face_down_characteristics(&cloak, 2, 2, true));
    assert!(assert_face_down_manifest(&man).can_turn_face_up_as_creature);
    assert_eq!(inspect_face_down_characteristics(&morph).visible_name, None);
    let tok_rec = ImageNumberRecord {
        card_name: "Morph Token".to_owned(),
        set_code: "KTK".to_owned(),
        collector_number: 10,
        is_token: true,
    };
    assert!(assert_face_down_morph_image_number(
        &morph, &tok_rec, "ktk", 10
    ));
    assert!(!assert_face_down_morph_image_number(
        &man, &tok_rec, "ktk", 10
    ));
    fnv_bool(&mut h, true);
    scenarios += 1;

    // s32: Regression CR 708.5 - owner who does NOT control a face-down permanent cannot view it.
    let stolen_fd = make_face_down_perm(
        20,
        1, // owner = P1
        2, // controller = P2
        FaceDownMethod::Cloak,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 4,
        },
        true,
    );
    let owner_view = project_card_view(&stolen_fd, ZoneKind::Battlefield, PlayerId(1));
    let ctrl_view = project_card_view(&stolen_fd, ZoneKind::Battlefield, PlayerId(2));
    let ctrl_stack = project_card_view(&stolen_fd, ZoneKind::Stack, PlayerId(2));
    let ctrl_exile = project_card_view(&stolen_fd, ZoneKind::Exile, PlayerId(2));
    assert!(!owner_view.revealed_to_viewer && owner_view.visible_name.is_none());
    assert!(ctrl_view.revealed_to_viewer && ctrl_view.visible_name.is_some());
    assert!(ctrl_stack.revealed_to_viewer && ctrl_stack.visible_name.is_some());
    assert!(!ctrl_exile.revealed_to_viewer && ctrl_exile.visible_name.is_none());
    assert!(assert_public_only_for_other_viewer(
        PlayerId(1),
        PlayerId(3),
        ZoneKind::Battlefield,
        &stolen_fd
    ));
    let gv = GameViewSnapshot {
        turn: 2,
        active_player: PlayerId(2),
        viewer: PlayerId(2),
        visible_cards: vec![owner_view, ctrl_view],
    };
    assert!(check_game_view(&gv, 2, 1));
    fnv_bool(
        &mut h,
        !gv.visible_cards[0].revealed_to_viewer && !ctrl_exile.revealed_to_viewer,
    );
    scenarios += 1;

    // s33: Regression CR 400.7 - same-zone ZccObjectRecord::transition does not bump ZCC.
    let orig = OriginalCardData::new("Grizzly Bears", 2, 2, 2, &["Creature", "Bear"]);
    assert!(assert_original_data(&orig, &orig));
    let mut zcc = prepare_zone_and_zcc(
        ObjectId(1),
        ObjectId(2),
        orig,
        ZoneKind::Hand,
        ZoneKind::Battlefield,
        false,
    );
    assert_eq!(zcc.zcc, 1);
    let noop = zcc.transition(ObjectId(99), ZoneKind::Battlefield);
    assert_eq!(zcc.zcc, 1);
    assert_eq!(noop.new_id, Some(ObjectId(2)));
    let real = zcc.transition(ObjectId(3), ZoneKind::Graveyard);
    assert_eq!(zcc.zcc, 2);
    assert_eq!(real.new_id, Some(ObjectId(3)));
    fnv_u64(&mut h, u64::from(zcc.zcc));
    scenarios += 1;

    // s34: token ZCC ceases to exist (CR 111.8) + prepare_cards + image list lookup.
    let mut tok_zcc = prepare_zone_and_zcc(
        ObjectId(50),
        ObjectId(51),
        OriginalCardData::new("Goblin", 0, 1, 1, &["Creature"]),
        ZoneKind::Battlefield,
        ZoneKind::Graveyard,
        true,
    );
    assert!(tok_zcc.current_id.is_none());
    let again = tok_zcc.transition(ObjectId(52), ZoneKind::Battlefield);
    assert!(again.ceases_to_exist && again.new_id.is_none());
    let batch = prepare_cards(&[("Island", ZoneKind::Hand, 0), ("Bolt", ZoneKind::Hand, 1)]);
    assert_eq!(batch.count, 2);
    assert!(assert_token_or_card_image_number_from_list(
        &[tok_rec],
        "morph token",
        "KTK",
        10,
        true
    ));
    fnv_u64(&mut h, batch.count as u64);
    scenarios += 1;

    // s35: Partner-With boost and playable abilities filter.
    let spec = PartnerPairSpec {
        primary_name: "Pir".to_owned(),
        partner_name: "Toothy".to_owned(),
        primary_base_pt: (1, 1),
        bonus_pt: (2, 2),
    };
    let mut bf = BTreeSet::new();
    assert!(!check_one_partner_boost(&spec, &bf).bonus_applied);
    bf.insert("toothy".to_owned());
    let boosted = check_one_partner_boost(&spec, &bf);
    assert!(boosted.bonus_applied && boosted.effective_pt == (3, 3));
    let cands = vec![
        PlayableAbilityEntry {
            ability_id: "tap_mana".to_owned(),
            sorcery_speed: false,
            mana_cost_generic: 0,
            requires_tap: true,
        },
        PlayableAbilityEntry {
            ability_id: "instant_ping".to_owned(),
            sorcery_speed: false,
            mana_cost_generic: 1,
            requires_tap: false,
        },
        PlayableAbilityEntry {
            ability_id: "sorcery_pump".to_owned(),
            sorcery_speed: true,
            mana_cost_generic: 1,
            requires_tap: false,
        },
    ];
    let flt = PlayableAbilityFilter {
        available_mana: 1,
        is_main_phase_empty_stack: false,
        summoning_sick: true,
    };
    assert!(assert_playable_abilities(&cands, &flt, &["instant_ping"]));
    fnv_i32(&mut h, boosted.effective_pt.0);
    scenarios += 1;

    // s36: simulate_tournament tiebreakers and assert_not_equals.
    let standings = simulate_tournament(&[
        TournamentMatchResult {
            player_a: PlayerId(1),
            player_b: PlayerId(2),
            winner: Some(PlayerId(1)),
        },
        TournamentMatchResult {
            player_a: PlayerId(2),
            player_b: PlayerId(3),
            winner: None,
        },
        TournamentMatchResult {
            player_a: PlayerId(1),
            player_b: PlayerId(3),
            winner: Some(PlayerId(1)),
        },
    ]);
    assert_eq!(standings[0].player, PlayerId(1));
    assert_eq!(standings[0].match_points, 6);
    assert_eq!(standings[1].match_points, 1);
    assert!(assert_not_equals(
        &standings[0].player,
        &standings[1].player
    ));
    fnv_u64(&mut h, u64::from(standings[0].match_points));
    scenarios += 1;

    assert_eq!(scenarios, 36);
    println!("G217_1_DIGEST=0x{h:016x} SCENARIOS={scenarios}");
    assert_eq!(h, 0x119e_7a5e_4c1b_91cc);
}

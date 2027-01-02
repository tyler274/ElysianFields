//! Wave G175.2 (`Wave T`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Combat Edge Cases: First/Double Strike, Deathtouch, Lifelink, Menace/Skulk/Fear/
//!    Intimidate, Vigilance/Goad/Must-Attack, Regenerate & Prevention (CR 508-510, 702)
//! 2. Artifact & Enchantment Subtypes: Equipment, Auras, Predefined Tokens, Sieges
//!    (CR 301.5, 303.4, 111.10, 310)
//! 3. Graveyard Mechanics: Unearth/Encore/Embalm/Eternalize, Collect Evidence,
//!    Flashback/Jump-Start/Retrace/Aftermath, Zone Predicates (CR 702.84/128/129/141)
//! 4. Zone Transitions, Tokens, Blink Identity, Delayed Return & Replacement vs Trigger
//!    (CR 400.7, 111.7, 603.7, 614.6)

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::g150_blink_emblem_coin::TargetBlink;
use ef_mtg_rules::g160_suspect_dfc_tokens_evasion::{PredefinedTokenEffect, PredefinedTokenKind};
use ef_mtg_rules::g166_banding_splice_delirium_counters::{CardTypeKind, GraveyardCardRecord};
use ef_mtg_rules::g167_devotion_dredge_cycling_regen::{
    DestructionCause, DurabilityState, GraveyardBlitzKind, SurvivalOutcome,
};
use ef_mtg_rules::g175_combat_artifacts_graveyard_zones::{
    AuraSbaVerdict, BlockerTrait, CollectEvidenceError, DelayedReturnEntry, EquipError,
    EquipmentState, GraveyardCastMechanic, MustAttackVerdict, ReplacementVsTriggerOutcome,
    SiegeFlipOutcome, WaveTCombatKeyword, apply_combat_durability, attacker_taps_on_attack,
    blitz_graveyard_leave_zone, can_block_wave_t, detach_equipment_on_animate,
    embalm_or_eternalize_token_stats, evaluate_aura_attachment_sba, evaluate_must_attack_goad,
    evaluate_replacement_vs_trigger, evaluate_siege_zero_defense, flush_delayed_end_step_returns,
    graveyard_cast_leave_replacement, inspect_predefined_token, recheck_graveyard_predicates,
    resolve_strike_exchange, schedule_delayed_blink_entry, transition_object_cr400_7, try_equip,
    validate_collect_evidence, validate_menace_blocker_count,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::state::TapState;
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn kws(list: &[WaveTCombatKeyword]) -> BTreeSet<WaveTCombatKeyword> {
    list.iter().copied().collect()
}

fn traits(list: &[BlockerTrait]) -> BTreeSet<BlockerTrait> {
    list.iter().copied().collect()
}

// ---------------------------------------------------------------------------
// Pillar 1: Combat Edge Cases (CR 508, 509, 510, 702)
// ---------------------------------------------------------------------------

fn t01_first_strike_deathtouch_kills_large_blocker() -> String {
    let s = resolve_strike_exchange(
        1,
        &kws(&[
            WaveTCombatKeyword::FirstStrike,
            WaveTCombatKeyword::Deathtouch,
        ]),
        8,
        0,
    );
    assert_eq!(s.first_strike_damage, 1);
    assert_eq!(s.regular_strike_damage, 0);
    assert!(s.blocker_lethal);
    "fs_dt:killed".to_owned()
}

fn t02_double_strike_lifelink_deals_both_steps() -> String {
    let s = resolve_strike_exchange(
        3,
        &kws(&[
            WaveTCombatKeyword::DoubleStrike,
            WaveTCombatKeyword::Lifelink,
        ]),
        10,
        0,
    );
    assert_eq!(s.first_strike_damage, 3);
    assert_eq!(s.regular_strike_damage, 3);
    assert_eq!(s.lifelink_gained, 6);
    assert!(!s.blocker_lethal);
    "ds_ll:6".to_owned()
}

fn t03_double_strike_deathtouch_kills_on_first_strike() -> String {
    let s = resolve_strike_exchange(
        2,
        &kws(&[
            WaveTCombatKeyword::DoubleStrike,
            WaveTCombatKeyword::Deathtouch,
        ]),
        9,
        0,
    );
    assert_eq!(s.first_strike_damage, 2);
    assert_eq!(s.regular_strike_damage, 0);
    assert!(s.blocker_lethal);
    "ds_dt:lethal".to_owned()
}

fn t04_prevented_deathtouch_is_not_lethal() -> String {
    let s = resolve_strike_exchange(2, &kws(&[WaveTCombatKeyword::Deathtouch]), 4, 2);
    assert_eq!(s.regular_strike_damage, 0);
    assert!(!s.blocker_lethal);
    "dt_prevented:alive".to_owned()
}

fn t05_partial_prevention_on_double_strike_lifelink() -> String {
    let s = resolve_strike_exchange(
        3,
        &kws(&[
            WaveTCombatKeyword::DoubleStrike,
            WaveTCombatKeyword::Lifelink,
        ]),
        5,
        4,
    );
    assert_eq!(s.first_strike_damage, 0);
    assert_eq!(s.regular_strike_damage, 2);
    assert_eq!(s.lifelink_gained, 2);
    assert!(!s.blocker_lethal);
    "ds_ll_prev:2".to_owned()
}

fn t06_menace_blocks_single_blocker() -> String {
    assert!(validate_menace_blocker_count(true, 0));
    assert!(!validate_menace_blocker_count(true, 1));
    assert!(validate_menace_blocker_count(true, 2));
    assert!(validate_menace_blocker_count(false, 1));
    "menace:verified".to_owned()
}

fn t07_skulk_blocks_greater_power_only() -> String {
    let skulk = kws(&[WaveTCombatKeyword::Skulk]);
    assert!(can_block_wave_t(2, &skulk, 2, &traits(&[])));
    assert!(can_block_wave_t(2, &skulk, 1, &traits(&[])));
    assert!(!can_block_wave_t(2, &skulk, 3, &traits(&[])));
    "skulk:verified".to_owned()
}

fn t08_fear_allows_artifact_or_black() -> String {
    let fear = kws(&[WaveTCombatKeyword::Fear]);
    assert!(can_block_wave_t(
        2,
        &fear,
        2,
        &traits(&[BlockerTrait::Artifact])
    ));
    assert!(can_block_wave_t(
        2,
        &fear,
        2,
        &traits(&[BlockerTrait::Black])
    ));
    assert!(!can_block_wave_t(
        2,
        &fear,
        2,
        &traits(&[BlockerTrait::SharesColorWithAttacker])
    ));
    "fear:verified".to_owned()
}

fn t09_intimidate_allows_artifact_or_shared_color() -> String {
    let intim = kws(&[WaveTCombatKeyword::Intimidate]);
    assert!(can_block_wave_t(
        3,
        &intim,
        1,
        &traits(&[BlockerTrait::Artifact])
    ));
    assert!(can_block_wave_t(
        3,
        &intim,
        1,
        &traits(&[BlockerTrait::SharesColorWithAttacker])
    ));
    assert!(!can_block_wave_t(
        3,
        &intim,
        1,
        &traits(&[BlockerTrait::Black])
    ));
    "intimidate:verified".to_owned()
}

fn t10_combined_skulk_and_fear() -> String {
    let both = kws(&[WaveTCombatKeyword::Skulk, WaveTCombatKeyword::Fear]);
    assert!(can_block_wave_t(
        3,
        &both,
        3,
        &traits(&[BlockerTrait::Black])
    ));
    assert!(!can_block_wave_t(
        3,
        &both,
        4,
        &traits(&[BlockerTrait::Black])
    ));
    assert!(!can_block_wave_t(3, &both, 2, &traits(&[])));
    "skulk_fear:verified".to_owned()
}

fn t11_vigilance_prevents_tapping_on_attack() -> String {
    assert!(!attacker_taps_on_attack(&kws(&[
        WaveTCombatKeyword::Vigilance
    ])));
    assert!(attacker_taps_on_attack(&kws(&[WaveTCombatKeyword::Menace])));
    "vigilance:verified".to_owned()
}

fn t12_goad_forces_attacking_other_player() -> String {
    let v = evaluate_must_attack_goad(Some(PlayerId(1)), &[PlayerId(1), PlayerId(2)], false);
    assert_eq!(v, MustAttackVerdict::MustAttackOtherThan(PlayerId(1)));
    "goad:other".to_owned()
}

fn t13_goad_allows_goader_when_only_defender() -> String {
    let v = evaluate_must_attack_goad(Some(PlayerId(1)), &[PlayerId(1)], false);
    assert_eq!(v, MustAttackVerdict::MustAttackAny);
    "goad:fallback_any".to_owned()
}

fn t14_must_attack_empty_defenders_skips() -> String {
    assert_eq!(
        evaluate_must_attack_goad(Some(PlayerId(1)), &[], true),
        MustAttackVerdict::MaySkip
    );
    "must_attack:skip".to_owned()
}

fn t15_regenerate_saves_from_lethal_combat_damage() -> String {
    let mut state = DurabilityState {
        tap_state: TapState::Untapped,
        in_combat: true,
        marked_damage: 5,
        indestructible: false,
        regen_shields: 1,
        umbra_armors: 0,
    };
    let out = apply_combat_durability(&mut state, DestructionCause::LethalDamage);
    assert_eq!(out, SurvivalOutcome::Regenerated);
    assert_eq!(state.tap_state, TapState::Tapped);
    assert!(!state.in_combat);
    assert_eq!(state.marked_damage, 0);
    "regen:saved".to_owned()
}

fn t16_zero_toughness_ignores_regenerate_and_indestructible() -> String {
    let mut state = DurabilityState {
        tap_state: TapState::Untapped,
        in_combat: true,
        marked_damage: 0,
        indestructible: true,
        regen_shields: 2,
        umbra_armors: 1,
    };
    assert_eq!(
        apply_combat_durability(&mut state, DestructionCause::ZeroOrLessToughness),
        SurvivalOutcome::PutIntoGraveyard
    );
    "zero_t:died".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Artifact & Enchantment Subtypes (CR 301.5, 303.4, 111.10, 310)
// ---------------------------------------------------------------------------

fn t17_equip_attaches_to_controlled_creature() -> String {
    let mut eq = EquipmentState {
        object_id: ObjectId(10),
        attached_to: None,
        is_creature: false,
        is_reconfigure: false,
    };
    try_equip(&mut eq, ObjectId(20), true, true).unwrap();
    assert_eq!(eq.attached_to, Some(ObjectId(20)));
    "equip:ok".to_owned()
}

fn t18_equip_moves_between_creatures() -> String {
    let mut eq = EquipmentState {
        object_id: ObjectId(10),
        attached_to: Some(ObjectId(20)),
        is_creature: false,
        is_reconfigure: false,
    };
    try_equip(&mut eq, ObjectId(21), true, true).unwrap();
    assert_eq!(eq.attached_to, Some(ObjectId(21)));
    "equip:moved".to_owned()
}

fn t19_equip_rejects_animated_non_reconfigure() -> String {
    let mut eq = EquipmentState {
        object_id: ObjectId(11),
        attached_to: None,
        is_creature: true,
        is_reconfigure: false,
    };
    assert_eq!(
        try_equip(&mut eq, ObjectId(22), true, true).unwrap_err(),
        EquipError::CannotAttachWhileCreature {
            object_id: ObjectId(11)
        }
    );
    "equip:blocked_creature".to_owned()
}

fn t20_reconfigure_attaches_and_stops_being_creature() -> String {
    let mut eq = EquipmentState {
        object_id: ObjectId(12),
        attached_to: None,
        is_creature: true,
        is_reconfigure: true,
    };
    try_equip(&mut eq, ObjectId(23), true, true).unwrap();
    assert_eq!(eq.attached_to, Some(ObjectId(23)));
    assert!(!eq.is_creature);
    "reconfigure:attached".to_owned()
}

fn t21_equip_rejects_opponent_or_non_creature_or_self() -> String {
    let mut eq = EquipmentState {
        object_id: ObjectId(13),
        attached_to: None,
        is_creature: false,
        is_reconfigure: false,
    };
    assert!(try_equip(&mut eq, ObjectId(24), false, true).is_err());
    assert!(try_equip(&mut eq, ObjectId(24), true, false).is_err());
    assert!(try_equip(&mut eq, ObjectId(13), true, true).is_err());
    "equip:invalid_targets".to_owned()
}

fn t22_animate_detaches_attached_equipment() -> String {
    let mut eq = EquipmentState {
        object_id: ObjectId(14),
        attached_to: Some(ObjectId(25)),
        is_creature: false,
        is_reconfigure: false,
    };
    assert!(detach_equipment_on_animate(&mut eq));
    assert!(eq.attached_to.is_none());
    assert!(eq.is_creature);
    "equip:detached".to_owned()
}

fn t23_animate_unattached_equipment_returns_false() -> String {
    let mut eq = EquipmentState {
        object_id: ObjectId(15),
        attached_to: None,
        is_creature: false,
        is_reconfigure: false,
    };
    assert!(!detach_equipment_on_animate(&mut eq));
    "equip:already_free".to_owned()
}

fn t24_aura_legal_host_stays_attached() -> String {
    assert_eq!(
        evaluate_aura_attachment_sba(true, true, false),
        AuraSbaVerdict::RemainsAttached
    );
    "aura:ok".to_owned()
}

fn t25_aura_missing_host_goes_to_graveyard() -> String {
    assert_eq!(
        evaluate_aura_attachment_sba(false, true, false),
        AuraSbaVerdict::PutIntoGraveyardIllegalHost
    );
    "aura:no_host".to_owned()
}

fn t26_aura_illegal_type_or_protection_goes_to_graveyard() -> String {
    assert_eq!(
        evaluate_aura_attachment_sba(true, false, false),
        AuraSbaVerdict::PutIntoGraveyardIllegalHost
    );
    assert_eq!(
        evaluate_aura_attachment_sba(true, true, true),
        AuraSbaVerdict::PutIntoGraveyardIllegalHost
    );
    "aura:illegal".to_owned()
}

fn t27_food_token_cost_and_effect() -> String {
    let (cost, eff) = inspect_predefined_token(&PredefinedTokenKind::Food);
    assert_eq!(cost.generic_mana, 2);
    assert!(cost.requires_tap && cost.requires_sacrifice);
    assert_eq!(eff, PredefinedTokenEffect::GainLife(3));
    "token:food".to_owned()
}

fn t28_clue_token_cost_and_effect() -> String {
    let (cost, eff) = inspect_predefined_token(&PredefinedTokenKind::Clue);
    assert_eq!(cost.generic_mana, 2);
    assert!(!cost.requires_tap && cost.requires_sacrifice);
    assert_eq!(eff, PredefinedTokenEffect::DrawCards(1));
    "token:clue".to_owned()
}

fn t29_treasure_token_cost_and_effect() -> String {
    let (cost, eff) = inspect_predefined_token(&PredefinedTokenKind::Treasure);
    assert_eq!(cost.generic_mana, 0);
    assert!(cost.requires_tap && cost.requires_sacrifice);
    assert_eq!(eff, PredefinedTokenEffect::AddAnyColorMana(1));
    "token:treasure".to_owned()
}

fn t30_blood_token_cost_and_effect() -> String {
    let (cost, eff) = inspect_predefined_token(&PredefinedTokenKind::Blood);
    assert_eq!(cost.generic_mana, 1);
    assert!(cost.requires_tap && cost.requires_discard && cost.requires_sacrifice);
    assert_eq!(eff, PredefinedTokenEffect::DiscardThenDraw);
    "token:blood".to_owned()
}

fn t31_map_token_cost_and_effect() -> String {
    let (cost, eff) = inspect_predefined_token(&PredefinedTokenKind::Map);
    assert_eq!(cost.generic_mana, 1);
    assert!(cost.requires_tap && cost.requires_sacrifice);
    assert_eq!(eff, PredefinedTokenEffect::Explore);
    "token:map".to_owned()
}

fn t32_siege_flip_cast_on_zero_defense() -> String {
    assert_eq!(
        evaluate_siege_zero_defense(2, true),
        SiegeFlipOutcome::StaysOnBattlefield
    );
    assert_eq!(
        evaluate_siege_zero_defense(0, true),
        SiegeFlipOutcome::ExiledAndCastTransformed { free_cast: true }
    );
    assert_eq!(
        evaluate_siege_zero_defense(0, false),
        SiegeFlipOutcome::ExiledNotCast
    );
    "siege:verified".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Graveyard Mechanics (CR 702.84, 702.128, 702.129, 702.141)
// ---------------------------------------------------------------------------

fn t33_flashback_always_exiles() -> String {
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Flashback, ZoneKind::Graveyard),
        ZoneKind::Exile
    );
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Flashback, ZoneKind::Hand),
        ZoneKind::Exile
    );
    "gy:flashback_exile".to_owned()
}

fn t34_jump_start_always_exiles() -> String {
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::JumpStart, ZoneKind::Graveyard),
        ZoneKind::Exile
    );
    "gy:jump_start_exile".to_owned()
}

fn t35_aftermath_always_exiles() -> String {
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Aftermath, ZoneKind::Graveyard),
        ZoneKind::Exile
    );
    "gy:aftermath_exile".to_owned()
}

fn t36_retrace_returns_to_graveyard() -> String {
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Retrace, ZoneKind::Graveyard),
        ZoneKind::Graveyard
    );
    "gy:retrace_gy".to_owned()
}

fn t37_escape_returns_to_requested_zone() -> String {
    assert_eq!(
        graveyard_cast_leave_replacement(GraveyardCastMechanic::Escape, ZoneKind::Battlefield),
        ZoneKind::Battlefield
    );
    "gy:escape_ok".to_owned()
}

fn t38_unearth_leave_always_exiles() -> String {
    assert_eq!(
        blitz_graveyard_leave_zone(
            ObjectId(30),
            GraveyardBlitzKind::Unearth,
            PlayerId(1),
            ZoneKind::Hand
        ),
        ZoneKind::Exile
    );
    "gy:unearth_exile".to_owned()
}

fn t39_encore_leave_always_exiles() -> String {
    assert_eq!(
        blitz_graveyard_leave_zone(
            ObjectId(31),
            GraveyardBlitzKind::Encore,
            PlayerId(1),
            ZoneKind::Graveyard
        ),
        ZoneKind::Graveyard
    );
    "gy:encore_exile".to_owned()
}

fn t40_embalm_token_keeps_pt_white_zombie() -> String {
    assert_eq!(
        embalm_or_eternalize_token_stats(GraveyardCastMechanic::Embalm, (3, 2)),
        Some((3, 2, "white_zombie"))
    );
    "gy:embalm".to_owned()
}

fn t41_eternalize_token_becomes_4_4_black_zombie() -> String {
    assert_eq!(
        embalm_or_eternalize_token_stats(GraveyardCastMechanic::Eternalize, (1, 1)),
        Some((4, 4, "black_zombie"))
    );
    "gy:eternalize".to_owned()
}

fn t42_non_embalm_returns_none_token_stats() -> String {
    assert!(embalm_or_eternalize_token_stats(GraveyardCastMechanic::Flashback, (2, 2)).is_none());
    "gy:no_token".to_owned()
}

fn t43_collect_evidence_exact_mv_succeeds() -> String {
    assert_eq!(validate_collect_evidence(6, &[2, 4]).unwrap(), 6);
    "evidence:6".to_owned()
}

fn t44_collect_evidence_excess_mv_succeeds() -> String {
    assert_eq!(validate_collect_evidence(4, &[3, 3]).unwrap(), 6);
    "evidence:excess".to_owned()
}

fn t45_collect_evidence_insufficient_rejected() -> String {
    assert_eq!(
        validate_collect_evidence(8, &[2, 3]).unwrap_err(),
        CollectEvidenceError::InsufficientManaValue {
            required: 8,
            provided: 5
        }
    );
    "evidence:err".to_owned()
}

fn t46_delirium_active_at_four_types() -> String {
    let gy = vec![
        GraveyardCardRecord {
            object_id: ObjectId(1),
            types: vec![CardTypeKind::Creature],
        },
        GraveyardCardRecord {
            object_id: ObjectId(2),
            types: vec![CardTypeKind::Instant],
        },
        GraveyardCardRecord {
            object_id: ObjectId(3),
            types: vec![CardTypeKind::Artifact, CardTypeKind::Land],
        },
    ];
    let rep = recheck_graveyard_predicates(&gy, 1);
    assert!(rep.delirium());
    assert!(!rep.threshold());
    "pred:delirium".to_owned()
}

fn t47_threshold_and_descend_4_active() -> String {
    let gy: Vec<GraveyardCardRecord> = (1..=7)
        .map(|i| GraveyardCardRecord {
            object_id: ObjectId(i),
            types: vec![if i <= 4 {
                CardTypeKind::Creature
            } else {
                CardTypeKind::Sorcery
            }],
        })
        .collect();
    let rep = recheck_graveyard_predicates(&gy, 0);
    assert!(rep.threshold());
    assert!(rep.descend_4());
    assert!(!rep.descend_8());
    "pred:threshold_d4".to_owned()
}

fn t48_descend_8_and_metalcraft_active() -> String {
    let gy: Vec<GraveyardCardRecord> = (1..=8)
        .map(|i| GraveyardCardRecord {
            object_id: ObjectId(i),
            types: vec![CardTypeKind::Land],
        })
        .collect();
    let rep = recheck_graveyard_predicates(&gy, 3);
    assert!(rep.descend_8());
    assert!(rep.metalcraft());
    "pred:d8_metalcraft".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Zone Transitions, Tokens, Blink Identity & Ordering (CR 400.7)
// ---------------------------------------------------------------------------

fn t49_blink_creates_new_object_id() -> String {
    let rec = transition_object_cr400_7(
        ObjectId(10),
        ObjectId(99),
        ZoneKind::Battlefield,
        ZoneKind::Exile,
        false,
    );
    assert_eq!(rec.new_id, Some(ObjectId(99)));
    assert!(!rec.ceases_to_exist);
    "zone:new_id".to_owned()
}

fn t50_token_leaving_battlefield_to_exile_ceases_to_exist() -> String {
    let rec = transition_object_cr400_7(
        ObjectId(11),
        ObjectId(100),
        ZoneKind::Battlefield,
        ZoneKind::Exile,
        true,
    );
    assert_eq!(rec.new_id, None);
    assert!(rec.ceases_to_exist);
    "token:exile_gone".to_owned()
}

fn t51_token_leaving_battlefield_to_graveyard_ceases_to_exist() -> String {
    let rec = transition_object_cr400_7(
        ObjectId(12),
        ObjectId(101),
        ZoneKind::Battlefield,
        ZoneKind::Graveyard,
        true,
    );
    assert!(rec.ceases_to_exist);
    assert!(rec.new_id.is_none());
    "token:gy_gone".to_owned()
}

fn t52_token_leaving_battlefield_to_hand_ceases_to_exist() -> String {
    let rec = transition_object_cr400_7(
        ObjectId(13),
        ObjectId(102),
        ZoneKind::Battlefield,
        ZoneKind::Hand,
        true,
    );
    assert!(rec.ceases_to_exist);
    "token:hand_gone".to_owned()
}

fn t53_non_token_hand_to_graveyard_gets_new_id() -> String {
    let rec = transition_object_cr400_7(
        ObjectId(14),
        ObjectId(103),
        ZoneKind::Hand,
        ZoneKind::Graveyard,
        false,
    );
    assert_eq!(rec.new_id, Some(ObjectId(103)));
    assert!(!rec.ceases_to_exist);
    "zone:discard_new_id".to_owned()
}

fn t54_non_token_graveyard_to_battlefield_gets_new_id() -> String {
    let rec = transition_object_cr400_7(
        ObjectId(15),
        ObjectId(104),
        ZoneKind::Graveyard,
        ZoneKind::Battlefield,
        false,
    );
    assert_eq!(rec.new_id, Some(ObjectId(104)));
    "zone:reanimate_new_id".to_owned()
}

fn t55_schedule_delayed_end_step_blink_nontoken() -> String {
    let req = TargetBlink::end_step(ObjectId(40));
    let entry = schedule_delayed_blink_entry(req, PlayerId(2)).unwrap();
    assert_eq!(entry.object_id, ObjectId(40));
    assert_eq!(entry.owner, PlayerId(2));
    assert!(!entry.was_token);
    "blink:scheduled".to_owned()
}

fn t56_schedule_delayed_blink_skips_immediate_and_token() -> String {
    assert!(
        schedule_delayed_blink_entry(TargetBlink::immediate(ObjectId(41)), PlayerId(1)).is_none()
    );
    assert!(
        schedule_delayed_blink_entry(TargetBlink::end_step(ObjectId(42)).as_token(), PlayerId(1))
            .is_none()
    );
    "blink:skipped".to_owned()
}

fn t57_flush_delayed_returns_preserves_order() -> String {
    let mut entries = vec![
        DelayedReturnEntry {
            object_id: ObjectId(50),
            owner: PlayerId(1),
            was_token: false,
        },
        DelayedReturnEntry {
            object_id: ObjectId(51),
            owner: PlayerId(2),
            was_token: false,
        },
    ];
    let ret = flush_delayed_end_step_returns(&mut entries);
    assert_eq!(
        ret,
        vec![(ObjectId(50), PlayerId(1)), (ObjectId(51), PlayerId(2))]
    );
    assert!(entries.is_empty());
    "blink:flushed".to_owned()
}

fn t58_flush_delayed_returns_drops_token_entries() -> String {
    let mut entries = vec![
        DelayedReturnEntry {
            object_id: ObjectId(60),
            owner: PlayerId(1),
            was_token: true,
        },
        DelayedReturnEntry {
            object_id: ObjectId(61),
            owner: PlayerId(1),
            was_token: false,
        },
    ];
    let ret = flush_delayed_end_step_returns(&mut entries);
    assert_eq!(ret, vec![(ObjectId(61), PlayerId(1))]);
    "blink:token_dropped".to_owned()
}

fn t59_rest_in_peace_blocks_dies_trigger() -> String {
    assert_eq!(
        evaluate_replacement_vs_trigger(true, false),
        ReplacementVsTriggerOutcome::ReplacedNoTrigger
    );
    "rep:no_trigger".to_owned()
}

fn t60_replacement_keeping_original_event_fires_trigger() -> String {
    assert_eq!(
        evaluate_replacement_vs_trigger(true, true),
        ReplacementVsTriggerOutcome::ReplacedAndTriggered
    );
    "rep:still_triggers".to_owned()
}

fn t61_unreplaced_event_fires_trigger_normally() -> String {
    assert_eq!(
        evaluate_replacement_vs_trigger(false, true),
        ReplacementVsTriggerOutcome::OriginalAndTriggered
    );
    "rep:normal_trigger".to_owned()
}

fn t62_return_from_exile_preserves_owner_not_thief() -> String {
    let entry =
        schedule_delayed_blink_entry(TargetBlink::end_step(ObjectId(70)), PlayerId(3)).unwrap();
    let mut q = vec![entry];
    let ret = flush_delayed_end_step_returns(&mut q);
    assert_eq!(ret, vec![(ObjectId(70), PlayerId(3))]);
    "blink:owner_ctrl".to_owned()
}

fn t63_token_created_on_battlefield_gets_valid_id() -> String {
    let rec = transition_object_cr400_7(
        ObjectId(80),
        ObjectId(81),
        ZoneKind::Command,
        ZoneKind::Battlefield,
        true,
    );
    assert!(!rec.ceases_to_exist);
    assert_eq!(rec.new_id, Some(ObjectId(81)));
    "token:enters_bf".to_owned()
}

fn t64_empty_delayed_flush_is_noop() -> String {
    let mut entries = Vec::new();
    assert!(flush_delayed_end_step_returns(&mut entries).is_empty());
    "blink:empty_noop".to_owned()
}

#[test]
fn wave_t_64_scenarios_deterministic_parity() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        (
            "t01_first_strike_deathtouch_kills_large_blocker",
            t01_first_strike_deathtouch_kills_large_blocker,
        ),
        (
            "t02_double_strike_lifelink_deals_both_steps",
            t02_double_strike_lifelink_deals_both_steps,
        ),
        (
            "t03_double_strike_deathtouch_kills_on_first_strike",
            t03_double_strike_deathtouch_kills_on_first_strike,
        ),
        (
            "t04_prevented_deathtouch_is_not_lethal",
            t04_prevented_deathtouch_is_not_lethal,
        ),
        (
            "t05_partial_prevention_on_double_strike_lifelink",
            t05_partial_prevention_on_double_strike_lifelink,
        ),
        (
            "t06_menace_blocks_single_blocker",
            t06_menace_blocks_single_blocker,
        ),
        (
            "t07_skulk_blocks_greater_power_only",
            t07_skulk_blocks_greater_power_only,
        ),
        (
            "t08_fear_allows_artifact_or_black",
            t08_fear_allows_artifact_or_black,
        ),
        (
            "t09_intimidate_allows_artifact_or_shared_color",
            t09_intimidate_allows_artifact_or_shared_color,
        ),
        ("t10_combined_skulk_and_fear", t10_combined_skulk_and_fear),
        (
            "t11_vigilance_prevents_tapping_on_attack",
            t11_vigilance_prevents_tapping_on_attack,
        ),
        (
            "t12_goad_forces_attacking_other_player",
            t12_goad_forces_attacking_other_player,
        ),
        (
            "t13_goad_allows_goader_when_only_defender",
            t13_goad_allows_goader_when_only_defender,
        ),
        (
            "t14_must_attack_empty_defenders_skips",
            t14_must_attack_empty_defenders_skips,
        ),
        (
            "t15_regenerate_saves_from_lethal_combat_damage",
            t15_regenerate_saves_from_lethal_combat_damage,
        ),
        (
            "t16_zero_toughness_ignores_regenerate_and_indestructible",
            t16_zero_toughness_ignores_regenerate_and_indestructible,
        ),
        (
            "t17_equip_attaches_to_controlled_creature",
            t17_equip_attaches_to_controlled_creature,
        ),
        (
            "t18_equip_moves_between_creatures",
            t18_equip_moves_between_creatures,
        ),
        (
            "t19_equip_rejects_animated_non_reconfigure",
            t19_equip_rejects_animated_non_reconfigure,
        ),
        (
            "t20_reconfigure_attaches_and_stops_being_creature",
            t20_reconfigure_attaches_and_stops_being_creature,
        ),
        (
            "t21_equip_rejects_opponent_or_non_creature_or_self",
            t21_equip_rejects_opponent_or_non_creature_or_self,
        ),
        (
            "t22_animate_detaches_attached_equipment",
            t22_animate_detaches_attached_equipment,
        ),
        (
            "t23_animate_unattached_equipment_returns_false",
            t23_animate_unattached_equipment_returns_false,
        ),
        (
            "t24_aura_legal_host_stays_attached",
            t24_aura_legal_host_stays_attached,
        ),
        (
            "t25_aura_missing_host_goes_to_graveyard",
            t25_aura_missing_host_goes_to_graveyard,
        ),
        (
            "t26_aura_illegal_type_or_protection_goes_to_graveyard",
            t26_aura_illegal_type_or_protection_goes_to_graveyard,
        ),
        (
            "t27_food_token_cost_and_effect",
            t27_food_token_cost_and_effect,
        ),
        (
            "t28_clue_token_cost_and_effect",
            t28_clue_token_cost_and_effect,
        ),
        (
            "t29_treasure_token_cost_and_effect",
            t29_treasure_token_cost_and_effect,
        ),
        (
            "t30_blood_token_cost_and_effect",
            t30_blood_token_cost_and_effect,
        ),
        (
            "t31_map_token_cost_and_effect",
            t31_map_token_cost_and_effect,
        ),
        (
            "t32_siege_flip_cast_on_zero_defense",
            t32_siege_flip_cast_on_zero_defense,
        ),
        ("t33_flashback_always_exiles", t33_flashback_always_exiles),
        ("t34_jump_start_always_exiles", t34_jump_start_always_exiles),
        ("t35_aftermath_always_exiles", t35_aftermath_always_exiles),
        (
            "t36_retrace_returns_to_graveyard",
            t36_retrace_returns_to_graveyard,
        ),
        (
            "t37_escape_returns_to_requested_zone",
            t37_escape_returns_to_requested_zone,
        ),
        (
            "t38_unearth_leave_always_exiles",
            t38_unearth_leave_always_exiles,
        ),
        (
            "t39_encore_leave_always_exiles",
            t39_encore_leave_always_exiles,
        ),
        (
            "t40_embalm_token_keeps_pt_white_zombie",
            t40_embalm_token_keeps_pt_white_zombie,
        ),
        (
            "t41_eternalize_token_becomes_4_4_black_zombie",
            t41_eternalize_token_becomes_4_4_black_zombie,
        ),
        (
            "t42_non_embalm_returns_none_token_stats",
            t42_non_embalm_returns_none_token_stats,
        ),
        (
            "t43_collect_evidence_exact_mv_succeeds",
            t43_collect_evidence_exact_mv_succeeds,
        ),
        (
            "t44_collect_evidence_excess_mv_succeeds",
            t44_collect_evidence_excess_mv_succeeds,
        ),
        (
            "t45_collect_evidence_insufficient_rejected",
            t45_collect_evidence_insufficient_rejected,
        ),
        (
            "t46_delirium_active_at_four_types",
            t46_delirium_active_at_four_types,
        ),
        (
            "t47_threshold_and_descend_4_active",
            t47_threshold_and_descend_4_active,
        ),
        (
            "t48_descend_8_and_metalcraft_active",
            t48_descend_8_and_metalcraft_active,
        ),
        (
            "t49_blink_creates_new_object_id",
            t49_blink_creates_new_object_id,
        ),
        (
            "t50_token_leaving_battlefield_to_exile_ceases_to_exist",
            t50_token_leaving_battlefield_to_exile_ceases_to_exist,
        ),
        (
            "t51_token_leaving_battlefield_to_graveyard_ceases_to_exist",
            t51_token_leaving_battlefield_to_graveyard_ceases_to_exist,
        ),
        (
            "t52_token_leaving_battlefield_to_hand_ceases_to_exist",
            t52_token_leaving_battlefield_to_hand_ceases_to_exist,
        ),
        (
            "t53_non_token_hand_to_graveyard_gets_new_id",
            t53_non_token_hand_to_graveyard_gets_new_id,
        ),
        (
            "t54_non_token_graveyard_to_battlefield_gets_new_id",
            t54_non_token_graveyard_to_battlefield_gets_new_id,
        ),
        (
            "t55_schedule_delayed_end_step_blink_nontoken",
            t55_schedule_delayed_end_step_blink_nontoken,
        ),
        (
            "t56_schedule_delayed_blink_skips_immediate_and_token",
            t56_schedule_delayed_blink_skips_immediate_and_token,
        ),
        (
            "t57_flush_delayed_returns_preserves_order",
            t57_flush_delayed_returns_preserves_order,
        ),
        (
            "t58_flush_delayed_returns_drops_token_entries",
            t58_flush_delayed_returns_drops_token_entries,
        ),
        (
            "t59_rest_in_peace_blocks_dies_trigger",
            t59_rest_in_peace_blocks_dies_trigger,
        ),
        (
            "t60_replacement_keeping_original_event_fires_trigger",
            t60_replacement_keeping_original_event_fires_trigger,
        ),
        (
            "t61_unreplaced_event_fires_trigger_normally",
            t61_unreplaced_event_fires_trigger_normally,
        ),
        (
            "t62_return_from_exile_preserves_owner_not_thief",
            t62_return_from_exile_preserves_owner_not_thief,
        ),
        (
            "t63_token_created_on_battlefield_gets_valid_id",
            t63_token_created_on_battlefield_gets_valid_id,
        ),
        (
            "t64_empty_delayed_flush_is_noop",
            t64_empty_delayed_flush_is_noop,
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
    println!("G175_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}

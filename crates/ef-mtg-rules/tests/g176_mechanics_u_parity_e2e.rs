//! Wave G176.2 (`Wave U`) executed CR-cited MTG/Commander parity test suite.
//!
//! Executes 64 deterministic scenarios across 4 mechanic pillars (16 each) and computes
//! a deterministic FNV-1a 64-bit digest via a local inline closure:
//! 1. Spell Fizzle, Illegal Targets, Partial Resolution, Redirect & Modal Legality (CR 608.2b, 115.7)
//! 2. Layer 6 Ability-Adding/Removing & Layer 7a-7d P/T Ordering (CR 613.1f-g, 613.4a-d)
//! 3. Protection (DEBT), Hexproof, Shroud, Ward & Indestructible (CR 702.16/11/18/21/12)
//! 4. Planeswalker Loyalty, Emblems, Saga-vs-Blood-Moon & Combat Redirect (CR 306, 114, 714)

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::KeywordAbility;
use ef_mtg_rules::g158_morph_mutate_classes_split::{
    DebtVerdict, HexproofFilter, ProtectionDomain, WardOutcome,
};
use ef_mtg_rules::g176_targets_layers67_protection_planeswalker::{
    CombatRedirectOutcome, EmblemInteractionVerdict, IndestructibleRemovalKind,
    IndestructibleVerdict, LoyaltyActivationOutcome, ModalTargetLegality, SagaBloodMoonVerdict,
    ShroudVerdict, TargetRedirectError, TargetResolutionVerdict, activate_pw_loyalty_ability,
    apply_layer7c_counters, apply_layer7d_switch, check_hexproof_wave_u,
    check_protection_debt_wave_u, check_ward_wave_u, emblem_survives_board_wipe,
    evaluate_indestructible_removal, evaluate_saga_under_blood_moon, evaluate_wave_u_layers67,
    redirect_combat_damage_to_pw, redirect_single_target_cr115_7, resolve_spell_targets_cr608_2b,
    shroud_blocks_targeting, validate_modal_targets,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, PtSublayer,
};
use ef_mtg_rules::mana::{Color, ColorIdentity};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn base_creature(id: u64, power: i32, toughness: i32) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(id),
        name: "Grizzly Bears".to_owned(),
        controller: PlayerId(1),
        types: vec!["Creature".to_owned(), "Bear".to_owned()],
        colors: ColorIdentity::from_color(Color::Green),
        keywords: BTreeSet::new(),
        power,
        toughness,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

fn ce(
    id: u64,
    target: u64,
    timestamp: u64,
    layer: Layer,
    effect: EffectModification,
) -> ContinuousEffect {
    ContinuousEffect {
        id,
        source: ObjectId(id + 100),
        timestamp,
        layer,
        target: ObjectId(target),
        effect,
    }
}

// ---------------------------------------------------------------------------
// Pillar 1: Spell Fizzle, Partial Targets, Redirect & Modal Legality
// ---------------------------------------------------------------------------

fn u01_targetless_spell_resolves_normally() -> String {
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[]),
        TargetResolutionVerdict::ResolvedTargetless
    );
    "tgt:targetless".to_owned()
}

fn u02_all_targets_legal_resolves_all() -> String {
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[true, true]),
        TargetResolutionVerdict::ResolvedAll
    );
    "tgt:all_legal".to_owned()
}

fn u03_one_target_illegal_resolves_partially() -> String {
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[true, false]),
        TargetResolutionVerdict::ResolvedPartially
    );
    "tgt:partial".to_owned()
}

fn u04_all_targets_illegal_fizzles() -> String {
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[false, false]),
        TargetResolutionVerdict::FizzledAllIllegal
    );
    "tgt:fizzle".to_owned()
}

fn u05_single_target_illegal_fizzles() -> String {
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[false]),
        TargetResolutionVerdict::FizzledAllIllegal
    );
    "tgt:single_fizzle".to_owned()
}

fn u06_three_targets_one_survives_resolves_partially() -> String {
    assert_eq!(
        resolve_spell_targets_cr608_2b(&[false, true, false]),
        TargetResolutionVerdict::ResolvedPartially
    );
    "tgt:one_of_three".to_owned()
}

fn u07_redirect_single_legal_target_succeeds() -> String {
    let out = redirect_single_target_cr115_7(1, ObjectId(10), ObjectId(20), true).unwrap();
    assert_eq!(out, ObjectId(20));
    "redir:ok".to_owned()
}

fn u08_redirect_rejects_multi_target_spell() -> String {
    assert_eq!(
        redirect_single_target_cr115_7(2, ObjectId(10), ObjectId(20), true).unwrap_err(),
        TargetRedirectError::NotSingleTarget { target_count: 2 }
    );
    "redir:multi_err".to_owned()
}

fn u09_redirect_rejects_zero_target_spell() -> String {
    assert_eq!(
        redirect_single_target_cr115_7(0, ObjectId(10), ObjectId(20), true).unwrap_err(),
        TargetRedirectError::NotSingleTarget { target_count: 0 }
    );
    "redir:zero_err".to_owned()
}

fn u10_redirect_rejects_same_target() -> String {
    assert_eq!(
        redirect_single_target_cr115_7(1, ObjectId(10), ObjectId(10), true).unwrap_err(),
        TargetRedirectError::SameTargetNoChange {
            target_id: ObjectId(10)
        }
    );
    "redir:same_err".to_owned()
}

fn u11_redirect_rejects_illegal_target() -> String {
    assert_eq!(
        redirect_single_target_cr115_7(1, ObjectId(10), ObjectId(30), false).unwrap_err(),
        TargetRedirectError::IllegalNewTarget {
            target_id: ObjectId(30)
        }
    );
    "redir:illegal_err".to_owned()
}

fn u12_modal_all_modes_legal() -> String {
    assert_eq!(
        validate_modal_targets(&[true, true, true], 2),
        ModalTargetLegality::Legal {
            valid_modes: vec![0, 1, 2]
        }
    );
    "modal:all".to_owned()
}

fn u13_modal_filters_out_illegal_mode() -> String {
    assert_eq!(
        validate_modal_targets(&[true, false, true], 2),
        ModalTargetLegality::Legal {
            valid_modes: vec![0, 2]
        }
    );
    "modal:filtered".to_owned()
}

fn u14_modal_no_legal_modes_is_illegal() -> String {
    assert_eq!(
        validate_modal_targets(&[false, false], 1),
        ModalTargetLegality::IllegalNoTargets
    );
    "modal:none".to_owned()
}

fn u15_modal_insufficient_modes_rejected() -> String {
    assert_eq!(
        validate_modal_targets(&[false, true, false], 2),
        ModalTargetLegality::InsufficientLegalModes {
            required: 2,
            available: 1
        }
    );
    "modal:insufficient".to_owned()
}

fn u16_modal_zero_required_always_legal() -> String {
    assert_eq!(
        validate_modal_targets(&[false, false], 0),
        ModalTargetLegality::Legal {
            valid_modes: Vec::new()
        }
    );
    "modal:zero_req".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 2: Layer 6 & Layer 7a-7d Ordering (CR 613.1f-g, 613.4a-d)
// ---------------------------------------------------------------------------

fn u17_layer6_grant_keyword() -> String {
    let base = base_creature(1, 2, 2);
    let eff = ce(
        1,
        1,
        1,
        Layer::Ability,
        EffectModification::GrantKeyword(KeywordAbility::Flying),
    );
    let tr = evaluate_wave_u_layers67(&base, &[eff], &[], false);
    assert!(tr.effective.keywords.contains(&KeywordAbility::Flying));
    assert_eq!(tr.layer6_ids, vec![1]);
    "l6:grant_flying".to_owned()
}

fn u18_layer6_remove_all_then_grant_by_timestamp() -> String {
    let base = base_creature(2, 2, 2);
    let rem = ce(
        1,
        2,
        1,
        Layer::Ability,
        EffectModification::RemoveAllKeywords,
    );
    let add = ce(
        2,
        2,
        2,
        Layer::Ability,
        EffectModification::GrantKeyword(KeywordAbility::Haste),
    );
    let tr = evaluate_wave_u_layers67(&base, &[rem, add], &[], false);
    assert!(tr.effective.keywords.contains(&KeywordAbility::Haste));
    "l6:rem_then_add".to_owned()
}

fn u19_layer6_dependency_applies_remove_all_before_grant() -> String {
    let base = base_creature(3, 2, 2);
    let add = ce(
        1,
        3,
        1,
        Layer::Ability,
        EffectModification::GrantKeyword(KeywordAbility::Trample),
    );
    let rem = ce(
        2,
        3,
        2,
        Layer::Ability,
        EffectModification::RemoveAllKeywords,
    );
    let tr = evaluate_wave_u_layers67(&base, &[add, rem], &[], false);
    assert_eq!(tr.layer6_ids, vec![2, 1]);
    assert!(tr.effective.keywords.contains(&KeywordAbility::Trample));
    "l6:dep_rem_before_grant".to_owned()
}

fn u20_layer6_remove_single_keyword() -> String {
    let mut base = base_creature(4, 2, 2);
    base.keywords.insert(KeywordAbility::Flying);
    base.keywords.insert(KeywordAbility::Vigilance);
    let rem = ce(
        1,
        4,
        1,
        Layer::Ability,
        EffectModification::RemoveKeyword(KeywordAbility::Flying),
    );
    let tr = evaluate_wave_u_layers67(&base, &[rem], &[], false);
    assert!(!tr.effective.keywords.contains(&KeywordAbility::Flying));
    assert!(tr.effective.keywords.contains(&KeywordAbility::Vigilance));
    "l6:rem_single".to_owned()
}

fn u21_layer7a_cda_sets_pt() -> String {
    let base = base_creature(5, 0, 0);
    let cda = ce(
        1,
        5,
        1,
        Layer::PowerToughness(PtSublayer::CharacteristicDefining),
        EffectModification::SetCharacteristicDefiningPt {
            power: 5,
            toughness: 5,
        },
    );
    let tr = evaluate_wave_u_layers67(&base, &[cda], &[], false);
    assert_eq!((tr.effective.power, tr.effective.toughness), (5, 5));
    assert_eq!(tr.layer7a_ids, vec![1]);
    "l7a:cda_5_5".to_owned()
}

fn u22_layer7b_overrides_7a_cda() -> String {
    let base = base_creature(6, 0, 0);
    let cda = ce(
        1,
        6,
        1,
        Layer::PowerToughness(PtSublayer::CharacteristicDefining),
        EffectModification::SetCharacteristicDefiningPt {
            power: 7,
            toughness: 7,
        },
    );
    let set = ce(
        2,
        6,
        2,
        Layer::PowerToughness(PtSublayer::SetBasePt),
        EffectModification::SetBasePt {
            power: 1,
            toughness: 1,
        },
    );
    let tr = evaluate_wave_u_layers67(&base, &[cda, set], &[], false);
    assert_eq!((tr.effective.power, tr.effective.toughness), (1, 1));
    assert_eq!(tr.layer7b_ids, vec![2]);
    "l7b:overrides_7a".to_owned()
}

fn u23_layer7c_modify_applies_after_7b() -> String {
    let base = base_creature(7, 2, 2);
    let set = ce(
        1,
        7,
        2,
        Layer::PowerToughness(PtSublayer::SetBasePt),
        EffectModification::SetBasePt {
            power: 1,
            toughness: 1,
        },
    );
    let pump = ce(
        2,
        7,
        1,
        Layer::PowerToughness(PtSublayer::ModifyPt),
        EffectModification::ModifyPt {
            power_delta: 3,
            toughness_delta: 2,
        },
    );
    let tr = evaluate_wave_u_layers67(&base, &[set, pump], &[], false);
    assert_eq!((tr.effective.power, tr.effective.toughness), (4, 3));
    "l7c:after_7b".to_owned()
}

fn u24_layer7d_switch_applies_after_7c() -> String {
    let base = base_creature(8, 1, 4);
    let pump = ce(
        1,
        8,
        2,
        Layer::PowerToughness(PtSublayer::ModifyPt),
        EffectModification::ModifyPt {
            power_delta: 2,
            toughness_delta: 0,
        },
    );
    let sw = ce(
        2,
        8,
        1,
        Layer::PowerToughness(PtSublayer::SwitchPt),
        EffectModification::SwitchPt,
    );
    let tr = evaluate_wave_u_layers67(&base, &[pump, sw], &[], false);
    assert_eq!((tr.effective.power, tr.effective.toughness), (4, 3));
    assert_eq!(tr.layer7d_ids, vec![2]);
    "l7d:after_7c".to_owned()
}

fn u25_double_switch_restores_pt() -> String {
    let base = base_creature(9, 2, 5);
    let sw1 = ce(
        1,
        9,
        1,
        Layer::PowerToughness(PtSublayer::SwitchPt),
        EffectModification::SwitchPt,
    );
    let sw2 = ce(
        2,
        9,
        2,
        Layer::PowerToughness(PtSublayer::SwitchPt),
        EffectModification::SwitchPt,
    );
    let tr = evaluate_wave_u_layers67(&base, &[sw1, sw2], &[], false);
    assert_eq!((tr.effective.power, tr.effective.toughness), (2, 5));
    "l7d:double_switch".to_owned()
}

fn u26_layer7c_counters_net_positive() -> String {
    assert_eq!(apply_layer7c_counters((2, 2), 3, 1), (4, 4));
    "l7c:counters_pos".to_owned()
}

fn u27_layer7c_counters_net_negative() -> String {
    assert_eq!(apply_layer7c_counters((2, 2), 0, 2), (0, 0));
    "l7c:counters_neg".to_owned()
}

fn u28_layer7c_counters_then_7d_switch() -> String {
    let after_c = apply_layer7c_counters((1, 4), 2, 0);
    assert_eq!(after_c, (3, 6));
    assert_eq!(apply_layer7d_switch(after_c), (6, 3));
    "l7cd:switch_6_3".to_owned()
}

fn u29_two_7b_effects_timestamp_wins() -> String {
    let base = base_creature(10, 2, 2);
    let s1 = ce(
        1,
        10,
        1,
        Layer::PowerToughness(PtSublayer::SetBasePt),
        EffectModification::SetBasePt {
            power: 4,
            toughness: 4,
        },
    );
    let s2 = ce(
        2,
        10,
        2,
        Layer::PowerToughness(PtSublayer::SetBasePt),
        EffectModification::SetBasePt {
            power: 0,
            toughness: 1,
        },
    );
    let tr = evaluate_wave_u_layers67(&base, &[s1, s2], &[], false);
    assert_eq!((tr.effective.power, tr.effective.toughness), (0, 1));
    "l7b:ts_wins".to_owned()
}

fn u30_multiple_7c_modify_effects_sum() -> String {
    let base = base_creature(11, 1, 1);
    let m1 = ce(
        1,
        11,
        1,
        Layer::PowerToughness(PtSublayer::ModifyPt),
        EffectModification::ModifyPt {
            power_delta: 2,
            toughness_delta: 1,
        },
    );
    let m2 = ce(
        2,
        11,
        2,
        Layer::PowerToughness(PtSublayer::ModifyPt),
        EffectModification::ModifyPt {
            power_delta: -1,
            toughness_delta: 3,
        },
    );
    let tr = evaluate_wave_u_layers67(&base, &[m1, m2], &[], false);
    assert_eq!((tr.effective.power, tr.effective.toughness), (2, 5));
    "l7c:sum_2_5".to_owned()
}

fn u31_full_l6_l7abcd_pipeline() -> String {
    let base = base_creature(12, 0, 0);
    let effects = vec![
        ce(
            1,
            12,
            1,
            Layer::Ability,
            EffectModification::GrantKeyword(KeywordAbility::Deathtouch),
        ),
        ce(
            2,
            12,
            2,
            Layer::PowerToughness(PtSublayer::CharacteristicDefining),
            EffectModification::SetCharacteristicDefiningPt {
                power: 3,
                toughness: 3,
            },
        ),
        ce(
            3,
            12,
            3,
            Layer::PowerToughness(PtSublayer::SetBasePt),
            EffectModification::SetBasePt {
                power: 2,
                toughness: 5,
            },
        ),
        ce(
            4,
            12,
            4,
            Layer::PowerToughness(PtSublayer::ModifyPt),
            EffectModification::ModifyPt {
                power_delta: 1,
                toughness_delta: 0,
            },
        ),
        ce(
            5,
            12,
            5,
            Layer::PowerToughness(PtSublayer::SwitchPt),
            EffectModification::SwitchPt,
        ),
    ];
    let tr = evaluate_wave_u_layers67(&base, &effects, &[], false);
    assert!(tr.effective.keywords.contains(&KeywordAbility::Deathtouch));
    assert_eq!((tr.effective.power, tr.effective.toughness), (5, 3));
    "l67:full_5_3".to_owned()
}

fn u32_empty_effects_preserves_base() -> String {
    let base = base_creature(13, 3, 4);
    let tr = evaluate_wave_u_layers67(&base, &[], &[], false);
    assert_eq!((tr.effective.power, tr.effective.toughness), (3, 4));
    assert!(tr.layer6_ids.is_empty());
    "l67:empty".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 3: Protection (DEBT), Hexproof, Shroud, Ward & Indestructible
// ---------------------------------------------------------------------------

fn u33_debt_damage_prevented() -> String {
    assert_eq!(
        check_protection_debt_wave_u(true, ProtectionDomain::Damage),
        DebtVerdict::DamagePrevented
    );
    "debt:D".to_owned()
}

fn u34_debt_enchant_or_equip_detached() -> String {
    assert_eq!(
        check_protection_debt_wave_u(true, ProtectionDomain::EnchantOrEquip),
        DebtVerdict::AttachmentDetached
    );
    "debt:E".to_owned()
}

fn u35_debt_block_illegal() -> String {
    assert_eq!(
        check_protection_debt_wave_u(true, ProtectionDomain::Block),
        DebtVerdict::IllegalBlock
    );
    "debt:B".to_owned()
}

fn u36_debt_target_illegal() -> String {
    assert_eq!(
        check_protection_debt_wave_u(true, ProtectionDomain::Target),
        DebtVerdict::IllegalTarget
    );
    "debt:T".to_owned()
}

fn u37_debt_unprotected_allows_all() -> String {
    assert_eq!(
        check_protection_debt_wave_u(false, ProtectionDomain::Damage),
        DebtVerdict::Allowed
    );
    assert_eq!(
        check_protection_debt_wave_u(false, ProtectionDomain::Target),
        DebtVerdict::Allowed
    );
    "debt:unprotected".to_owned()
}

fn u38_hexproof_blocks_opponent_not_controller() -> String {
    assert!(check_hexproof_wave_u(
        &HexproofFilter::All,
        true,
        ColorIdentity::EMPTY,
        &[]
    ));
    assert!(!check_hexproof_wave_u(
        &HexproofFilter::All,
        false,
        ColorIdentity::EMPTY,
        &[]
    ));
    "hexproof:all".to_owned()
}

fn u39_hexproof_from_color_matches_color() -> String {
    assert!(check_hexproof_wave_u(
        &HexproofFilter::Color(Color::Black),
        true,
        ColorIdentity::from_color(Color::Black),
        &[]
    ));
    assert!(!check_hexproof_wave_u(
        &HexproofFilter::Color(Color::Black),
        true,
        ColorIdentity::from_color(Color::White),
        &[]
    ));
    "hexproof:color".to_owned()
}

fn u40_hexproof_from_card_type() -> String {
    assert!(check_hexproof_wave_u(
        &HexproofFilter::CardType("Instant".to_owned()),
        true,
        ColorIdentity::EMPTY,
        &["Instant"]
    ));
    assert!(!check_hexproof_wave_u(
        &HexproofFilter::CardType("Instant".to_owned()),
        true,
        ColorIdentity::EMPTY,
        &["Sorcery"]
    ));
    "hexproof:type".to_owned()
}

fn u41_shroud_blocks_even_controller() -> String {
    assert_eq!(
        shroud_blocks_targeting(true),
        ShroudVerdict::BlockedByShroud
    );
    assert_eq!(shroud_blocks_targeting(false), ShroudVerdict::Allowed);
    "shroud:verified".to_owned()
}

fn u42_ward_paid_resolves() -> String {
    assert_eq!(check_ward_wave_u(true, false), WardOutcome::ResolvedPaid);
    "ward:paid".to_owned()
}

fn u43_ward_unpaid_counters_spell() -> String {
    assert_eq!(
        check_ward_wave_u(false, false),
        WardOutcome::CounteredUnpaid
    );
    "ward:countered".to_owned()
}

fn u44_ward_bypassed_by_uncounterable() -> String {
    assert_eq!(
        check_ward_wave_u(false, true),
        WardOutcome::BypassedUncounterable
    );
    "ward:uncounterable".to_owned()
}

fn u45_indestructible_survives_destroy_and_lethal() -> String {
    assert_eq!(
        evaluate_indestructible_removal(true, IndestructibleRemovalKind::Destroy),
        IndestructibleVerdict::Survives
    );
    assert_eq!(
        evaluate_indestructible_removal(true, IndestructibleRemovalKind::LethalDamage),
        IndestructibleVerdict::Survives
    );
    "indestr:survives".to_owned()
}

fn u46_indestructible_loses_to_exile_sacrifice_and_minus_zero() -> String {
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
    "indestr:bypassed".to_owned()
}

fn u47_non_indestructible_dies_to_destroy_and_lethal() -> String {
    assert_eq!(
        evaluate_indestructible_removal(false, IndestructibleRemovalKind::Destroy),
        IndestructibleVerdict::LeavesBattlefield
    );
    assert_eq!(
        evaluate_indestructible_removal(false, IndestructibleRemovalKind::LethalDamage),
        IndestructibleVerdict::LeavesBattlefield
    );
    "indestr:absent".to_owned()
}

fn u48_ward_paid_on_uncounterable_still_paid() -> String {
    assert_eq!(check_ward_wave_u(true, true), WardOutcome::ResolvedPaid);
    "ward:paid_uncounterable".to_owned()
}

// ---------------------------------------------------------------------------
// Pillar 4: Planeswalker Loyalty, Emblems, Saga-vs-Blood-Moon & Redirect
// ---------------------------------------------------------------------------

fn u49_pw_plus_ability_adds_loyalty() -> String {
    assert_eq!(
        activate_pw_loyalty_ability(3, 2, false, false),
        LoyaltyActivationOutcome::Activated { new_loyalty: 5 }
    );
    "pw:plus".to_owned()
}

fn u50_pw_zero_ability_keeps_loyalty() -> String {
    assert_eq!(
        activate_pw_loyalty_ability(4, 0, false, false),
        LoyaltyActivationOutcome::Activated { new_loyalty: 4 }
    );
    "pw:zero".to_owned()
}

fn u51_pw_minus_ability_subtracts_exact_to_zero() -> String {
    assert_eq!(
        activate_pw_loyalty_ability(4, -4, false, false),
        LoyaltyActivationOutcome::Activated { new_loyalty: 0 }
    );
    "pw:ult_0".to_owned()
}

fn u52_pw_minus_insufficient_rejected() -> String {
    assert_eq!(
        activate_pw_loyalty_ability(3, -5, false, false),
        LoyaltyActivationOutcome::RejectedInsufficientLoyalty
    );
    "pw:low_loyalty".to_owned()
}

fn u53_pw_second_activation_blocked_without_chain_veil() -> String {
    assert_eq!(
        activate_pw_loyalty_ability(4, 1, true, false),
        LoyaltyActivationOutcome::RejectedAlreadyActivated
    );
    "pw:once_per_turn".to_owned()
}

fn u54_pw_chain_veil_allows_second_activation() -> String {
    assert_eq!(
        activate_pw_loyalty_ability(4, 1, true, true),
        LoyaltyActivationOutcome::Activated { new_loyalty: 5 }
    );
    "pw:chain_veil".to_owned()
}

fn u55_emblem_survives_board_wipe() -> String {
    assert_eq!(
        emblem_survives_board_wipe(),
        EmblemInteractionVerdict::ImmuneInCommandZone
    );
    "emblem:immune".to_owned()
}

fn u56_urzas_saga_sacrificed_under_blood_moon() -> String {
    assert_eq!(
        evaluate_saga_under_blood_moon(true, true, true),
        SagaBloodMoonVerdict::SacrificedZeroFinalChapter
    );
    "saga:blood_moon_sac".to_owned()
}

fn u57_urzas_saga_survives_without_blood_moon() -> String {
    assert_eq!(
        evaluate_saga_under_blood_moon(true, true, false),
        SagaBloodMoonVerdict::RemainsOnBattlefield
    );
    "saga:no_moon".to_owned()
}

fn u58_non_land_saga_survives_blood_moon() -> String {
    assert_eq!(
        evaluate_saga_under_blood_moon(false, false, true),
        SagaBloodMoonVerdict::RemainsOnBattlefield
    );
    "saga:enchant_ok".to_owned()
}

fn u59_basic_land_saga_survives_blood_moon() -> String {
    assert_eq!(
        evaluate_saga_under_blood_moon(true, false, true),
        SagaBloodMoonVerdict::RemainsOnBattlefield
    );
    "saga:basic_ok".to_owned()
}

fn u60_combat_redirect_partial_to_pw() -> String {
    assert_eq!(
        redirect_combat_damage_to_pw(7, 4, true),
        CombatRedirectOutcome::RedirectedToPlaneswalker {
            pw_damage: 4,
            player_damage: 3
        }
    );
    "redir_pw:4_3".to_owned()
}

fn u61_combat_redirect_capped_at_damage() -> String {
    assert_eq!(
        redirect_combat_damage_to_pw(3, 10, true),
        CombatRedirectOutcome::RedirectedToPlaneswalker {
            pw_damage: 3,
            player_damage: 0
        }
    );
    "redir_pw:capped".to_owned()
}

fn u62_combat_redirect_no_pw_hits_player() -> String {
    assert_eq!(
        redirect_combat_damage_to_pw(5, 5, false),
        CombatRedirectOutcome::DealtToPlayer { player_damage: 5 }
    );
    "redir_pw:no_pw".to_owned()
}

fn u63_combat_redirect_zero_amount_hits_player() -> String {
    assert_eq!(
        redirect_combat_damage_to_pw(6, 0, true),
        CombatRedirectOutcome::DealtToPlayer { player_damage: 6 }
    );
    "redir_pw:zero_amt".to_owned()
}

fn u64_combat_redirect_zero_damage_is_zero() -> String {
    assert_eq!(
        redirect_combat_damage_to_pw(0, 5, true),
        CombatRedirectOutcome::DealtToPlayer { player_damage: 0 }
    );
    "redir_pw:zero_dmg".to_owned()
}

#[test]
fn wave_u_64_scenarios_deterministic_parity() {
    let scenarios: [(&str, ScenarioFn); 64] = [
        (
            "u01_targetless_spell_resolves_normally",
            u01_targetless_spell_resolves_normally,
        ),
        (
            "u02_all_targets_legal_resolves_all",
            u02_all_targets_legal_resolves_all,
        ),
        (
            "u03_one_target_illegal_resolves_partially",
            u03_one_target_illegal_resolves_partially,
        ),
        (
            "u04_all_targets_illegal_fizzles",
            u04_all_targets_illegal_fizzles,
        ),
        (
            "u05_single_target_illegal_fizzles",
            u05_single_target_illegal_fizzles,
        ),
        (
            "u06_three_targets_one_survives_resolves_partially",
            u06_three_targets_one_survives_resolves_partially,
        ),
        (
            "u07_redirect_single_legal_target_succeeds",
            u07_redirect_single_legal_target_succeeds,
        ),
        (
            "u08_redirect_rejects_multi_target_spell",
            u08_redirect_rejects_multi_target_spell,
        ),
        (
            "u09_redirect_rejects_zero_target_spell",
            u09_redirect_rejects_zero_target_spell,
        ),
        (
            "u10_redirect_rejects_same_target",
            u10_redirect_rejects_same_target,
        ),
        (
            "u11_redirect_rejects_illegal_target",
            u11_redirect_rejects_illegal_target,
        ),
        ("u12_modal_all_modes_legal", u12_modal_all_modes_legal),
        (
            "u13_modal_filters_out_illegal_mode",
            u13_modal_filters_out_illegal_mode,
        ),
        (
            "u14_modal_no_legal_modes_is_illegal",
            u14_modal_no_legal_modes_is_illegal,
        ),
        (
            "u15_modal_insufficient_modes_rejected",
            u15_modal_insufficient_modes_rejected,
        ),
        (
            "u16_modal_zero_required_always_legal",
            u16_modal_zero_required_always_legal,
        ),
        ("u17_layer6_grant_keyword", u17_layer6_grant_keyword),
        (
            "u18_layer6_remove_all_then_grant_by_timestamp",
            u18_layer6_remove_all_then_grant_by_timestamp,
        ),
        (
            "u19_layer6_dependency_applies_remove_all_before_grant",
            u19_layer6_dependency_applies_remove_all_before_grant,
        ),
        (
            "u20_layer6_remove_single_keyword",
            u20_layer6_remove_single_keyword,
        ),
        ("u21_layer7a_cda_sets_pt", u21_layer7a_cda_sets_pt),
        ("u22_layer7b_overrides_7a_cda", u22_layer7b_overrides_7a_cda),
        (
            "u23_layer7c_modify_applies_after_7b",
            u23_layer7c_modify_applies_after_7b,
        ),
        (
            "u24_layer7d_switch_applies_after_7c",
            u24_layer7d_switch_applies_after_7c,
        ),
        (
            "u25_double_switch_restores_pt",
            u25_double_switch_restores_pt,
        ),
        (
            "u26_layer7c_counters_net_positive",
            u26_layer7c_counters_net_positive,
        ),
        (
            "u27_layer7c_counters_net_negative",
            u27_layer7c_counters_net_negative,
        ),
        (
            "u28_layer7c_counters_then_7d_switch",
            u28_layer7c_counters_then_7d_switch,
        ),
        (
            "u29_two_7b_effects_timestamp_wins",
            u29_two_7b_effects_timestamp_wins,
        ),
        (
            "u30_multiple_7c_modify_effects_sum",
            u30_multiple_7c_modify_effects_sum,
        ),
        ("u31_full_l6_l7abcd_pipeline", u31_full_l6_l7abcd_pipeline),
        (
            "u32_empty_effects_preserves_base",
            u32_empty_effects_preserves_base,
        ),
        ("u33_debt_damage_prevented", u33_debt_damage_prevented),
        (
            "u34_debt_enchant_or_equip_detached",
            u34_debt_enchant_or_equip_detached,
        ),
        ("u35_debt_block_illegal", u35_debt_block_illegal),
        ("u36_debt_target_illegal", u36_debt_target_illegal),
        (
            "u37_debt_unprotected_allows_all",
            u37_debt_unprotected_allows_all,
        ),
        (
            "u38_hexproof_blocks_opponent_not_controller",
            u38_hexproof_blocks_opponent_not_controller,
        ),
        (
            "u39_hexproof_from_color_matches_color",
            u39_hexproof_from_color_matches_color,
        ),
        ("u40_hexproof_from_card_type", u40_hexproof_from_card_type),
        (
            "u41_shroud_blocks_even_controller",
            u41_shroud_blocks_even_controller,
        ),
        ("u42_ward_paid_resolves", u42_ward_paid_resolves),
        (
            "u43_ward_unpaid_counters_spell",
            u43_ward_unpaid_counters_spell,
        ),
        (
            "u44_ward_bypassed_by_uncounterable",
            u44_ward_bypassed_by_uncounterable,
        ),
        (
            "u45_indestructible_survives_destroy_and_lethal",
            u45_indestructible_survives_destroy_and_lethal,
        ),
        (
            "u46_indestructible_loses_to_exile_sacrifice_and_minus_zero",
            u46_indestructible_loses_to_exile_sacrifice_and_minus_zero,
        ),
        (
            "u47_non_indestructible_dies_to_destroy_and_lethal",
            u47_non_indestructible_dies_to_destroy_and_lethal,
        ),
        (
            "u48_ward_paid_on_uncounterable_still_paid",
            u48_ward_paid_on_uncounterable_still_paid,
        ),
        (
            "u49_pw_plus_ability_adds_loyalty",
            u49_pw_plus_ability_adds_loyalty,
        ),
        (
            "u50_pw_zero_ability_keeps_loyalty",
            u50_pw_zero_ability_keeps_loyalty,
        ),
        (
            "u51_pw_minus_ability_subtracts_exact_to_zero",
            u51_pw_minus_ability_subtracts_exact_to_zero,
        ),
        (
            "u52_pw_minus_insufficient_rejected",
            u52_pw_minus_insufficient_rejected,
        ),
        (
            "u53_pw_second_activation_blocked_without_chain_veil",
            u53_pw_second_activation_blocked_without_chain_veil,
        ),
        (
            "u54_pw_chain_veil_allows_second_activation",
            u54_pw_chain_veil_allows_second_activation,
        ),
        (
            "u55_emblem_survives_board_wipe",
            u55_emblem_survives_board_wipe,
        ),
        (
            "u56_urzas_saga_sacrificed_under_blood_moon",
            u56_urzas_saga_sacrificed_under_blood_moon,
        ),
        (
            "u57_urzas_saga_survives_without_blood_moon",
            u57_urzas_saga_survives_without_blood_moon,
        ),
        (
            "u58_non_land_saga_survives_blood_moon",
            u58_non_land_saga_survives_blood_moon,
        ),
        (
            "u59_basic_land_saga_survives_blood_moon",
            u59_basic_land_saga_survives_blood_moon,
        ),
        (
            "u60_combat_redirect_partial_to_pw",
            u60_combat_redirect_partial_to_pw,
        ),
        (
            "u61_combat_redirect_capped_at_damage",
            u61_combat_redirect_capped_at_damage,
        ),
        (
            "u62_combat_redirect_no_pw_hits_player",
            u62_combat_redirect_no_pw_hits_player,
        ),
        (
            "u63_combat_redirect_zero_amount_hits_player",
            u63_combat_redirect_zero_amount_hits_player,
        ),
        (
            "u64_combat_redirect_zero_damage_is_zero",
            u64_combat_redirect_zero_damage_is_zero,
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
    println!("G176_2_STATS total=64 passed={passed} failed=0 digest={hash:016x}");
}

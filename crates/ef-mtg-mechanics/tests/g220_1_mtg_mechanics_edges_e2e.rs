#![forbid(unsafe_code)]

//! Wave G220.1 clean-room CR edge-case E2E suite covering all modules of `ef-mtg-mechanics`:
//! - `alt_costs.rs` (Kicker CR 702.33, Flashback CR 702.34, Escape CR 702.138,
//!   Foretell CR 702.143, Adventure CR 715).
//! - `attachments.rs` (CR 301.5c self-equip rejection, CR 702.6a timing/control,
//!   CR 704.5m/n/p SBAs, host departure).
//! - `battles.rs` (CR 310, CR 704.5v).
//! - `dfcs.rs` (CR 712, CR 712.14a).
//! - `legend_rule.rs` (CR 704.5j).
//! - `legend_saga_dfc_layer_guards.rs` (CR 613 layers/sublayers, uniqueness, Kani-backed guards).
//! - `planeswalkers.rs` (CR 306.5-306.9, CR 606.6, CR 704.5i).
//! - `sagas.rs` (CR 714, CR 704.5s).

use ef_mtg_mechanics::{
    AdventureCardState, AltCostKind, AttachmentKind, AttachmentSbaAction, AttachmentState,
    BattleSbaAction, BattleState, CastDestination, Cr613Layer, Cr613LayerStamp, DfcKind,
    DoubleFacedCardState, FaceKind, HostKind, HostSnapshot, LayerGuardError, LegendRuleViolation,
    LegendaryPermanent, LoyaltyAbility, MechanicError, PlaneswalkerSbaAction, PlaneswalkerState,
    SagaChapter, SagaSbaAction, SagaState, SorceryTimingContext, activate_loyalty_ability,
    advance_saga_lore, advance_saga_on_etb, advance_saga_on_precombat_main,
    apply_damage_to_planeswalker, apply_dfc_flips_pure, audit_legend_resolution_uniqueness,
    cast_adventure_half, cast_creature_from_adventure, cast_foretold, cast_with_escape,
    cast_with_flashback, check_attachment_sba, check_battle_sba, check_planeswalker_sba,
    check_saga_sba, deal_damage_to_battle, detach_on_host_departure, detect_legend_rule_violations,
    evaluate_saga_guard, firefly_sam_transforming_dfc, flashback_leave_stack_destination,
    flip_tdfc_preserving_identity, foretell_from_hand, legend_group_survivor_count,
    mark_saga_stack_clear, normalize_cr613_sublayer, pay_kicker_cost, reset_loyalty_activation,
    resolve_all_legend_violations_unique, resolve_legend_rule_choice, run_mechanics_parity_suite,
    saga_chapter_step_pure, select_mdfc_cast_face, sort_cr613_stamps, toggle_face_u8,
    transform_dfc, validate_cr613_layer_and_sublayer, validate_equip_activation,
    verify_cr613_monotonic,
};
use ef_mtg_rules::{
    CardDefId, Color, ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId, Phase, PlayerId, ZoneKind,
};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv1a_hash_str(mut hash: u64, text: &str) -> u64 {
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash ^= u64::from(b'|');
    hash.wrapping_mul(FNV_PRIME)
}

fn main_timing(player: PlayerId) -> SorceryTimingContext {
    SorceryTimingContext::new(player, Phase::PrecombatMain, true)
}

fn pool_generic(n: u32) -> ManaPool {
    let mut p = ManaPool::new();
    p.add(ManaUnit::Colorless, n);
    p
}

fn s01_parity_suite_all_pass() -> String {
    let rep = run_mechanics_parity_suite();
    assert!(rep.all_passed);
    assert_eq!(rep.total, 7);
    assert_eq!(rep.passed, 7);
    "s01:parity_suite_ok".to_owned()
}

fn s02_equip_rejects_self_attachment_cr301_5c() -> String {
    let p1 = PlayerId(1);
    let eq_id = ObjectId(100);
    let eq = AttachmentState {
        object_id: eq_id,
        kind: AttachmentKind::Equipment,
        controller: p1,
        attached_to: None,
        equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(1)])),
    };
    let self_host = HostSnapshot {
        object_id: eq_id,
        controller: p1,
        kind: HostKind::Creature,
        legal_for_aura: true,
    };
    let err = validate_equip_activation(&eq, p1, &self_host, main_timing(p1), &pool_generic(3))
        .expect_err("self-equip must fail per CR 301.5c");
    assert!(matches!(
        err,
        MechanicError::InvalidEquipTarget {
            attachment_id,
            target_id,
            ..
        } if attachment_id == eq_id && target_id == eq_id
    ));
    "s02:equip_self_rejected_cr301_5c".to_owned()
}

fn s03_equip_rejects_non_equipment_and_wrong_controller() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let host = HostSnapshot {
        object_id: ObjectId(2),
        controller: p1,
        kind: HostKind::Creature,
        legal_for_aura: true,
    };
    let aura = AttachmentState {
        object_id: ObjectId(1),
        kind: AttachmentKind::Aura,
        controller: p1,
        attached_to: None,
        equip_cost: None,
    };
    assert!(matches!(
        validate_equip_activation(&aura, p1, &host, main_timing(p1), &pool_generic(2)),
        Err(MechanicError::NotEquipment { .. })
    ));
    let eq = AttachmentState {
        kind: AttachmentKind::Equipment,
        equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(1)])),
        ..aura
    };
    assert!(matches!(
        validate_equip_activation(&eq, p2, &host, main_timing(p2), &pool_generic(2)),
        Err(MechanicError::NotController { .. })
    ));
    "s03:equip_kind_ctrl".to_owned()
}

fn s04_equip_rejects_timing_opponent_host_and_missing_cost() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let eq = AttachmentState {
        object_id: ObjectId(1),
        kind: AttachmentKind::Equipment,
        controller: p1,
        attached_to: None,
        equip_cost: None,
    };
    let host = HostSnapshot {
        object_id: ObjectId(2),
        controller: p1,
        kind: HostKind::Creature,
        legal_for_aura: true,
    };
    let not_main = SorceryTimingContext::new(
        p1,
        Phase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers),
        true,
    );
    assert!(matches!(
        validate_equip_activation(&eq, p1, &host, not_main, &pool_generic(2)),
        Err(MechanicError::NotSorcerySpeed { .. })
    ));
    let opp_host = HostSnapshot {
        controller: p2,
        ..host
    };
    assert!(matches!(
        validate_equip_activation(&eq, p1, &opp_host, main_timing(p1), &pool_generic(2)),
        Err(MechanicError::InvalidEquipTarget { .. })
    ));
    assert!(matches!(
        validate_equip_activation(&eq, p1, &host, main_timing(p1), &pool_generic(2)),
        Err(MechanicError::MissingEquipCost { .. })
    ));
    "s04:equip_timing_cost".to_owned()
}

fn s05_equip_valid_deducts_mana_without_mutating_input() -> String {
    let p1 = PlayerId(1);
    let eq = AttachmentState {
        object_id: ObjectId(1),
        kind: AttachmentKind::Equipment,
        controller: p1,
        attached_to: None,
        equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(2)])),
    };
    let host = HostSnapshot {
        object_id: ObjectId(2),
        controller: p1,
        kind: HostKind::Creature,
        legal_for_aura: true,
    };
    let input = pool_generic(3);
    let out = validate_equip_activation(&eq, p1, &host, main_timing(p1), &input).expect("ok");
    assert_eq!(input.total(), 3);
    assert_eq!(out.total(), 1);
    "s05:equip_atomic_mana".to_owned()
}

fn s06_attachment_sbas_aura_equipment_fortification() -> String {
    let p1 = PlayerId(1);
    let mut atts = vec![
        AttachmentState {
            object_id: ObjectId(1),
            kind: AttachmentKind::Aura,
            controller: p1,
            attached_to: Some(ObjectId(10)),
            equip_cost: None,
        },
        AttachmentState {
            object_id: ObjectId(2),
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: Some(ObjectId(11)),
            equip_cost: None,
        },
        AttachmentState {
            object_id: ObjectId(3),
            kind: AttachmentKind::Fortification,
            controller: p1,
            attached_to: Some(ObjectId(10)),
            equip_cost: None,
        },
        AttachmentState {
            object_id: ObjectId(4),
            kind: AttachmentKind::Fortification,
            controller: p1,
            attached_to: Some(ObjectId(11)),
            equip_cost: None,
        },
    ];
    let hosts = [
        HostSnapshot {
            object_id: ObjectId(10),
            controller: p1,
            kind: HostKind::Creature,
            legal_for_aura: false,
        },
        HostSnapshot {
            object_id: ObjectId(11),
            controller: p1,
            kind: HostKind::Land,
            legal_for_aura: true,
        },
    ];
    let sbas = check_attachment_sba(&atts, &hosts);
    assert_eq!(sbas.len(), 3);
    assert!(matches!(
        sbas[0],
        AttachmentSbaAction::PutAuraIntoGraveyard {
            object_id: ObjectId(1),
            ..
        }
    ));
    assert!(matches!(
        sbas[1],
        AttachmentSbaAction::UnattachEquipment {
            object_id: ObjectId(2),
            ..
        }
    ));
    assert!(matches!(
        sbas[2],
        AttachmentSbaAction::UnattachFortification {
            object_id: ObjectId(3),
            ..
        }
    ));
    let detached = detach_on_host_departure(&mut atts, ObjectId(11));
    assert_eq!(detached, vec![ObjectId(2), ObjectId(4)]);
    "s06:attachment_sbas".to_owned()
}

fn s07_planeswalker_loyalty_plus_zero_minus_and_once_per_turn() -> String {
    let p1 = PlayerId(1);
    let mut pw = PlaneswalkerState {
        object_id: ObjectId(1),
        controller: p1,
        loyalty: 3,
        activated_this_turn: false,
        abilities: vec![
            LoyaltyAbility {
                ability_index: 0,
                delta: 1,
                effect_label: "up".to_owned(),
            },
            LoyaltyAbility {
                ability_index: 1,
                delta: 0,
                effect_label: "zero".to_owned(),
            },
            LoyaltyAbility {
                ability_index: 2,
                delta: -5,
                effect_label: "ult".to_owned(),
            },
        ],
    };
    assert!(matches!(
        activate_loyalty_ability(&mut pw, p1, 2, main_timing(p1)),
        Err(MechanicError::InsufficientLoyalty {
            required: 5,
            available: 3,
            ..
        })
    ));
    let out = activate_loyalty_ability(&mut pw, p1, 0, main_timing(p1)).expect("plus ok");
    assert_eq!(out.new_loyalty, 4);
    assert!(matches!(
        activate_loyalty_ability(&mut pw, p1, 1, main_timing(p1)),
        Err(MechanicError::LoyaltyAlreadyActivated { .. })
    ));
    reset_loyalty_activation(&mut pw);
    let out2 = activate_loyalty_ability(&mut pw, p1, 1, main_timing(p1)).expect("zero ok");
    assert_eq!(out2.new_loyalty, 4);
    "s07:pw_loyalty".to_owned()
}

fn s08_planeswalker_damage_sba_and_overflow() -> String {
    let p1 = PlayerId(1);
    let mut pw = PlaneswalkerState {
        object_id: ObjectId(1),
        controller: p1,
        loyalty: u32::MAX,
        activated_this_turn: false,
        abilities: vec![LoyaltyAbility {
            ability_index: 0,
            delta: 1,
            effect_label: "boom".to_owned(),
        }],
    };
    assert!(matches!(
        activate_loyalty_ability(&mut pw, p1, 0, main_timing(p1)),
        Err(MechanicError::LoyaltyOverflow { .. })
    ));
    pw.loyalty = 3;
    assert_eq!(apply_damage_to_planeswalker(&mut pw, 10), 0);
    assert!(matches!(
        check_planeswalker_sba(&[pw]).as_slice(),
        [PlaneswalkerSbaAction::PutIntoGraveyard {
            object_id: ObjectId(1),
            ..
        }]
    ));
    "s08:pw_overflow_sba".to_owned()
}

fn s09_saga_etb_precombat_jump_and_stack_guard() -> String {
    let p1 = PlayerId(1);
    let mut saga = SagaState {
        object_id: ObjectId(1),
        controller: p1,
        lore_counters: 0,
        chapters: vec![
            SagaChapter {
                chapter: 1,
                effect_label: "c1".to_owned(),
            },
            SagaChapter {
                chapter: 2,
                effect_label: "c2".to_owned(),
            },
            SagaChapter {
                chapter: 3,
                effect_label: "c3".to_owned(),
            },
        ],
        source_on_stack: false,
    };
    assert_eq!(advance_saga_on_etb(&mut saga).len(), 1);
    assert!(advance_saga_on_precombat_main(&mut saga, Phase::PostcombatMain).is_empty());
    let jumped = advance_saga_lore(&mut saga, 2);
    assert_eq!(jumped.len(), 2);
    assert_eq!((jumped[0].chapter, jumped[1].chapter), (2, 3));
    assert!(check_saga_sba(std::slice::from_ref(&saga)).is_empty());
    mark_saga_stack_clear(&mut saga);
    assert!(matches!(
        check_saga_sba(&[saga]).as_slice(),
        [SagaSbaAction::Sacrifice { max_chapter: 3, .. }]
    ));
    "s09:saga_progression".to_owned()
}

fn s10_saga_zero_chapters_and_zero_lore_add() -> String {
    let mut empty = SagaState {
        object_id: ObjectId(9),
        controller: PlayerId(1),
        lore_counters: 0,
        chapters: vec![],
        source_on_stack: false,
    };
    assert!(advance_saga_lore(&mut empty, 0).is_empty());
    assert!(check_saga_sba(std::slice::from_ref(&empty)).is_empty());
    let g = evaluate_saga_guard(&empty);
    assert!(!g.should_sacrifice && g.final_chapter == 0);
    "s10:saga_empty".to_owned()
}

fn s11_battle_damage_saturation_and_defeat_sba() -> String {
    let mut b = BattleState {
        object_id: ObjectId(1),
        owner: PlayerId(1),
        controller: PlayerId(1),
        protector: PlayerId(2),
        defense: 4,
        transformed_back_face: CardDefId::new("back"),
    };
    assert_eq!(deal_damage_to_battle(&mut b, 2), 2);
    assert!(check_battle_sba(std::slice::from_ref(&b)).is_empty());
    assert_eq!(deal_damage_to_battle(&mut b, 99), 0);
    assert!(matches!(
        check_battle_sba(&[b]).as_slice(),
        [BattleSbaAction::DefeatAndCastTransformed {
            owner: PlayerId(1),
            protector: PlayerId(2),
            ..
        }]
    ));
    "s11:battle_sba".to_owned()
}

fn s12_dfc_tdfc_flip_and_mdfc_rejection() -> String {
    let mut tdfc = firefly_sam_transforming_dfc(ObjectId(5));
    let a1 = flip_tdfc_preserving_identity(&mut tdfc).expect("flip 1");
    assert!(a1.identity_preserved && a1.alternated && a1.face_after == FaceKind::Back);
    let a2 = flip_tdfc_preserving_identity(&mut tdfc).expect("flip 2");
    assert!(a2.identity_preserved && a2.alternated && a2.face_after == FaceKind::Front);
    assert!(matches!(
        select_mdfc_cast_face(&mut tdfc, FaceKind::Back),
        Err(MechanicError::NotModalDfc { .. })
    ));

    let mut mdfc = DoubleFacedCardState {
        object_id: ObjectId(6),
        kind: DfcKind::ModalDfc,
        active_face: FaceKind::Front,
        front_def_id: CardDefId::new("mf"),
        back_def_id: CardDefId::new("mb"),
    };
    assert!(matches!(
        transform_dfc(&mut mdfc),
        Err(MechanicError::CannotTransformModalDfc { .. })
    ));
    assert_eq!(
        select_mdfc_cast_face(&mut mdfc, FaceKind::Back)
            .unwrap()
            .as_str(),
        "mb"
    );
    "s12:dfc_tdfc_mdfc".to_owned()
}

fn s13_legend_rule_grouping_and_unique_resolution() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let perms = vec![
        LegendaryPermanent {
            object_id: ObjectId(1),
            controller: p1,
            owner: p1,
            name: "L".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(2),
            controller: p1,
            owner: p1,
            name: "L".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(3),
            controller: p1,
            owner: p1,
            name: "L".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(4),
            controller: p2,
            owner: p2,
            name: "L".to_owned(),
        },
    ];
    let v = detect_legend_rule_violations(&perms);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].permanents.len(), 3);
    assert!(matches!(
        resolve_all_legend_violations_unique(&perms, &[]),
        Err(LayerGuardError::LegendMissingChoice { .. })
    ));
    let res = resolve_all_legend_violations_unique(&perms, &[(p1, "L", ObjectId(2))]).unwrap();
    assert_eq!(res[0].kept, ObjectId(2));
    assert_eq!(res[0].put_into_graveyard, vec![ObjectId(1), ObjectId(3)]);
    "s13:legend_rule_unique".to_owned()
}

fn s14_legend_rule_error_guards() -> String {
    let empty = LegendRuleViolation {
        controller: PlayerId(1),
        name: "X".to_owned(),
        permanents: vec![],
    };
    assert!(matches!(
        resolve_legend_rule_choice(&empty, ObjectId(1)),
        Err(MechanicError::EmptyLegendRuleViolation { .. })
    ));
    let dup = LegendRuleViolation {
        controller: PlayerId(1),
        name: "X".to_owned(),
        permanents: vec![ObjectId(1), ObjectId(1)],
    };
    assert!(matches!(
        resolve_legend_rule_choice(&dup, ObjectId(1)),
        Err(MechanicError::InvalidLegendRuleKeep { .. })
    ));
    let out = legend_group_survivor_count(4, 2);
    assert!(out.valid && out.kept_count == 1 && out.binned_count == 3);
    assert!(!legend_group_survivor_count(4, 4).valid);
    "s14:legend_guards".to_owned()
}

fn s15_legend_audit_rejects_mismatch_and_dup_bin() -> String {
    let v = LegendRuleViolation {
        controller: PlayerId(1),
        name: "A".to_owned(),
        permanents: vec![ObjectId(1), ObjectId(2)],
    };
    let mut bad = resolve_legend_rule_choice(&v, ObjectId(1)).unwrap();
    bad.put_into_graveyard.push(ObjectId(2));
    assert!(matches!(
        audit_legend_resolution_uniqueness(&v, &bad),
        Err(LayerGuardError::LegendDuplicateObjectId {
            object_id: ObjectId(2)
        })
    ));
    "s15:legend_audit_dup".to_owned()
}

fn s16_cr613_layer_validation_and_monotonic_sort() -> String {
    assert!(matches!(
        validate_cr613_layer_and_sublayer(0, 0),
        Err(LayerGuardError::InvalidCr613Layer { layer: 0 })
    ));
    assert!(matches!(
        validate_cr613_layer_and_sublayer(4, 1),
        Err(LayerGuardError::InvalidCr613Sublayer {
            layer: 4,
            sublayer: 1
        })
    ));
    assert!(matches!(
        validate_cr613_layer_and_sublayer(7, 5),
        Err(LayerGuardError::InvalidCr613Sublayer {
            layer: 7,
            sublayer: 5
        })
    ));
    assert_eq!(normalize_cr613_sublayer(Cr613Layer::Type, 3), 0);
    assert_eq!(normalize_cr613_sublayer(Cr613Layer::PowerToughness, 9), 4);
    let mut stamps = [
        Cr613LayerStamp {
            layer: Cr613Layer::PowerToughness,
            sublayer: 3,
            dependency_depth: 0,
            timestamp: 1,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::Copy,
            sublayer: 0,
            dependency_depth: 0,
            timestamp: 9,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::PowerToughness,
            sublayer: 1,
            dependency_depth: 0,
            timestamp: 5,
        },
    ];
    assert!(!verify_cr613_monotonic(&stamps));
    sort_cr613_stamps(&mut stamps);
    assert!(verify_cr613_monotonic(&stamps));
    "s16:cr613_monotonic".to_owned()
}

fn s17_pure_saga_and_dfc_flip_helpers() -> String {
    let step = saga_chapter_step_pure(1, 2, 3, true);
    assert_eq!((step.new_lore, step.triggered_chapter_count), (3, 2));
    assert!(step.blocked_by_stack && !step.should_sacrifice);
    assert_eq!(toggle_face_u8(0), 1);
    assert_eq!(toggle_face_u8(1), 0);
    assert_eq!(apply_dfc_flips_pure(42, 0, 3), (42, 1));
    assert_eq!(apply_dfc_flips_pure(42, 0, 4), (42, 0));
    "s17:pure_saga_dfc".to_owned()
}

fn s18_kicker_combines_costs_and_checks_variant() -> String {
    let base = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Green),
    ]);
    let kicker = AltCostKind::Kicker(ManaCost::new(vec![ManaSymbol::Generic(2)]));
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Green), 1);
    pool.add(ManaUnit::Colorless, 3);
    let rem = pay_kicker_cost(ObjectId(1), &base, &kicker, &pool).expect("kicker ok");
    assert_eq!(rem.total(), 0);
    let wrong = AltCostKind::Flashback(ManaCost::new(vec![ManaSymbol::Generic(1)]));
    assert!(matches!(
        pay_kicker_cost(ObjectId(1), &base, &wrong, &pool),
        Err(MechanicError::InvalidAltCostKind { .. })
    ));
    "s18:kicker".to_owned()
}

fn s19_flashback_exiles_and_requires_graveyard() -> String {
    assert_eq!(flashback_leave_stack_destination(), CastDestination::Exile);
    let fb = AltCostKind::Flashback(ManaCost::new(vec![ManaSymbol::Generic(2)]));
    assert!(matches!(
        cast_with_flashback(ObjectId(1), ZoneKind::Hand, &fb, &pool_generic(3)),
        Err(MechanicError::InvalidZoneForAltCast { .. })
    ));
    let out = cast_with_flashback(ObjectId(1), ZoneKind::Graveyard, &fb, &pool_generic(3)).unwrap();
    assert_eq!(out.destination, CastDestination::Exile);
    assert_eq!(out.remaining_mana.total(), 1);
    "s19:flashback".to_owned()
}

fn s20_escape_dedups_and_excludes_self() -> String {
    let esc = AltCostKind::Escape {
        cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
        exile_count: 2,
    };
    assert!(matches!(
        cast_with_escape(
            ObjectId(1),
            ZoneKind::Graveyard,
            &esc,
            &[ObjectId(1), ObjectId(2), ObjectId(2)],
            CastDestination::Battlefield,
            &pool_generic(3)
        ),
        Err(MechanicError::InsufficientGraveyardCards {
            required: 2,
            available: 1
        })
    ));
    let out = cast_with_escape(
        ObjectId(1),
        ZoneKind::Graveyard,
        &esc,
        &[ObjectId(1), ObjectId(2), ObjectId(2), ObjectId(3)],
        CastDestination::Battlefield,
        &pool_generic(3),
    )
    .expect("escape ok");
    assert_eq!(out.exiled_graveyard_cards, vec![ObjectId(2), ObjectId(3)]);
    "s20:escape".to_owned()
}

fn s21_foretell_same_turn_blocked_and_next_turn_ok() -> String {
    let ft = AltCostKind::Foretell {
        foretell_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
        cast_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
    };
    assert!(matches!(
        foretell_from_hand(
            ObjectId(1),
            PlayerId(1),
            ZoneKind::Graveyard,
            1,
            &ft,
            &pool_generic(5)
        ),
        Err(MechanicError::InvalidZoneForAltCast { .. })
    ));
    let (state, rem) = foretell_from_hand(
        ObjectId(1),
        PlayerId(1),
        ZoneKind::Hand,
        2,
        &ft,
        &pool_generic(5),
    )
    .expect("foretell ok");
    assert!(state.face_down && rem.total() == 3);
    assert!(matches!(
        cast_foretold(&state, 2, CastDestination::Graveyard, &rem),
        Err(MechanicError::ForetellSameTurnBlocked {
            foretold_turn: 2,
            current_turn: 2,
            ..
        })
    ));
    let cast = cast_foretold(&state, 3, CastDestination::Graveyard, &rem).expect("cast ok");
    assert_eq!(cast.remaining_mana.total(), 2);
    "s21:foretell".to_owned()
}

fn s22_adventure_roundtrip_and_state_guards() -> String {
    let mut adv = AdventureCardState {
        object_id: ObjectId(1),
        controller: PlayerId(1),
        on_adventure: false,
        adventure_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        creature_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
    };
    assert!(matches!(
        cast_creature_from_adventure(&mut adv, &pool_generic(5)),
        Err(MechanicError::NotOnAdventure { .. })
    ));
    let half = cast_adventure_half(&mut adv, ZoneKind::Hand, &pool_generic(5)).expect("half ok");
    assert_eq!(half.destination, CastDestination::Exile);
    assert!(matches!(
        cast_adventure_half(&mut adv, ZoneKind::Hand, &half.remaining_mana),
        Err(MechanicError::AlreadyOnAdventure { .. })
    ));
    let creat = cast_creature_from_adventure(&mut adv, &half.remaining_mana).expect("creat ok");
    assert_eq!(creat.destination, CastDestination::Battlefield);
    assert_eq!(creat.remaining_mana.total(), 2);
    assert!(!adv.on_adventure);
    "s22:adventure".to_owned()
}

fn s23_sorcery_timing_rejects_nonempty_stack_and_wrong_player() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let busy = SorceryTimingContext::new(p1, Phase::PrecombatMain, false);
    assert!(!busy.is_sorcery_speed_for(p1));
    let main = SorceryTimingContext::new(p1, Phase::PostcombatMain, true);
    assert!(main.is_sorcery_speed_for(p1));
    assert!(!main.is_sorcery_speed_for(p2));
    "s23:sorcery_timing".to_owned()
}

fn s24_planeswalker_invalid_index_and_controller() -> String {
    let p1 = PlayerId(1);
    let mut pw = PlaneswalkerState {
        object_id: ObjectId(1),
        controller: p1,
        loyalty: 3,
        activated_this_turn: false,
        abilities: vec![],
    };
    assert!(matches!(
        activate_loyalty_ability(&mut pw, PlayerId(2), 0, main_timing(PlayerId(2))),
        Err(MechanicError::NotController { .. })
    ));
    assert!(matches!(
        activate_loyalty_ability(&mut pw, p1, 0, main_timing(p1)),
        Err(MechanicError::InvalidAbilityIndex { .. })
    ));
    "s24:pw_errors".to_owned()
}

fn s25_attachment_unattached_equipment_stays_quiet() -> String {
    let eq = AttachmentState {
        object_id: ObjectId(1),
        kind: AttachmentKind::Equipment,
        controller: PlayerId(1),
        attached_to: None,
        equip_cost: None,
    };
    let fort = AttachmentState {
        kind: AttachmentKind::Fortification,
        object_id: ObjectId(2),
        ..eq.clone()
    };
    let aura = AttachmentState {
        kind: AttachmentKind::Aura,
        object_id: ObjectId(3),
        ..eq.clone()
    };
    let sbas = check_attachment_sba(&[eq, fort, aura], &[]);
    assert_eq!(sbas.len(), 1);
    assert!(matches!(
        sbas[0],
        AttachmentSbaAction::PutAuraIntoGraveyard {
            object_id: ObjectId(3),
            ..
        }
    ));
    "s25:unattached_sba".to_owned()
}

fn s26_equip_noncreature_target_rejected() -> String {
    let p1 = PlayerId(1);
    let eq = AttachmentState {
        object_id: ObjectId(1),
        kind: AttachmentKind::Equipment,
        controller: p1,
        attached_to: None,
        equip_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(1)])),
    };
    let land = HostSnapshot {
        object_id: ObjectId(2),
        controller: p1,
        kind: HostKind::Land,
        legal_for_aura: true,
    };
    assert!(matches!(
        validate_equip_activation(&eq, p1, &land, main_timing(p1), &pool_generic(2)),
        Err(MechanicError::InvalidEquipTarget { .. })
    ));
    "s26:equip_land_rejected".to_owned()
}

fn s27_foretell_non_facedown_rejected() -> String {
    let mut state = ef_mtg_mechanics::ForetoldCardState {
        object_id: ObjectId(1),
        controller: PlayerId(1),
        foretold_turn: 1,
        cast_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        face_down: false,
    };
    assert!(matches!(
        cast_foretold(&state, 2, CastDestination::Graveyard, &pool_generic(2)),
        Err(MechanicError::InvalidAltCostKind { .. })
    ));
    state.face_down = true;
    assert!(cast_foretold(&state, 2, CastDestination::Graveyard, &pool_generic(2)).is_ok());
    "s27:foretell_facedown_guard".to_owned()
}

fn s28_escape_wrong_zone_and_wrong_kind() -> String {
    let esc = AltCostKind::Escape {
        cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        exile_count: 1,
    };
    assert!(matches!(
        cast_with_escape(
            ObjectId(1),
            ZoneKind::Hand,
            &esc,
            &[ObjectId(2)],
            CastDestination::Battlefield,
            &pool_generic(2)
        ),
        Err(MechanicError::InvalidZoneForAltCast { .. })
    ));
    let fb = AltCostKind::Flashback(ManaCost::new(vec![ManaSymbol::Generic(1)]));
    assert!(matches!(
        cast_with_escape(
            ObjectId(1),
            ZoneKind::Graveyard,
            &fb,
            &[ObjectId(2)],
            CastDestination::Battlefield,
            &pool_generic(2)
        ),
        Err(MechanicError::InvalidAltCostKind { .. })
    ));
    "s28:escape_guards".to_owned()
}

fn s29_adventure_wrong_zone_rejected() -> String {
    let mut adv = AdventureCardState {
        object_id: ObjectId(1),
        controller: PlayerId(1),
        on_adventure: false,
        adventure_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        creature_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
    };
    assert!(matches!(
        cast_adventure_half(&mut adv, ZoneKind::Graveyard, &pool_generic(3)),
        Err(MechanicError::InvalidZoneForAltCast { .. })
    ));
    "s29:adventure_zone".to_owned()
}

fn s30_cr613_layer_parse_all_valid_ordinals() -> String {
    for n in 1..=7u8 {
        let l = Cr613Layer::from_u8(n).expect("valid layer");
        assert_eq!(l.layer_num(), n);
    }
    assert!(Cr613Layer::from_u8(8).is_none());
    assert_eq!(Cr613Layer::clamped_from_u8(0), Cr613Layer::Copy);
    assert_eq!(Cr613Layer::clamped_from_u8(99), Cr613Layer::PowerToughness);
    "s30:cr613_ordinals".to_owned()
}

fn s31_saga_max_chapter_and_already_past_final() -> String {
    let step = saga_chapter_step_pure(3, 1, 3, false);
    assert_eq!(step.triggered_chapter_count, 0);
    assert!(step.should_sacrifice && !step.blocked_by_stack);
    "s31:saga_past_final".to_owned()
}

fn s32_serde_roundtrip_mechanics_report() -> String {
    let rep = run_mechanics_parity_suite();
    let json = serde_json::to_string(&rep).expect("ser");
    let back: ef_mtg_mechanics::MechanicsSuiteReport = serde_json::from_str(&json).expect("de");
    assert_eq!(rep, back);
    "s32:serde_rt".to_owned()
}

#[test]
fn g220_1_mtg_mechanics_edges_suite() {
    type ScenarioFn = (&'static str, fn() -> String);
    let scenarios: &[ScenarioFn] = &[
        ("s01", s01_parity_suite_all_pass),
        ("s02", s02_equip_rejects_self_attachment_cr301_5c),
        ("s03", s03_equip_rejects_non_equipment_and_wrong_controller),
        (
            "s04",
            s04_equip_rejects_timing_opponent_host_and_missing_cost,
        ),
        ("s05", s05_equip_valid_deducts_mana_without_mutating_input),
        ("s06", s06_attachment_sbas_aura_equipment_fortification),
        (
            "s07",
            s07_planeswalker_loyalty_plus_zero_minus_and_once_per_turn,
        ),
        ("s08", s08_planeswalker_damage_sba_and_overflow),
        ("s09", s09_saga_etb_precombat_jump_and_stack_guard),
        ("s10", s10_saga_zero_chapters_and_zero_lore_add),
        ("s11", s11_battle_damage_saturation_and_defeat_sba),
        ("s12", s12_dfc_tdfc_flip_and_mdfc_rejection),
        ("s13", s13_legend_rule_grouping_and_unique_resolution),
        ("s14", s14_legend_rule_error_guards),
        ("s15", s15_legend_audit_rejects_mismatch_and_dup_bin),
        ("s16", s16_cr613_layer_validation_and_monotonic_sort),
        ("s17", s17_pure_saga_and_dfc_flip_helpers),
        ("s18", s18_kicker_combines_costs_and_checks_variant),
        ("s19", s19_flashback_exiles_and_requires_graveyard),
        ("s20", s20_escape_dedups_and_excludes_self),
        ("s21", s21_foretell_same_turn_blocked_and_next_turn_ok),
        ("s22", s22_adventure_roundtrip_and_state_guards),
        (
            "s23",
            s23_sorcery_timing_rejects_nonempty_stack_and_wrong_player,
        ),
        ("s24", s24_planeswalker_invalid_index_and_controller),
        ("s25", s25_attachment_unattached_equipment_stays_quiet),
        ("s26", s26_equip_noncreature_target_rejected),
        ("s27", s27_foretell_non_facedown_rejected),
        ("s28", s28_escape_wrong_zone_and_wrong_kind),
        ("s29", s29_adventure_wrong_zone_rejected),
        ("s30", s30_cr613_layer_parse_all_valid_ordinals),
        ("s31", s31_saga_max_chapter_and_already_past_final),
        ("s32", s32_serde_roundtrip_mechanics_report),
    ];

    let mut digest = FNV_OFFSET_BASIS;
    for (id, func) in scenarios {
        let label = func();
        digest = fnv1a_hash_str(digest, id);
        digest = fnv1a_hash_str(digest, &label);
    }

    println!(
        "G220_1_DIGEST=0x{digest:016x} SCENARIOS={}",
        scenarios.len()
    );
    assert_eq!(scenarios.len(), 32);
    assert_eq!(digest, 0xaf5f44d5a2fea1ba);
}

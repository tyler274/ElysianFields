//! Deterministic E2E tests for `ef-mtg-mechanics` bounds, layer ordering, and state machines.

#![forbid(unsafe_code)]

use ef_mtg_mechanics::{
    AttachmentKind, AttachmentSbaAction, AttachmentState, BattleState, Cr613Layer, Cr613LayerStamp,
    DfcKind, DoubleFacedCardState, FaceKind, LayerGuardError, LegendRuleViolation,
    LegendaryPermanent, LoyaltyAbility, MechanicError, MechanicsSuiteReport, PlaneswalkerState,
    SagaChapter, SagaState, SorceryTimingContext, activate_loyalty_ability, advance_saga_on_etb,
    advance_saga_on_precombat_main, apply_damage_to_planeswalker, apply_dfc_flips_pure,
    audit_legend_resolution_uniqueness, check_attachment_sba, check_battle_sba,
    check_planeswalker_sba, check_saga_sba, deal_damage_to_battle, detach_on_host_departure,
    detect_legend_rule_violations, evaluate_saga_guard, flip_tdfc_preserving_identity,
    legend_group_survivor_count, mark_saga_stack_clear, resolve_all_legend_violations_unique,
    resolve_legend_rule_choice, run_mechanics_parity_suite, saga_chapter_step_pure,
    sort_cr613_stamps, toggle_face_u8, transform_dfc, validate_cr613_layer_and_sublayer,
    verify_cr613_monotonic,
};
use ef_mtg_rules::{CardDefId, ObjectId, Phase, PlayerId};

#[test]
fn mechanics_suite_is_repeatable_and_json_roundtrips() {
    let report_a = run_mechanics_parity_suite();
    let report_b = run_mechanics_parity_suite();
    assert_eq!(report_a, report_b);
    assert!(report_a.all_passed);
    assert_eq!(report_a.total, 7);
    assert_eq!(report_a.passed, 7);

    let json_a = serde_json::to_string(&report_a).expect("serialize report_a");
    let json_b = serde_json::to_string(&report_b).expect("serialize report_b");
    assert_eq!(json_a, json_b);

    let decoded: MechanicsSuiteReport = serde_json::from_str(&json_a).expect("deserialize report");
    assert_eq!(decoded, report_a);
}

#[test]
fn cr613_layer_guards_and_dfc_flip_identity_invariants() {
    for layer in 1u8..=7u8 {
        let (parsed, sub) = validate_cr613_layer_and_sublayer(layer, 0).expect("valid base layer");
        assert_eq!(parsed.layer_num(), layer);
        assert_eq!(sub, 0);
        if layer < 7 {
            assert_eq!(
                validate_cr613_layer_and_sublayer(layer, 1),
                Err(LayerGuardError::InvalidCr613Sublayer { layer, sublayer: 1 })
            );
        }
    }
    for sublayer in 0u8..=4u8 {
        let (parsed, sub) =
            validate_cr613_layer_and_sublayer(7, sublayer).expect("valid layer 7 sublayer");
        assert_eq!(parsed, Cr613Layer::PowerToughness);
        assert_eq!(sub, sublayer);
    }
    assert_eq!(
        validate_cr613_layer_and_sublayer(0, 0),
        Err(LayerGuardError::InvalidCr613Layer { layer: 0 })
    );
    assert_eq!(
        validate_cr613_layer_and_sublayer(8, 0),
        Err(LayerGuardError::InvalidCr613Layer { layer: 8 })
    );
    assert_eq!(
        validate_cr613_layer_and_sublayer(7, 5),
        Err(LayerGuardError::InvalidCr613Sublayer {
            layer: 7,
            sublayer: 5
        })
    );

    let mut stamps = vec![
        Cr613LayerStamp {
            layer: Cr613Layer::PowerToughness,
            sublayer: 3,
            dependency_depth: 0,
            timestamp: 10,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::Copy,
            sublayer: 0,
            dependency_depth: 1,
            timestamp: 50,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::PowerToughness,
            sublayer: 1,
            dependency_depth: 0,
            timestamp: 5,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::Type,
            sublayer: 0,
            dependency_depth: 0,
            timestamp: 20,
        },
    ];
    assert!(!verify_cr613_monotonic(&stamps));
    sort_cr613_stamps(&mut stamps);
    assert!(verify_cr613_monotonic(&stamps));
    assert_eq!(stamps[0].layer, Cr613Layer::Copy);
    assert_eq!(stamps[1].layer, Cr613Layer::Type);
    assert_eq!(stamps[2].sublayer, 1);
    assert_eq!(stamps[3].sublayer, 3);

    // Pure DFC flip parity preserves identity and alternates front/back strictly.
    assert_eq!(toggle_face_u8(0), 1);
    assert_eq!(toggle_face_u8(1), 0);
    assert_eq!(apply_dfc_flips_pure(42, 0, 0), (42, 0));
    assert_eq!(apply_dfc_flips_pure(42, 0, 3), (42, 1));
    assert_eq!(apply_dfc_flips_pure(42, 0, 4), (42, 0));

    let mut tdfc = DoubleFacedCardState {
        object_id: ObjectId(901),
        kind: DfcKind::TransformingDfc,
        active_face: FaceKind::Front,
        front_def_id: CardDefId::new("front_id"),
        back_def_id: CardDefId::new("back_id"),
    };
    let flip1 = flip_tdfc_preserving_identity(&mut tdfc).expect("first flip");
    assert!(flip1.identity_preserved && flip1.alternated);
    assert_eq!(flip1.face_after, FaceKind::Back);
    let flip2 = flip_tdfc_preserving_identity(&mut tdfc).expect("second flip");
    assert!(flip2.identity_preserved && flip2.alternated);
    assert_eq!(flip2.face_after, FaceKind::Front);

    let mut mdfc = DoubleFacedCardState {
        object_id: ObjectId(902),
        kind: DfcKind::ModalDfc,
        active_face: FaceKind::Front,
        front_def_id: CardDefId::new("mdfc_front"),
        back_def_id: CardDefId::new("mdfc_back"),
    };
    assert!(matches!(
        transform_dfc(&mut mdfc),
        Err(MechanicError::CannotTransformModalDfc { .. })
    ));
}

#[test]
fn legend_rule_saga_pw_battle_and_attachment_bounds_conserve() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    // Pure-integer Legend Rule conservation bounds.
    let invalid_zero = legend_group_survivor_count(0, 0);
    assert!(!invalid_zero.valid);
    let invalid_oob = legend_group_survivor_count(3, 3);
    assert!(!invalid_oob.valid);
    let valid_three = legend_group_survivor_count(3, 1);
    assert!(valid_three.valid);
    assert_eq!(valid_three.kept_count, 1);
    assert_eq!(valid_three.binned_count, 2);

    let perms = vec![
        LegendaryPermanent {
            object_id: ObjectId(11),
            controller: p1,
            owner: p1,
            name: "Astral Archon".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(12),
            controller: p1,
            owner: p1,
            name: "Astral Archon".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(13),
            controller: p1,
            owner: p1,
            name: "Astral Archon".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(14),
            controller: p2,
            owner: p2,
            name: "Astral Archon".to_owned(),
        },
    ];
    let violations = detect_legend_rule_violations(&perms);
    assert_eq!(violations.len(), 1);
    let resolved = resolve_legend_rule_choice(&violations[0], ObjectId(12)).expect("keep 12");
    let audit =
        audit_legend_resolution_uniqueness(&violations[0], &resolved).expect("audit unique");
    assert!(audit.unique_survivor);
    assert_eq!(audit.total_count, 3);
    assert_eq!(audit.binned_count, 2);

    let batch =
        resolve_all_legend_violations_unique(&perms, &[(p1, "Astral Archon", ObjectId(11))])
            .expect("batch resolve");
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].kept, ObjectId(11));

    let empty_group = LegendRuleViolation {
        controller: p1,
        name: "Ghost".to_owned(),
        permanents: Vec::new(),
    };
    assert_eq!(
        audit_legend_resolution_uniqueness(&empty_group, &resolved),
        Err(LayerGuardError::LegendGroupEmpty)
    );

    // Saga chapter progression and hold-on-stack SBA invariant.
    let step_saturating = saga_chapter_step_pure(u32::MAX - 1, 10, 3, false);
    assert_eq!(step_saturating.new_lore, u32::MAX);
    assert!(step_saturating.should_sacrifice);
    let mut saga = SagaState {
        object_id: ObjectId(21),
        controller: p1,
        lore_counters: 0,
        chapters: vec![
            SagaChapter {
                chapter: 1,
                effect_label: "Chapter I".to_owned(),
            },
            SagaChapter {
                chapter: 2,
                effect_label: "Chapter II".to_owned(),
            },
        ],
        source_on_stack: false,
    };
    assert_eq!(advance_saga_on_etb(&mut saga).len(), 1);
    mark_saga_stack_clear(&mut saga);
    assert_eq!(
        advance_saga_on_precombat_main(&mut saga, Phase::PrecombatMain).len(),
        1
    );
    let held = evaluate_saga_guard(&saga);
    assert!(held.blocked_by_stack && !held.should_sacrifice);
    assert!(check_saga_sba(&[saga.clone()]).is_empty());
    mark_saga_stack_clear(&mut saga);
    assert!(evaluate_saga_guard(&saga).should_sacrifice);
    assert_eq!(check_saga_sba(&[saga]).len(), 1);

    // Planeswalker, Battle, and Attachment saturation/SBA checks.
    let timing = SorceryTimingContext::new(p1, Phase::PrecombatMain, true);
    let mut pw = PlaneswalkerState {
        object_id: ObjectId(31),
        controller: p1,
        loyalty: 2,
        activated_this_turn: false,
        abilities: vec![
            LoyaltyAbility {
                ability_index: 0,
                delta: -3,
                effect_label: "Too costly".to_owned(),
            },
            LoyaltyAbility {
                ability_index: 1,
                delta: 1,
                effect_label: "Tick up".to_owned(),
            },
        ],
    };
    assert!(activate_loyalty_ability(&mut pw, p1, 0, timing).is_err());
    assert_eq!(
        activate_loyalty_ability(&mut pw, p1, 1, timing)
            .expect("tick up")
            .new_loyalty,
        3
    );
    assert_eq!(apply_damage_to_planeswalker(&mut pw, 99), 0);
    assert_eq!(check_planeswalker_sba(&[pw]).len(), 1);

    let mut battle = BattleState {
        object_id: ObjectId(41),
        owner: p1,
        controller: p1,
        protector: p2,
        defense: 4,
        transformed_back_face: CardDefId::new("battle_back"),
    };
    assert_eq!(deal_damage_to_battle(&mut battle, 2), 2);
    assert!(check_battle_sba(&[battle.clone()]).is_empty());
    assert_eq!(deal_damage_to_battle(&mut battle, 50), 0);
    assert_eq!(check_battle_sba(&[battle]).len(), 1);

    let host_id = ObjectId(50);
    let mut attachments = vec![
        AttachmentState {
            object_id: ObjectId(51),
            kind: AttachmentKind::Aura,
            controller: p1,
            attached_to: Some(host_id),
            equip_cost: None,
        },
        AttachmentState {
            object_id: ObjectId(52),
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: Some(host_id),
            equip_cost: None,
        },
    ];
    let detached = detach_on_host_departure(&mut attachments, host_id);
    assert_eq!(detached.len(), 2);
    let sbas = check_attachment_sba(&attachments, &[]);
    assert_eq!(sbas.len(), 1);
    assert!(matches!(
        sbas[0],
        AttachmentSbaAction::PutAuraIntoGraveyard { .. }
    ));
}

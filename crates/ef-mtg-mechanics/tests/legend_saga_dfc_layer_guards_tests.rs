//! Integration and boundary tests for
//! `ef_mtg_mechanics::legend_saga_dfc_layer_guards`.

use ef_mtg_mechanics::{
    Cr613Layer, Cr613LayerStamp, DfcKind, DoubleFacedCardState, FaceKind,
    LEGEND_SAGA_DFC_LAYER_KANI_HARNESS_COUNT, LayerGuardError, LegendRuleResolution,
    LegendRuleViolation, LegendaryPermanent, MAX_CR613_LAYER, MIN_CR613_LAYER, SagaChapter,
    SagaState, advance_saga_on_etb, apply_dfc_flips_pure, audit_legend_resolution_uniqueness,
    evaluate_saga_guard, firefly_sam_transforming_dfc, flip_tdfc_preserving_identity,
    legend_group_survivor_count, mark_saga_stack_clear, resolve_all_legend_violations_unique,
    saga_chapter_step_pure, sort_cr613_stamps, toggle_face_u8, validate_cr613_layer_and_sublayer,
    verify_cr613_monotonic,
};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId};

#[test]
fn legend_rule_uniqueness_enforces_exact_one_survivor_per_group() {
    assert_eq!(LEGEND_SAGA_DFC_LAYER_KANI_HARNESS_COUNT, 2);

    let ok_pure = legend_group_survivor_count(3, 1);
    assert!(ok_pure.valid);
    assert_eq!(ok_pure.kept_count, 1);
    assert_eq!(ok_pure.binned_count, 2);
    assert!(!legend_group_survivor_count(0, 0).valid);
    assert!(!legend_group_survivor_count(2, 2).valid);

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let perms = vec![
        LegendaryPermanent {
            object_id: ObjectId(10),
            controller: p1,
            owner: p1,
            name: "Kafka".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(11),
            controller: p1,
            owner: p1,
            name: "Kafka".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(12),
            controller: p1,
            owner: p1,
            name: "Kafka".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(20),
            controller: p2,
            owner: p2,
            name: "Kafka".to_owned(),
        },
    ];

    let resolved = resolve_all_legend_violations_unique(&perms, &[(p1, "Kafka", ObjectId(11))])
        .expect("valid unique choice");
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].kept, ObjectId(11));
    assert_eq!(
        resolved[0].put_into_graveyard,
        vec![ObjectId(10), ObjectId(12)]
    );

    // Missing choice fails closed.
    assert!(matches!(
        resolve_all_legend_violations_unique(&perms, &[]),
        Err(LayerGuardError::LegendMissingChoice { .. })
    ));

    // Tampered resolution keeping two survivors (missing one binned duplicate) fails audit.
    let violation = LegendRuleViolation {
        controller: p1,
        name: "Kafka".to_owned(),
        permanents: vec![ObjectId(10), ObjectId(11), ObjectId(12)],
    };
    let tampered = LegendRuleResolution {
        controller: p1,
        name: "Kafka".to_owned(),
        kept: ObjectId(11),
        put_into_graveyard: vec![ObjectId(10)],
        rule: "CR 704.5j".to_owned(),
    };
    assert!(matches!(
        audit_legend_resolution_uniqueness(&violation, &tampered),
        Err(LayerGuardError::LegendSurvivorCountInvalid { .. })
    ));

    // Duplicate ID in violation group fails closed.
    let dup_violation = LegendRuleViolation {
        controller: p1,
        name: "Kafka".to_owned(),
        permanents: vec![ObjectId(10), ObjectId(10)],
    };
    let dup_res = LegendRuleResolution {
        controller: p1,
        name: "Kafka".to_owned(),
        kept: ObjectId(10),
        put_into_graveyard: vec![],
        rule: "CR 704.5j".to_owned(),
    };
    assert!(matches!(
        audit_legend_resolution_uniqueness(&dup_violation, &dup_res),
        Err(LayerGuardError::LegendDuplicateObjectId { .. })
    ));
}

#[test]
fn saga_chapter_progression_and_sacrifice_signal_respect_stack() {
    let s1 = saga_chapter_step_pure(0, 1, 3, true);
    assert_eq!(s1.new_lore, 1);
    assert_eq!(s1.triggered_chapter_count, 1);
    assert!(!s1.should_sacrifice);
    assert!(!s1.blocked_by_stack);

    // Jumping straight from 1 to 5 triggers chapters 2 and 3, holds while on stack.
    let s2 = saga_chapter_step_pure(1, 4, 3, true);
    assert_eq!(s2.new_lore, 5);
    assert_eq!(s2.triggered_chapter_count, 2);
    assert!(!s2.should_sacrifice);
    assert!(s2.blocked_by_stack);

    // Once stack clears, sacrifice signal fires.
    let s3 = saga_chapter_step_pure(5, 0, 3, false);
    assert_eq!(s3.triggered_chapter_count, 0);
    assert!(s3.should_sacrifice);
    assert!(!s3.blocked_by_stack);

    // Live SagaState integration.
    let mut saga = SagaState {
        object_id: ObjectId(201),
        controller: PlayerId(1),
        lore_counters: 0,
        chapters: vec![SagaChapter {
            chapter: 1,
            effect_label: "Chapter I".to_owned(),
        }],
        source_on_stack: false,
    };
    let _ = advance_saga_on_etb(&mut saga);
    let while_on_stack = evaluate_saga_guard(&saga);
    assert!(while_on_stack.blocked_by_stack);
    assert!(!while_on_stack.should_sacrifice);
    mark_saga_stack_clear(&mut saga);
    let cleared = evaluate_saga_guard(&saga);
    assert!(cleared.should_sacrifice);
    assert!(!cleared.blocked_by_stack);
}

#[test]
fn dfc_flip_preserves_permanent_identity_and_alternates_faces() {
    assert_eq!(toggle_face_u8(0), 1);
    assert_eq!(toggle_face_u8(1), 0);
    assert_eq!(apply_dfc_flips_pure(42, 0, 0), (42, 0));
    assert_eq!(apply_dfc_flips_pure(42, 0, 1), (42, 1));
    assert_eq!(apply_dfc_flips_pure(42, 0, 2), (42, 0));

    let mut tdfc = firefly_sam_transforming_dfc(ObjectId(401));
    let first = flip_tdfc_preserving_identity(&mut tdfc).expect("transform front -> back");
    assert!(first.identity_preserved);
    assert!(first.alternated);
    assert_eq!(first.face_before, FaceKind::Front);
    assert_eq!(first.face_after, FaceKind::Back);

    let second = flip_tdfc_preserving_identity(&mut tdfc).expect("transform back -> front");
    assert!(second.identity_preserved);
    assert!(second.alternated);
    assert_eq!(second.object_id, ObjectId(401));
    assert_eq!(second.face_after, FaceKind::Front);

    let mut mdfc = DoubleFacedCardState {
        object_id: ObjectId(402),
        kind: DfcKind::ModalDfc,
        active_face: FaceKind::Front,
        front_def_id: CardDefId::new("front"),
        back_def_id: CardDefId::new("back"),
    };
    assert!(flip_tdfc_preserving_identity(&mut mdfc).is_err());
}

#[test]
fn cr613_layers_validate_and_sort_monotonically() {
    assert_eq!(MIN_CR613_LAYER, 1);
    assert_eq!(MAX_CR613_LAYER, 7);
    assert!(validate_cr613_layer_and_sublayer(0, 0).is_err());
    assert!(validate_cr613_layer_and_sublayer(8, 0).is_err());
    assert!(validate_cr613_layer_and_sublayer(4, 1).is_err());
    assert!(validate_cr613_layer_and_sublayer(7, 5).is_err());
    assert_eq!(
        validate_cr613_layer_and_sublayer(7, 3).expect("layer 7c valid"),
        (Cr613Layer::PowerToughness, 3)
    );

    let mut stamps = vec![
        Cr613LayerStamp {
            layer: Cr613Layer::PowerToughness,
            sublayer: 4,
            dependency_depth: 0,
            timestamp: 1,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::Copy,
            sublayer: 0,
            dependency_depth: 0,
            timestamp: 99,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::PowerToughness,
            sublayer: 2,
            dependency_depth: 0,
            timestamp: 5,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::Type,
            sublayer: 0,
            dependency_depth: 1,
            timestamp: 2,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::Abilities,
            sublayer: 0,
            dependency_depth: 0,
            timestamp: 3,
        },
    ];
    assert!(!verify_cr613_monotonic(&stamps));
    sort_cr613_stamps(&mut stamps);
    assert!(verify_cr613_monotonic(&stamps));
    assert_eq!(stamps[0].layer, Cr613Layer::Copy);
    assert_eq!(stamps[1].layer, Cr613Layer::Type);
    assert_eq!(stamps[2].layer, Cr613Layer::Abilities);
    assert_eq!(stamps[3].sublayer, 2);
    assert_eq!(stamps[4].sublayer, 4);
}

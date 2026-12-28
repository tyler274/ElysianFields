//! Extended QA tests for `ef-mtg-mechanics` covering CR 613 layer ordering,
//! Legend Rule uniqueness, Saga/DFC guards, and parity-suite determinism.

#![forbid(unsafe_code)]

use ef_mtg_mechanics::{
    Cr613Layer, Cr613LayerStamp, DfcKind, DoubleFacedCardState, FaceKind, LayerGuardError,
    LegendaryPermanent, MAX_CR613_LAYER, MAX_CR613_SUBLAYER_ORDER, MIN_CR613_LAYER,
    audit_legend_resolution_uniqueness, detect_legend_rule_violations,
    flip_tdfc_preserving_identity, legend_group_survivor_count,
    resolve_all_legend_violations_unique, resolve_legend_rule_choice, run_mechanics_parity_suite,
    sort_cr613_stamps, toggle_face_u8, validate_cr613_layer_and_sublayer, verify_cr613_monotonic,
};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId};

#[test]
fn parity_suite_is_deterministic_and_passes_all_modules() {
    let report_a = run_mechanics_parity_suite();
    let report_b = run_mechanics_parity_suite();
    assert_eq!(report_a, report_b);
    assert!(report_a.all_passed);
    assert_eq!(report_a.passed, report_a.total);
    assert_eq!(report_a.total, 7);
}

#[test]
fn cr613_layer_validation_and_sorting_enforce_monotonic_bounds() {
    for layer in MIN_CR613_LAYER..=MAX_CR613_LAYER {
        assert!(validate_cr613_layer_and_sublayer(layer, 0).is_ok());
    }
    assert!(matches!(
        validate_cr613_layer_and_sublayer(0, 0),
        Err(LayerGuardError::InvalidCr613Layer { layer: 0 })
    ));
    assert!(matches!(
        validate_cr613_layer_and_sublayer(MAX_CR613_LAYER + 1, 0),
        Err(LayerGuardError::InvalidCr613Layer { .. })
    ));
    assert!(matches!(
        validate_cr613_layer_and_sublayer(MAX_CR613_LAYER, MAX_CR613_SUBLAYER_ORDER + 1),
        Err(LayerGuardError::InvalidCr613Sublayer { .. })
    ));
    assert!(matches!(
        validate_cr613_layer_and_sublayer(1, 1),
        Err(LayerGuardError::InvalidCr613Sublayer {
            layer: 1,
            sublayer: 1
        })
    ));

    let mut stamps = vec![
        Cr613LayerStamp {
            layer: Cr613Layer::PowerToughness,
            sublayer: 3,
            dependency_depth: 0,
            timestamp: 10,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::PowerToughness,
            sublayer: 1,
            dependency_depth: 0,
            timestamp: 20,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::Type,
            sublayer: 0,
            dependency_depth: 0,
            timestamp: 50,
        },
        Cr613LayerStamp {
            layer: Cr613Layer::Copy,
            sublayer: 0,
            dependency_depth: 0,
            timestamp: 99,
        },
    ];
    sort_cr613_stamps(&mut stamps);
    assert!(verify_cr613_monotonic(&stamps));
    assert_eq!(stamps[0].timestamp, 99);
    assert_eq!(stamps[1].timestamp, 50);
    assert_eq!(stamps[2].timestamp, 20);
    assert_eq!(stamps[3].timestamp, 10);
}

#[test]
fn legend_rule_and_dfc_guards_fail_closed_on_invalid_inputs() {
    assert!(!legend_group_survivor_count(0, 0).valid);
    assert!(!legend_group_survivor_count(2, 2).valid);
    let ok = legend_group_survivor_count(3, 1);
    assert!(ok.valid && ok.kept_count == 1 && ok.binned_count == 2);

    let p1 = PlayerId(1);
    let perms = vec![
        LegendaryPermanent {
            object_id: ObjectId(10),
            controller: p1,
            owner: p1,
            name: "Himeko".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(11),
            controller: p1,
            owner: p1,
            name: "Himeko".to_owned(),
        },
    ];
    let violations = detect_legend_rule_violations(&perms);
    assert_eq!(violations.len(), 1);
    let res = resolve_legend_rule_choice(&violations[0], ObjectId(11)).expect("valid keep choice");
    let audit = audit_legend_resolution_uniqueness(&violations[0], &res).expect("audit passes");
    assert!(audit.unique_survivor);
    assert_eq!(audit.kept, ObjectId(11));
    assert_eq!(audit.binned_count, 1);

    assert!(matches!(
        resolve_all_legend_violations_unique(&perms, &[]),
        Err(LayerGuardError::LegendMissingChoice { .. })
    ));

    let mut tdfc = DoubleFacedCardState {
        object_id: ObjectId(77),
        kind: DfcKind::TransformingDfc,
        active_face: FaceKind::Front,
        front_def_id: CardDefId::new("front"),
        back_def_id: CardDefId::new("back"),
    };
    let flip = flip_tdfc_preserving_identity(&mut tdfc).expect("valid tdfc flip");
    assert_eq!(flip.object_id, ObjectId(77));
    assert_eq!(flip.face_after, FaceKind::Back);
    assert_eq!(toggle_face_u8(0), 1);
    assert_eq!(toggle_face_u8(1), 0);
}

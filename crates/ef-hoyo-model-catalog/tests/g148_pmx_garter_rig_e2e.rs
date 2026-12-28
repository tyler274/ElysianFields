//! G148.30 E2E tests for `ef-hoyo-model-catalog`: garter-belt strap anchor
//! bounds, skindentation tension caps, dissipative spring energy monotonicity,
//! Commercial replacement-prompt parity, and zero hardcoded host paths.

#![forbid(unsafe_code)]

use ef_hoyo_model_catalog::{
    CommercialReplacementSpec, DEFAULT_MIRROR_ROOT, GarterAnchorSpec, GarterRigViolation,
    JiggleSpringSpec, MAX_GARTER_TENSION_BPS, MAX_SKINDENTATION_UM, MIN_SPRING_DAMPING_BPS,
    PmxDistributionProfile, audit_skindentation_and_garter_rig, is_valid_garter_anchor_pure,
    is_valid_jiggle_spring_pure, step_damped_spring_energy_bps,
};

#[test]
fn garter_anchor_skindentation_and_spring_bounds_fail_closed() {
    assert!(!DEFAULT_MIRROR_ROOT.is_empty());
    assert!(!DEFAULT_MIRROR_ROOT.starts_with('/'));
    assert!(!DEFAULT_MIRROR_ROOT.contains('\\'));
    assert!(!DEFAULT_MIRROR_ROOT.contains(".."));

    assert!(is_valid_garter_anchor_pure(
        MAX_GARTER_TENSION_BPS,
        MAX_SKINDENTATION_UM,
        100
    ));
    assert!(!is_valid_garter_anchor_pure(
        MAX_GARTER_TENSION_BPS + 1,
        1000,
        100
    ));
    assert!(!is_valid_garter_anchor_pure(
        5000,
        MAX_SKINDENTATION_UM + 1,
        100
    ));
    assert!(!is_valid_garter_anchor_pure(5000, 1000, 0));

    assert!(is_valid_jiggle_spring_pure(
        5000,
        MIN_SPRING_DAMPING_BPS,
        10_000
    ));
    assert!(!is_valid_jiggle_spring_pure(
        5000,
        MIN_SPRING_DAMPING_BPS - 1,
        10_000
    ));
    assert!(!is_valid_jiggle_spring_pure(10_001, 500, 10_000));

    let mut energy = 10_000u32;
    for _ in 0..32 {
        let next = step_damped_spring_energy_bps(energy, 1_500);
        assert!(
            next <= energy,
            "spring energy must be monotonically non-increasing"
        );
        energy = next;
    }
    assert!(
        energy < 100,
        "damped spring energy should decay toward zero"
    );

    let anchors = [
        GarterAnchorSpec {
            anchor_id: 1,
            tension_bps: 6_500,
            skindentation_um: 2_200,
            strap_width_um: 8_000,
        },
        GarterAnchorSpec {
            anchor_id: 2,
            tension_bps: 7_200,
            skindentation_um: 2_800,
            strap_width_um: 8_000,
        },
    ];
    let springs = [JiggleSpringSpec {
        bone_id: 10,
        stiffness_bps: 4_500,
        damping_bps: 1_200,
        max_energy_bps: 9_000,
    }];
    let commercial_ok = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: true,
        replacement_prompt_len: 32,
        uses_original_ip_mesh: false,
    };
    let report_a = audit_skindentation_and_garter_rig(&anchors, &springs, &commercial_ok);
    let report_b = audit_skindentation_and_garter_rig(&anchors, &springs, &commercial_ok);
    assert!(report_a.is_clean);
    assert_eq!(report_a.audit_digest_hex, report_b.audit_digest_hex);

    let bad_anchors = [
        anchors[0],
        GarterAnchorSpec {
            anchor_id: 1,
            tension_bps: 6_500,
            skindentation_um: 2_200,
            strap_width_um: 8_000,
        },
        GarterAnchorSpec {
            anchor_id: 3,
            tension_bps: MAX_GARTER_TENSION_BPS + 50,
            skindentation_um: MAX_SKINDENTATION_UM + 10,
            strap_width_um: 0,
        },
    ];
    let bad_commercial = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: false,
        replacement_prompt_len: 4,
        uses_original_ip_mesh: true,
    };
    let bad_report = audit_skindentation_and_garter_rig(&bad_anchors, &springs, &bad_commercial);
    assert!(!bad_report.is_clean);
    assert!(
        bad_report
            .violations
            .iter()
            .any(|v| matches!(v, GarterRigViolation::DuplicateAnchorId { anchor_id: 1 }))
    );
    assert!(bad_report.violations.iter().any(|v| matches!(
        v,
        GarterRigViolation::InvalidGarterAnchor { anchor_id: 3, .. }
    )));
}

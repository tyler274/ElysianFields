#![forbid(unsafe_code)]
//! Integration tests for pure-integer garter-belt anchor tension, skindentation
//! depth bounds, dissipative jiggle spring energy, and Commercial replacement
//! prompt parity.

use ef_hoyo_model_catalog::{
    CommercialReplacementSpec, GarterAnchorSpec, GarterRigViolation, JiggleSpringSpec,
    MAX_GARTER_TENSION_BPS, MAX_SKINDENTATION_UM, MIN_SPRING_DAMPING_BPS, PmxDistributionProfile,
    SKINDENTATION_GARTER_KANI_HARNESS_COUNT, audit_skindentation_and_garter_rig,
    step_damped_spring_energy_bps,
};

#[test]
fn valid_garter_rig_passes_audit_and_digest_is_order_independent() {
    assert_eq!(SKINDENTATION_GARTER_KANI_HARNESS_COUNT, 2);
    let a1 = GarterAnchorSpec {
        anchor_id: 1,
        tension_bps: 4_200,
        skindentation_um: 1_800,
        strap_width_um: 8_000,
    };
    let a2 = GarterAnchorSpec {
        anchor_id: 2,
        tension_bps: 6_500,
        skindentation_um: 2_600,
        strap_width_um: 10_000,
    };
    let s1 = JiggleSpringSpec {
        bone_id: 10,
        stiffness_bps: 5_000,
        damping_bps: 1_500,
        max_energy_bps: 8_000,
    };
    let s2 = JiggleSpringSpec {
        bone_id: 11,
        stiffness_bps: 3_500,
        damping_bps: 2_000,
        max_energy_bps: 6_000,
    };
    let commercial = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: true,
        replacement_prompt_len: 48,
        uses_original_ip_mesh: false,
    };

    let r1 = audit_skindentation_and_garter_rig(&[a1, a2], &[s1, s2], &commercial);
    let r2 = audit_skindentation_and_garter_rig(&[a2, a1], &[s2, s1], &commercial);
    assert!(r1.is_clean);
    assert!(r1.commercial_parity_ok);
    assert_eq!(r1.max_observed_tension_bps, 6_500);
    assert_eq!(r1.max_observed_skindentation_um, 2_600);
    assert_eq!(r1.min_observed_damping_bps, 1_500);
    assert_eq!(r1.audit_digest_hex, r2.audit_digest_hex);
    assert_eq!(r1.audit_digest_hex.len(), 16);
}

#[test]
fn rejects_excess_tension_depth_undamped_spring_duplicates_and_commercial_breach() {
    let anchors = [
        GarterAnchorSpec {
            anchor_id: 1,
            tension_bps: MAX_GARTER_TENSION_BPS + 1,
            skindentation_um: MAX_SKINDENTATION_UM + 1,
            strap_width_um: 0,
        },
        GarterAnchorSpec {
            anchor_id: 1,
            tension_bps: 1_000,
            skindentation_um: 500,
            strap_width_um: 4_000,
        },
    ];
    let springs = [
        JiggleSpringSpec {
            bone_id: 7,
            stiffness_bps: 4_000,
            damping_bps: MIN_SPRING_DAMPING_BPS - 1,
            max_energy_bps: 5_000,
        },
        JiggleSpringSpec {
            bone_id: 7,
            stiffness_bps: 4_000,
            damping_bps: 500,
            max_energy_bps: 5_000,
        },
    ];
    let bad_commercial = CommercialReplacementSpec {
        profile: PmxDistributionProfile::Commercial,
        has_replacement_prompt: false,
        replacement_prompt_len: 0,
        uses_original_ip_mesh: true,
    };

    let report = audit_skindentation_and_garter_rig(&anchors, &springs, &bad_commercial);
    assert!(!report.is_clean);
    assert!(!report.commercial_parity_ok);
    assert!(
        report
            .violations
            .iter()
            .any(|v| matches!(v, GarterRigViolation::DuplicateAnchorId { anchor_id: 1 }))
    );
    assert!(report.violations.iter().any(|v| matches!(
        v,
        GarterRigViolation::InvalidGarterAnchor { anchor_id: 1, .. }
    )));
    assert!(
        report
            .violations
            .iter()
            .any(|v| matches!(v, GarterRigViolation::DuplicateSpringBoneId { bone_id: 7 }))
    );
    assert!(report.violations.iter().any(|v| matches!(
        v,
        GarterRigViolation::InvalidJiggleSpring { bone_id: 7, .. }
    )));
    assert!(
        report
            .violations
            .contains(&GarterRigViolation::CommercialReplacementParityFailed)
    );

    // NonCommercial allows original IP mesh without replacement prompt.
    let non_comm = CommercialReplacementSpec {
        profile: PmxDistributionProfile::NonCommercial,
        has_replacement_prompt: false,
        replacement_prompt_len: 0,
        uses_original_ip_mesh: true,
    };
    assert!(audit_skindentation_and_garter_rig(&[], &[], &non_comm).commercial_parity_ok);
}

#[test]
fn damped_spring_energy_strictly_dissipates_over_ticks() {
    let mut e = 10_000u32;
    for _ in 0..20 {
        let next = step_damped_spring_energy_bps(e, 1_500);
        assert!(next < e || e == 0);
        e = next;
    }
    assert!(e < 500);
    assert_eq!(step_damped_spring_energy_bps(10_000, 10_000), 0);
}

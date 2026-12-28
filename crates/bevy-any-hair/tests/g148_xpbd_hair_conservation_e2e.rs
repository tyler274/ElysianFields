//! G148.30 E2E tests for `bevy-any-hair`: 120 Hz XPBD Cosserat solver budget
//! invariants, capsule clearance projection, stiffness monotonicity, and exact
//! wide integer square-root bounds.

#![forbid(unsafe_code)]

use bevy_any_hair::{
    COSERAT_STEP_US, COSERAT_TICK_HZ, CapsuleSegmentUm, DEFAULT_SUBSTEPS_PER_TICK,
    MAX_CAPSULE_CLEARANCE_UM, MAX_PARTICLES_PER_GROOM, Point3Um, cap_strands_for_particle_budget,
    clamp_compliance_bps, clamp_stretch_ratio_bps, compute_particle_count, effective_stiffness_bps,
    evaluate_capsule_clearance_3d_um, isqrt_u128, substep_dt_us,
};

#[test]
fn cosserat_120hz_budget_clearance_and_conservation_invariants() {
    assert_eq!(COSERAT_TICK_HZ, 120);
    const { assert!(COSERAT_STEP_US > 0) };
    assert!(substep_dt_us(DEFAULT_SUBSTEPS_PER_TICK) > 0);
    assert!(substep_dt_us(0) > 0);

    let max_strands = cap_strands_for_particle_budget(u32::MAX, 24, MAX_PARTICLES_PER_GROOM);
    let particles = compute_particle_count(max_strands, 24);
    assert!(particles <= MAX_PARTICLES_PER_GROOM);

    let stiff_low_comp = effective_stiffness_bps(clamp_compliance_bps(0));
    let stiff_high_comp = effective_stiffness_bps(clamp_compliance_bps(u16::MAX));
    assert!(stiff_low_comp >= stiff_high_comp);
    assert!(clamp_stretch_ratio_bps(u16::MAX) >= clamp_stretch_ratio_bps(0));

    let capsule = CapsuleSegmentUm {
        a: Point3Um {
            x: 0,
            y: 1_500_000,
            z: 0,
        },
        b: Point3Um {
            x: 0,
            y: 1_600_000,
            z: 0,
        },
        radius_um: 80_000,
    };
    let inside = Point3Um {
        x: 10_000,
        y: 1_550_000,
        z: 0,
    };
    let proj = evaluate_capsule_clearance_3d_um(inside, capsule, MAX_CAPSULE_CLEARANCE_UM)
        .expect("valid capsule projection");
    assert!(proj.violated_before_projection);
    assert!(proj.projected_dist_um >= proj.required_dist_um);
    assert!(proj.signed_clearance_um >= proj.clamped_min_clearance_um);

    for v in [0u128, 1, 4, 15, 16, u64::MAX as u128, u128::MAX] {
        let r = u128::from(isqrt_u128(v));
        assert!(r.checked_mul(r).is_some_and(|sq| sq <= v));
        if let Some(rp1) = r.checked_add(1) {
            assert!(rp1.checked_mul(rp1).is_none_or(|sq| sq > v));
        }
    }
}

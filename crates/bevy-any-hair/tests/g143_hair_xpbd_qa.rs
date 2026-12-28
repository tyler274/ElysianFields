//! G143 QA tests for `bevy-any-hair` XPBD Cosserat stability bounds,
//! compliance/stiffness conservation, particle budgets, and `Aabb3` safety.

#![forbid(unsafe_code)]

use bevy_any_hair::guides::{GuideConfig, GuideError, compute_xpbd_bind_u};
use bevy_any_hair::math::{Aabb3, Vec3, clamp01, smoothstep};
use bevy_any_hair::strand_stability_and_budget::{
    DEFAULT_SUBSTEPS_PER_TICK, MAX_ALLOWED_STRETCH_BPS, MAX_COMPLIANCE_BPS,
    MAX_GLOBAL_STRAND_BUDGET, MAX_PARTICLES_PER_GROOM, MAX_SUBSTEPS_PER_TICK,
    MIN_CAPSULE_CLEARANCE_UM, MIN_STRETCH_RATIO_BPS, MIN_SUBSTEPS_PER_TICK, clamp_clearance_um,
    clamp_compliance_bps, clamp_stretch_ratio_bps, clamp_substeps, compute_particle_count,
    effective_stiffness_bps, substep_dt_us,
};

#[test]
fn aabb3_distance_and_math_helpers_handle_empty_and_non_finite_inputs() {
    let empty = Aabb3::empty();
    assert_eq!(empty.distance_sq_to_point(Vec3::ZERO), f32::INFINITY);

    let inverted = Aabb3 {
        min: Vec3::new(2.0, 0.0, 0.0),
        max: Vec3::new(1.0, 1.0, 1.0),
    };
    assert_eq!(inverted.distance_sq_to_point(Vec3::ZERO), f32::INFINITY);

    let valid = Aabb3 {
        min: Vec3::new(-1.0, -1.0, -1.0),
        max: Vec3::new(1.0, 1.0, 1.0),
    };
    assert_eq!(valid.distance_sq_to_point(Vec3::ZERO), 0.0);
    assert_eq!(valid.distance_sq_to_point(Vec3::new(3.0, 0.0, 0.0)), 4.0);
    assert_eq!(
        valid.distance_sq_to_point(Vec3::new(f32::NAN, 0.0, 0.0)),
        f32::INFINITY
    );

    assert_eq!(clamp01(f32::NAN), 0.0);
    assert_eq!(clamp01(f32::INFINITY), 0.0);
    assert_eq!(clamp01(-0.5), 0.0);
    assert_eq!(clamp01(1.5), 1.0);
    assert_eq!(smoothstep(0.0, 1.0, f32::NAN), 0.0);
}

#[test]
fn xpbd_cosserat_compliance_substeps_and_particle_budgets_stay_bounded() {
    for raw in [0u16, 2_500, MAX_COMPLIANCE_BPS, u16::MAX] {
        let comp = clamp_compliance_bps(raw);
        let stiff = effective_stiffness_bps(raw);
        assert!(comp <= MAX_COMPLIANCE_BPS);
        assert_eq!(comp + stiff, MAX_COMPLIANCE_BPS);
    }

    assert_eq!(clamp_substeps(0), MIN_SUBSTEPS_PER_TICK);
    assert_eq!(clamp_substeps(u16::MAX), MAX_SUBSTEPS_PER_TICK);
    assert!(substep_dt_us(MAX_SUBSTEPS_PER_TICK) <= substep_dt_us(DEFAULT_SUBSTEPS_PER_TICK));
    assert!(substep_dt_us(DEFAULT_SUBSTEPS_PER_TICK) <= substep_dt_us(MIN_SUBSTEPS_PER_TICK));

    assert_eq!(clamp_stretch_ratio_bps(0), MIN_STRETCH_RATIO_BPS);
    assert_eq!(clamp_stretch_ratio_bps(u16::MAX), MAX_ALLOWED_STRETCH_BPS);
    assert_eq!(clamp_clearance_um(0), MIN_CAPSULE_CLEARANCE_UM);

    let hero_particles = compute_particle_count(592, 16);
    assert!(hero_particles <= MAX_PARTICLES_PER_GROOM);
    assert_eq!(compute_particle_count(u32::MAX, u16::MAX), u32::MAX);
    const { assert!(592 <= MAX_GLOBAL_STRAND_BUDGET) };
}

#[test]
fn guide_config_validation_and_xpbd_bind_monotonicity() {
    let valid = GuideConfig::default();
    assert!(valid.validate().is_ok());

    let mut bad_count = valid;
    bad_count.master_guide_count = 10;
    assert!(matches!(
        bad_count.validate(),
        Err(GuideError::InvalidMasterGuideCount(10))
    ));

    let mut bad_len = valid;
    bad_len.base_length = f32::NAN;
    assert!(matches!(
        bad_len.validate(),
        Err(GuideError::InvalidLength(_))
    ));

    let mut prev_free = -1.0_f32;
    let mut prev_tied = -1.0_f32;
    for i in 0..16 {
        let u_free = compute_xpbd_bind_u(i, 16, 0);
        let u_tied = compute_xpbd_bind_u(i, 16, 1);
        assert!((0.0..=1.0).contains(&u_free) && u_free >= prev_free);
        assert!((0.0..=1.0).contains(&u_tied) && u_tied >= prev_tied);
        assert!(u_tied <= u_free + 1.0e-6);
        prev_free = u_free;
        prev_tied = u_tied;
    }
}

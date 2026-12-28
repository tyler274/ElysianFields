//! Deterministic unit and boundary tests for
//! `bevy_any_hair::strand_stability_and_budget`.

use bevy_any_hair::{
    COSERAT_STEP_US, COSERAT_TICK_HZ, CapsuleSegmentUm, CosseratBudgetError,
    CosseratComplianceConfig, CosseratStrandBudgetConfig, DEFAULT_MASTER_GUIDE_COUNT,
    HairLodBudget, HairSimLodTier, LodDistanceThresholds, MAX_ALLOWED_STRETCH_BPS,
    MAX_CAPSULE_CLEARANCE_UM, MAX_CAPSULE_RADIUS_UM, MAX_COMPLIANCE_BPS, MAX_GLOBAL_STRAND_BUDGET,
    MAX_MASTER_GUIDE_BUDGET, MAX_MASTER_GUIDE_COUNT, MAX_PARTICLES_PER_GROOM,
    MAX_SEGMENTS_PER_STRAND, MAX_SUBSTEPS_PER_TICK, MIN_CAPSULE_CLEARANCE_UM,
    MIN_SEGMENTS_PER_STRAND, MIN_STRETCH_RATIO_BPS, MIN_SUBSTEPS_PER_TICK, Point3Um,
    STRAND_STABILITY_KANI_HARNESS_COUNT, cap_strands_for_particle_budget, clamp_compliance_bps,
    clamp_stretch_ratio_bps, clamp_substeps, compute_particle_count, effective_stiffness_bps,
    enforce_radial_clearance_um, evaluate_capsule_clearance_3d_um, isqrt_u128,
    point_to_segment_distance_um, substep_dt_us,
};

#[test]
fn defaults_match_crate_guide_constants_and_validate() {
    let cfg = CosseratStrandBudgetConfig::default();
    assert_eq!(cfg.tick_hz, 120);
    assert_eq!(COSERAT_TICK_HZ, 120);
    assert_eq!(COSERAT_STEP_US, 8_333);
    assert_eq!(cfg.max_master_guides as usize, DEFAULT_MASTER_GUIDE_COUNT);
    assert_eq!(MAX_MASTER_GUIDE_BUDGET as usize, MAX_MASTER_GUIDE_COUNT);
    assert_eq!(STRAND_STABILITY_KANI_HARNESS_COUNT, 2);
    assert!(cfg.validate().is_ok());
}

#[test]
fn compliance_and_stiffness_are_complementary_and_clamped() {
    for raw in [0u16, 1, 250, 5_000, 9_999, 10_000, 10_001, 40_000, u16::MAX] {
        let clamped = clamp_compliance_bps(raw);
        let stiff = effective_stiffness_bps(raw);
        assert!(clamped <= MAX_COMPLIANCE_BPS);
        assert!(stiff <= MAX_COMPLIANCE_BPS);
        assert_eq!(clamped + stiff, MAX_COMPLIANCE_BPS);
    }

    let bad = CosseratComplianceConfig {
        bend_bps: 10_001,
        ..CosseratComplianceConfig::default()
    };
    assert_eq!(
        bad.validate(),
        Err(CosseratBudgetError::ComplianceOutOfRange {
            field: "bend_bps",
            got: 10_001,
        })
    );
    assert_eq!(bad.sanitized().bend_bps, MAX_COMPLIANCE_BPS);

    let bad_damp = CosseratComplianceConfig {
        damping_bps: 12_000,
        ..CosseratComplianceConfig::default()
    };
    assert_eq!(
        bad_damp.validate(),
        Err(CosseratBudgetError::DampingOutOfRange { got: 12_000 })
    );
    assert!(bad_damp.sanitized().validate().is_ok());
}

#[test]
fn substeps_and_stretch_ratio_bounds() {
    assert_eq!(clamp_substeps(0), MIN_SUBSTEPS_PER_TICK);
    assert_eq!(clamp_substeps(4), 4);
    assert_eq!(clamp_substeps(99), MAX_SUBSTEPS_PER_TICK);
    assert_eq!(substep_dt_us(4), 2_083);
    assert!(substep_dt_us(8) * 8 <= COSERAT_STEP_US);

    assert_eq!(clamp_stretch_ratio_bps(0), MIN_STRETCH_RATIO_BPS);
    assert_eq!(clamp_stretch_ratio_bps(10_500), 10_500);
    assert_eq!(clamp_stretch_ratio_bps(25_000), MAX_ALLOWED_STRETCH_BPS);

    let mut cfg = CosseratStrandBudgetConfig {
        tick_hz: 60,
        ..CosseratStrandBudgetConfig::default()
    };
    assert_eq!(
        cfg.validate(),
        Err(CosseratBudgetError::InvalidTickHz {
            got: 60,
            expected: 120,
        })
    );
    cfg.tick_hz = 120;
    cfg.substeps_per_tick = 16;
    assert_eq!(
        cfg.validate(),
        Err(CosseratBudgetError::SubstepsOutOfRange { got: 16 })
    );
    assert!(cfg.sanitized().validate().is_ok());
}

#[test]
fn lod_thresholds_and_budgets_are_monotone_and_capped() {
    let thresholds = LodDistanceThresholds::default();
    assert_eq!(thresholds.classify_distance(0), HairSimLodTier::HeroLod0);
    assert_eq!(
        thresholds.classify_distance(3_000),
        HairSimLodTier::HeroLod0
    );
    assert_eq!(thresholds.classify_distance(3_001), HairSimLodTier::MidLod1);
    assert_eq!(
        thresholds.classify_distance(10_000),
        HairSimLodTier::MidLod1
    );
    assert_eq!(
        thresholds.classify_distance(25_000),
        HairSimLodTier::FarLod2
    );
    assert_eq!(thresholds.classify_distance(25_001), HairSimLodTier::Culled);

    let inverted = LodDistanceThresholds {
        lod0_max_mm: 12_000,
        lod1_max_mm: 5_000,
        lod2_max_mm: 3_000,
    };
    assert!(matches!(
        inverted.validate(),
        Err(CosseratBudgetError::InvalidLodThresholds { .. })
    ));
    assert!(inverted.sanitized().validate().is_ok());

    let cfg = CosseratStrandBudgetConfig::default();
    let b0 = cfg.budget_for_distance(1_000);
    let b1 = cfg.budget_for_distance(6_000);
    let b2 = cfg.budget_for_distance(15_000);
    let b3 = cfg.budget_for_distance(30_000);

    assert_eq!(b0.tier, HairSimLodTier::HeroLod0);
    assert_eq!(b1.tier, HairSimLodTier::MidLod1);
    assert_eq!(b2.tier, HairSimLodTier::FarLod2);
    assert_eq!(b3.tier, HairSimLodTier::Culled);
    assert!(b0.enable_twist_constraints);
    assert!(!b1.enable_twist_constraints);

    assert!(b0.max_strands >= b1.max_strands);
    assert!(b1.max_strands >= b2.max_strands);
    assert!(b2.max_strands >= b3.max_strands);
    assert!(b0.max_segments_per_strand >= b1.max_segments_per_strand);
    assert!(b1.max_segments_per_strand >= b2.max_segments_per_strand);
    assert!(b0.total_particles() <= MAX_PARTICLES_PER_GROOM);
    assert_eq!(b3.total_particles(), 0);

    let extreme = HairLodBudget::from_tier(
        HairSimLodTier::HeroLod0,
        MAX_GLOBAL_STRAND_BUDGET,
        MAX_SEGMENTS_PER_STRAND,
        MAX_SUBSTEPS_PER_TICK,
    );
    let extreme_mid = HairLodBudget::from_tier(
        HairSimLodTier::MidLod1,
        MAX_GLOBAL_STRAND_BUDGET,
        MAX_SEGMENTS_PER_STRAND,
        MAX_SUBSTEPS_PER_TICK,
    );
    let extreme_far = HairLodBudget::from_tier(
        HairSimLodTier::FarLod2,
        MAX_GLOBAL_STRAND_BUDGET,
        MAX_SEGMENTS_PER_STRAND,
        MAX_SUBSTEPS_PER_TICK,
    );
    assert!(extreme.total_particles() <= MAX_PARTICLES_PER_GROOM);
    assert!(extreme.max_strands >= extreme_mid.max_strands);
    assert!(extreme_mid.max_strands >= extreme_far.max_strands);
    assert_eq!(
        extreme.max_strands,
        cap_strands_for_particle_budget(
            MAX_GLOBAL_STRAND_BUDGET,
            MAX_SEGMENTS_PER_STRAND,
            MAX_PARTICLES_PER_GROOM,
        )
    );
}

#[test]
fn groom_allocation_check_and_digest_determinism() {
    let cfg = CosseratStrandBudgetConfig::default();
    let ok = cfg.check_groom_allocation(592, 16);
    assert!(ok.within_budget);
    assert_eq!(ok.effective_strands, 592);
    assert_eq!(ok.effective_segments, 16);
    assert_eq!(ok.effective_particles, compute_particle_count(592, 16));

    let over = cfg.check_groom_allocation(9_000, 48);
    assert!(!over.within_budget);
    assert_eq!(over.effective_segments, cfg.max_segments_per_strand);
    assert!(over.effective_particles <= MAX_PARTICLES_PER_GROOM);

    let max_seg_cfg = CosseratStrandBudgetConfig {
        max_segments_per_strand: MAX_SEGMENTS_PER_STRAND,
        ..cfg
    };
    let over_max = max_seg_cfg.check_groom_allocation(9_000, 48);
    assert!(!over_max.within_budget);
    assert_eq!(over_max.effective_segments, MAX_SEGMENTS_PER_STRAND);
    assert!(over_max.effective_particles <= MAX_PARTICLES_PER_GROOM);

    let tiny = cfg.check_groom_allocation(10, 0);
    assert!(!tiny.within_budget);
    assert_eq!(tiny.effective_segments, MIN_SEGMENTS_PER_STRAND);

    let d1 = cfg.digest();
    let d2 = CosseratStrandBudgetConfig::default().digest();
    assert_eq!(d1, d2);

    let altered = CosseratStrandBudgetConfig {
        substeps_per_tick: 8,
        ..cfg
    };
    assert_ne!(d1, altered.digest());
}

#[test]
fn isqrt_and_3d_capsule_clearance_enforcement() {
    assert_eq!(isqrt_u128(0), 0);
    assert_eq!(isqrt_u128(1), 1);
    assert_eq!(isqrt_u128(15), 3);
    assert_eq!(isqrt_u128(16), 4);
    assert_eq!(isqrt_u128(10_000_000_000), 100_000);
    let large = (u64::MAX as u128) * (u64::MAX as u128);
    assert_eq!(isqrt_u128(large), u64::MAX);

    let capsule = CapsuleSegmentUm {
        a: Point3Um { x: 0, y: 0, z: 0 },
        b: Point3Um {
            x: 0,
            y: 100_000,
            z: 0,
        },
        radius_um: 90_000,
    };

    // Inside capsule spine midpoint: dist = 50 mm, radius = 90 mm, clearance = 2 mm -> push 42 mm.
    let inside = Point3Um {
        x: 50_000,
        y: 50_000,
        z: 0,
    };
    assert_eq!(point_to_segment_distance_um(inside, capsule), 50_000);
    let res = evaluate_capsule_clearance_3d_um(inside, capsule, 2_000).unwrap();
    assert!(res.violated_before_projection);
    assert_eq!(res.required_dist_um, 92_000);
    assert_eq!(res.pushed_um, 42_000);
    assert_eq!(res.signed_clearance_um, 2_000);

    // Outside capsule: dist = 100 mm -> no push needed.
    let outside = Point3Um {
        x: 100_000,
        y: 50_000,
        z: 0,
    };
    let clear = evaluate_capsule_clearance_3d_um(outside, capsule, 2_000).unwrap();
    assert!(!clear.violated_before_projection);
    assert_eq!(clear.pushed_um, 0);
    assert_eq!(clear.signed_clearance_um, 10_000);

    // Out-of-bounds validation checks.
    assert_eq!(
        evaluate_capsule_clearance_3d_um(outside, capsule, MIN_CAPSULE_CLEARANCE_UM - 1),
        Err(CosseratBudgetError::ClearanceOutOfRange {
            got_um: MIN_CAPSULE_CLEARANCE_UM - 1
        })
    );
    let bad_cap = CapsuleSegmentUm {
        radius_um: MAX_CAPSULE_RADIUS_UM + 1,
        ..capsule
    };
    assert_eq!(
        evaluate_capsule_clearance_3d_um(outside, bad_cap, 2_000),
        Err(CosseratBudgetError::CapsuleRadiusOutOfRange {
            radius_um: MAX_CAPSULE_RADIUS_UM + 1
        })
    );

    // Extreme symbolic-like radial clamp check.
    let extreme = enforce_radial_clearance_um(0, u32::MAX, u32::MAX);
    assert_eq!(extreme.clamped_radius_um, MAX_CAPSULE_RADIUS_UM);
    assert_eq!(extreme.clamped_min_clearance_um, MAX_CAPSULE_CLEARANCE_UM);
    assert!(extreme.signed_clearance_um >= MIN_CAPSULE_CLEARANCE_UM);
}

#[test]
fn degenerate_zero_length_capsule_and_extreme_coords_do_not_overflow() {
    let sphere_capsule = CapsuleSegmentUm {
        a: Point3Um {
            x: i32::MAX / 2,
            y: i32::MIN / 2,
            z: 0,
        },
        b: Point3Um {
            x: i32::MAX / 2,
            y: i32::MIN / 2,
            z: 0,
        },
        radius_um: 10_000,
    };
    let far = Point3Um {
        x: i32::MIN / 2,
        y: i32::MAX / 2,
        z: 0,
    };
    let dist = point_to_segment_distance_um(far, sphere_capsule);
    assert!(dist > 1_000_000);
}

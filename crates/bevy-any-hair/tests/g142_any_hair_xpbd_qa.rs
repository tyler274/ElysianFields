//! G142 integration QA tests for `bevy-any-hair` covering strand/segment budget
//! caps, compliance/stiffness/damping clamps, 3D capsule clearance projection,
//! and deterministic configuration digests.

#![forbid(unsafe_code)]

use bevy_any_hair::{
    COSERAT_STEP_US, COSERAT_TICK_HZ, CapsuleSegmentUm, CosseratBudgetError,
    CosseratComplianceConfig, CosseratStrandBudgetConfig, HairSimLodTier, LodDistanceThresholds,
    MAX_ALLOWED_STRETCH_BPS, MAX_CAPSULE_CLEARANCE_UM, MAX_CAPSULE_RADIUS_UM, MAX_COMPLIANCE_BPS,
    MAX_GLOBAL_STRAND_BUDGET, MAX_LOD_DISTANCE_MM, MAX_MASTER_GUIDE_BUDGET,
    MAX_PARTICLES_PER_GROOM, MAX_SEGMENTS_PER_STRAND, MIN_CAPSULE_CLEARANCE_UM,
    MIN_SEGMENTS_PER_STRAND, MIN_STRETCH_RATIO_BPS, Point3Um, clamp_capsule_radius_um,
    clamp_clearance_um, clamp_compliance_bps, clamp_stretch_ratio_bps, clamp_substeps,
    compute_particle_count, effective_stiffness_bps, evaluate_capsule_clearance_3d_um,
    substep_dt_us,
};

#[test]
fn strand_segment_and_particle_budget_caps_fail_closed_and_sanitize() {
    let default_cfg = CosseratStrandBudgetConfig::default();
    assert!(default_cfg.validate().is_ok());

    assert_eq!(
        CosseratStrandBudgetConfig {
            tick_hz: 60,
            ..default_cfg
        }
        .validate(),
        Err(CosseratBudgetError::InvalidTickHz {
            got: 60,
            expected: COSERAT_TICK_HZ
        })
    );
    assert_eq!(
        CosseratStrandBudgetConfig {
            max_global_strands: MAX_GLOBAL_STRAND_BUDGET + 1,
            ..default_cfg
        }
        .validate(),
        Err(CosseratBudgetError::StrandCapExceeded {
            strands: MAX_GLOBAL_STRAND_BUDGET + 1,
            max_strands: MAX_GLOBAL_STRAND_BUDGET
        })
    );
    assert_eq!(
        CosseratStrandBudgetConfig {
            max_master_guides: MAX_MASTER_GUIDE_BUDGET + 1,
            ..default_cfg
        }
        .validate(),
        Err(CosseratBudgetError::MasterGuideCapExceeded {
            got: MAX_MASTER_GUIDE_BUDGET + 1
        })
    );
    assert_eq!(
        CosseratStrandBudgetConfig {
            max_segments_per_strand: MAX_SEGMENTS_PER_STRAND + 1,
            ..default_cfg
        }
        .validate(),
        Err(CosseratBudgetError::SegmentCountOutOfRange {
            segments: MAX_SEGMENTS_PER_STRAND + 1
        })
    );
    assert_eq!(
        CosseratStrandBudgetConfig {
            max_particles_per_groom: MAX_PARTICLES_PER_GROOM + 1,
            ..default_cfg
        }
        .validate(),
        Err(CosseratBudgetError::ParticleBudgetExceeded {
            particles: MAX_PARTICLES_PER_GROOM + 1,
            max_particles: MAX_PARTICLES_PER_GROOM
        })
    );

    let extreme = CosseratStrandBudgetConfig {
        tick_hz: 0,
        max_global_strands: u32::MAX,
        max_master_guides: u32::MAX,
        max_segments_per_strand: u16::MAX,
        max_particles_per_groom: u32::MAX,
        substeps_per_tick: 0,
        min_capsule_clearance_um: 0,
        max_stretch_ratio_bps: u16::MAX,
        compliance: CosseratComplianceConfig {
            stretch_bps: u16::MAX,
            bend_bps: u16::MAX,
            twist_bps: u16::MAX,
            tether_bps: u16::MAX,
            damping_bps: u16::MAX,
        },
        lod_thresholds: LodDistanceThresholds {
            lod0_max_mm: u32::MAX,
            lod1_max_mm: 100,
            lod2_max_mm: 50,
        },
    };
    let clean = extreme.sanitized();
    assert!(clean.validate().is_ok());
    assert_eq!(clean.max_global_strands, MAX_GLOBAL_STRAND_BUDGET);
    assert_eq!(clean.max_master_guides, MAX_MASTER_GUIDE_BUDGET);
    assert_eq!(clean.max_segments_per_strand, MAX_SEGMENTS_PER_STRAND);
    assert_eq!(clean.lod_thresholds.lod2_max_mm, MAX_LOD_DISTANCE_MM);
    assert_eq!(compute_particle_count(0, 16), 0);
    assert_eq!(compute_particle_count(u32::MAX, u16::MAX), u32::MAX);

    let over = clean.check_groom_allocation(MAX_GLOBAL_STRAND_BUDGET, MAX_SEGMENTS_PER_STRAND);
    assert!(!over.within_budget);
    assert!(over.effective_particles <= MAX_PARTICLES_PER_GROOM);
    assert!(over.effective_segments >= MIN_SEGMENTS_PER_STRAND);
}

#[test]
fn compliance_damping_substeps_and_lod_monotonicity_clamps() {
    for raw in [0u16, 150, 5_000, MAX_COMPLIANCE_BPS, u16::MAX] {
        let comp = clamp_compliance_bps(raw);
        let stiff = effective_stiffness_bps(raw);
        assert!(comp <= MAX_COMPLIANCE_BPS);
        assert_eq!(comp + stiff, MAX_COMPLIANCE_BPS);
    }

    assert_eq!(clamp_stretch_ratio_bps(0), MIN_STRETCH_RATIO_BPS);
    assert_eq!(clamp_stretch_ratio_bps(u16::MAX), MAX_ALLOWED_STRETCH_BPS);

    for raw_sub in [0u16, 1, 4, 8, 99] {
        let sub = clamp_substeps(raw_sub);
        let dt = substep_dt_us(raw_sub);
        assert!(dt > 0);
        assert!(dt * u32::from(sub) <= COSERAT_STEP_US);
    }

    let cfg = CosseratStrandBudgetConfig::default();
    let d_a = cfg.digest();
    let d_b = cfg.digest();
    assert_eq!(d_a, d_b);
    let tweaked = CosseratStrandBudgetConfig {
        substeps_per_tick: cfg.substeps_per_tick + 1,
        ..cfg
    };
    assert_ne!(d_a, tweaked.digest());

    let b0 = cfg.budget_for_distance(500);
    let b1 = cfg.budget_for_distance(5_000);
    let b2 = cfg.budget_for_distance(15_000);
    let bc = cfg.budget_for_distance(50_000);
    assert_eq!(b0.tier, HairSimLodTier::HeroLod0);
    assert_eq!(b1.tier, HairSimLodTier::MidLod1);
    assert_eq!(b2.tier, HairSimLodTier::FarLod2);
    assert_eq!(bc.tier, HairSimLodTier::Culled);
    assert!(b0.max_strands >= b1.max_strands && b1.max_strands >= b2.max_strands);
    assert_eq!(bc.max_strands, 0);
}

#[test]
fn capsule_clearance_3d_projection_and_error_bounds() {
    let seg = CapsuleSegmentUm {
        a: Point3Um { x: 0, y: 0, z: 0 },
        b: Point3Um {
            x: 0,
            y: 100_000,
            z: 0,
        },
        radius_um: 80_000,
    };
    let inside = Point3Um {
        x: 10_000,
        y: 50_000,
        z: 0,
    };
    let proj = evaluate_capsule_clearance_3d_um(inside, seg, 2_000).expect("valid clearance");
    assert!(proj.violated_before_projection);
    assert!(proj.pushed_um > 0);
    assert!(proj.signed_clearance_um >= 2_000);

    assert_eq!(
        evaluate_capsule_clearance_3d_um(
            inside,
            CapsuleSegmentUm {
                radius_um: MAX_CAPSULE_RADIUS_UM + 1,
                ..seg
            },
            2_000
        ),
        Err(CosseratBudgetError::CapsuleRadiusOutOfRange {
            radius_um: MAX_CAPSULE_RADIUS_UM + 1
        })
    );
    assert_eq!(
        evaluate_capsule_clearance_3d_um(inside, seg, MIN_CAPSULE_CLEARANCE_UM - 1),
        Err(CosseratBudgetError::ClearanceOutOfRange {
            got_um: MIN_CAPSULE_CLEARANCE_UM - 1
        })
    );
    assert_eq!(clamp_clearance_um(0), MIN_CAPSULE_CLEARANCE_UM);
    assert_eq!(clamp_clearance_um(u32::MAX), MAX_CAPSULE_CLEARANCE_UM);
    assert_eq!(clamp_capsule_radius_um(u32::MAX), MAX_CAPSULE_RADIUS_UM);
}

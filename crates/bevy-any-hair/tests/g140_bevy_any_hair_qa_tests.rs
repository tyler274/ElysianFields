//! Integration QA tests for `bevy-any-hair` groom generation, Cosserat strand
//! budget/clearance bounds, multi-LOD card monotonicity, and deterministic export.

#![forbid(unsafe_code)]

use bevy_any_hair::{
    AnyHairConfig, COSERAT_STEP_US, COSERAT_TICK_HZ, CapsuleSegmentUm, CosseratBudgetError,
    CosseratStrandBudgetConfig, DEFAULT_MASTER_GUIDE_COUNT, GuideConfig, GuideError,
    HairAtlasConfig, HairFlowField, HairLodBudget, HairSimLodTier, LodDistanceThresholds,
    MAX_ALLOWED_STRETCH_BPS, MAX_CAPSULE_CLEARANCE_UM, MAX_COMPLIANCE_BPS,
    MAX_GLOBAL_STRAND_BUDGET, MAX_MASTER_GUIDE_COUNT, MAX_PARTICLES_PER_GROOM,
    MAX_SUBSTEPS_PER_TICK, MIN_CAPSULE_CLEARANCE_UM, MIN_MASTER_GUIDE_COUNT, MIN_STRETCH_RATIO_BPS,
    MIN_SUBSTEPS_PER_TICK, Point3Um, ScalpEllipsoid, ScalpProxy, build_groom_manifest,
    build_hair_groom, cap_strands_for_particle_budget, clamp_clearance_um, clamp_compliance_bps,
    clamp_stretch_ratio_bps, clamp_substeps, compute_particle_count, effective_stiffness_bps,
    enforce_radial_clearance_um, evaluate_capsule_clearance_3d_um, export_cards_obj,
    export_groom_manifest_json, generate_guides_and_children, isqrt_u128, substep_dt_us,
};

#[test]
fn cosserat_compliance_substeps_stretch_and_particle_budget_bounds() {
    for raw in [0u16, 150, 5_000, MAX_COMPLIANCE_BPS, u16::MAX] {
        let comp = clamp_compliance_bps(raw);
        let stiff = effective_stiffness_bps(raw);
        assert!(comp <= MAX_COMPLIANCE_BPS);
        assert_eq!(comp + stiff, MAX_COMPLIANCE_BPS);
    }

    assert_eq!(clamp_substeps(0), MIN_SUBSTEPS_PER_TICK);
    assert_eq!(clamp_substeps(u16::MAX), MAX_SUBSTEPS_PER_TICK);
    assert_eq!(substep_dt_us(1), COSERAT_STEP_US);
    assert_eq!(substep_dt_us(4), COSERAT_STEP_US / 4);

    assert_eq!(clamp_stretch_ratio_bps(0), MIN_STRETCH_RATIO_BPS);
    assert_eq!(clamp_stretch_ratio_bps(u16::MAX), MAX_ALLOWED_STRETCH_BPS);
    assert_eq!(clamp_clearance_um(0), MIN_CAPSULE_CLEARANCE_UM);
    assert_eq!(clamp_clearance_um(u32::MAX), MAX_CAPSULE_CLEARANCE_UM);

    assert_eq!(compute_particle_count(0, 16), 0);
    assert_eq!(compute_particle_count(10, 16), 170);
    let capped = cap_strands_for_particle_budget(u32::MAX, 32, MAX_PARTICLES_PER_GROOM);
    assert!(compute_particle_count(capped, 32) <= MAX_PARTICLES_PER_GROOM);

    let cfg = CosseratStrandBudgetConfig::default();
    assert!(cfg.validate().is_ok());
    assert_eq!(cfg.digest(), cfg.digest());

    let bad_tick = CosseratStrandBudgetConfig {
        tick_hz: COSERAT_TICK_HZ + 1,
        ..cfg
    };
    assert!(matches!(
        bad_tick.validate(),
        Err(CosseratBudgetError::InvalidTickHz { .. })
    ));
    let bad_sub = CosseratStrandBudgetConfig {
        substeps_per_tick: MAX_SUBSTEPS_PER_TICK + 1,
        ..cfg
    };
    assert!(matches!(
        bad_sub.validate(),
        Err(CosseratBudgetError::SubstepsOutOfRange { .. })
    ));
    let bad_strands = CosseratStrandBudgetConfig {
        max_global_strands: MAX_GLOBAL_STRAND_BUDGET + 1,
        ..cfg
    };
    assert!(matches!(
        bad_strands.validate(),
        Err(CosseratBudgetError::StrandCapExceeded { .. })
    ));
    let bad_particles = CosseratStrandBudgetConfig {
        max_particles_per_groom: MAX_PARTICLES_PER_GROOM + 1,
        ..cfg
    };
    assert!(matches!(
        bad_particles.validate(),
        Err(CosseratBudgetError::ParticleBudgetExceeded { .. })
    ));

    // Sanitized config always validates cleanly.
    let insane = CosseratStrandBudgetConfig {
        tick_hz: 999,
        max_global_strands: u32::MAX,
        max_master_guides: u32::MAX,
        max_segments_per_strand: u16::MAX,
        max_particles_per_groom: u32::MAX,
        substeps_per_tick: u16::MAX,
        min_capsule_clearance_um: 0,
        max_stretch_ratio_bps: u16::MAX,
        compliance: cfg.compliance,
        lod_thresholds: LodDistanceThresholds {
            lod0_max_mm: 50_000,
            lod1_max_mm: 10_000,
            lod2_max_mm: 1_000,
        },
    };
    assert!(insane.sanitized().validate().is_ok());
}

#[test]
fn lod_distance_classification_and_capsule_clearance_non_penetration() {
    let lods = LodDistanceThresholds::default();
    assert!(lods.validate().is_ok());
    assert_eq!(lods.classify_distance(0), HairSimLodTier::HeroLod0);
    assert_eq!(
        lods.classify_distance(lods.lod0_max_mm),
        HairSimLodTier::HeroLod0
    );
    assert_eq!(
        lods.classify_distance(lods.lod0_max_mm + 1),
        HairSimLodTier::MidLod1
    );
    assert_eq!(
        lods.classify_distance(lods.lod1_max_mm + 1),
        HairSimLodTier::FarLod2
    );
    assert_eq!(
        lods.classify_distance(lods.lod2_max_mm + 1),
        HairSimLodTier::Culled
    );

    let b0 = HairLodBudget::from_tier(HairSimLodTier::HeroLod0, 592, 16, 4);
    let b1 = HairLodBudget::from_tier(HairSimLodTier::MidLod1, 592, 16, 4);
    let b2 = HairLodBudget::from_tier(HairSimLodTier::FarLod2, 592, 16, 4);
    let bc = HairLodBudget::from_tier(HairSimLodTier::Culled, 592, 16, 4);
    assert!(b0.total_particles() >= b1.total_particles());
    assert!(b1.total_particles() >= b2.total_particles());
    assert_eq!(bc.total_particles(), 0);
    assert!(b0.total_particles() <= MAX_PARTICLES_PER_GROOM);

    assert_eq!(isqrt_u128(0), 0);
    assert_eq!(isqrt_u128(15), 3);
    assert_eq!(isqrt_u128(16), 4);
    assert_eq!(isqrt_u128(100_000_000), 10_000);

    let proj = enforce_radial_clearance_um(1_000, 80_000, 2_000);
    assert!(proj.violated_before_projection);
    assert!(proj.signed_clearance_um >= proj.clamped_min_clearance_um);
    assert_eq!(proj.projected_dist_um, 82_000);

    let capsule = CapsuleSegmentUm {
        a: Point3Um { x: 0, y: 0, z: 0 },
        b: Point3Um {
            x: 0,
            y: 100_000,
            z: 0,
        },
        radius_um: 50_000,
    };
    let res = evaluate_capsule_clearance_3d_um(
        Point3Um {
            x: 10_000,
            y: 50_000,
            z: 0,
        },
        capsule,
        2_000,
    )
    .expect("capsule clearance");
    assert!(res.violated_before_projection);
    assert!(res.signed_clearance_um >= res.clamped_min_clearance_um);
}

#[test]
fn guide_generation_bounds_and_end_to_end_groom_export() {
    let scalp = ScalpProxy::uv_sphere(ScalpEllipsoid::default(), 10, 14);
    let flow = HairFlowField::center_part_layered();

    let too_few = GuideConfig {
        master_guide_count: MIN_MASTER_GUIDE_COUNT - 1,
        ..GuideConfig::default()
    };
    assert!(matches!(
        generate_guides_and_children(&scalp, &flow, Default::default(), None, &too_few),
        Err(GuideError::InvalidMasterGuideCount(_))
    ));
    let too_many = GuideConfig {
        master_guide_count: MAX_MASTER_GUIDE_COUNT + 1,
        ..GuideConfig::default()
    };
    assert!(matches!(
        generate_guides_and_children(&scalp, &flow, Default::default(), None, &too_many),
        Err(GuideError::InvalidMasterGuideCount(_))
    ));

    let cfg = AnyHairConfig {
        guides: GuideConfig {
            master_guide_count: DEFAULT_MASTER_GUIDE_COUNT,
            points_per_guide: 10,
            children_per_guide: 2,
            ..GuideConfig::default()
        },
        atlas: HairAtlasConfig {
            width: 64,
            height: 64,
            columns: 4,
            ..HairAtlasConfig::default()
        },
        ..AnyHairConfig::default()
    };
    let groom = build_hair_groom(scalp, flow, None, cfg).expect("build hair groom");
    assert_eq!(
        groom.strands.master_guides.len(),
        DEFAULT_MASTER_GUIDE_COUNT
    );
    assert!(groom.cards.is_monotonic());
    assert!(groom.cards.lod0.triangle_count() > 0);
    assert!(groom.cards.lod2.triangle_count() > 0);

    for v in &groom.cards.lod0.vertices {
        assert!(v.position.is_finite());
        assert!(v.uv[0].is_finite() && (0.0..=1.0).contains(&v.uv[0]));
        assert!(v.uv[1].is_finite() && (0.0..=1.0).contains(&v.uv[1]));
        assert!((0.0..=1.0).contains(&v.xpbd_bind_u));
        assert!((0.0..=1.0).contains(&v.xpbd_surface_hold));
    }

    let obj = export_cards_obj(&groom.cards.lod2, "hair_lod2");
    assert!(obj.is_ascii() && obj.contains("v ") && obj.contains("f "));

    let m1 = build_groom_manifest(&groom);
    let m2 = build_groom_manifest(&groom);
    assert_eq!(m1, m2);
    let json = export_groom_manifest_json(&groom).expect("manifest json");
    assert!(json.is_ascii());
}

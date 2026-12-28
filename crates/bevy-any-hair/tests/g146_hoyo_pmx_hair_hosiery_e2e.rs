#![forbid(unsafe_code)]
//! G146.9 end-to-end offline QA tests for `bevy-any-hair`:
//! - Grooming pipeline across presets produces finite, bounded strands and monotonic LODs
//! - Deterministic Wavefront OBJ and JSON manifest digests
//! - `GuideConfig::validate` rejects non-finite and out-of-range hair parameters
//! - Pure-integer Cosserat strand budget and capsule clearance enforcement

use bevy_any_hair::{
    AnyHairConfig, CapsuleSegmentUm, DEFAULT_MASTER_GUIDE_COUNT, GuideConfig, GuideError,
    HairFlowField, HairLodBudget, HairSimLodTier, MAX_GLOBAL_STRAND_BUDGET,
    MAX_PARTICLES_PER_GROOM, Point3Um, ScalpEllipsoid, ScalpProxy, SolidHairMesh, build_hair_groom,
    evaluate_capsule_clearance_3d_um, export_cards_obj, export_groom_manifest_json, fnv1a_64,
};

#[test]
fn groom_presets_produce_finite_monotone_lods_and_deterministic_outputs() {
    let scalp = ScalpProxy::uv_sphere(ScalpEllipsoid::default(), 10, 16);
    let solid = SolidHairMesh::synthetic_shell(&scalp, 0.025, 0.28);
    let cfg = AnyHairConfig {
        guides: GuideConfig {
            master_guide_count: DEFAULT_MASTER_GUIDE_COUNT,
            ..GuideConfig::default()
        },
        ..AnyHairConfig::default()
    };

    for flow in [
        HairFlowField::center_part_layered(),
        HairFlowField::twin_tails_with_bangs(),
        HairFlowField::braided_side_part(),
    ] {
        let groom_a = build_hair_groom(scalp.clone(), flow.clone(), Some(&solid), cfg.clone())
            .expect("build groom a");
        let groom_b = build_hair_groom(scalp.clone(), flow, Some(&solid), cfg.clone())
            .expect("build groom b");

        assert_eq!(
            groom_a.strands.master_guides.len(),
            DEFAULT_MASTER_GUIDE_COUNT
        );
        assert!(groom_a.cards.lod0.triangle_count() >= groom_a.cards.lod1.triangle_count());
        assert!(groom_a.cards.lod1.triangle_count() >= groom_a.cards.lod2.triangle_count());

        for g in &groom_a.strands.master_guides {
            assert!(
                g.points
                    .iter()
                    .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
            );
            assert!(
                g.xpbd_bind_u
                    .iter()
                    .all(|u| u.is_finite() && (0.0..=1.0).contains(u))
            );
            assert!(
                g.xpbd_surface_hold
                    .iter()
                    .all(|h| h.is_finite() && (0.0..=1.0).contains(h))
            );
        }

        let obj_a = export_cards_obj(&groom_a.cards.lod0, "hair_e2e");
        let obj_b = export_cards_obj(&groom_b.cards.lod0, "hair_e2e");
        assert!(obj_a.is_ascii());
        assert_eq!(fnv1a_64(obj_a.as_bytes()), fnv1a_64(obj_b.as_bytes()));

        let json_a = export_groom_manifest_json(&groom_a).expect("manifest a");
        let json_b = export_groom_manifest_json(&groom_b).expect("manifest b");
        assert!(json_a.is_ascii());
        assert_eq!(fnv1a_64(json_a.as_bytes()), fnv1a_64(json_b.as_bytes()));
    }
}

#[test]
fn guide_config_rejects_non_finite_and_out_of_range_parameters() {
    assert!(matches!(
        GuideConfig {
            flyaway_ratio: f32::NAN,
            ..GuideConfig::default()
        }
        .validate(),
        Err(GuideError::InvalidParam {
            field: "flyaway_ratio",
            ..
        })
    ));

    assert!(matches!(
        GuideConfig {
            flyaway_ratio: 1.5,
            ..GuideConfig::default()
        }
        .validate(),
        Err(GuideError::InvalidParam {
            field: "flyaway_ratio",
            ..
        })
    ));

    assert!(matches!(
        GuideConfig {
            clump_radius: -0.01,
            ..GuideConfig::default()
        }
        .validate(),
        Err(GuideError::InvalidParam {
            field: "clump_radius",
            ..
        })
    ));

    assert!(matches!(
        GuideConfig {
            clump_tightness: 1.2,
            ..GuideConfig::default()
        }
        .validate(),
        Err(GuideError::InvalidParam {
            field: "clump_tightness",
            ..
        })
    ));

    assert!(matches!(
        GuideConfig {
            curl_amplitude: f32::INFINITY,
            ..GuideConfig::default()
        }
        .validate(),
        Err(GuideError::InvalidParam {
            field: "curl_amplitude",
            ..
        })
    ));

    assert!(matches!(
        GuideConfig {
            curl_frequency: -1.0,
            ..GuideConfig::default()
        }
        .validate(),
        Err(GuideError::InvalidParam {
            field: "curl_frequency",
            ..
        })
    ));

    assert!(matches!(
        GuideConfig {
            min_clearance: -0.001,
            ..GuideConfig::default()
        }
        .validate(),
        Err(GuideError::InvalidParam {
            field: "min_clearance",
            ..
        })
    ));
}

#[test]
fn strand_budget_and_capsule_clearance_stay_bounded() {
    let lod0 = HairLodBudget::from_tier(HairSimLodTier::HeroLod0, u32::MAX, u16::MAX, u16::MAX);
    assert!(lod0.max_strands <= MAX_GLOBAL_STRAND_BUDGET);
    assert!(lod0.total_particles() <= MAX_PARTICLES_PER_GROOM);

    let capsule = CapsuleSegmentUm {
        a: Point3Um { x: 0, y: 0, z: 0 },
        b: Point3Um {
            x: 0,
            y: 200_000,
            z: 0,
        },
        radius_um: 85_000,
    };
    let proj = evaluate_capsule_clearance_3d_um(
        Point3Um {
            x: 20_000,
            y: 100_000,
            z: 0,
        },
        capsule,
        2_500,
    )
    .expect("valid clearance evaluation");
    assert!(proj.violated_before_projection);
    assert!(proj.projected_dist_um >= proj.required_dist_um);
    assert!(proj.signed_clearance_um >= 2_500);
}

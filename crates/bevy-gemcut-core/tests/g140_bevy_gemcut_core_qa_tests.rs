//! Integration QA for `bevy-gemcut-core`: GemCAD `.asc`/`.gem`/`.gcs` parser
//! round-trips and fail-closed checks, facet geometry / symmetry expansion / mesh
//! export invariants, and spectral optical score & intaglio relief bounds.

#![forbid(unsafe_code)]

use bevy_gemcut_core::{
    GemFormatError, GemcadOpticsBoundsError, GemcadOpticsInput, IntaglioMode, MeritWeights,
    MineralKind, OPTICS_SCORE_MAX_BPS, PresetCut, RaytraceConfig, build_gem_mesh,
    compute_merit_score, critical_angle_rad, dispersion_fire_bps_pure,
    evaluate_gemcad_intaglio_optics, expand_symmetry_steps, export_obj, export_stl_binary,
    fresnel_unpolarized, mineral_profiles, parse_asc, parse_gcs, parse_gem_binary, serialize_asc,
    serialize_gcs, serialize_gem_binary, snell_critical_angle_mdeg_pure, trace_gem_optics,
};

#[test]
fn gemcad_asc_gem_and_gcs_roundtrip_and_reject_malformed_inputs() {
    for preset in [
        PresetCut::RoundBrilliant,
        PresetCut::Emerald,
        PresetCut::Princess,
    ] {
        let design = preset.to_design().expect("preset parses");

        let asc = serialize_asc(&design);
        let from_asc = parse_asc(&asc).expect("asc round-trips");
        assert_eq!(from_asc.gear, design.gear);
        assert_eq!(from_asc.symmetry, design.symmetry);
        assert_eq!(from_asc.tiers.len(), design.tiers.len());

        let gem = serialize_gem_binary(&design);
        let from_gem = parse_gem_binary(&gem).expect("gem binary round-trips");
        assert_eq!(from_gem, design);

        let gcs = serialize_gcs(&design);
        let from_gcs = parse_gcs(&gcs).expect("gcs xml round-trips");
        assert_eq!(from_gcs.gear, design.gear);
        assert_eq!(from_gcs.tiers.len(), design.tiers.len());
    }

    // Fail-closed malformed input checks.
    assert_eq!(parse_asc(""), Err(GemFormatError::EmptyInput));
    assert!(matches!(
        parse_asc("BadHeader 1.0\n"),
        Err(GemFormatError::InvalidHeader(_))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\ng 0 0\n"),
        Err(GemFormatError::InvalidGear(0))
    ));
    assert!(matches!(
        parse_gem_binary(&[0_u8; 4]),
        Err(GemFormatError::BinaryTooShort { .. })
    ));
    assert!(matches!(parse_gcs(""), Err(GemFormatError::EmptyInput)));
}

#[test]
fn facet_geometry_symmetry_expansion_and_mesh_exports_stay_valid() {
    assert_eq!(
        expand_symmetry_steps(96, 8, 96),
        Ok(vec![12, 24, 36, 48, 60, 72, 84, 96])
    );
    assert_eq!(expand_symmetry_steps(64, 4, 1), Ok(vec![1, 17, 33, 49]));
    assert_eq!(
        expand_symmetry_steps(120, 6, 1),
        Ok(vec![1, 21, 41, 61, 81, 101])
    );
    assert_eq!(
        expand_symmetry_steps(72, 8, 1),
        Err(GemcadOpticsBoundsError::UnsupportedIndexGear { gear: 72 })
    );
    assert_eq!(
        expand_symmetry_steps(96, 7, 1),
        Err(GemcadOpticsBoundsError::InvalidSymmetryFold { fold: 7, gear: 96 })
    );

    let design = PresetCut::RoundBrilliant
        .to_design()
        .expect("round brilliant");
    let mesh = build_gem_mesh(&design).expect("polyhedron mesh builds");
    assert!(!mesh.faces.is_empty());
    assert!(mesh.metrics.volume_mm3.is_finite() && mesh.metrics.volume_mm3 > 0.0);
    assert!(mesh.metrics.is_watertight);
    assert!(mesh.metrics.is_bounded);

    for face in &mesh.faces {
        assert!(face.vertices.len() >= 3);
        assert!(face.normal.is_finite());
        for v in &face.vertices {
            assert!(v.is_finite());
        }
    }

    let obj = export_obj(&mesh, "round_brilliant");
    assert!(obj.contains("\nv ") && obj.contains("\nf "));

    let stl_bin = export_stl_binary(&mesh);
    assert!(stl_bin.len() >= 84);
    let tri_count = u32::from_le_bytes([stl_bin[80], stl_bin[81], stl_bin[82], stl_bin[83]]);
    assert!(tri_count > 0);
    assert_eq!(stl_bin.len(), 84 + (tri_count as usize) * 50);
}

#[test]
fn optical_scores_snell_dispersion_and_intaglio_bounds_hold() {
    let profiles = mineral_profiles();
    assert!(profiles.len() >= 12);
    let diamond_prof = profiles
        .iter()
        .find(|p| p.kind == MineralKind::Diamond)
        .expect("diamond profile");
    let quartz_prof = profiles
        .iter()
        .find(|p| p.kind == MineralKind::Quartz)
        .expect("quartz profile");

    // Physical critical-angle and Fresnel bounds.
    let crit_d = critical_angle_rad(diamond_prof.refractive_index, 1.0);
    let crit_q = critical_angle_rad(quartz_prof.refractive_index, 1.0);
    assert!(crit_d.is_finite() && crit_q.is_finite());
    assert!(crit_d < crit_q);
    assert!(snell_critical_angle_mdeg_pure(2_417) < snell_critical_angle_mdeg_pure(1_544));
    assert!(dispersion_fire_bps_pure(2_417, 44) > dispersion_fire_bps_pure(1_544, 13));

    for cos_i in [0.0_f64, 0.25, 0.5, 0.75, 1.0] {
        let f = fresnel_unpolarized(cos_i, 1.0, diamond_prof.refractive_index);
        assert!(f.is_finite() && (0.0..=1.0).contains(&f));
    }

    // Deterministic spectral raytrace on Round Brilliant.
    let design = PresetCut::RoundBrilliant
        .to_design()
        .expect("round brilliant");
    let mesh = build_gem_mesh(&design).expect("mesh builds");
    let cfg = RaytraceConfig {
        grid_res: 14,
        max_bounces: 10,
        spectral_samples: 5,
        tilt_angles_deg: vec![0.0, 10.0],
    };
    let d_optics = trace_gem_optics(&mesh, diamond_prof, &cfg);
    let q_optics = trace_gem_optics(&mesh, quartz_prof, &cfg);
    assert!(d_optics.rays_traced > 0 && q_optics.rays_traced > 0);
    assert!(d_optics.fire > q_optics.fire);
    let merit = compute_merit_score(&d_optics, &MeritWeights::default());
    assert!(merit.is_finite());

    // Intaglio relief thickness & mode bonus invariants.
    let base = GemcadOpticsInput {
        index_gear: 96,
        symmetry_fold: 8,
        base_index: 96,
        ri_milli: 2_417,
        dispersion_milli: 44,
        host_thickness_um: 3_000,
        relief_depth_um: 1_200,
        mode: IntaglioMode::FrontTableIntaglio,
        iso_bps: 8_500,
        cos_bps: 8_000,
    };
    let front = evaluate_gemcad_intaglio_optics(base).expect("front intaglio");
    let essex = evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
        mode: IntaglioMode::EssexDomeReverseIntaglio,
        ..base
    })
    .expect("essex intaglio");
    assert!(essex.optical_ascendancy_bps > front.optical_ascendancy_bps);
    assert!(essex.optical_ascendancy_bps <= OPTICS_SCORE_MAX_BPS);

    assert_eq!(
        evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
            host_thickness_um: 1_000,
            relief_depth_um: 950,
            ..base
        }),
        Err(GemcadOpticsBoundsError::ReliefDepthOutOfRange {
            depth_um: 950,
            max_allowed_um: 800,
        })
    );
}

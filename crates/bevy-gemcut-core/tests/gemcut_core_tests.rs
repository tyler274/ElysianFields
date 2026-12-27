use bevy_gemcut_core::{
    FRAUNHOFER_C_UM, FRAUNHOFER_D_UM, FRAUNHOFER_F_UM, FacetTier, GemDesign, GemFormatError,
    MineralKind, MineralProfile, OptimizationConfig, PresetCut, RaytraceConfig, SymmetrySpec,
    build_gem_mesh, compute_merit_score, export_obj, export_stl_ascii, export_stl_binary,
    facet_normal, mandrel_for_pavilion_facet, mineral_profiles, optimize_crown_pavilion_angles,
    parse_asc, parse_gcs, parse_gem_binary, realign_tier_to_meetpoint, rescale_design_for_ri,
    serialize_asc, serialize_gcs, serialize_gem_binary, solve_meetpoint_distance,
    solve_three_plane_vertex, subtract_mandrel_from_mesh, tangent_ratio_scale_angle,
    tessellate_mandrel_cap, trace_gem_optics,
};

#[test]
fn asc_round_trip_preserves_design() {
    let original = PresetCut::RoundBrilliant
        .to_design()
        .expect("round brilliant preset should parse");
    let encoded = serialize_asc(&original);
    let decoded = parse_asc(&encoded).expect("round-tripped asc should parse");
    assert_eq!(original.gear, decoded.gear);
    assert_eq!(original.symmetry, decoded.symmetry);
    assert!((original.refractive_index - decoded.refractive_index).abs() < 1.0e-6);
    assert_eq!(original.tiers.len(), decoded.tiers.len());
    for (a, b) in original.tiers.iter().zip(decoded.tiers.iter()) {
        assert!((a.angle_deg - b.angle_deg).abs() < 1.0e-6);
        assert!((a.distance - b.distance).abs() < 1.0e-6);
        assert_eq!(a.indices, b.indices);
        assert_eq!(a.name, b.name);
    }
    assert_eq!(original.notes, decoded.notes);
}

#[test]
fn asc_rejects_malformed_inputs() {
    assert_eq!(parse_asc(""), Err(GemFormatError::EmptyInput));
    assert!(matches!(
        parse_asc("NotGemCad 1.0\n"),
        Err(GemFormatError::InvalidHeader(_))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\ng 0 0\n"),
        Err(GemFormatError::InvalidGear(0))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\ny 0 y\n"),
        Err(GemFormatError::InvalidSymmetryFold(0))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\na 95 1.0 0\n"),
        Err(GemFormatError::InvalidDirective { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\nn Orphan\n"),
        Err(GemFormatError::InvalidDirective { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\nz unknown\n"),
        Err(GemFormatError::InvalidDirective { .. })
    ));
}

#[test]
fn gem_binary_round_trip_and_bounds_safety() {
    let original = PresetCut::Emerald
        .to_design()
        .expect("emerald preset should parse");
    let bytes = serialize_gem_binary(&original);
    let decoded = parse_gem_binary(&bytes).expect("binary round-trip should succeed");
    assert_eq!(original, decoded);

    // Too short
    assert!(matches!(
        parse_gem_binary(&bytes[..8]),
        Err(GemFormatError::BinaryTooShort { .. })
    ));

    // Invalid magic
    let mut bad_magic = bytes.clone();
    bad_magic[0] = b'X';
    assert!(matches!(
        parse_gem_binary(&bad_magic),
        Err(GemFormatError::BinaryInvalidMagic { .. })
    ));

    // Unsupported version
    let mut bad_ver = bytes.clone();
    bad_ver[4] = 99;
    assert!(matches!(
        parse_gem_binary(&bad_ver),
        Err(GemFormatError::BinaryUnsupportedVersion(_))
    ));

    // Excessive tier count
    let mut bad_count = bytes.clone();
    bad_count[31..35].copy_from_slice(&9999u32.to_le_bytes());
    assert!(matches!(
        parse_gem_binary(&bad_count),
        Err(GemFormatError::BinaryInvalidCount { .. })
    ));

    // Non-finite RI
    let mut nan_ri = bytes.clone();
    nan_ri[23..31].copy_from_slice(&f64::NAN.to_le_bytes());
    assert!(matches!(
        parse_gem_binary(&nan_ri),
        Err(GemFormatError::BinaryNonFinite { .. })
    ));

    // Every truncated prefix fails cleanly with zero panics
    for cut in 0..bytes.len() {
        let err = parse_gem_binary(&bytes[..cut]);
        assert!(err.is_err(), "truncated length {cut} must return Err");
    }
}

#[test]
fn gcs_xml_round_trip_and_entity_escaping() {
    let design = GemDesign {
        format_version: "1.0".to_string(),
        title: Some("Alpha & Beta <Cut>".to_string()),
        gear: 96,
        offset: 0.5,
        symmetry: SymmetrySpec {
            fold: 8,
            mirror: true,
        },
        refractive_index: 2.15,
        headers: vec!["Designer \"A\" & 'B'".to_string()],
        footers: vec!["End note".to_string()],
        notes: vec!["Polish <fine>".to_string()],
        tiers: vec![
            FacetTier {
                angle_deg: 90.0,
                distance: 1.0,
                indices: vec![3.0],
                name: Some("Girdle & Rim".to_string()),
            },
            FacetTier {
                angle_deg: -41.0,
                distance: 0.67,
                indices: vec![0.0],
                name: Some("Pavilion".to_string()),
            },
            FacetTier {
                angle_deg: 0.0,
                distance: 0.32,
                indices: vec![0.0],
                name: Some("Table".to_string()),
            },
        ],
    };

    let xml = serialize_gcs(&design);
    assert!(xml.contains("&amp;"));
    assert!(xml.contains("&lt;Cut&gt;"));
    let parsed = parse_gcs(&xml).expect("gcs round-trip should parse");
    assert_eq!(design, parsed);

    assert!(matches!(
        parse_gcs("<WrongRoot/>"),
        Err(GemFormatError::XmlMalformed(_))
    ));
    assert!(matches!(
        parse_gcs("<GemDesign><Meta gear=\"96\" ri=\"1.5\""),
        Err(GemFormatError::XmlUnexpectedEof)
    ));
}

#[test]
fn all_twelve_presets_build_watertight_bounded_meshes() {
    assert_eq!(PresetCut::ALL.len(), 12);
    for preset in PresetCut::ALL {
        let design = preset
            .to_design()
            .unwrap_or_else(|e| panic!("preset {} failed to parse: {e}", preset.id()));
        let mesh = build_gem_mesh(&design)
            .unwrap_or_else(|e| panic!("preset {} failed to build: {e}", preset.id()));
        let m = &mesh.metrics;
        assert!(m.is_bounded, "preset {} must be bounded", preset.id());
        assert!(m.is_watertight, "preset {} must be watertight", preset.id());
        assert!(
            m.volume_mm3 > 0.1,
            "preset {} must have positive volume",
            preset.id()
        );
        assert!(
            m.face_count >= 10,
            "preset {} must have >= 10 faces",
            preset.id()
        );
        assert!(
            m.lw_ratio >= 0.99,
            "preset {} lw_ratio invalid",
            preset.id()
        );
        assert!(m.hw_ratio > 0.1, "preset {} hw_ratio invalid", preset.id());
        assert!(
            m.carat_weight(3.52) > 0.0,
            "preset {} carat invalid",
            preset.id()
        );
    }
}

#[test]
fn round_brilliant_matches_ideal_proportions() {
    let design = PresetCut::RoundBrilliant.to_design().expect("parse");
    let mesh = build_gem_mesh(&design).expect("build");
    let m = &mesh.metrics;
    assert!((m.lw_ratio - 1.0).abs() < 0.03, "lw={}", m.lw_ratio);
    assert!(m.hw_ratio > 0.56 && m.hw_ratio < 0.65, "hw={}", m.hw_ratio);
    assert!(m.tw_ratio > 0.48 && m.tw_ratio < 0.64, "tw={}", m.tw_ratio);
}

#[test]
fn meetpoint_and_tangent_ratio_solver() {
    let n0 = facet_normal(90.0, 0.0, 96, 0.0);
    let n1 = facet_normal(90.0, 24.0, 96, 0.0);
    let n2 = facet_normal(0.0, 0.0, 96, 0.0);
    let vertex = solve_three_plane_vertex((n0, 1.0), (n1, 1.0), (n2, 0.5))
        .expect("orthogonal planes intersect");
    assert!((vertex.x - 1.0).abs() < 1.0e-9);
    assert!((vertex.y - 0.5).abs() < 1.0e-9);
    assert!((vertex.z - 1.0).abs() < 1.0e-9);

    let d = solve_meetpoint_distance(n0, vertex);
    assert!((d - 1.0).abs() < 1.0e-9);

    // Parallel planes return None.
    assert!(solve_three_plane_vertex((n0, 1.0), (n0, 2.0), (n2, 0.5)).is_none());

    // Higher RI -> shallower tangent-ratio angle; lower RI -> steeper.
    let q_pav = tangent_ratio_scale_angle(-41.0, 2.417, 1.544);
    assert!(q_pav < -41.0 && q_pav > -89.5, "scaled q_pav={q_pav}");
    assert_eq!(tangent_ratio_scale_angle(0.0, 2.417, 1.544), 0.0);
    assert_eq!(tangent_ratio_scale_angle(90.0, 2.417, 1.544), 90.0);

    let mut design = PresetCut::RoundBrilliant.to_design().expect("parse");
    let new_dist = realign_tier_to_meetpoint(&mut design, 1, vertex).expect("realign");
    assert!(new_dist.is_finite());

    let rescaled = rescale_design_for_ri(&design, 1.544).expect("rescale");
    assert!((rescaled.refractive_index - 1.544).abs() < 1.0e-9);
}

#[test]
fn concave_mandrel_carving_and_exporters() {
    let design = PresetCut::RoundBrilliant.to_design().expect("parse");
    let mesh = build_gem_mesh(&design).expect("build");
    let pav_plane = mesh
        .planes
        .iter()
        .find(|p| p.angle_deg < -30.0 && p.angle_deg > -50.0)
        .expect("pavilion plane exists");
    let mandrel = mandrel_for_pavilion_facet(pav_plane, 0.35, 0.9, 8);
    let cap = tessellate_mandrel_cap(&mandrel);
    assert_eq!(cap.len(), 8);

    let carved = subtract_mandrel_from_mesh(&mesh, &mandrel);
    assert!(carved.metrics.face_count >= mesh.metrics.face_count);
    assert!(carved.sharp_vertices.len() == carved.sharp_normals.len());
    assert!(carved.indices.len().is_multiple_of(3));

    let obj = export_obj(&mesh, "round_brilliant");
    assert!(obj.starts_with("# Exported by bevy-gemcut-core\n"));
    assert!(obj.contains("o round_brilliant\n"));
    assert!(obj.contains("\nv "));
    assert!(obj.contains("\nvn "));
    assert!(obj.contains("\nf "));

    let stl_ascii = export_stl_ascii(&mesh, "round_brilliant");
    assert!(stl_ascii.starts_with("solid round_brilliant\n"));
    assert!(stl_ascii.ends_with("endsolid round_brilliant\n"));
    assert!(stl_ascii.contains("facet normal"));

    let stl_bin = export_stl_binary(&mesh);
    let tri_count = (mesh.indices.len() / 3) as usize;
    assert_eq!(stl_bin.len(), 84 + tri_count * 50);
    let encoded_count = u32::from_le_bytes([stl_bin[80], stl_bin[81], stl_bin[82], stl_bin[83]]);
    assert_eq!(encoded_count as usize, tri_count);
}

#[test]
fn mineral_profiles_are_calibrated_correctly() {
    let profiles = mineral_profiles();
    assert_eq!(profiles.len(), 12);
    for p in &profiles {
        let ri_d = p.ri_at_wavelength(FRAUNHOFER_D_UM);
        let disp = p.ri_at_wavelength(FRAUNHOFER_F_UM) - p.ri_at_wavelength(FRAUNHOFER_C_UM);
        assert!(
            (ri_d - p.refractive_index).abs() < 1.0e-9,
            "{} ri_d mismatch",
            p.name
        );
        assert!(
            (disp - p.dispersion).abs() < 1.0e-9,
            "{} dispersion mismatch",
            p.name
        );
        assert!(p.specific_gravity > 2.0);
        assert!(
            p.critical_angle_rad() > 0.0 && p.critical_angle_rad() < std::f64::consts::FRAC_PI_2
        );
    }
}

#[test]
fn diamond_outperforms_quartz_at_diamond_angles() {
    let design = PresetCut::RoundBrilliant.to_design().expect("parse");
    let mesh = build_gem_mesh(&design).expect("build");
    let cfg = RaytraceConfig {
        grid_res: 20,
        max_bounces: 16,
        spectral_samples: 5,
        tilt_angles_deg: vec![0.0, 5.0, 10.0, 15.0],
    };
    let diamond = MineralProfile::from_kind(MineralKind::Diamond);
    let quartz = MineralProfile::from_kind(MineralKind::Quartz);

    let d_metrics = trace_gem_optics(&mesh, &diamond, &cfg);
    let q_metrics = trace_gem_optics(&mesh, &quartz, &cfg);

    println!(
        "DIAMOND SRB: iso={:.4} cos={:.4} fire={:.4} scint={:.4} window={:.4} rays={}",
        d_metrics.iso_brightness,
        d_metrics.cos_brightness,
        d_metrics.fire,
        d_metrics.scintillation,
        d_metrics.windowing,
        d_metrics.rays_traced
    );
    println!(
        "QUARTZ  SRB: iso={:.4} cos={:.4} fire={:.4} scint={:.4} window={:.4} rays={}",
        q_metrics.iso_brightness,
        q_metrics.cos_brightness,
        q_metrics.fire,
        q_metrics.scintillation,
        q_metrics.windowing,
        q_metrics.rays_traced
    );

    assert!(d_metrics.iso_brightness > q_metrics.iso_brightness);
    assert!(d_metrics.fire > q_metrics.fire * 3.0);
    assert!(d_metrics.windowing < q_metrics.windowing);
    assert!(d_metrics.iso_brightness > 0.80);

    // At a shallower 36-degree pavilion (below Quartz's 40.4 deg critical angle,
    // well above Diamond's 24.4 deg critical angle), Diamond dominates every metric.
    let mut shallow_design = design;
    for tier in &mut shallow_design.tiers {
        if tier.angle_deg < -30.0 && tier.angle_deg > -50.0 {
            tier.angle_deg = -36.0;
        }
    }
    let shallow_mesh = build_gem_mesh(&shallow_design).expect("shallow build");
    let d_shallow = trace_gem_optics(&shallow_mesh, &diamond, &cfg);
    let q_shallow = trace_gem_optics(&shallow_mesh, &quartz, &cfg);
    assert!(d_shallow.iso_brightness > q_shallow.iso_brightness);
    assert!(d_shallow.cos_brightness > q_shallow.cos_brightness);
    assert!(d_shallow.fire > q_shallow.fire);
    assert!(d_shallow.windowing < q_shallow.windowing);
}

#[test]
fn optimizer_never_regresses_merit_score() {
    // Deliberately start from a shallow windowed pavilion so the optimizer finds a clear gain.
    let mut design = PresetCut::RoundBrilliant.to_design().expect("parse");
    for tier in &mut design.tiers {
        if tier.angle_deg < -30.0 && tier.angle_deg > -50.0 {
            tier.angle_deg += 12.0;
        }
    }
    let quartz = MineralProfile::from_kind(MineralKind::Quartz);
    let opt_cfg = OptimizationConfig {
        crown_delta_range_deg: (-8.0, 8.0),
        pavilion_delta_range_deg: (-4.0, 18.0),
        initial_step_deg: 3.0,
        iterations: 4,
        ..OptimizationConfig::default()
    };

    let result = optimize_crown_pavilion_angles(&design, &quartz, &opt_cfg).expect("optimize");
    assert!(result.final_score >= result.initial_score - 1.0e-9);
    let recomputed = compute_merit_score(&result.final_metrics, &opt_cfg.weights);
    assert!((recomputed - result.final_score).abs() < 1.0e-9);
    assert!(result.evaluations > 1);
}

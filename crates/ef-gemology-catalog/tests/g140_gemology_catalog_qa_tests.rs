//! Integration QA tests for `ef-gemology-catalog`.
//!
//! Covers catalog entries, mineral/cut/material bounds, deterministic digests,
//! optical inspection/analysis/OBJ/optimization repeatability, intaglio relief
//! projection and peak-gem scoring/permanence invariants, and MCP protocol checks.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::path::Path;

use bevy_gemcut_core::PresetCut;
use ef_gemology_catalog::{
    CATALOG_SCHEMA_VERSION, CatalogError, DesignFormat, DesignKind, IntaglioProjError,
    IntaglioProjectionAxis, IntaglioProjectionConfig, IntaglioReliefBoundsError,
    IntaglioReliefSpec, IntaglioUpgradeInput, LearnedDesignEntry, LearnedDesignVault,
    MAX_CARD_UPGRADE_POWER_BONUS, MAX_COMBINED_SCORE_BPS, MAX_FACET_COUNT, MAX_HOST_THICKNESS_UM,
    MAX_RELIEF_DIM_PX, MAX_REVERSE_INTAGLIO_RELIEF_UM, MAX_RI_MILLI, MCP_PROTOCOL_VERSION,
    MIN_FACET_COUNT, MIN_HOST_THICKNESS_UM, MIN_REMAINING_WALL_UM, MIN_RI_MILLI,
    OpticalCutBoundsError, OpticalCutSpec, QualityTier, ReliefCarvingFace, VaultError,
    VaultInsertOutcome, analyze_cut, build_reference_catalog,
    compute_combined_intaglio_score_bps_pure, export_cut_obj, handle_request_line, inspect_cut,
    list_tool_definitions, optimize_cut, project_triangles_to_heightfield, resolve_mineral,
    score_intaglio_upgrade, to_ascii_display, validate_intaglio_relief_spec,
    validate_optical_cut_spec,
};
use serde_json::Value;

fn is_lower_hex_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_cut_spec() -> OpticalCutSpec {
    OpticalCutSpec {
        refractive_index_milli: 1_544,
        crown_angle_mdeg: 42_000,
        pavilion_angle_mdeg: 43_000,
        tilt_mdeg: 0,
        facet_count: 57,
    }
}

fn valid_relief_spec() -> IntaglioReliefSpec {
    IntaglioReliefSpec {
        face: ReliefCarvingFace::PavilionReverse,
        host_thickness_um: 3_000,
        relief_depth_um: 2_000,
        width_px: 64,
        height_px: 64,
    }
}

fn sample_peak_triangles() -> (Vec<[f32; 3]>, Vec<u32>) {
    let verts = vec![
        [-0.5, -0.5, 0.0],
        [0.5, -0.5, 0.0],
        [0.5, 0.5, 0.0],
        [-0.5, 0.5, 0.0],
        [0.0, 0.0, 0.8],
    ];
    let indices = vec![0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4];
    (verts, indices)
}

#[test]
fn reference_catalog_metadata_filters_and_json_digest_are_deterministic() {
    let cat1 = build_reference_catalog().expect("catalog 1");
    let cat2 = build_reference_catalog().expect("catalog 2");

    assert_eq!(cat1.schema_version, CATALOG_SCHEMA_VERSION);
    assert_eq!(cat1.records.len(), PresetCut::ALL.len());
    assert_eq!(cat1.records.len(), 12);

    let json1 = serde_json::to_string(&cat1).expect("serialize cat1");
    let json2 = serde_json::to_string(&cat2).expect("serialize cat2");
    assert_eq!(json1, json2);

    let mut ids = BTreeSet::new();
    let mut hashes = BTreeSet::new();
    for rec in &cat1.records {
        assert!(!rec.id.is_empty() && rec.id.is_ascii());
        assert!(!rec.title.is_empty() && rec.title.is_ascii());
        assert!(ids.insert(rec.id.clone()), "duplicate id: {}", rec.id);
        assert!(
            is_lower_hex_sha256(&rec.sha256),
            "bad sha256: {}",
            rec.sha256
        );
        assert!(hashes.insert(rec.sha256.clone()), "duplicate sha256");
        assert!((MIN_FACET_COUNT as usize..=MAX_FACET_COUNT as usize).contains(&rec.facet_count));
        assert!(rec.refractive_index >= 1.0 && rec.refractive_index <= 3.5);
    }

    let step_cuts = cat1.filter(Some("STEP"), None);
    assert!(!step_cuts.is_empty());
    assert!(
        step_cuts
            .iter()
            .all(|r| r.tags.iter().any(|t| t.eq_ignore_ascii_case("step")))
    );

    let mut prev_count = cat1.records.len();
    for min_facets in [0_usize, 20, 40, 60, 200] {
        let count = cat1.filter(None, Some(min_facets)).len();
        assert!(count <= prev_count);
        prev_count = count;
    }
    assert_eq!(prev_count, 0);

    assert_eq!(
        DesignFormat::from_path(Path::new("cut.ASC")),
        Some(DesignFormat::Asc)
    );
    assert_eq!(
        DesignFormat::from_path(Path::new("cut.gem")),
        Some(DesignFormat::Gem)
    );
    assert_eq!(
        DesignFormat::from_path(Path::new("cut.gcs")),
        Some(DesignFormat::Gcs)
    );
    assert_eq!(DesignFormat::from_path(Path::new("cut.obj")), None);
}

#[test]
fn mineral_aliases_resolve_and_unknown_or_invalid_inputs_fail_closed() {
    let aliases = [
        ("diamond", "Diamond"),
        ("DIA", "Diamond"),
        ("corundum", "Corundum"),
        ("sapphire", "Corundum"),
        ("ruby", "Corundum"),
        ("quartz", "Quartz"),
        ("rock-crystal", "Quartz"),
        ("amethyst", "Quartz"),
        ("emerald", "Emerald"),
        ("garnet", "Garnet"),
        ("zircon", "Zircon"),
        ("titanite", "Sphene"),
        ("moissanite", "Moissanite"),
        ("yag", "YAG"),
        ("cz", "Cubic Zirconia"),
        ("tourmaline", "Tourmaline"),
        ("zoisite", "Tanzanite"),
    ];

    for (query, expected_label) in aliases {
        let profile =
            resolve_mineral(query).unwrap_or_else(|err| panic!("mineral `{query}` failed: {err}"));
        let display = to_ascii_display(profile.name);
        assert!(display.is_ascii());
        assert_eq!(display, expected_label);
        assert!(profile.refractive_index >= 1.0 && profile.refractive_index <= 3.5);
        assert!(profile.dispersion >= 0.0);
        assert!(profile.specific_gravity > 0.0);
        let crit_deg = profile.critical_angle_rad().to_degrees();
        assert!(crit_deg > 10.0 && crit_deg < 89.0);
    }

    for bad in ["", "   ", "unobtainium"] {
        let err = resolve_mineral(bad).expect_err("unknown mineral must fail");
        assert!(matches!(err, CatalogError::UnknownMineral(_)));
        assert!(err.to_string().is_ascii());
    }

    assert!(matches!(
        optimize_cut("round_brilliant", "quartz", 1, 0.0, None),
        Err(CatalogError::InvalidParam(_))
    ));
    assert!(matches!(
        optimize_cut("round_brilliant", "quartz", 1, f64::NAN, None),
        Err(CatalogError::InvalidParam(_))
    ));
    assert!(matches!(
        inspect_cut("does_not_exist_preset", None),
        Err(CatalogError::NotFound(_))
    ));
}

#[test]
fn inspect_analyze_export_obj_and_optimize_are_deterministic() {
    let cat = build_reference_catalog().expect("catalog");
    let insp = inspect_cut("round_brilliant", Some(&cat)).expect("inspect");
    assert!(insp.is_watertight);
    assert!(insp.is_bounded);
    assert!(insp.volume_mm3 > 0.0);
    assert!(is_lower_hex_sha256(&insp.sha256));

    let an1 = analyze_cut("emerald", "emerald", 1, 0, Some(&cat)).expect("analyze 1");
    let an2 = analyze_cut("emerald", "emerald", 4, 1, Some(&cat)).expect("analyze 2");
    assert_eq!(an1.optics, an2.optics);
    assert!((an1.merit_score - an2.merit_score).abs() <= 1.0e-12);
    assert!(an1.carat_weight > 0.0);

    let obj1 = export_cut_obj("asscher", Some("qa_gem"), Some(&cat)).expect("obj 1");
    let obj2 = export_cut_obj("asscher", Some("qa_gem"), Some(&cat)).expect("obj 2");
    assert_eq!(obj1.object_name, "qa_gem");
    assert_eq!(obj1.obj_sha256, obj2.obj_sha256);
    assert_eq!(obj1.obj_bytes, obj1.obj_text.len());
    assert!(is_lower_hex_sha256(&obj1.obj_sha256));

    let opt1 = optimize_cut("round_brilliant", "quartz", 1, 1.0, Some(&cat)).expect("opt 1");
    let opt2 = optimize_cut("round_brilliant", "quartz", 1, 1.0, Some(&cat)).expect("opt 2");
    assert_eq!(opt1.optimized_sha256, opt2.optimized_sha256);
    assert!(is_lower_hex_sha256(&opt1.optimized_sha256));
    assert!(opt1.final_score >= opt1.initial_score - 1.0e-9);
}

#[test]
fn cut_and_relief_bounds_cover_facet_count_thickness_and_dimension_limits() {
    assert_eq!(
        validate_optical_cut_spec(OpticalCutSpec {
            facet_count: MIN_FACET_COUNT - 1,
            ..valid_cut_spec()
        }),
        Err(OpticalCutBoundsError::FacetCountOutOfBounds {
            value: MIN_FACET_COUNT - 1
        })
    );
    assert_eq!(
        validate_optical_cut_spec(OpticalCutSpec {
            facet_count: MAX_FACET_COUNT + 1,
            ..valid_cut_spec()
        }),
        Err(OpticalCutBoundsError::FacetCountOutOfBounds {
            value: MAX_FACET_COUNT + 1
        })
    );
    assert!(
        validate_optical_cut_spec(OpticalCutSpec {
            refractive_index_milli: MIN_RI_MILLI,
            facet_count: MIN_FACET_COUNT,
            ..valid_cut_spec()
        })
        .is_ok()
    );
    assert!(
        validate_optical_cut_spec(OpticalCutSpec {
            refractive_index_milli: MAX_RI_MILLI,
            facet_count: MAX_FACET_COUNT,
            ..valid_cut_spec()
        })
        .is_ok()
    );

    assert_eq!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            host_thickness_um: MIN_HOST_THICKNESS_UM - 1,
            relief_depth_um: 0,
            ..valid_relief_spec()
        }),
        Err(IntaglioReliefBoundsError::HostThicknessOutOfBounds {
            value: MIN_HOST_THICKNESS_UM - 1
        })
    );
    assert_eq!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            host_thickness_um: MAX_HOST_THICKNESS_UM + 1,
            relief_depth_um: 0,
            ..valid_relief_spec()
        }),
        Err(IntaglioReliefBoundsError::HostThicknessOutOfBounds {
            value: MAX_HOST_THICKNESS_UM + 1
        })
    );
    assert_eq!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            width_px: 0,
            ..valid_relief_spec()
        }),
        Err(IntaglioReliefBoundsError::DimensionsOutOfBounds {
            width_px: 0,
            height_px: 64
        })
    );
    assert_eq!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            height_px: MAX_RELIEF_DIM_PX + 1,
            ..valid_relief_spec()
        }),
        Err(IntaglioReliefBoundsError::DimensionsOutOfBounds {
            width_px: 64,
            height_px: MAX_RELIEF_DIM_PX + 1
        })
    );
    assert!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            host_thickness_um: MIN_HOST_THICKNESS_UM,
            relief_depth_um: (MIN_HOST_THICKNESS_UM - MIN_REMAINING_WALL_UM) as i32,
            width_px: 1,
            height_px: MAX_RELIEF_DIM_PX,
            face: ReliefCarvingFace::TableSurface,
        })
        .is_ok()
    );
}

#[test]
fn intaglio_projection_peak_invariants_and_vault_guards_hold() {
    let (verts, indices) = sample_peak_triangles();
    let cfg = IntaglioProjectionConfig {
        width: 32,
        height: 32,
        axis: IntaglioProjectionAxis::FrontNegZ,
        background_margin_frac: 0.10,
        max_depth_mm: 2.5,
        bevel_radius_px: 1,
        bevel_strength: 0.4,
        depth_gamma: 1.0,
        bust_top_fraction: None,
        invert_depth: false,
    };

    let rep1 = project_triangles_to_heightfield(&verts, &indices, &cfg).expect("project 1");
    let rep2 = project_triangles_to_heightfield(&verts, &indices, &cfg).expect("project 2");
    assert_eq!(rep1.heightfield_sha256, rep2.heightfield_sha256);
    assert!(is_lower_hex_sha256(&rep1.heightfield_sha256));
    assert!(rep1.covered_pixels > 0);
    assert!(rep1.coverage_ratio > 0.0 && rep1.coverage_ratio <= 1.0);
    assert!(rep1.max_depth > 0.9);
    assert!(rep1.min_depth >= 0.0);

    let inverted_cfg = IntaglioProjectionConfig {
        invert_depth: true,
        ..cfg
    };
    let rep_inv =
        project_triangles_to_heightfield(&verts, &indices, &inverted_cfg).expect("inverted");
    assert_ne!(rep_inv.heightfield_sha256, rep1.heightfield_sha256);

    assert!(matches!(
        project_triangles_to_heightfield(&[], &indices, &cfg),
        Err(IntaglioProjError::EmptyMesh)
    ));
    assert!(matches!(
        project_triangles_to_heightfield(&verts, &[0, 1], &cfg),
        Err(IntaglioProjError::NoValidTriangles)
    ));
    assert!(matches!(
        project_triangles_to_heightfield(
            &verts,
            &indices,
            &IntaglioProjectionConfig {
                depth_gamma: -1.0,
                ..cfg
            }
        ),
        Err(IntaglioProjError::InvalidParam(_))
    ));

    // Peak-gem reverse-intaglio scoring bounds and vault required-spec guards.
    let peak = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: MAX_COMBINED_SCORE_BPS,
        reverse_intaglio_depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Heirloom,
    })
    .expect("peak score");
    assert_eq!(peak.combined_score_bps, MAX_COMBINED_SCORE_BPS);
    assert_eq!(peak.card_power_bonus, MAX_CARD_UPGRADE_POWER_BONUS);

    let mid_reverse =
        compute_combined_intaglio_score_bps_pure(5_000, 2_500, ReliefCarvingFace::PavilionReverse)
            .expect("mid reverse");
    let mid_table =
        compute_combined_intaglio_score_bps_pure(5_000, 2_500, ReliefCarvingFace::TableSurface)
            .expect("mid table");
    assert!(mid_reverse > mid_table);

    let mut vault = LearnedDesignVault::new();
    let missing_cut = LearnedDesignEntry {
        design_id: 1,
        kind: DesignKind::GemCadCut,
        tier: QualityTier::Standard,
        optical_score_bps: 6_000,
        version: 1,
        payload_hash_prefix: 10,
        optical_cut: None,
        relief: None,
    };
    assert_eq!(
        vault.learn(missing_cut),
        Err(VaultError::MissingOpticalCutSpec { design_id: 1 })
    );

    let missing_relief = LearnedDesignEntry {
        design_id: 2,
        kind: DesignKind::IntaglioRelief,
        optical_cut: None,
        relief: None,
        ..missing_cut
    };
    assert_eq!(
        vault.learn(missing_relief),
        Err(VaultError::MissingReliefSpec { design_id: 2 })
    );

    let valid_entry = LearnedDesignEntry {
        design_id: 3,
        kind: DesignKind::ReverseIntaglioRelief,
        tier: QualityTier::Masterwork,
        optical_score_bps: 9_000,
        version: 2,
        payload_hash_prefix: 30,
        optical_cut: None,
        relief: Some(valid_relief_spec()),
    };
    assert_eq!(vault.learn(valid_entry), Ok(VaultInsertOutcome::Inserted));
    assert!(matches!(
        vault.learn(LearnedDesignEntry {
            version: 1,
            tier: QualityTier::Heirloom,
            ..valid_entry
        }),
        Err(VaultError::VersionRegression { design_id: 3, .. })
    ));
    assert!(matches!(
        vault.learn(LearnedDesignEntry {
            optical_score_bps: 8_000,
            tier: QualityTier::Heirloom,
            ..valid_entry
        }),
        Err(VaultError::OpticalScoreRegression { design_id: 3, .. })
    ));
    let vault_json = serde_json::to_string(&vault).expect("serialize vault");
    let vault_back: LearnedDesignVault = serde_json::from_str(&vault_json).expect("deserialize");
    assert_eq!(vault_back, vault);
}

#[test]
fn mcp_line_handler_handles_initialize_tools_and_notifications() {
    let defs = list_tool_definitions();
    assert_eq!(defs.len(), 6);
    for tool in &defs {
        let name = tool["name"].as_str().expect("tool name");
        assert!(name.starts_with("gemology_") && name.is_ascii());
    }

    assert!(
        handle_request_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none()
    );

    let init_line =
        handle_request_line(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
            .expect("initialize response");
    let init_json: Value = serde_json::from_str(&init_line).expect("parse init json");
    assert_eq!(init_json["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);

    let bad_json = handle_request_line("{not-json").expect("parse error response");
    let bad_val: Value = serde_json::from_str(&bad_json).expect("parse error json");
    assert_eq!(bad_val["error"]["code"], -32700);

    let unknown_method = handle_request_line(r#"{"jsonrpc":"2.0","id":2,"method":"nope"}"#)
        .expect("method error response");
    let unknown_val: Value = serde_json::from_str(&unknown_method).expect("parse method err");
    assert_eq!(unknown_val["error"]["code"], -32601);
}

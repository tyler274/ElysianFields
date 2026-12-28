//! G142 integration QA tests for `ef-gemology-catalog` covering all built-in
//! cuts, mineral refraction critical angles, LearnedDesignVault upgrade/conflict
//! guards, multi-axis orthographic projection, and scoring weight contracts.

#![forbid(unsafe_code)]

use bevy_gemcut_core::intaglio::{CarvingFinish, IntaglioMode, MAX_RELIEF_DIM};
use ef_gemology_catalog::{
    CatalogError, DesignKind, IntaglioProjectionAxis, IntaglioProjectionConfig, IntaglioReliefSpec,
    IntaglioScoringError, LearnedDesignEntry, LearnedDesignVault, MAX_CARD_UPGRADE_POWER_BONUS,
    MAX_RELIEF_DIM_PX, MAX_REVERSE_INTAGLIO_RELIEF_UM, MIN_REMAINING_WALL_UM,
    OPTICAL_SCORE_MAX_BPS, OpticalCutSpec, QualityTier, REVERSE_LIGHT_RETURN_WEIGHT_BPS,
    REVERSE_RELIEF_WEIGHT_BPS, ReliefCarvingFace, TABLE_LIGHT_RETURN_WEIGHT_BPS,
    TABLE_RELIEF_WEIGHT_BPS, VaultError, VaultInsertOutcome, analyze_cut,
    bounded_upgrade_power_bonus_pure, build_reference_catalog, card_power_bonus_from_optical_score,
    project_triangles_to_heightfield, relief_depth_to_bps_pure, resolve_mineral,
    sample_intaglio_preview_metrics, validate_intaglio_relief_spec,
};

fn is_lower_sha256_hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[test]
fn reference_catalog_all_cuts_and_minerals_optical_bounds() {
    let manifest = build_reference_catalog().expect("reference catalog");
    assert_eq!(manifest.records.len(), 12);

    for rec in &manifest.records {
        assert!(
            is_lower_sha256_hex(&rec.sha256),
            "bad digest for {}",
            rec.id
        );
        assert!(rec.refractive_index.is_finite());
        assert!((1.0..=3.5).contains(&rec.refractive_index));
        assert!(rec.facet_count >= 4);
        assert!(rec.volume_mm3.is_finite() && rec.volume_mm3 > 0.0);
        assert!(rec.lw_ratio.is_finite() && rec.lw_ratio > 0.0);
        assert!(rec.hw_ratio.is_finite() && rec.hw_ratio > 0.0);
        for metric in [
            rec.optics.iso,
            rec.optics.cos,
            rec.optics.fire,
            rec.optics.scint,
            rec.optics.window,
        ] {
            assert!(metric.is_finite() && (0.0..=1.0).contains(&metric));
        }
    }

    // Check critical-angle Snell identity sin(theta_c) == 1 / n across mineral aliases.
    for (alias, expected_ri) in [
        ("diamond", 2.418),
        ("sapphire", 1.762),
        ("rock-crystal", 1.544),
        ("cz", 2.150),
    ] {
        let profile = resolve_mineral(alias).expect("known mineral");
        assert!((profile.refractive_index - expected_ri).abs() < 0.02);
        let report = analyze_cut("round_brilliant", alias, 8, 3, Some(&manifest))
            .expect("analyze round brilliant");
        let sin_crit = report.critical_angle_deg.to_radians().sin();
        assert!((sin_crit - 1.0 / report.mineral_ri).abs() < 1.0e-5);
        assert!(report.carat_weight.is_finite() && report.carat_weight > 0.0);
        assert!(report.merit_score.is_finite());
    }

    assert!(matches!(
        resolve_mineral("unobtanium"),
        Err(CatalogError::UnknownMineral(_))
    ));
}

#[test]
fn intaglio_vault_monotone_upgrade_and_conflict_guards() {
    let mut vault = LearnedDesignVault::new();
    let cut = OpticalCutSpec {
        refractive_index_milli: 1_544,
        crown_angle_mdeg: 34_500,
        pavilion_angle_mdeg: 41_000,
        tilt_mdeg: 0,
        facet_count: 57,
    };
    let relief = IntaglioReliefSpec {
        face: ReliefCarvingFace::PavilionReverse,
        host_thickness_um: 3_000,
        relief_depth_um: 2_000,
        width_px: 128,
        height_px: 128,
    };

    // Missing required specs and out-of-range optical scores fail closed.
    let bad_gem = LearnedDesignEntry {
        design_id: 1,
        kind: DesignKind::GemCadCut,
        tier: QualityTier::Standard,
        optical_score_bps: 7_500,
        version: 1,
        payload_hash_prefix: 0x1111,
        optical_cut: None,
        relief: None,
    };
    assert_eq!(
        vault.learn(bad_gem),
        Err(VaultError::MissingOpticalCutSpec { design_id: 1 })
    );

    let bad_relief = LearnedDesignEntry {
        design_id: 2,
        kind: DesignKind::ReverseIntaglioRelief,
        tier: QualityTier::Fine,
        optical_score_bps: 8_000,
        version: 1,
        payload_hash_prefix: 0x2222,
        optical_cut: None,
        relief: None,
    };
    assert_eq!(
        vault.learn(bad_relief),
        Err(VaultError::MissingReliefSpec { design_id: 2 })
    );

    let bad_score = LearnedDesignEntry {
        optical_cut: Some(cut),
        optical_score_bps: OPTICAL_SCORE_MAX_BPS + 1,
        ..bad_gem
    };
    assert_eq!(
        vault.learn(bad_score),
        Err(VaultError::OpticalScoreOutOfBounds {
            value: OPTICAL_SCORE_MAX_BPS + 1
        })
    );

    // Valid insertion + idempotent duplicate.
    let base_entry = LearnedDesignEntry {
        design_id: 10,
        kind: DesignKind::ReverseIntaglioRelief,
        tier: QualityTier::Standard,
        optical_score_bps: 6_000,
        version: 2,
        payload_hash_prefix: 0xaaaa,
        optical_cut: None,
        relief: Some(relief),
    };
    assert_eq!(vault.learn(base_entry), Ok(VaultInsertOutcome::Inserted));
    assert_eq!(
        vault.learn(base_entry),
        Ok(VaultInsertOutcome::AlreadyPresent)
    );

    // Reject lower-tier, version regression, score regression, and same-tier hash conflict.
    assert!(matches!(
        vault.learn(LearnedDesignEntry {
            tier: QualityTier::Rough,
            ..base_entry
        }),
        Err(VaultError::OverwriteByLowerTier { design_id: 10, .. })
    ));
    assert!(matches!(
        vault.learn(LearnedDesignEntry {
            version: 1,
            ..base_entry
        }),
        Err(VaultError::VersionRegression { design_id: 10, .. })
    ));
    assert!(matches!(
        vault.learn(LearnedDesignEntry {
            optical_score_bps: 5_999,
            ..base_entry
        }),
        Err(VaultError::OpticalScoreRegression { design_id: 10, .. })
    ));
    assert!(matches!(
        vault.learn(LearnedDesignEntry {
            payload_hash_prefix: 0xbbbb,
            ..base_entry
        }),
        Err(VaultError::ConflictingSameTierPayload { design_id: 10, .. })
    ));

    // Monotonic tier upgrade succeeds; deletion is unconditionally forbidden.
    let upgraded = LearnedDesignEntry {
        tier: QualityTier::Heirloom,
        optical_score_bps: 9_200,
        version: 3,
        payload_hash_prefix: 0xcccc,
        ..base_entry
    };
    assert_eq!(vault.learn(upgraded), Ok(VaultInsertOutcome::UpgradedTier));
    assert_eq!(
        vault.attempt_delete(10),
        Err(VaultError::DeletionForbidden { design_id: 10 })
    );
    assert_eq!(vault.len(), 1);
}

#[test]
fn intaglio_projection_all_axes_invert_and_refraction_modes() {
    let verts = [
        [-1.0_f32, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0],
        [0.0, 0.1, 1.2],
        [0.0, 0.0, -0.5],
    ];
    let tris = [
        0u32, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4, 1, 0, 5, 2, 1, 5, 3, 2, 5, 0, 3, 5,
    ];

    let mut digests = Vec::new();
    for axis in [
        IntaglioProjectionAxis::FrontNegZ,
        IntaglioProjectionAxis::FrontPosZ,
        IntaglioProjectionAxis::TopNegY,
        IntaglioProjectionAxis::SideNegX,
    ] {
        let cfg = IntaglioProjectionConfig {
            width: 32,
            height: 32,
            axis,
            background_margin_frac: f32::NAN,
            bevel_strength: f32::INFINITY,
            bust_top_fraction: Some(0.85),
            ..IntaglioProjectionConfig::default()
        };
        let r1 = project_triangles_to_heightfield(&verts, &tris, &cfg).expect("proj 1");
        let r2 = project_triangles_to_heightfield(&verts, &tris, &cfg).expect("proj 2");
        assert_eq!(r1.heightfield_sha256, r2.heightfield_sha256);
        assert!(r1.covered_pixels > 0);
        assert!(r1.min_depth >= 0.0 && r1.max_depth <= 1.0);
        assert!(r1.heightfield.depths().iter().all(|d| d.is_finite()));
        digests.push(r1.heightfield_sha256.clone());

        for (mode, finish) in [
            (IntaglioMode::FrontTableIntaglio, CarvingFinish::Polished),
            (
                IntaglioMode::ReversePavilionIntaglio,
                CarvingFinish::FrostedMatte,
            ),
            (
                IntaglioMode::EssexDomeReverseIntaglio,
                CarvingFinish::GildedEnamel,
            ),
        ] {
            let preview = sample_intaglio_preview_metrics(&r1, mode, finish, 1.544);
            assert_eq!(preview.sampled_rays, 81);
            assert!(preview.hit_ratio.is_finite() && (0.0..=1.0).contains(&preview.hit_ratio));
            assert!(preview.mean_parallax.is_finite() && preview.mean_parallax >= 0.0);
        }
    }
    assert_eq!(digests.len(), 4);

    // Inverted depth remains bounded and changes the heightfield digest.
    let base_cfg = IntaglioProjectionConfig {
        width: 32,
        height: 32,
        ..IntaglioProjectionConfig::default()
    };
    let normal = project_triangles_to_heightfield(&verts, &tris, &base_cfg).expect("normal");
    let inverted = project_triangles_to_heightfield(
        &verts,
        &tris,
        &IntaglioProjectionConfig {
            invert_depth: true,
            ..base_cfg
        },
    )
    .expect("inverted");
    assert_ne!(normal.heightfield_sha256, inverted.heightfield_sha256);
    assert!(inverted.min_depth >= 0.0 && inverted.max_depth <= 1.0);
}

#[test]
fn scoring_weights_and_bound_divergence_contracts() {
    assert_eq!(
        REVERSE_LIGHT_RETURN_WEIGHT_BPS + REVERSE_RELIEF_WEIGHT_BPS,
        OPTICAL_SCORE_MAX_BPS as u32
    );
    assert_eq!(
        TABLE_LIGHT_RETURN_WEIGHT_BPS + TABLE_RELIEF_WEIGHT_BPS,
        OPTICAL_SCORE_MAX_BPS as u32
    );
    assert_eq!(relief_depth_to_bps_pure(0), Ok(0));
    assert_eq!(
        relief_depth_to_bps_pure(MAX_REVERSE_INTAGLIO_RELIEF_UM),
        Ok(OPTICAL_SCORE_MAX_BPS)
    );
    assert_eq!(
        relief_depth_to_bps_pure(u32::MAX),
        Err(IntaglioScoringError::ReliefDepthOutOfRange { depth_um: u32::MAX })
    );

    // Documented contrast between scoring module bonus (max 12) and vault bonus (max 8).
    assert_eq!(
        bounded_upgrade_power_bonus_pure(OPTICAL_SCORE_MAX_BPS, QualityTier::Heirloom),
        MAX_CARD_UPGRADE_POWER_BONUS
    );
    assert_eq!(
        card_power_bonus_from_optical_score(QualityTier::Heirloom, OPTICAL_SCORE_MAX_BPS),
        8
    );

    // Documented contrast between integer vault relief limit (1024) and raytracer grid (256).
    assert_eq!(MAX_RELIEF_DIM, 256);
    assert_eq!(MAX_RELIEF_DIM_PX, 1_024);
    assert!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            face: ReliefCarvingFace::PavilionReverse,
            host_thickness_um: 1_000,
            relief_depth_um: (1_000 - MIN_REMAINING_WALL_UM) as i32,
            width_px: MAX_RELIEF_DIM_PX,
            height_px: MAX_RELIEF_DIM_PX,
        })
        .is_ok()
    );
}

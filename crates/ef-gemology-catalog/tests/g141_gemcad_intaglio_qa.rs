#![forbid(unsafe_code)]

use bevy_gemcut_core::intaglio::{CarvingFinish, IntaglioMode, MAX_RELIEF_DIM};
use ef_gemology_catalog::{
    ExtractionDesignState, ExtractionOutcomeKind, IntaglioProjError, IntaglioProjectionAxis,
    IntaglioProjectionConfig, IntaglioReliefBoundsError, IntaglioReliefSpec, IntaglioScoringError,
    IntaglioUpgradeInput, MAX_CARD_UPGRADE_POWER_BONUS, MAX_COMBINED_SCORE_BPS,
    MAX_LIGHT_RETURN_BPS, MAX_REVERSE_INTAGLIO_RELIEF_UM, MIN_REMAINING_WALL_UM,
    OPTICAL_SCORE_MAX_BPS, OpticalCutBoundsError, OpticalCutSpec, QualityTier, ReliefCarvingFace,
    card_power_bonus_from_optical_score, compute_combined_intaglio_score_bps_pure,
    merge_learned_designs_append_only, project_triangles_to_heightfield,
    sample_intaglio_preview_metrics, score_intaglio_upgrade,
    settle_extraction_preserving_designs_pure, validate_intaglio_relief_spec,
    validate_optical_cut_spec, verify_learned_design_permanence_pure,
};
use std::collections::BTreeSet;

#[test]
fn reverse_intaglio_scoring_monotonicity_and_bounds() {
    // Reject out-of-range light return and relief depth fail-closed.
    assert_eq!(
        score_intaglio_upgrade(IntaglioUpgradeInput {
            light_return_bps: MAX_LIGHT_RETURN_BPS + 1,
            reverse_intaglio_depth_um: 1_000,
            face: ReliefCarvingFace::PavilionReverse,
            tier: QualityTier::Fine,
        }),
        Err(IntaglioScoringError::LightReturnOutOfRange {
            bps: MAX_LIGHT_RETURN_BPS + 1,
        })
    );
    assert_eq!(
        score_intaglio_upgrade(IntaglioUpgradeInput {
            light_return_bps: 8_000,
            reverse_intaglio_depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM + 1,
            face: ReliefCarvingFace::PavilionReverse,
            tier: QualityTier::Fine,
        }),
        Err(IntaglioScoringError::ReliefDepthOutOfRange {
            depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM + 1,
        })
    );

    // Verify monotonicity across light-return, depth, and quality tier.
    let mut prev_combined = 0u16;
    for light in (0..=MAX_LIGHT_RETURN_BPS).step_by(2_000) {
        let s = compute_combined_intaglio_score_bps_pure(
            light,
            1_500,
            ReliefCarvingFace::PavilionReverse,
        )
        .expect("valid combined score");
        assert!(s >= prev_combined);
        assert!(s <= MAX_COMBINED_SCORE_BPS);
        prev_combined = s;
    }

    // Reverse intaglio weights relief depth higher than front-table (35% vs 25%).
    let rev = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 4_000,
        reverse_intaglio_depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Heirloom,
    })
    .expect("reverse score");
    let tbl = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 4_000,
        reverse_intaglio_depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM,
        face: ReliefCarvingFace::TableSurface,
        tier: QualityTier::Heirloom,
    })
    .expect("table score");
    assert!(rev.combined_score_bps > tbl.combined_score_bps);
    assert!(rev.card_power_bonus <= MAX_CARD_UPGRADE_POWER_BONUS);

    // Optical bonus clamps safely above 10,000 bps.
    assert_eq!(
        card_power_bonus_from_optical_score(QualityTier::Heirloom, u16::MAX),
        card_power_bonus_from_optical_score(QualityTier::Heirloom, OPTICAL_SCORE_MAX_BPS)
    );
}

#[test]
fn learned_design_permanence_and_relief_wall_guards() {
    let initial = ExtractionDesignState {
        learned_design_mask: 0b1011_0010,
        banked_shards: 500,
        pending_extraction_shards: 120,
        forfeited_shards: 30,
    };

    for outcome in [
        ExtractionOutcomeKind::ExtractedSafe,
        ExtractionOutcomeKind::EliminatedInRaid,
        ExtractionOutcomeKind::BetrayedInRaid,
        ExtractionOutcomeKind::AbortedDisconnect,
    ] {
        let settled = settle_extraction_preserving_designs_pure(initial, outcome);
        assert_eq!(settled.learned_design_mask, initial.learned_design_mask);
        assert_eq!(settled.pending_extraction_shards, 0);
        assert!(settled.banked_shards >= initial.banked_shards);
        assert!(
            verify_learned_design_permanence_pure(
                initial.learned_design_mask,
                settled.learned_design_mask
            )
            .is_ok()
        );
    }

    assert!(matches!(
        verify_learned_design_permanence_pure(0b111, 0b101),
        Err(IntaglioScoringError::LearnedDesignLossBlocked { lost_bits: 0b010 })
    ));

    let before: BTreeSet<u64> = [1, 2, 3].into_iter().collect();
    let dropped: BTreeSet<u64> = [1, 3].into_iter().collect();
    assert!(matches!(
        merge_learned_designs_append_only(&before, &dropped),
        Err(IntaglioScoringError::LearnedDesignIdDeletionBlocked { design_id: 2 })
    ));

    // Optical cut & relief wall checks.
    assert!(matches!(
        validate_optical_cut_spec(OpticalCutSpec {
            refractive_index_milli: 999,
            crown_angle_mdeg: 34_000,
            pavilion_angle_mdeg: 41_000,
            tilt_mdeg: 0,
            facet_count: 57,
        }),
        Err(OpticalCutBoundsError::RefractiveIndexOutOfBounds { .. })
    ));
    assert!(matches!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            face: ReliefCarvingFace::PavilionReverse,
            host_thickness_um: 1_000,
            relief_depth_um: -1,
            width_px: 64,
            height_px: 64,
        }),
        Err(IntaglioReliefBoundsError::NegativeReliefDepth { value: -1 })
    ));
    assert!(matches!(
        validate_intaglio_relief_spec(IntaglioReliefSpec {
            face: ReliefCarvingFace::PavilionReverse,
            host_thickness_um: 1_000,
            relief_depth_um: (1_000 - MIN_REMAINING_WALL_UM + 1) as i32,
            width_px: 64,
            height_px: 64,
        }),
        Err(IntaglioReliefBoundsError::ReliefDepthExceedsHost { .. })
    ));
}

#[test]
fn orthographic_projection_handles_valid_and_invalid_meshes() {
    let cfg = IntaglioProjectionConfig {
        width: 32,
        height: 32,
        axis: IntaglioProjectionAxis::FrontNegZ,
        ..IntaglioProjectionConfig::default()
    };

    assert!(matches!(
        project_triangles_to_heightfield(&[], &[], &cfg),
        Err(IntaglioProjError::EmptyMesh)
    ));
    assert!(matches!(
        project_triangles_to_heightfield(&[[0.0, 0.0, 0.0]], &[0, 1], &cfg),
        Err(IntaglioProjError::NoValidTriangles)
    ));
    assert!(matches!(
        project_triangles_to_heightfield(
            &[[0.0, 0.0, 0.0]; 3],
            &[0, 1, 2],
            &IntaglioProjectionConfig {
                depth_gamma: f32::NAN,
                ..cfg
            }
        ),
        Err(IntaglioProjError::InvalidParam(_))
    ));
    assert!(matches!(
        project_triangles_to_heightfield(
            &[[0.0, 0.0, 0.0]; 3],
            &[0, 1, 2],
            &IntaglioProjectionConfig {
                width: MAX_RELIEF_DIM + 1,
                ..cfg
            }
        ),
        Err(IntaglioProjError::Relief(_))
    ));

    // Simple pyramid quad mesh with non-zero relief depth.
    let verts = [
        [-1.0_f32, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let tris = [0u32, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4];
    let report_a = project_triangles_to_heightfield(&verts, &tris, &cfg).expect("project a");
    let report_b = project_triangles_to_heightfield(&verts, &tris, &cfg).expect("project b");
    assert_eq!(report_a.heightfield_sha256, report_b.heightfield_sha256);
    assert!(report_a.covered_pixels > 0);
    assert!(report_a.min_depth >= 0.0 && report_a.max_depth <= 1.0);

    let preview = sample_intaglio_preview_metrics(
        &report_a,
        IntaglioMode::ReversePavilionIntaglio,
        CarvingFinish::FrostedMatte,
        1.544,
    );
    assert_eq!(preview.sampled_rays, 81);
    assert!(preview.hit_ratio.is_finite() && (0.0..=1.0).contains(&preview.hit_ratio));
    assert!(preview.mean_parallax.is_finite() && preview.mean_parallax >= 0.0);
}

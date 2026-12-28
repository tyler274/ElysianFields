#![forbid(unsafe_code)]

use ef_gemology_catalog::{
    ExtractionDesignState, ExtractionOutcomeKind, IntaglioReliefBoundsError, IntaglioReliefSpec,
    MAX_FACET_ANGLE_MDEG, MAX_FACET_COUNT, MAX_HOST_THICKNESS_UM, MAX_RELIEF_DIM_PX, MAX_RI_MILLI,
    MAX_TILT_MDEG, MIN_FACET_ANGLE_MDEG, MIN_FACET_COUNT, MIN_HOST_THICKNESS_UM,
    MIN_REMAINING_WALL_UM, MIN_RI_MILLI, MIN_TILT_MDEG, OPTICAL_SCORE_MAX_BPS,
    OpticalCutBoundsError, OpticalCutSpec, QualityTier, ReliefCarvingFace, build_reference_catalog,
    card_power_bonus_from_optical_score, is_power_bonus_monotone_pair,
    settle_extraction_preserving_designs_pure, validate_intaglio_relief_spec,
    validate_optical_cut_spec,
};

#[test]
fn optical_cut_and_intaglio_relief_specs_enforce_ri_and_wall_safety() {
    let valid_cut = OpticalCutSpec {
        refractive_index_milli: MIN_RI_MILLI,
        crown_angle_mdeg: MIN_FACET_ANGLE_MDEG,
        pavilion_angle_mdeg: MAX_FACET_ANGLE_MDEG,
        tilt_mdeg: MIN_TILT_MDEG,
        facet_count: MIN_FACET_COUNT,
    };
    assert_eq!(validate_optical_cut_spec(valid_cut), Ok(valid_cut));

    let mut bad_ri = valid_cut;
    bad_ri.refractive_index_milli = MAX_RI_MILLI + 1;
    assert_eq!(
        validate_optical_cut_spec(bad_ri),
        Err(OpticalCutBoundsError::RefractiveIndexOutOfBounds {
            value: MAX_RI_MILLI + 1,
        })
    );

    let mut bad_tilt = valid_cut;
    bad_tilt.tilt_mdeg = MAX_TILT_MDEG + 1;
    assert!(matches!(
        validate_optical_cut_spec(bad_tilt),
        Err(OpticalCutBoundsError::TiltOutOfBounds { .. })
    ));

    let mut bad_facets = valid_cut;
    bad_facets.facet_count = MAX_FACET_COUNT + 1;
    assert!(matches!(
        validate_optical_cut_spec(bad_facets),
        Err(OpticalCutBoundsError::FacetCountOutOfBounds { .. })
    ));

    let safe_relief = IntaglioReliefSpec {
        face: ReliefCarvingFace::PavilionReverse,
        host_thickness_um: MIN_HOST_THICKNESS_UM,
        relief_depth_um: (MIN_HOST_THICKNESS_UM - MIN_REMAINING_WALL_UM) as i32,
        width_px: MAX_RELIEF_DIM_PX,
        height_px: MAX_RELIEF_DIM_PX,
    };
    assert_eq!(validate_intaglio_relief_spec(safe_relief), Ok(safe_relief));

    let mut too_deep = safe_relief;
    too_deep.relief_depth_um += 1;
    assert!(matches!(
        validate_intaglio_relief_spec(too_deep),
        Err(IntaglioReliefBoundsError::ReliefDepthExceedsHost { .. })
    ));

    let mut neg_depth = safe_relief;
    neg_depth.relief_depth_um = -1;
    assert_eq!(
        validate_intaglio_relief_spec(neg_depth),
        Err(IntaglioReliefBoundsError::NegativeReliefDepth { value: -1 })
    );

    let mut thick_hi = safe_relief;
    thick_hi.host_thickness_um = MAX_HOST_THICKNESS_UM + 1;
    assert!(matches!(
        validate_intaglio_relief_spec(thick_hi),
        Err(IntaglioReliefBoundsError::HostThicknessOutOfBounds { .. })
    ));

    assert!(is_power_bonus_monotone_pair(
        QualityTier::Standard,
        4_000,
        QualityTier::Fine,
        6_000
    ));
}

#[test]
fn reference_catalog_and_extraction_preserve_learned_designs_deterministically() {
    let manifest = build_reference_catalog().expect("reference catalog");
    assert!(!manifest.records.is_empty());
    assert!(serde_json::to_string(&manifest).expect("json").is_ascii());

    let bonus_cap =
        card_power_bonus_from_optical_score(QualityTier::Heirloom, OPTICAL_SCORE_MAX_BPS);
    let bonus_over = card_power_bonus_from_optical_score(QualityTier::Heirloom, u16::MAX);
    assert_eq!(bonus_cap, bonus_over);

    let state = ExtractionDesignState {
        learned_design_mask: 0b1_0111,
        banked_shards: 100,
        pending_extraction_shards: 25,
        forfeited_shards: 0,
    };
    let extracted =
        settle_extraction_preserving_designs_pure(state, ExtractionOutcomeKind::ExtractedSafe);
    assert_eq!(extracted.learned_design_mask, state.learned_design_mask);
    assert_eq!(extracted.banked_shards, 125);
    assert_eq!(extracted.forfeited_shards, 0);

    for loss in [
        ExtractionOutcomeKind::EliminatedInRaid,
        ExtractionOutcomeKind::BetrayedInRaid,
        ExtractionOutcomeKind::AbortedDisconnect,
    ] {
        let settled = settle_extraction_preserving_designs_pure(state, loss);
        assert_eq!(settled.learned_design_mask, state.learned_design_mask);
        assert_eq!(settled.banked_shards, 100);
        assert_eq!(settled.pending_extraction_shards, 0);
        assert_eq!(settled.forfeited_shards, 25);
    }
}

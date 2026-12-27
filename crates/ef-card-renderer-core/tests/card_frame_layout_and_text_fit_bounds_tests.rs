use ef_card_renderer_core::{
    CardFrameBoundsError, CardFrameBoxSet, ORACLE_FONT_MAX_TENTHS_PT, ORACLE_FONT_MIN_TENTHS_PT,
    RectBps, canonical_card_frame_boxes, compute_frame_layout_report,
    estimate_oracle_capacity_chars_pure, select_oracle_font_tenths_pt_pure,
    validate_frame_boxes_non_overlapping,
};

#[test]
fn canonical_frame_boxes_are_in_bounds_and_pairwise_disjoint() {
    let boxes = canonical_card_frame_boxes();
    assert_eq!(validate_frame_boxes_non_overlapping(&boxes), Ok(()));

    let overlapping = CardFrameBoxSet {
        art: RectBps::new(600, 1_000, 8_800, 3_600),
        ..boxes
    };
    assert_eq!(
        validate_frame_boxes_non_overlapping(&overlapping),
        Err(CardFrameBoundsError::SlotOverlap {
            a: "title",
            b: "art",
        })
    );

    let oob = CardFrameBoxSet {
        pt_box: RectBps::new(9_000, 8_800, 2_000, 750),
        ..boxes
    };
    assert_eq!(
        validate_frame_boxes_non_overlapping(&oob),
        Err(CardFrameBoundsError::SlotOutOfBounds { slot: "pt_box" })
    );
}

#[test]
fn oracle_font_steps_down_monotonically_to_readability_floor() {
    let (f_short, fits_short) = select_oracle_font_tenths_pt_pure(40);
    assert_eq!(f_short, ORACLE_FONT_MAX_TENTHS_PT);
    assert!(fits_short);

    let (f_med, fits_med) = select_oracle_font_tenths_pt_pure(350);
    assert!(f_med < ORACLE_FONT_MAX_TENTHS_PT);
    assert!(f_med >= ORACLE_FONT_MIN_TENTHS_PT);
    assert!(fits_med);

    let (f_huge, fits_huge) = select_oracle_font_tenths_pt_pure(5_000);
    assert_eq!(f_huge, ORACLE_FONT_MIN_TENTHS_PT);
    assert!(!fits_huge);
    assert!(
        estimate_oracle_capacity_chars_pure(ORACLE_FONT_MIN_TENTHS_PT)
            > estimate_oracle_capacity_chars_pure(ORACLE_FONT_MAX_TENTHS_PT)
    );

    let report = compute_frame_layout_report(
        canonical_card_frame_boxes(),
        "Vigilance, Ward {2}. Draw a card whenever this attacks.",
    )
    .expect("valid report");
    assert!(report.fits_without_truncation);
    assert_ne!(report.digest_u64, 0);
}

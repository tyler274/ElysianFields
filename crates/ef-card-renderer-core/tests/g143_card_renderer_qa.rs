#![forbid(unsafe_code)]

use ef_card_renderer_core::{
    CardFrameBoundsError, ORACLE_FONT_MAX_TENTHS_PT, ORACLE_FONT_MIN_TENTHS_PT,
    ORACLE_FONT_STEP_TENTHS_PT, canonical_card_frame_boxes, compute_frame_layout_report,
    estimate_oracle_capacity_chars_pure, is_pure_ascii, rects_overlap_pure,
    sanitize_card_text_ascii, select_oracle_font_tenths_pt_pure, showcase_card_renderer_core,
    validate_frame_boxes_non_overlapping,
};

#[test]
fn g143_card_frame_boxes_disjoint_and_overlap_rejected() {
    let boxes = canonical_card_frame_boxes();
    assert!(validate_frame_boxes_non_overlapping(&boxes).is_ok());

    let mut overlapping = boxes;
    overlapping.art = overlapping.title;
    assert!(rects_overlap_pure(overlapping.title, overlapping.art));
    assert!(matches!(
        validate_frame_boxes_non_overlapping(&overlapping),
        Err(CardFrameBoundsError::SlotOverlap { .. })
    ));

    let mut empty = boxes;
    empty.pt_box.w = 0;
    assert!(matches!(
        validate_frame_boxes_non_overlapping(&empty),
        Err(CardFrameBoundsError::SlotOutOfBounds { slot: "pt_box" })
    ));
}

#[test]
fn g143_oracle_font_step_down_and_ascii_fallback_sanitization() {
    let (f_short, fits_short) = select_oracle_font_tenths_pt_pure(20);
    assert_eq!(f_short, ORACLE_FONT_MAX_TENTHS_PT);
    assert!(fits_short);

    let (f_huge, fits_huge) = select_oracle_font_tenths_pt_pure(50_000);
    assert_eq!(f_huge, ORACLE_FONT_MIN_TENTHS_PT);
    assert!(!fits_huge);
    assert_eq!(
        (ORACLE_FONT_MAX_TENTHS_PT - f_huge) % ORACLE_FONT_STEP_TENTHS_PT,
        0
    );
    assert!(
        estimate_oracle_capacity_chars_pure(ORACLE_FONT_MIN_TENTHS_PT)
            > estimate_oracle_capacity_chars_pure(ORACLE_FONT_MAX_TENTHS_PT)
    );

    let report_a = compute_frame_layout_report(canonical_card_frame_boxes(), "Flying, Vigilance")
        .expect("layout report");
    let report_b = compute_frame_layout_report(canonical_card_frame_boxes(), "Flying, Vigilance")
        .expect("layout report");
    assert_eq!(report_a.digest_u64, report_b.digest_u64);

    let raw = "Legendary Creature \u{2014} \u{201C}Aeon\u{201D} {W}{U}";
    let ascii = sanitize_card_text_ascii(raw);
    assert!(is_pure_ascii(&ascii));
}

#[test]
fn g143_card_renderer_showcase_deterministic_and_zero_overlaps() {
    let s1 = showcase_card_renderer_core();
    let s2 = showcase_card_renderer_core();
    assert_eq!(s1.combined_digest_fnv1a, s2.combined_digest_fnv1a);
    assert_eq!(s1.lod_count, 5);
    assert!(
        s1.entries
            .iter()
            .all(|e| e.zero_primary_overlaps && e.all_in_bounds)
    );
}

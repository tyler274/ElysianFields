//! G142.7 Section 6 regression QA for `ef-card-renderer-core`:
//! canonical card-frame box validation, overlap symmetry, and oracle font
//! capacity monotonicity across the full step-down ladder.

#![forbid(unsafe_code)]

use ef_card_renderer_core::{
    CardFrameBoundsError, CardFrameBoxSet, ORACLE_FONT_MAX_TENTHS_PT, ORACLE_FONT_MIN_TENTHS_PT,
    ORACLE_FONT_STEP_TENTHS_PT, RectBps, canonical_card_frame_boxes, compute_frame_layout_report,
    estimate_oracle_capacity_chars_pure, rects_overlap_pure, select_oracle_font_tenths_pt_pure,
    validate_frame_boxes_non_overlapping,
};

#[test]
fn oracle_capacity_is_strictly_monotonic_across_step_down_ladder() {
    let mut font = ORACLE_FONT_MAX_TENTHS_PT;
    let mut prev_cap = 0u32;
    loop {
        let cap = estimate_oracle_capacity_chars_pure(font);
        assert!(
            cap > prev_cap,
            "capacity must strictly grow as font shrinks: font={font} cap={cap} prev={prev_cap}"
        );
        let (selected, fits) = select_oracle_font_tenths_pt_pure(cap as usize);
        assert!(fits);
        assert!(selected >= font);
        prev_cap = cap;
        if font <= ORACLE_FONT_MIN_TENTHS_PT {
            break;
        }
        font -= ORACLE_FONT_STEP_TENTHS_PT;
    }

    // One char over minimum-font capacity sets fits_without_truncation = false.
    let min_cap = estimate_oracle_capacity_chars_pure(ORACLE_FONT_MIN_TENTHS_PT);
    assert_eq!(
        select_oracle_font_tenths_pt_pure(min_cap as usize + 1),
        (ORACLE_FONT_MIN_TENTHS_PT, false)
    );
}

#[test]
fn canonical_boxes_disjoint_and_all_five_slots_reject_invalid_geometry() {
    let base = canonical_card_frame_boxes();
    assert_eq!(validate_frame_boxes_non_overlapping(&base), Ok(()));

    let slots = [
        ("title", base.title),
        ("art", base.art),
        ("typeline", base.typeline),
        ("oracle", base.oracle),
        ("pt_box", base.pt_box),
    ];
    for i in 0..slots.len() {
        for j in (i + 1)..slots.len() {
            assert!(!rects_overlap_pure(slots[i].1, slots[j].1));
            assert!(!rects_overlap_pure(slots[j].1, slots[i].1));
        }
    }

    let invalid_cases = [
        (
            "title",
            CardFrameBoxSet {
                title: RectBps::new(0, 0, 0, 100),
                ..base
            },
        ),
        (
            "art",
            CardFrameBoxSet {
                art: RectBps::new(9_900, 1_300, 200, 3_600),
                ..base
            },
        ),
        (
            "typeline",
            CardFrameBoxSet {
                typeline: RectBps::new(600, 5_000, 8_800, 0),
                ..base
            },
        ),
        (
            "oracle",
            CardFrameBoxSet {
                oracle: RectBps::new(600, 9_900, 8_800, 200),
                ..base
            },
        ),
        (
            "pt_box",
            CardFrameBoxSet {
                pt_box: RectBps::new(10_000, 8_800, 1, 100),
                ..base
            },
        ),
    ];
    for (slot, bad_boxes) in invalid_cases {
        assert_eq!(
            validate_frame_boxes_non_overlapping(&bad_boxes),
            Err(CardFrameBoundsError::SlotOutOfBounds { slot })
        );
        assert_eq!(
            compute_frame_layout_report(bad_boxes, "Flying."),
            Err(CardFrameBoundsError::SlotOutOfBounds { slot })
        );
    }
}

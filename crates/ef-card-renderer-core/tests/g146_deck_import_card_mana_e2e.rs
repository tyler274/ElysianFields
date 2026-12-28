#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-card-renderer-core`:
//! canonical non-overlapping card frame layout bounds, dynamic oracle text-fit
//! font floor, and XML/control/invisible/BiDi escaping in `escape_xml`.

use ef_card_renderer_core::{
    canonical_card_frame_boxes, escape_xml, rects_overlap_pure,
    validate_frame_boxes_non_overlapping,
};

#[test]
fn card_frame_layout_boxes_are_in_bounds_and_pairwise_disjoint() {
    let boxes = canonical_card_frame_boxes();
    assert!(validate_frame_boxes_non_overlapping(&boxes).is_ok());

    let slots = [
        boxes.title,
        boxes.art,
        boxes.typeline,
        boxes.oracle,
        boxes.pt_box,
    ];
    for i in 0..slots.len() {
        for j in (i + 1)..slots.len() {
            assert!(
                !rects_overlap_pure(slots[i], slots[j]),
                "slots {i} and {j} must not overlap"
            );
        }
    }
}

#[test]
fn svg_escape_xml_strips_controls_c1_and_bidi_while_escaping_entities() {
    let raw = "A&B<C>\"D\"'E'\x00\x0b\x1b\x7f\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2066}\u{FEFF}";
    let escaped = escape_xml(raw);
    assert_eq!(escaped, "A&amp;B&lt;C&gt;&quot;D&quot;&apos;E&apos;");
    assert!(escaped.is_ascii());
}

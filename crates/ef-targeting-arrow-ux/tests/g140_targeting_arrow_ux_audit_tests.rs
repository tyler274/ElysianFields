#![forbid(unsafe_code)]

//! Deep audit regression tests covering XML/BiDi SVG escaping, extreme-coordinate
//! Bezier arrow geometry bounds, framed digest collision resistance, badge Y
//! saturation, and runtime em-dash preservation.

use ef_targeting_arrow_ux::{
    ArrowKind, ArrowLinkRequest, BlockReason, ManaColor, OverlayBuildOptions, Point2i,
    TargetCandidate, TargetEvaluation, TargetHighlightState, TargetQuery, WardCost, ZoneKind,
    build_targeting_overlay, compute_arrow_curve, escape_svg_text, evaluate_target,
};

fn make_request(target_id: u64, tooltip: &str, ward_warning: Option<&str>) -> ArrowLinkRequest {
    ArrowLinkRequest {
        source_id: 1,
        source_label: "Src".to_owned(),
        source_anchor: Point2i::new(100, 800),
        target_id,
        target_label: "Dst".to_owned(),
        target_anchor: Point2i::new(500, 200),
        kind: ArrowKind::SpellTarget,
        order_index: Some(1),
        highlight: TargetHighlightState::Legal,
        tooltip: tooltip.to_owned(),
        ward_warning: ward_warning.map(str::to_owned),
    }
}

#[test]
fn escape_svg_text_strips_xml_controls_and_bidi_chars_while_preserving_escaping() {
    let raw = "A\x00\x08\x0B\x0C\x0E\x1F\x7F<tag>&\"q\"'s'\u{200B}\u{200F}\u{202A}\u{202E}\u{2066}\u{2069}\u{FEFF}\t\n\rB";
    let escaped = escape_svg_text(raw);
    assert_eq!(escaped, "A&lt;tag&gt;&amp;&quot;q&quot;&#39;s&#39;\t\n\rB");
}

#[test]
fn compute_arrow_curve_handles_extreme_i32_coordinates_without_arc_overshoot() {
    let max_arc = 140;
    let head_len = 20;
    let half_w = 10;

    let horizontal = compute_arrow_curve(
        Point2i::new(i32::MIN, 0),
        Point2i::new(i32::MAX, 0),
        max_arc,
        head_len,
        half_w,
    );
    assert_eq!(horizontal.span_px, i32::MAX);
    assert_eq!(horizontal.arc_height_px, max_arc);
    assert!(horizontal.control_1.y.abs() <= max_arc);
    assert!(horizontal.control_2.y.abs() <= max_arc);
    assert!(horizontal.arrowhead_left.x >= i32::MAX - head_len - half_w);
    assert!(horizontal.arrowhead_right.x >= i32::MAX - head_len - half_w);

    let diagonal = compute_arrow_curve(
        Point2i::new(i32::MIN, i32::MIN),
        Point2i::new(i32::MAX, i32::MAX),
        max_arc,
        head_len,
        half_w,
    );
    assert_eq!(diagonal.span_px, i32::MAX);
    assert_eq!(diagonal.arc_height_px, max_arc);
    let rev_diagonal = compute_arrow_curve(
        Point2i::new(i32::MAX, i32::MAX),
        Point2i::new(i32::MIN, i32::MIN),
        max_arc,
        head_len,
        half_w,
    );
    assert_eq!(diagonal.span_px, rev_diagonal.span_px);
    assert_eq!(diagonal.arc_height_px, rev_diagonal.arc_height_px);
    assert_eq!(diagonal.control_1, rev_diagonal.control_2);
    assert_eq!(diagonal.control_2, rev_diagonal.control_1);

    // Arrowhead near i32::MAX boundary saturates cleanly instead of wrapping.
    let edge = compute_arrow_curve(
        Point2i::new(i32::MAX - 10, i32::MAX),
        Point2i::new(i32::MAX, i32::MAX),
        0,
        2,
        10,
    );
    assert_eq!(edge.arrowhead_left.y, i32::MAX);
    assert_eq!(edge.arrowhead_right.y, i32::MAX - 10);
}

#[test]
fn badge_y_saturates_near_i32_max_without_wrapping() {
    let mut req = make_request(2, "Edge badge", None);
    req.source_anchor = Point2i::new(100, i32::MAX);
    req.target_anchor = Point2i::new(500, i32::MAX);
    let mut opts = OverlayBuildOptions::new("edge-badge");
    opts.max_arc_height_px = 0;

    let overlay = build_targeting_overlay(&[req], &[], &opts).expect("overlay builds");
    assert!(overlay.svg_markup.contains(&format!("y=\"{}\"", i32::MAX)));
    assert!(!overlay.svg_markup.contains(&format!("y=\"{}\"", i32::MIN)));
}

#[test]
fn overlay_digest_prevents_delimiter_collision_and_tracks_ward_warning() {
    let eval_a = TargetEvaluation {
        object_id: 1,
        label: "A".to_owned(),
        state: TargetHighlightState::Legal,
        block_reasons: Vec::new(),
        primary_tooltip: "x|e:2|Legal|y".to_owned(),
        ward_warning: None,
        indestructible_note: None,
        glow_hex: "#22c55e".to_owned(),
    };
    let eval_b1 = TargetEvaluation {
        object_id: 1,
        label: "A".to_owned(),
        state: TargetHighlightState::Legal,
        block_reasons: Vec::new(),
        primary_tooltip: "x".to_owned(),
        ward_warning: None,
        indestructible_note: None,
        glow_hex: "#22c55e".to_owned(),
    };
    let eval_b2 = TargetEvaluation {
        object_id: 2,
        label: "B".to_owned(),
        state: TargetHighlightState::Legal,
        block_reasons: Vec::new(),
        primary_tooltip: "y".to_owned(),
        ward_warning: None,
        indestructible_note: None,
        glow_hex: "#22c55e".to_owned(),
    };
    let opts = OverlayBuildOptions::new("digest-frame");
    let ov_a = build_targeting_overlay(&[], &[eval_a], &opts).expect("ov_a");
    let ov_b = build_targeting_overlay(&[], &[eval_b1, eval_b2], &opts).expect("ov_b");
    assert_ne!(ov_a.digest_hex, ov_b.digest_hex);

    let ov_no_ward =
        build_targeting_overlay(&[make_request(1, "Legal", None)], &[], &opts).expect("no ward");
    let ov_with_ward = build_targeting_overlay(
        &[make_request(1, "Legal", Some("Ward warning"))],
        &[],
        &opts,
    )
    .expect("with ward");
    assert_ne!(ov_no_ward.digest_hex, ov_with_ward.digest_hex);
}

#[test]
fn runtime_tooltips_preserve_exact_unicode_em_dash() {
    let em_dash = '\u{2014}';
    assert!(WardCost::mana(2).warning_tooltip().contains(em_dash));
    assert!(
        WardCost::custom("Pay 3 life")
            .warning_tooltip()
            .contains(em_dash)
    );
    for reason in [
        BlockReason::Hexproof,
        BlockReason::Shroud,
        BlockReason::Protection {
            color: ManaColor::Red,
        },
        BlockReason::WrongType,
        BlockReason::WrongController,
        BlockReason::PhasedOut,
        BlockReason::AlreadyTargeted,
        BlockReason::OutOfZone {
            zone: ZoneKind::Graveyard,
        },
    ] {
        assert!(reason.tooltip().contains(em_dash), "missing for {reason:?}");
    }

    let mut cand = TargetCandidate::new(7, "Golem", ZoneKind::Battlefield, 1, Point2i::new(0, 0));
    cand.indestructible_note = Some("Unbreakable".to_owned());
    let eval = evaluate_target(&cand, &TargetQuery::new(9, 0));
    assert_eq!(
        eval.primary_tooltip,
        format!("Legal target {em_dash} Unbreakable")
    );
}

#![forbid(unsafe_code)]

use ef_targeting_arrow_ux::{
    ActiveArrowPoolState, ArrowKind, ArrowLinkRequest, ArrowViewportBounds, BezierControlPoints,
    MAX_ACTIVE_ARROWS, OverlayBuildOptions, Point2i, TargetHighlightState, build_targeting_overlay,
    compute_arrow_curve, escape_svg_text,
};

#[test]
fn integer_arrow_curve_stays_safe_at_i32_extremes_and_zero_span() {
    let extreme = compute_arrow_curve(
        Point2i::new(i32::MIN, i32::MAX),
        Point2i::new(i32::MAX, i32::MIN),
        140,
        16,
        8,
    );
    assert!(extreme.span_px > 0);
    assert!(extreme.svg_cubic_path_data().is_ascii());

    let zero = compute_arrow_curve(Point2i::new(100, 100), Point2i::new(100, 100), 140, 16, 8);
    assert_eq!(zero.span_px, 0);
    assert_eq!(zero.arc_height_px, 0);
}

#[test]
fn bezier_viewport_clamp_and_active_arrow_cap_fail_closed() {
    let bounds = ArrowViewportBounds::standard_1440x900();
    let clamped = BezierControlPoints {
        p0: Point2i::new(i32::MIN, i32::MAX),
        p1: Point2i::new(-99_999, 99_999),
        p2: Point2i::new(99_999, -99_999),
        p3: Point2i::new(i32::MAX, i32::MIN),
    }
    .clamp_to_viewport(bounds);
    assert!(clamped.all_within(bounds));

    let mut pool = ActiveArrowPoolState::new(u32::MAX);
    assert_eq!(pool.max_arrows, MAX_ACTIVE_ARROWS);
    for _ in 0..MAX_ACTIVE_ARROWS {
        pool = pool.acquire_one().expect("within cap");
    }
    assert!(pool.acquire_one().is_err());
    assert!(ActiveArrowPoolState::new(4).release_one().is_err());
}

#[test]
fn overlay_escapes_svg_controls_and_bidi_characters_in_tooltips() {
    let hostile = "Ward\u{202E}\u{200B}\x00\x07\x1b <2> & \"pay\"";
    assert_eq!(
        escape_svg_text(hostile),
        "Ward &lt;2&gt; &amp; &quot;pay&quot;"
    );

    let req = ArrowLinkRequest {
        source_id: 1,
        source_label: "Src".to_owned(),
        source_anchor: Point2i::new(100, 800),
        target_id: 2,
        target_label: "Dst".to_owned(),
        target_anchor: Point2i::new(500, 200),
        kind: ArrowKind::SpellTarget,
        order_index: Some(1),
        highlight: TargetHighlightState::Legal,
        tooltip: hostile.to_owned(),
        ward_warning: None,
    };
    let ov = build_targeting_overlay(&[req], &[], &OverlayBuildOptions::new("g145-qa"))
        .expect("overlay builds");
    assert!(!ov.svg_markup.contains('\u{202E}'));
    assert!(!ov.svg_markup.contains('\u{200B}'));
    assert!(!ov.svg_markup.contains('\x07'));
    assert!(!ov.svg_markup.contains('\x1b'));
    assert!(
        ov.svg_markup
            .contains("Ward &lt;2&gt; &amp; &quot;pay&quot;")
    );
}

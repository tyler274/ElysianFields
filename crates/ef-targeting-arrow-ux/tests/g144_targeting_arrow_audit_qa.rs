#![forbid(unsafe_code)]

use ef_targeting_arrow_ux::{
    ArrowKind, ArrowLinkRequest, ArrowViewportBounds, MAX_ACTIVE_ARROWS, MAX_BEZIER_SEGMENTS,
    MIN_BEZIER_SEGMENTS, OverlayBuildOptions, Point2i, TargetHighlightState,
    build_targeting_overlay, clamp_bezier_segments, clamp_max_active_arrows,
    clamp_point_to_viewport, clear_overlay, compute_arrow_curve, escape_svg_text, isqrt_u64,
};

#[test]
fn escape_svg_text_strips_c1_invisible_and_bidi_controls() {
    let hostile = concat!(
        "A",
        "\u{0000}\u{0008}\u{000B}\u{000C}\u{001F}\u{007F}",
        "\u{0080}\u{0085}\u{009B}\u{009F}",
        "\u{00AD}\u{061C}\u{180E}",
        "\u{200B}\u{200C}\u{200D}\u{200E}\u{200F}",
        "\u{202A}\u{202B}\u{202C}\u{202D}\u{202E}",
        "\u{2060}\u{2061}\u{2062}\u{2063}\u{2064}\u{2065}",
        "\u{2066}\u{2067}\u{2068}\u{2069}",
        "\u{FEFF}",
        "<&>\"'B"
    );
    let escaped = escape_svg_text(hostile);
    assert_eq!(escaped, "A&lt;&amp;&gt;&quot;&#39;B");
    for ch in escaped.chars() {
        assert!(!('\u{0080}'..='\u{009F}').contains(&ch));
        assert!(!('\u{2060}'..='\u{2069}').contains(&ch));
        assert!(ch != '\u{00AD}' && ch != '\u{061C}' && ch != '\u{180E}' && ch != '\u{FEFF}');
    }
}

#[test]
fn overlay_tooltip_sanitizes_control_and_xml_payloads_and_clears_in_0ms() {
    let req = ArrowLinkRequest {
        source_id: 10,
        source_label: "Src".to_owned(),
        source_anchor: Point2i::new(100, 100),
        target_id: 20,
        target_label: "Dst".to_owned(),
        target_anchor: Point2i::new(600, 300),
        kind: ArrowKind::SpellTarget,
        order_index: Some(1),
        highlight: TargetHighlightState::Legal,
        tooltip: "Ward\u{0085}\u{00AD}\u{061C}\u{180E}\u{2060}\u{2063}\u{202E}<script>".to_owned(),
        ward_warning: None,
    };
    let options = OverlayBuildOptions::new("g144-audit");
    let overlay = build_targeting_overlay(&[req], &[], &options).expect("valid overlay");
    assert_eq!(overlay.clear_duration_ms, 0);
    assert!(!overlay.svg_markup.contains("<script>"));
    assert!(overlay.svg_markup.contains("&lt;script&gt;"));
    for banned in [
        '\u{0085}', '\u{00AD}', '\u{061C}', '\u{180E}', '\u{2060}', '\u{2063}', '\u{202E}',
    ] {
        assert!(!overlay.svg_markup.contains(banned));
    }

    let cleared = clear_overlay(&overlay);
    assert!(cleared.is_cleared);
    assert_eq!(cleared.clear_duration_ms, 0);
    assert!(cleared.arrows.is_empty());
}

#[test]
fn extreme_integer_arrow_geometry_and_caps_never_overflow() {
    assert_eq!(isqrt_u64(0), 0);
    assert_eq!(isqrt_u64(u64::MAX), u32::MAX as u64);

    let curve = compute_arrow_curve(
        Point2i::new(i32::MIN, i32::MIN),
        Point2i::new(i32::MAX, i32::MAX),
        200,
        24,
        12,
    );
    assert!(curve.arc_height_px >= 0);
    assert!(curve.arc_height_px <= 200);

    let zero_curve = compute_arrow_curve(Point2i::new(50, 50), Point2i::new(50, 50), 120, 16, 8);
    assert_eq!(zero_curve.span_px, 0);
    assert_eq!(zero_curve.arc_height_px, 0);

    let bounds = ArrowViewportBounds::standard_1440x900();
    let clamped = clamp_point_to_viewport(Point2i::new(i32::MIN, i32::MAX), bounds);
    assert_eq!(clamped.x, bounds.min_x);
    assert_eq!(clamped.y, bounds.max_y);
    assert_eq!(clamp_bezier_segments(0), MIN_BEZIER_SEGMENTS);
    assert_eq!(clamp_bezier_segments(u32::MAX), MAX_BEZIER_SEGMENTS);
    assert_eq!(clamp_max_active_arrows(0), 1);
    assert_eq!(clamp_max_active_arrows(u32::MAX), MAX_ACTIVE_ARROWS);
}

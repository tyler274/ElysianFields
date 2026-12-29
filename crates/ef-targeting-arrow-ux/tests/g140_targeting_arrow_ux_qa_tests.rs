#![forbid(unsafe_code)]

//! Integration QA verifying Bezier targeting-arrow spline endpoint and apex
//! bounds, targeting color semantics, concurrent arrow/segment limits, and
//! extreme-integer / empty-overlay sanitization.

use ef_targeting_arrow_ux::{
    ActiveArrowPoolState, ArrowKind, ArrowLinkRequest, ArrowViewportBounds, BezierControlPoints,
    DEFAULT_BEZIER_SEGMENTS, DEFAULT_MAX_ACTIVE_ARROWS, MAX_ACTIVE_ARROWS, MAX_BEZIER_SEGMENTS,
    MAX_VIEWPORT_COORD, MIN_ACTIVE_ARROWS, MIN_BEZIER_SEGMENTS, MIN_VIEWPORT_COORD,
    OverlayBuildOptions, Point2i, TargetCandidate, TargetHighlightState, TargetQuery,
    TargetingArrowBoundsError, WardCost, ZoneKind, build_targeting_overlay, clamp_active_arrows,
    clamp_bezier_segments, clamp_max_active_arrows, clear_overlay, compute_arrow_curve,
    escape_svg_text, evaluate_target, isqrt_u64, showcase_targeting_arrow_ux,
};

#[test]
fn spline_endpoint_apex_bounds_and_symmetry_hold_across_spans() {
    let a = Point2i::new(180, 620);
    let b = Point2i::new(1_120, 620);
    let max_arc = 140;
    let ab = compute_arrow_curve(a, b, max_arc, 16, 8);
    let ba = compute_arrow_curve(b, a, max_arc, 16, 8);

    assert_eq!(ab.span_px, ba.span_px);
    assert_eq!(ab.arc_height_px, ba.arc_height_px);
    assert!(ab.arc_height_px > 0 && ab.arc_height_px <= max_arc);
    assert_eq!(ab.quadratic_control, ba.quadratic_control);
    assert_eq!(ab.badge_center, ba.badge_center);
    assert_eq!(ab.control_1, ba.control_2);
    assert_eq!(ab.control_2, ba.control_1);

    // Zero-span curve stays degenerate and safe.
    let zero = compute_arrow_curve(a, a, max_arc, 16, 8);
    assert_eq!(zero.span_px, 0);
    assert_eq!(zero.arc_height_px, 0);
    assert_eq!(zero.arrowhead_tip, a);
    assert_eq!(zero.badge_center, a);

    // Exact integer square root stays monotonic and exact across checkpoints.
    for val in [0u64, 1, 2, 15, 16, 999, 1_000_000, 99_999_999] {
        let r = isqrt_u64(val);
        assert!(r * r <= val);
        assert!((r + 1) * (r + 1) > val);
    }

    // Arc height scales monotonically with horizontal span.
    let short = compute_arrow_curve(Point2i::new(0, 500), Point2i::new(80, 500), 160, 16, 8);
    let mid = compute_arrow_curve(Point2i::new(0, 500), Point2i::new(400, 500), 160, 16, 8);
    let long = compute_arrow_curve(Point2i::new(0, 500), Point2i::new(1_200, 500), 160, 16, 8);
    assert!(short.arc_height_px <= mid.arc_height_px);
    assert!(mid.arc_height_px <= long.arc_height_px);
    assert!(long.arc_height_px <= 160);
}

#[test]
fn targeting_color_semantics_and_svg_markup_escaping_are_consistent() {
    for kind in ArrowKind::ALL {
        let hex = kind.stroke_hex();
        assert!(hex.starts_with('#') && hex.len() == 7);
        assert!(hex[1..].bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(!kind.label().is_empty() && kind.label().is_ascii());
    }

    let base = TargetCandidate::new(1, "Unit", ZoneKind::Battlefield, 1, Point2i::new(400, 300));
    let query = TargetQuery::new(42, 0);

    let legal = evaluate_target(&base, &query);
    assert_eq!(legal.state, TargetHighlightState::Legal);
    assert_eq!(legal.glow_hex, "#22c55e");

    let mut warded = base.clone();
    warded.has_ward_cost = Some(WardCost::mana(2));
    let ward_eval = evaluate_target(&warded, &query);
    assert_eq!(ward_eval.state, TargetHighlightState::LegalWithWard);
    assert_eq!(ward_eval.glow_hex, "#f59e0b");

    let mut hexproof = base;
    hexproof.has_hexproof = true;
    let illegal = evaluate_target(&hexproof, &query);
    assert_eq!(illegal.state, TargetHighlightState::Illegal);
    assert!(illegal.glow_hex.starts_with('#') && illegal.glow_hex.len() == 7);

    // Every arrow kind renders cleanly with safe SVG escaping and instant 0ms clear.
    let reqs: Vec<ArrowLinkRequest> = ArrowKind::ALL
        .iter()
        .enumerate()
        .map(|(i, &kind)| ArrowLinkRequest {
            source_id: 10 + i as u64,
            source_label: "Src <A> & \"B\"".to_owned(),
            source_anchor: Point2i::new(100 + (i as i32) * 80, 820),
            target_id: 50 + i as u64,
            target_label: "Dst 'C'".to_owned(),
            target_anchor: Point2i::new(180 + (i as i32) * 80, 200),
            kind,
            order_index: Some((i + 1) as u32),
            highlight: TargetHighlightState::Legal,
            tooltip: escape_svg_text(kind.label()),
            ward_warning: None,
        })
        .collect();
    let overlay =
        build_targeting_overlay(&reqs, &[], &OverlayBuildOptions::new("qa-arrows")).unwrap();
    assert_eq!(overlay.arrows.len(), ArrowKind::ALL.len());
    assert!(!overlay.svg_markup.contains("<script"));

    let cleared = clear_overlay(&overlay);
    assert!(cleared.is_cleared && cleared.clear_duration_ms == 0 && cleared.arrows.is_empty());
    assert_eq!(
        showcase_targeting_arrow_ux().digest_hex,
        showcase_targeting_arrow_ux().digest_hex
    );
}

#[test]
fn viewport_clamping_segment_limits_and_arrow_pool_sanitize_extreme_integers() {
    let vp = ArrowViewportBounds::new(i32::MIN, i32::MAX, i32::MIN, i32::MAX)
        .expect("extreme bounds clamp cleanly");
    assert_eq!(vp.min_x, MIN_VIEWPORT_COORD);
    assert_eq!(vp.max_x, MAX_VIEWPORT_COORD);
    assert_eq!(vp.min_y, MIN_VIEWPORT_COORD);
    assert_eq!(vp.max_y, MAX_VIEWPORT_COORD);

    // Inverted bounds fail closed.
    assert!(matches!(
        ArrowViewportBounds::new(500, 100, 0, 100),
        Err(TargetingArrowBoundsError::InvalidViewportBounds { .. })
    ));

    let extreme = BezierControlPoints {
        p0: Point2i::new(i32::MIN, i32::MAX),
        p1: Point2i::new(i32::MAX, i32::MIN),
        p2: Point2i::new(i32::MIN, i32::MIN),
        p3: Point2i::new(i32::MAX, i32::MAX),
    };
    let clamped = extreme.clamp_to_viewport(ArrowViewportBounds::standard_1440x900());
    assert!(clamped.all_within(ArrowViewportBounds::standard_1440x900()));
    assert_eq!(
        clamped.clamp_to_viewport(ArrowViewportBounds::standard_1440x900()),
        clamped
    );

    assert_eq!(clamp_bezier_segments(0), MIN_BEZIER_SEGMENTS);
    assert_eq!(
        clamp_bezier_segments(DEFAULT_BEZIER_SEGMENTS),
        DEFAULT_BEZIER_SEGMENTS
    );
    assert_eq!(clamp_bezier_segments(u32::MAX), MAX_BEZIER_SEGMENTS);

    assert_eq!(clamp_max_active_arrows(0), MIN_ACTIVE_ARROWS);
    assert_eq!(
        clamp_max_active_arrows(DEFAULT_MAX_ACTIVE_ARROWS),
        DEFAULT_MAX_ACTIVE_ARROWS
    );
    assert_eq!(clamp_max_active_arrows(u32::MAX), MAX_ACTIVE_ARROWS);
    assert_eq!(clamp_active_arrows(u32::MAX, 0), MIN_ACTIVE_ARROWS);

    let mut pool = ActiveArrowPoolState::new(u32::MAX);
    assert_eq!(pool.max_arrows, MAX_ACTIVE_ARROWS);
    for expected in 1..=MAX_ACTIVE_ARROWS {
        pool = pool.acquire_one().expect("slot below ceiling");
        assert_eq!(pool.active, expected);
    }
    assert_eq!(
        pool.acquire_one(),
        Err(TargetingArrowBoundsError::ArrowCapExceeded {
            active: MAX_ACTIVE_ARROWS + 1,
            max_arrows: MAX_ACTIVE_ARROWS,
        })
    );
    for expected in (0..MAX_ACTIVE_ARROWS).rev() {
        pool = pool.release_one().expect("slot release");
        assert_eq!(pool.active, expected);
    }
    assert_eq!(
        pool.release_one(),
        Err(TargetingArrowBoundsError::NoActiveArrowToRelease)
    );
}

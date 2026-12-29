//! G142.40 QA suite for `ef-targeting-arrow-ux`.
//!
//! Covers zero-length/self-targeting integer Bezier curves, viewport clamping
//! and pool cap bounds, colorblind line/dash distinction across highlight
//! states, overlay validation guards, and deterministic digest stability.

#![forbid(unsafe_code)]

use ef_targeting_arrow_ux::{
    ActiveArrowPoolState, ArrowKind, ArrowLinkRequest, ArrowViewportBounds, BezierControlPoints,
    MAX_ACTIVE_ARROWS, MAX_BEZIER_SEGMENTS, MIN_ACTIVE_ARROWS, MIN_BEZIER_SEGMENTS,
    OverlayBuildOptions, Point2i, TargetHighlightState, TargetingArrowBoundsError,
    TargetingArrowError, build_multi_target_chain, build_targeting_overlay, clamp_active_arrows,
    clamp_bezier_segments, clear_overlay, compute_arrow_curve,
};

#[test]
fn self_targeting_zero_length_and_clamped_bezier_viewport_bounds() {
    // Self-targeting / zero-length arrow must return a safe degenerate curve.
    let anchor = Point2i::new(640, 360);
    let curve = compute_arrow_curve(anchor, anchor, 140, 16, 8);
    assert_eq!(curve.span_px, 0);
    assert_eq!(curve.arc_height_px, 0);
    assert_eq!(curve.start, anchor);
    assert_eq!(curve.end, anchor);
    assert_eq!(curve.control_1, anchor);
    assert_eq!(curve.control_2, anchor);
    assert_eq!(curve.arrowhead_tip, anchor);
    assert_eq!(curve.arrowhead_left, anchor);
    assert_eq!(curve.arrowhead_right, anchor);
    assert_eq!(curve.badge_center, anchor);

    // Inverted viewport bounds fail closed.
    assert!(matches!(
        ArrowViewportBounds::new(500, 100, 0, 900),
        Err(TargetingArrowBoundsError::InvalidViewportBounds { .. })
    ));
    assert!(matches!(
        ArrowViewportBounds::new(0, 1440, 800, 200),
        Err(TargetingArrowBoundsError::InvalidViewportBounds { .. })
    ));

    let bounds = ArrowViewportBounds::standard_1440x900();
    let raw_pts = BezierControlPoints {
        p0: Point2i::new(-5_000, -100),
        p1: Point2i::new(500, 20_000),
        p2: Point2i::new(9_999, 450),
        p3: Point2i::new(1_200, 901),
    };
    let clamped = raw_pts.clamp_to_viewport(bounds);
    assert!(clamped.all_within(bounds));
    assert_eq!(clamped.p0, Point2i::new(0, 0));
    assert_eq!(clamped.p1, Point2i::new(500, 900));
    assert_eq!(clamped.p2, Point2i::new(1_440, 450));
    assert_eq!(clamped.p3, Point2i::new(1_200, 900));

    // Segment tessellation and active arrow pool bounds.
    assert_eq!(clamp_bezier_segments(0), MIN_BEZIER_SEGMENTS);
    assert_eq!(clamp_bezier_segments(9_999), MAX_BEZIER_SEGMENTS);
    assert_eq!(clamp_active_arrows(500, 10), 10);
    assert_eq!(clamp_active_arrows(500, 999), MAX_ACTIVE_ARROWS);

    let mut pool = ActiveArrowPoolState::new(0);
    assert_eq!(pool.max_arrows, MIN_ACTIVE_ARROWS);
    assert_eq!(
        pool.release_one(),
        Err(TargetingArrowBoundsError::NoActiveArrowToRelease)
    );
    pool = pool.acquire_one().expect("acquire slot");
    assert_eq!(pool.active, 1);
    assert!(matches!(
        pool.acquire_one(),
        Err(TargetingArrowBoundsError::ArrowCapExceeded { .. })
    ));
    pool = pool.release_one().expect("release slot");
    assert_eq!(pool.active, 0);
}

#[test]
fn colorblind_dash_distinction_and_overlay_validation_guards() {
    let requests = vec![
        ArrowLinkRequest {
            source_id: 1,
            source_label: "Caster".to_owned(),
            source_anchor: Point2i::new(100, 700),
            target_id: 2,
            target_label: "Legal".to_owned(),
            target_anchor: Point2i::new(500, 200),
            kind: ArrowKind::SpellTarget,
            order_index: Some(1),
            highlight: TargetHighlightState::Legal,
            tooltip: "Legal target".to_owned(),
            ward_warning: None,
        },
        ArrowLinkRequest {
            source_id: 1,
            source_label: "Caster".to_owned(),
            source_anchor: Point2i::new(100, 700),
            target_id: 3,
            target_label: "Ward".to_owned(),
            target_anchor: Point2i::new(700, 220),
            kind: ArrowKind::SpellTarget,
            order_index: Some(2),
            highlight: TargetHighlightState::LegalWithWard,
            tooltip: "Ward 2".to_owned(),
            ward_warning: Some("Ward 2".to_owned()),
        },
        ArrowLinkRequest {
            source_id: 1,
            source_label: "Caster".to_owned(),
            source_anchor: Point2i::new(100, 700),
            target_id: 4,
            target_label: "Hexproof".to_owned(),
            target_anchor: Point2i::new(900, 240),
            kind: ArrowKind::SpellTarget,
            order_index: Some(3),
            highlight: TargetHighlightState::Illegal,
            tooltip: "Hexproof".to_owned(),
            ward_warning: None,
        },
    ];

    let opts = OverlayBuildOptions::new("g142-dash");
    let ov = build_targeting_overlay(&requests, &[], &opts).expect("overlay");
    assert_eq!(ov.arrows.len(), 3);

    // Distinct stroke-dasharray patterns ensure state readability beyond color alone.
    assert!(ov.svg_markup.contains("stroke-dasharray=\"14 4\""));
    assert!(ov.svg_markup.contains("stroke-dasharray=\"10 6\""));
    assert_eq!(
        ov.svg_markup.matches("stroke-dasharray=\"").count(),
        2,
        "legal arrow stays solid while ward and illegal arrows use distinct dashes"
    );

    // Unique DOM identifiers across all rendered arrows.
    let path_ids: std::collections::BTreeSet<&str> =
        ov.arrows.iter().map(|a| a.path_id.as_str()).collect();
    let marker_ids: std::collections::BTreeSet<&str> =
        ov.arrows.iter().map(|a| a.marker_id.as_str()).collect();
    assert_eq!(path_ids.len(), 3);
    assert_eq!(marker_ids.len(), 3);

    // Validation guards reject malformed overlay options.
    assert!(matches!(
        build_targeting_overlay(&requests, &[], &OverlayBuildOptions::new("")),
        Err(TargetingArrowError::EmptyOverlayId)
    ));
    assert!(matches!(
        build_targeting_overlay(&requests, &[], &OverlayBuildOptions::new("bad id/1")),
        Err(TargetingArrowError::InvalidOverlayIdChar(_))
    ));
    let mut bad_dim = OverlayBuildOptions::new("dim");
    bad_dim.canvas_width_px = 0;
    assert!(matches!(
        build_targeting_overlay(&requests, &[], &bad_dim),
        Err(TargetingArrowError::InvalidCanvasDimensions { .. })
    ));
    let mut bad_op = OverlayBuildOptions::new("op");
    bad_op.dim_opacity_percent = 101;
    assert!(matches!(
        build_targeting_overlay(&requests, &[], &bad_op),
        Err(TargetingArrowError::InvalidOpacityPercent(101))
    ));
    let mut bad_hover = OverlayBuildOptions::new("hover");
    bad_hover.hovered_arrow_index = Some(9);
    assert!(matches!(
        build_targeting_overlay(&requests, &[], &bad_hover),
        Err(TargetingArrowError::InvalidHoverIndex { index: 9, count: 3 })
    ));

    // Clear overlay resolves in 0 ms with empty arrows.
    let cleared = clear_overlay(&ov);
    assert!(cleared.is_cleared);
    assert_eq!(cleared.clear_duration_ms, 0);
    assert!(cleared.arrows.is_empty());
}

#[test]
fn deterministic_overlay_digests_and_multi_target_chain_ordering() {
    let targets = [
        (10, "Alpha".to_owned(), Point2i::new(300, 200)),
        (11, "Beta".to_owned(), Point2i::new(600, 200)),
        (12, "Gamma".to_owned(), Point2i::new(900, 200)),
    ];
    let chain = build_multi_target_chain(
        1,
        "ChainSpell",
        Point2i::new(600, 800),
        ArrowKind::TriggeredAbility,
        &targets,
        &[],
    );
    assert_eq!(
        chain.iter().map(|r| r.order_index).collect::<Vec<_>>(),
        vec![Some(1), Some(2), Some(3)]
    );

    let opts = OverlayBuildOptions::new("det-chain");
    let ov_a = build_targeting_overlay(&chain, &[], &opts).expect("ov a");
    let ov_b = build_targeting_overlay(&chain, &[], &opts).expect("ov b");
    assert_eq!(ov_a.digest_hex, ov_b.digest_hex);
    assert_eq!(ov_a.svg_markup, ov_b.svg_markup);

    let mut hovered_opts = opts;
    hovered_opts.hovered_arrow_index = Some(1);
    let ov_hover = build_targeting_overlay(&chain, &[], &hovered_opts).expect("ov hover");
    assert_ne!(ov_a.digest_hex, ov_hover.digest_hex);
    assert!(ov_hover.arrows[1].is_hovered);
    assert!(ov_hover.arrows[0].is_dimmed);
    assert!(ov_hover.arrows[2].is_dimmed);
}

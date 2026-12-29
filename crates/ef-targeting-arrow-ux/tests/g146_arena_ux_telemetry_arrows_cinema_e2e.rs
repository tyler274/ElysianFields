//! G146 E2E coverage for `ef-targeting-arrow-ux`: SVG/XML/BiDi escaping and
//! integer Bezier curve overflow safety on extreme coordinates.

#![forbid(unsafe_code)]

use ef_targeting_arrow_ux::{Point2i, compute_arrow_curve, escape_svg_text};

#[test]
fn svg_escaping_and_extreme_arrow_curves_stay_safe() {
    let escaped = escape_svg_text("<script>'\"&\u{200B}\u{202E}\u{FEFF}\x00\x07");
    assert_eq!(escaped, "&lt;script&gt;&#39;&quot;&amp;");

    let curve = compute_arrow_curve(
        Point2i::new(i32::MIN, i32::MIN),
        Point2i::new(i32::MAX, i32::MAX),
        200,
        12,
        6,
    );
    assert!(curve.arc_height_px >= 0 && curve.arc_height_px <= 200);
    assert!(!curve.svg_cubic_path_data().is_empty());
    assert!(!curve.svg_quadratic_path_data().is_empty());
}

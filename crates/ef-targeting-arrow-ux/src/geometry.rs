use serde::{Deserialize, Serialize};

use crate::types::Point2i;

/// Pure integer floor square root using binary search (zero floating-point ops).
#[must_use]
pub const fn isqrt_u64(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    let mut lo: u64 = 1;
    let mut hi: u64 = n;
    if hi > u32::MAX as u64 {
        hi = u32::MAX as u64;
    }
    let mut ans: u64 = 1;
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        if mid <= n / mid {
            ans = mid;
            if mid == u64::MAX {
                break;
            }
            lo = mid + 1;
        } else {
            hi = mid - 1;
        }
    }
    ans
}

/// Computed integer Bezier curve, arrowhead geometry, and badge anchor.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct ArrowCurve {
    pub start: Point2i,
    pub control_1: Point2i,
    pub control_2: Point2i,
    pub end: Point2i,
    pub quadratic_control: Point2i,
    pub span_px: i32,
    pub arc_height_px: i32,
    pub arrowhead_tip: Point2i,
    pub arrowhead_left: Point2i,
    pub arrowhead_right: Point2i,
    pub badge_center: Point2i,
}

impl ArrowCurve {
    /// Returns the SVG cubic Bezier path data string `M x0 y0 C c1x c1y, c2x c2y, x1 y1`.
    #[must_use]
    pub fn svg_cubic_path_data(&self) -> String {
        format!(
            "M {} {} C {} {}, {} {}, {} {}",
            self.start.x,
            self.start.y,
            self.control_1.x,
            self.control_1.y,
            self.control_2.x,
            self.control_2.y,
            self.end.x,
            self.end.y
        )
    }

    /// Returns the SVG quadratic Bezier path data string `M x0 y0 Q cx cy, x1 y1`.
    #[must_use]
    pub fn svg_quadratic_path_data(&self) -> String {
        format!(
            "M {} {} Q {} {}, {} {}",
            self.start.x,
            self.start.y,
            self.quadratic_control.x,
            self.quadratic_control.y,
            self.end.x,
            self.end.y
        )
    }
}

fn euclidean_dist_u64(a: Point2i, b: Point2i) -> u64 {
    let dx = a.dx(b).unsigned_abs() as u128;
    let dy = a.dy(b).unsigned_abs() as u128;
    let d2 = dx * dx + dy * dy;
    if d2 <= u64::MAX as u128 {
        return isqrt_u64(d2 as u64);
    }
    let mut lo: u128 = u32::MAX as u128;
    let mut hi: u128 = u64::MAX as u128;
    let mut ans: u128 = lo;
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        if mid <= d2 / mid {
            ans = mid;
            if mid == u64::MAX as u128 {
                break;
            }
            lo = mid + 1;
        } else {
            hi = mid - 1;
        }
    }
    ans as u64
}

/// Computes an integer Bezier arrow curve from `start` to `end`.
///
/// The perpendicular arc height scales deterministically with span distance.
/// For symmetric visual arcs, horizontal arrows always arch toward negative Y
/// (upward in screen coordinates), so reversing `start` and `end` yields the
/// exact same `span_px`, `arc_height_px`, `quadratic_control`, and mirrored
/// cubic control points.
#[must_use]
pub fn compute_arrow_curve(
    start: Point2i,
    end: Point2i,
    max_arc_height_px: i32,
    arrowhead_len_px: i32,
    arrowhead_half_width_px: i32,
) -> ArrowCurve {
    let clamped_max_arc = max_arc_height_px.max(0);
    let dx = start.dx(end);
    let dy = start.dy(end);
    let span_u64 = euclidean_dist_u64(start, end);
    let span_i64 = span_u64.min(i64::MAX as u64) as i64;
    let span_px = i32::try_from(span_u64).unwrap_or(i32::MAX);

    if span_i64 == 0 {
        return ArrowCurve {
            start,
            control_1: start,
            control_2: end,
            end,
            quadratic_control: start,
            span_px: 0,
            arc_height_px: 0,
            arrowhead_tip: end,
            arrowhead_left: end,
            arrowhead_right: end,
            badge_center: start,
        };
    }

    // Arc height scales deterministically as span / 4, clamped to [18, max_arc_height_px].
    let scaled_arc = (span_i64 / 4).clamp(18.min(clamped_max_arc as i64), clamped_max_arc as i64);
    let arc_height_px = scaled_arc as i32;

    // Canonical perpendicular normal (nx, ny) scaled by span:
    // Choose the orientation so reversing (start, end) preserves the arc side.
    let (mut nx, mut ny) = (-dy, dx);
    if ny > 0 || (ny == 0 && nx < 0) {
        nx = -nx;
        ny = -ny;
    }

    // Offset in pixels = (nx * scaled_arc) / span_i64 (integer division).
    let off_x = (nx.saturating_mul(scaled_arc)) / span_i64;
    let off_y = (ny.saturating_mul(scaled_arc)) / span_i64;

    // Cubic control points at 1/3 and 2/3 along the chord, lifted by (off_x, off_y).
    let c1_x = (start.x as i64) + (dx / 3) + off_x;
    let c1_y = (start.y as i64) + (dy / 3) + off_y;
    let c2_x = (end.x as i64) - (dx / 3) + off_x;
    let c2_y = (end.y as i64) - (dy / 3) + off_y;

    // Quadratic control point at the chord midpoint, lifted by (off_x * 4 / 3, off_y * 4 / 3)
    // so its peak matches the cubic curve's apex at t = 1/2.
    let mid_x = ((start.x as i64) + (end.x as i64)) / 2;
    let mid_y = ((start.y as i64) + (end.y as i64)) / 2;
    let q_x = mid_x + (off_x.saturating_mul(4)) / 3;
    let q_y = mid_y + (off_y.saturating_mul(4)) / 3;

    let control_1 = Point2i::new(
        c1_x.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        c1_y.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
    );
    let control_2 = Point2i::new(
        c2_x.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        c2_y.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
    );
    let quadratic_control = Point2i::new(
        q_x.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        q_y.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
    );

    // Cubic Bezier midpoint B(1/2) = (P0 + 3*C1 + 3*C2 + P3) / 8.
    let badge_x =
        ((start.x as i64) + 3 * (control_1.x as i64) + 3 * (control_2.x as i64) + (end.x as i64))
            / 8;
    let badge_y =
        ((start.y as i64) + 3 * (control_1.y as i64) + 3 * (control_2.y as i64) + (end.y as i64))
            / 8;
    let badge_center = Point2i::new(badge_x as i32, badge_y as i32);

    // Arrowhead direction tangent from control_2 -> end (fallback start -> end).
    let (mut tx, mut ty) = (control_2.dx(end), control_2.dy(end));
    let mut t_len = euclidean_dist_u64(control_2, end).min(i64::MAX as u64) as i64;
    if t_len == 0 {
        tx = dx;
        ty = dy;
        t_len = span_i64;
    }

    let head_len = arrowhead_len_px.max(0) as i64;
    let half_w = arrowhead_half_width_px.max(0) as i64;

    let base_x = (end.x as i64) - (tx.saturating_mul(head_len)) / t_len;
    let base_y = (end.y as i64) - (ty.saturating_mul(head_len)) / t_len;

    // Perpendicular to tangent: (-ty, tx).
    let wing_dx = ((-ty).saturating_mul(half_w)) / t_len;
    let wing_dy = (tx.saturating_mul(half_w)) / t_len;

    let arrowhead_left = Point2i::new(
        (base_x + wing_dx).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        (base_y + wing_dy).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
    );
    let arrowhead_right = Point2i::new(
        (base_x - wing_dx).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        (base_y - wing_dy).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
    );

    ArrowCurve {
        start,
        control_1,
        control_2,
        end,
        quadratic_control,
        span_px,
        arc_height_px,
        arrowhead_tip: end,
        arrowhead_left,
        arrowhead_right,
        badge_center,
    }
}

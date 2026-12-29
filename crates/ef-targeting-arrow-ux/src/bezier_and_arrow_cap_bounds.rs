//! Pure-integer Bezier control-point viewport clamping, segment tessellation count
//! clamping, and concurrent targeting-arrow cap bounds for `ef-targeting-arrow-ux`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.
//! Reuses `crate::types::Point2i`.

use thiserror::Error;

use crate::types::Point2i;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const TARGETING_ARROW_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum allowed clamped viewport coordinate.
pub const MIN_VIEWPORT_COORD: i32 = -4_096;
/// Maximum allowed clamped viewport coordinate.
pub const MAX_VIEWPORT_COORD: i32 = 8_192;

/// Minimum Bezier segment tessellation count.
pub const MIN_BEZIER_SEGMENTS: u32 = 2;
/// Default Bezier segment tessellation count (matches gizmo default).
pub const DEFAULT_BEZIER_SEGMENTS: u32 = 16;
/// Maximum allowed Bezier segment tessellation count.
pub const MAX_BEZIER_SEGMENTS: u32 = 128;

/// Minimum allowed concurrent targeting arrow cap.
pub const MIN_ACTIVE_ARROWS: u32 = 1;
/// Default concurrent targeting arrow cap.
pub const DEFAULT_MAX_ACTIVE_ARROWS: u32 = 32;
/// Hard upper bound on concurrent targeting arrows.
pub const MAX_ACTIVE_ARROWS: u32 = 128;

/// Fail-closed validation errors for arrow viewport bounds and concurrent arrow pools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TargetingArrowBoundsError {
    #[error("invalid viewport bounds x=[{min_x}..={max_x}] y=[{min_y}..={max_y}]")]
    InvalidViewportBounds {
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    },
    #[error("active targeting arrows {active} exceed cap {max_arrows}")]
    ArrowCapExceeded { active: u32, max_arrows: u32 },
    #[error("cannot release targeting arrow when active count is zero")]
    NoActiveArrowToRelease,
}

/// Safe integer viewport rectangle clamping Bezier control points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrowViewportBounds {
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
}

impl Default for ArrowViewportBounds {
    fn default() -> Self {
        Self::standard_1440x900()
    }
}

impl ArrowViewportBounds {
    /// Constructs validated viewport bounds clamped into `[MIN_VIEWPORT_COORD, MAX_VIEWPORT_COORD]`.
    pub const fn new(
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    ) -> Result<Self, TargetingArrowBoundsError> {
        let lo_x = clamp_i32(min_x, MIN_VIEWPORT_COORD, MAX_VIEWPORT_COORD);
        let hi_x = clamp_i32(max_x, MIN_VIEWPORT_COORD, MAX_VIEWPORT_COORD);
        let lo_y = clamp_i32(min_y, MIN_VIEWPORT_COORD, MAX_VIEWPORT_COORD);
        let hi_y = clamp_i32(max_y, MIN_VIEWPORT_COORD, MAX_VIEWPORT_COORD);
        if lo_x > hi_x || lo_y > hi_y {
            return Err(TargetingArrowBoundsError::InvalidViewportBounds {
                min_x: lo_x,
                max_x: hi_x,
                min_y: lo_y,
                max_y: hi_y,
            });
        }
        Ok(Self {
            min_x: lo_x,
            max_x: hi_x,
            min_y: lo_y,
            max_y: hi_y,
        })
    }

    /// Standard desktop viewport bounds (`0..=1440`, `0..=900`).
    #[must_use]
    pub const fn standard_1440x900() -> Self {
        Self {
            min_x: 0,
            max_x: 1_440,
            min_y: 0,
            max_y: 900,
        }
    }

    /// Returns `true` when `point` lies inclusively inside these viewport bounds.
    #[must_use]
    pub const fn contains(self, point: Point2i) -> bool {
        point.x >= self.min_x
            && point.x <= self.max_x
            && point.y >= self.min_y
            && point.y <= self.max_y
    }
}

/// Cubic Bezier control-point quadruple reusing `crate::types::Point2i`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BezierControlPoints {
    pub p0: Point2i,
    pub p1: Point2i,
    pub p2: Point2i,
    pub p3: Point2i,
}

impl BezierControlPoints {
    /// Clamps all four control points inclusively into `bounds`.
    #[must_use]
    pub const fn clamp_to_viewport(self, bounds: ArrowViewportBounds) -> Self {
        Self {
            p0: clamp_point_to_viewport(self.p0, bounds),
            p1: clamp_point_to_viewport(self.p1, bounds),
            p2: clamp_point_to_viewport(self.p2, bounds),
            p3: clamp_point_to_viewport(self.p3, bounds),
        }
    }

    /// Returns `true` when all four control points lie inclusively inside `bounds`.
    #[must_use]
    pub const fn all_within(self, bounds: ArrowViewportBounds) -> bool {
        bounds.contains(self.p0)
            && bounds.contains(self.p1)
            && bounds.contains(self.p2)
            && bounds.contains(self.p3)
    }
}

/// Bounded concurrent targeting-arrow pool state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveArrowPoolState {
    pub active: u32,
    pub max_arrows: u32,
}

impl Default for ActiveArrowPoolState {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_ACTIVE_ARROWS)
    }
}

impl ActiveArrowPoolState {
    /// Creates an empty pool state with clamped arrow cap.
    #[must_use]
    pub const fn new(requested_max_arrows: u32) -> Self {
        Self {
            active: 0,
            max_arrows: clamp_max_active_arrows(requested_max_arrows),
        }
    }

    /// Acquires one targeting arrow slot, failing closed at `max_arrows`.
    pub const fn acquire_one(self) -> Result<Self, TargetingArrowBoundsError> {
        let cap = clamp_max_active_arrows(self.max_arrows);
        if self.active >= cap {
            return Err(TargetingArrowBoundsError::ArrowCapExceeded {
                active: self.active.saturating_add(1),
                max_arrows: cap,
            });
        }
        Ok(Self {
            active: self.active + 1,
            max_arrows: cap,
        })
    }

    /// Releases one active targeting arrow slot, failing closed at zero.
    pub const fn release_one(self) -> Result<Self, TargetingArrowBoundsError> {
        if self.active == 0 {
            return Err(TargetingArrowBoundsError::NoActiveArrowToRelease);
        }
        Ok(Self {
            active: self.active - 1,
            max_arrows: clamp_max_active_arrows(self.max_arrows),
        })
    }
}

/// Pure `const fn` clamp for `i32`.
#[must_use]
pub const fn clamp_i32(value: i32, lo: i32, hi: i32) -> i32 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Pure `const fn` clamp for `u32`.
#[must_use]
pub const fn clamp_u32(value: u32, lo: u32, hi: u32) -> u32 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Clamps a `Point2i` inclusively into `bounds`.
#[must_use]
pub const fn clamp_point_to_viewport(point: Point2i, bounds: ArrowViewportBounds) -> Point2i {
    Point2i::new(
        clamp_i32(point.x, bounds.min_x, bounds.max_x),
        clamp_i32(point.y, bounds.min_y, bounds.max_y),
    )
}

/// Clamps Bezier segment tessellation count into `[MIN_BEZIER_SEGMENTS, MAX_BEZIER_SEGMENTS]`.
#[must_use]
pub const fn clamp_bezier_segments(requested: u32) -> u32 {
    clamp_u32(requested, MIN_BEZIER_SEGMENTS, MAX_BEZIER_SEGMENTS)
}

/// Clamps concurrent targeting arrow cap into `[MIN_ACTIVE_ARROWS, MAX_ACTIVE_ARROWS]`.
#[must_use]
pub const fn clamp_max_active_arrows(requested: u32) -> u32 {
    clamp_u32(requested, MIN_ACTIVE_ARROWS, MAX_ACTIVE_ARROWS)
}

/// Clamps active targeting arrow count into `[0, clamp_max_active_arrows(requested_max)]`.
#[must_use]
pub const fn clamp_active_arrows(active: u32, requested_max: u32) -> u32 {
    clamp_u32(active, 0, clamp_max_active_arrows(requested_max))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_bezier_control_points_clamp_within_viewport() {
        let min_x: i32 = kani::any();
        let max_x: i32 = kani::any();
        let min_y: i32 = kani::any();
        let max_y: i32 = kani::any();

        let bezier = BezierControlPoints {
            p0: Point2i::new(kani::any(), kani::any()),
            p1: Point2i::new(kani::any(), kani::any()),
            p2: Point2i::new(kani::any(), kani::any()),
            p3: Point2i::new(kani::any(), kani::any()),
        };

        if let Ok(bounds) = ArrowViewportBounds::new(min_x, max_x, min_y, max_y) {
            assert!(bounds.min_x >= MIN_VIEWPORT_COORD && bounds.max_x <= MAX_VIEWPORT_COORD);
            assert!(bounds.min_y >= MIN_VIEWPORT_COORD && bounds.max_y <= MAX_VIEWPORT_COORD);
            assert!(bounds.min_x <= bounds.max_x && bounds.min_y <= bounds.max_y);

            let clamped = bezier.clamp_to_viewport(bounds);
            assert!(clamped.all_within(bounds));
            assert!(clamped.clamp_to_viewport(bounds) == clamped);
        }
    }

    #[kani::proof]
    fn kani_segment_tessellation_and_arrow_cap_bounds() {
        let raw_segments: u32 = kani::any();
        let raw_max: u32 = kani::any();
        let raw_active: u32 = kani::any();

        let segments = clamp_bezier_segments(raw_segments);
        assert!(segments >= MIN_BEZIER_SEGMENTS && segments <= MAX_BEZIER_SEGMENTS);
        assert!(clamp_bezier_segments(segments) == segments);

        let eff_max = clamp_max_active_arrows(raw_max);
        assert!(eff_max >= MIN_ACTIVE_ARROWS && eff_max <= MAX_ACTIVE_ARROWS);
        assert!(clamp_max_active_arrows(eff_max) == eff_max);

        let active = clamp_active_arrows(raw_active, raw_max);
        assert!(active <= eff_max);
        let pool = ActiveArrowPoolState {
            active,
            max_arrows: eff_max,
        };

        match pool.acquire_one() {
            Ok(next) => {
                assert!(active < eff_max);
                assert!(next.active == active + 1 && next.active <= eff_max);
            }
            Err(TargetingArrowBoundsError::ArrowCapExceeded { .. }) => {
                assert!(active == eff_max);
            }
            Err(_) => unreachable!(),
        }

        match pool.release_one() {
            Ok(next) => {
                assert!(active > 0 && next.active == active - 1);
            }
            Err(TargetingArrowBoundsError::NoActiveArrowToRelease) => {
                assert!(active == 0);
            }
            Err(_) => unreachable!(),
        }
    }
}

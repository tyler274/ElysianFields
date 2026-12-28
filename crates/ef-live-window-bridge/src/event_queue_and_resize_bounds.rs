#![forbid(unsafe_code)]
//! Pure-integer event-queue capacity, window resize, and DPI scale bounds for
//! `ef-live-window-bridge`.
//!
//! Zero floats, zero unordered maps, zero wall-clock APIs, zero PRNG, and
//! `wasm32`-clean so desktop and browser shells share identical clamped bounds
//! and exact accepted/dropped event conservation.

use thiserror::Error;

use crate::dto::DEFAULT_MAX_RETAINED_INTENTS;

/// Minimum allowed live event-queue capacity.
pub const MIN_EVENT_QUEUE_CAPACITY: usize = 1;

/// Default live event-queue capacity, reusing [`DEFAULT_MAX_RETAINED_INTENTS`].
pub const DEFAULT_EVENT_QUEUE_CAPACITY: usize = DEFAULT_MAX_RETAINED_INTENTS;

/// Maximum allowed live event-queue capacity.
pub const MAX_EVENT_QUEUE_CAPACITY: usize = 4_096;

/// Minimum supported logical window width or height in pixels.
pub const MIN_WINDOW_DIMENSION_PX: u32 = 320;

/// Maximum supported logical window width or height in pixels (8K UHD width).
pub const MAX_WINDOW_DIMENSION_PX: u32 = 7_680;

/// Default logical window width in pixels.
pub const DEFAULT_WINDOW_WIDTH_PX: u32 = 1_280;

/// Default logical window height in pixels.
pub const DEFAULT_WINDOW_HEIGHT_PX: u32 = 720;

/// Minimum supported DPI scale factor in basis points (`0.50x`).
pub const MIN_DPI_SCALE_BPS: u32 = 5_000;

/// Default supported DPI scale factor in basis points (`1.00x`).
pub const DEFAULT_DPI_SCALE_BPS: u32 = 10_000;

/// Maximum supported DPI scale factor in basis points (`4.00x`).
pub const MAX_DPI_SCALE_BPS: u32 = 40_000;

/// Basis-point denominator representing `1.00x` DPI scaling.
pub const DPI_SCALE_BPS_BASE: u64 = 10_000;

/// Number of unconditional Kani proof harnesses provided by this module.
pub const LIVE_WINDOW_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed validation errors emitted by fail-closed live window bounds checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WindowBridgeBoundsError {
    /// Requested event-queue capacity fell outside `[min, max]`.
    #[error("event queue capacity {requested} outside [{min}, {max}]")]
    InvalidQueueCapacity {
        /// Requested capacity.
        requested: usize,
        /// Minimum allowed capacity.
        min: usize,
        /// Maximum allowed capacity.
        max: usize,
    },
    /// Requested window dimension fell outside `[min, max]`.
    #[error("window {axis} dimension {requested}px outside [{min}, {max}]")]
    InvalidWindowDimension {
        /// Axis label (`"width"` or `"height"`).
        axis: &'static str,
        /// Requested logical dimension in pixels.
        requested: u32,
        /// Minimum allowed logical dimension in pixels.
        min: u32,
        /// Maximum allowed logical dimension in pixels.
        max: u32,
    },
    /// Requested DPI scale factor fell outside `[min, max]` basis points.
    #[error("DPI scale {requested} bps outside [{min}, {max}]")]
    InvalidDpiScaleBps {
        /// Requested DPI scale factor in basis points.
        requested: u32,
        /// Minimum allowed DPI scale factor in basis points.
        min: u32,
        /// Maximum allowed DPI scale factor in basis points.
        max: u32,
    },
}

/// Exact accounting result of admitting a batch of events into a bounded queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventQueueAdmission {
    /// Clamped queue capacity in `[MIN_EVENT_QUEUE_CAPACITY, MAX_EVENT_QUEUE_CAPACITY]`.
    pub capacity: usize,
    /// Clamped prior occupancy in `[0, capacity]`.
    pub prior_len: usize,
    /// Requested incoming event count.
    pub requested: usize,
    /// Events accepted without exceeding `capacity`.
    pub accepted: usize,
    /// Events dropped because queue capacity was exhausted.
    pub dropped: usize,
    /// Resulting queue occupancy after admission (`prior_len + accepted`).
    pub new_len: usize,
}

impl EventQueueAdmission {
    /// Returns `true` iff capacity bounds and exact accepted/dropped conservation hold.
    #[must_use]
    pub const fn invariants_hold(self) -> bool {
        let cap_ok =
            self.capacity >= MIN_EVENT_QUEUE_CAPACITY && self.capacity <= MAX_EVENT_QUEUE_CAPACITY;
        let len_ok = self.prior_len <= self.capacity && self.new_len <= self.capacity;
        let req_ok = match self.accepted.checked_add(self.dropped) {
            Some(total) => total == self.requested,
            None => false,
        };
        let next_ok = match self.prior_len.checked_add(self.accepted) {
            Some(total) => total == self.new_len,
            None => false,
        };
        cap_ok && len_ok && req_ok && next_ok
    }
}

/// Validated logical window dimensions paired with a bounded DPI scale factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowResizeBounds {
    /// Logical width in `[MIN_WINDOW_DIMENSION_PX, MAX_WINDOW_DIMENSION_PX]`.
    pub width_px: u32,
    /// Logical height in `[MIN_WINDOW_DIMENSION_PX, MAX_WINDOW_DIMENSION_PX]`.
    pub height_px: u32,
    /// DPI scale factor in `[MIN_DPI_SCALE_BPS, MAX_DPI_SCALE_BPS]`.
    pub dpi_scale_bps: u32,
}

impl Default for WindowResizeBounds {
    fn default() -> Self {
        Self {
            width_px: DEFAULT_WINDOW_WIDTH_PX,
            height_px: DEFAULT_WINDOW_HEIGHT_PX,
            dpi_scale_bps: DEFAULT_DPI_SCALE_BPS,
        }
    }
}

impl WindowResizeBounds {
    /// Returns `true` iff width, height, and DPI scale all lie within canonical bounds.
    #[must_use]
    pub const fn invariants_hold(self) -> bool {
        self.width_px >= MIN_WINDOW_DIMENSION_PX
            && self.width_px <= MAX_WINDOW_DIMENSION_PX
            && self.height_px >= MIN_WINDOW_DIMENSION_PX
            && self.height_px <= MAX_WINDOW_DIMENSION_PX
            && self.dpi_scale_bps >= MIN_DPI_SCALE_BPS
            && self.dpi_scale_bps <= MAX_DPI_SCALE_BPS
    }

    /// Logical viewport pixel count computed in exact `u64` arithmetic.
    #[must_use]
    pub const fn logical_pixel_count_u64(self) -> u64 {
        (self.width_px as u64) * (self.height_px as u64)
    }

    /// Rounded physical pixel width using half-up integer DPI scaling.
    #[must_use]
    pub const fn physical_width_px(self) -> u32 {
        scaled_pixel_dimension_pure(self.width_px, self.dpi_scale_bps)
    }

    /// Rounded physical pixel height using half-up integer DPI scaling.
    #[must_use]
    pub const fn physical_height_px(self) -> u32 {
        scaled_pixel_dimension_pure(self.height_px, self.dpi_scale_bps)
    }
}

/// Clamps an event-queue capacity into `[MIN_EVENT_QUEUE_CAPACITY, MAX_EVENT_QUEUE_CAPACITY]`.
#[must_use]
pub const fn clamp_event_queue_capacity_pure(requested: usize) -> usize {
    if requested < MIN_EVENT_QUEUE_CAPACITY {
        MIN_EVENT_QUEUE_CAPACITY
    } else if requested > MAX_EVENT_QUEUE_CAPACITY {
        MAX_EVENT_QUEUE_CAPACITY
    } else {
        requested
    }
}

/// Fail-closed check ensuring an event-queue capacity lies within canonical bounds.
pub const fn validate_event_queue_capacity(
    requested: usize,
) -> Result<usize, WindowBridgeBoundsError> {
    if requested < MIN_EVENT_QUEUE_CAPACITY || requested > MAX_EVENT_QUEUE_CAPACITY {
        return Err(WindowBridgeBoundsError::InvalidQueueCapacity {
            requested,
            min: MIN_EVENT_QUEUE_CAPACITY,
            max: MAX_EVENT_QUEUE_CAPACITY,
        });
    }
    Ok(requested)
}

/// Admits up to `requested` events into a bounded queue with exact accepted/dropped conservation.
///
/// Both `capacity` and `prior_len` are clamped before computing available slack so
/// `accepted + dropped == requested` and `new_len <= capacity` hold unconditionally.
#[must_use]
pub const fn admit_events_bounded_pure(
    prior_len: usize,
    requested: usize,
    capacity: usize,
) -> EventQueueAdmission {
    let clamped_cap = clamp_event_queue_capacity_pure(capacity);
    let clamped_prior = if prior_len > clamped_cap {
        clamped_cap
    } else {
        prior_len
    };
    let available = clamped_cap - clamped_prior;
    let accepted = if requested <= available {
        requested
    } else {
        available
    };
    let dropped = requested - accepted;
    let new_len = clamped_prior + accepted;
    EventQueueAdmission {
        capacity: clamped_cap,
        prior_len: clamped_prior,
        requested,
        accepted,
        dropped,
        new_len,
    }
}

/// Clamps a logical window dimension (width or height) into `[320, 7_680]`.
#[must_use]
pub const fn clamp_window_dimension_pure(requested_px: u32) -> u32 {
    if requested_px < MIN_WINDOW_DIMENSION_PX {
        MIN_WINDOW_DIMENSION_PX
    } else if requested_px > MAX_WINDOW_DIMENSION_PX {
        MAX_WINDOW_DIMENSION_PX
    } else {
        requested_px
    }
}

/// Clamps a DPI scale factor in basis points into `[5_000, 40_000]`.
#[must_use]
pub const fn clamp_dpi_scale_bps_pure(requested_bps: u32) -> u32 {
    if requested_bps < MIN_DPI_SCALE_BPS {
        MIN_DPI_SCALE_BPS
    } else if requested_bps > MAX_DPI_SCALE_BPS {
        MAX_DPI_SCALE_BPS
    } else {
        requested_bps
    }
}

/// Clamps logical window dimensions and DPI scale factor into canonical bounds.
#[must_use]
pub const fn clamp_window_resize_pure(
    width_px: u32,
    height_px: u32,
    dpi_scale_bps: u32,
) -> WindowResizeBounds {
    WindowResizeBounds {
        width_px: clamp_window_dimension_pure(width_px),
        height_px: clamp_window_dimension_pure(height_px),
        dpi_scale_bps: clamp_dpi_scale_bps_pure(dpi_scale_bps),
    }
}

/// Fail-closed validation for logical window dimensions and DPI scale factor.
pub const fn validate_window_resize(
    width_px: u32,
    height_px: u32,
    dpi_scale_bps: u32,
) -> Result<WindowResizeBounds, WindowBridgeBoundsError> {
    if width_px < MIN_WINDOW_DIMENSION_PX || width_px > MAX_WINDOW_DIMENSION_PX {
        return Err(WindowBridgeBoundsError::InvalidWindowDimension {
            axis: "width",
            requested: width_px,
            min: MIN_WINDOW_DIMENSION_PX,
            max: MAX_WINDOW_DIMENSION_PX,
        });
    }
    if height_px < MIN_WINDOW_DIMENSION_PX || height_px > MAX_WINDOW_DIMENSION_PX {
        return Err(WindowBridgeBoundsError::InvalidWindowDimension {
            axis: "height",
            requested: height_px,
            min: MIN_WINDOW_DIMENSION_PX,
            max: MAX_WINDOW_DIMENSION_PX,
        });
    }
    if dpi_scale_bps < MIN_DPI_SCALE_BPS || dpi_scale_bps > MAX_DPI_SCALE_BPS {
        return Err(WindowBridgeBoundsError::InvalidDpiScaleBps {
            requested: dpi_scale_bps,
            min: MIN_DPI_SCALE_BPS,
            max: MAX_DPI_SCALE_BPS,
        });
    }
    Ok(WindowResizeBounds {
        width_px,
        height_px,
        dpi_scale_bps,
    })
}

/// Scales a clamped logical pixel dimension by a clamped DPI basis-point factor
/// using overflow-free half-up integer rounding.
#[must_use]
pub const fn scaled_pixel_dimension_pure(logical_px: u32, dpi_scale_bps: u32) -> u32 {
    let w = clamp_window_dimension_pure(logical_px) as u64;
    let dpi = clamp_dpi_scale_bps_pure(dpi_scale_bps) as u64;
    let rounded = (w * dpi + (DPI_SCALE_BPS_BASE / 2)) / DPI_SCALE_BPS_BASE;
    rounded as u32
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_event_queue_capacity_and_admission_conservation() {
        let prior: usize = kani::any();
        let requested: usize = kani::any();
        let capacity: usize = kani::any();

        let clamped_cap = clamp_event_queue_capacity_pure(capacity);
        assert!(clamped_cap >= MIN_EVENT_QUEUE_CAPACITY);
        assert!(clamped_cap <= MAX_EVENT_QUEUE_CAPACITY);

        let admission = admit_events_bounded_pure(prior, requested, capacity);
        assert!(admission.invariants_hold());
        assert!(admission.capacity == clamped_cap);
        assert!(admission.accepted + admission.dropped == requested);
        assert!(admission.prior_len + admission.accepted == admission.new_len);
        assert!(admission.new_len <= admission.capacity);

        let valid = validate_event_queue_capacity(capacity);
        if capacity >= MIN_EVENT_QUEUE_CAPACITY && capacity <= MAX_EVENT_QUEUE_CAPACITY {
            assert!(valid == Ok(capacity));
        } else {
            assert!(valid.is_err());
        }
    }

    #[kani::proof]
    fn proof_window_resize_and_dpi_scale_bps_bounds() {
        let width_px: u32 = kani::any();
        let height_px: u32 = kani::any();
        let dpi_scale_bps: u32 = kani::any();

        let bounds = clamp_window_resize_pure(width_px, height_px, dpi_scale_bps);
        assert!(bounds.invariants_hold());

        let min_phys = ((MIN_WINDOW_DIMENSION_PX as u64) * (MIN_DPI_SCALE_BPS as u64)
            + (DPI_SCALE_BPS_BASE / 2))
            / DPI_SCALE_BPS_BASE;
        let max_phys = ((MAX_WINDOW_DIMENSION_PX as u64) * (MAX_DPI_SCALE_BPS as u64)
            + (DPI_SCALE_BPS_BASE / 2))
            / DPI_SCALE_BPS_BASE;

        let phys_w = u64::from(bounds.physical_width_px());
        let phys_h = u64::from(bounds.physical_height_px());
        assert!(phys_w >= min_phys && phys_w <= max_phys);
        assert!(phys_h >= min_phys && phys_h <= max_phys);

        let valid = validate_window_resize(width_px, height_px, dpi_scale_bps);
        let in_range = width_px >= MIN_WINDOW_DIMENSION_PX
            && width_px <= MAX_WINDOW_DIMENSION_PX
            && height_px >= MIN_WINDOW_DIMENSION_PX
            && height_px <= MAX_WINDOW_DIMENSION_PX
            && dpi_scale_bps >= MIN_DPI_SCALE_BPS
            && dpi_scale_bps <= MAX_DPI_SCALE_BPS;
        assert!(valid.is_ok() == in_range);
    }
}

#![forbid(unsafe_code)]
//! Pure-integer playmat dimensions, permanent-slot index bounds, and camera
//! zoom-distance clamping for `ef-tabletop-3d`.
//!
//! Zero floats, zero unordered maps, zero wall-clock APIs, zero PRNG, and
//! `wasm32`-clean so desktop and browser tabletop clients share exact metric
//! millimeter bounds and fail-closed validation.

use thiserror::Error;

/// Standard card width in millimeters matching `constants::CARD_WIDTH` (`0.63`).
pub const CARD_WIDTH_MM: u32 = 63;

/// Standard card height in millimeters matching `constants::CARD_HEIGHT` (`0.88`).
pub const CARD_HEIGHT_MM: u32 = 88;

/// Minimum supported playmat width in millimeters.
pub const MIN_PLAYMAT_WIDTH_MM: u32 = 300;

/// Default standard playmat width in millimeters.
pub const DEFAULT_PLAYMAT_WIDTH_MM: u32 = 610;

/// Maximum supported playmat width in millimeters.
pub const MAX_PLAYMAT_WIDTH_MM: u32 = 2_400;

/// Minimum supported playmat depth in millimeters.
pub const MIN_PLAYMAT_DEPTH_MM: u32 = 200;

/// Default standard playmat depth in millimeters.
pub const DEFAULT_PLAYMAT_DEPTH_MM: u32 = 355;

/// Maximum supported playmat depth in millimeters.
pub const MAX_PLAYMAT_DEPTH_MM: u32 = 1_600;

/// Minimum allowed permanent-slot capacity per board region.
pub const MIN_PERMANENT_SLOT_CAPACITY: usize = 1;

/// Default permanent-slot capacity per board region.
pub const DEFAULT_PERMANENT_SLOT_CAPACITY: usize = 32;

/// Maximum allowed permanent-slot capacity per board region.
pub const MAX_PERMANENT_SLOT_CAPACITY: usize = 512;

/// Minimum allowed tabletop camera zoom distance in millimeters.
pub const MIN_ZOOM_MM: u32 = 150;

/// Default tabletop camera zoom distance in millimeters.
pub const DEFAULT_ZOOM_MM: u32 = 900;

/// Maximum allowed tabletop camera zoom distance in millimeters.
pub const MAX_ZOOM_MM: u32 = 4_500;

/// Number of unconditional Kani proof harnesses provided by this module.
pub const TABLETOP_3D_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed validation errors emitted by fail-closed tabletop 3D bounds checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TabletopBoundsError {
    /// Playmat width fell outside `[min, max]` millimeters.
    #[error("playmat width {requested}mm outside [{min}, {max}]")]
    InvalidPlaymatWidthMm {
        /// Requested playmat width in millimeters.
        requested: u32,
        /// Minimum allowed width in millimeters.
        min: u32,
        /// Maximum allowed width in millimeters.
        max: u32,
    },
    /// Playmat depth fell outside `[min, max]` millimeters.
    #[error("playmat depth {requested}mm outside [{min}, {max}]")]
    InvalidPlaymatDepthMm {
        /// Requested playmat depth in millimeters.
        requested: u32,
        /// Minimum allowed depth in millimeters.
        min: u32,
        /// Maximum allowed depth in millimeters.
        max: u32,
    },
    /// Permanent-slot capacity fell outside `[min, max]`.
    #[error("permanent slot capacity {requested} outside [{min}, {max}]")]
    InvalidSlotCapacity {
        /// Requested slot capacity.
        requested: usize,
        /// Minimum allowed slot capacity.
        min: usize,
        /// Maximum allowed slot capacity.
        max: usize,
    },
    /// Permanent-slot index was not strictly less than `capacity`.
    #[error("permanent slot index {index} out of bounds for capacity {capacity}")]
    SlotIndexOutOfBounds {
        /// Requested slot index.
        index: usize,
        /// Validated slot capacity.
        capacity: usize,
    },
    /// Camera zoom distance fell outside `[min, max]` millimeters.
    #[error("camera zoom distance {requested}mm outside [{min}, {max}]")]
    InvalidZoomMm {
        /// Requested camera zoom distance in millimeters.
        requested: u32,
        /// Minimum allowed zoom distance in millimeters.
        min: u32,
        /// Maximum allowed zoom distance in millimeters.
        max: u32,
    },
}

/// Validated playmat width and depth in millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaymatBoundsMm {
    /// Playmat width in `[MIN_PLAYMAT_WIDTH_MM, MAX_PLAYMAT_WIDTH_MM]`.
    pub width_mm: u32,
    /// Playmat depth in `[MIN_PLAYMAT_DEPTH_MM, MAX_PLAYMAT_DEPTH_MM]`.
    pub depth_mm: u32,
}

impl Default for PlaymatBoundsMm {
    fn default() -> Self {
        Self {
            width_mm: DEFAULT_PLAYMAT_WIDTH_MM,
            depth_mm: DEFAULT_PLAYMAT_DEPTH_MM,
        }
    }
}

impl PlaymatBoundsMm {
    /// Returns `true` iff both playmat axes lie within canonical millimeter bounds.
    #[must_use]
    pub const fn invariants_hold(self) -> bool {
        self.width_mm >= MIN_PLAYMAT_WIDTH_MM
            && self.width_mm <= MAX_PLAYMAT_WIDTH_MM
            && self.depth_mm >= MIN_PLAYMAT_DEPTH_MM
            && self.depth_mm <= MAX_PLAYMAT_DEPTH_MM
    }

    /// Playmat surface area in exact square millimeters.
    #[must_use]
    pub const fn area_sq_mm(self) -> u64 {
        (self.width_mm as u64) * (self.depth_mm as u64)
    }

    /// Maximum non-overlapping upright card columns fitting across `width_mm`.
    #[must_use]
    pub const fn max_card_columns(self) -> u32 {
        self.width_mm / CARD_WIDTH_MM
    }

    /// Maximum non-overlapping upright card rows fitting along `depth_mm`.
    #[must_use]
    pub const fn max_card_rows(self) -> u32 {
        self.depth_mm / CARD_HEIGHT_MM
    }
}

/// Clamped tabletop camera zoom distance in millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletopCameraZoomMm {
    /// Distance from camera to playmat focus point in `[MIN_ZOOM_MM, MAX_ZOOM_MM]`.
    pub distance_mm: u32,
}

impl Default for TabletopCameraZoomMm {
    fn default() -> Self {
        Self {
            distance_mm: DEFAULT_ZOOM_MM,
        }
    }
}

impl TabletopCameraZoomMm {
    /// Returns `true` iff `distance_mm` lies within `[MIN_ZOOM_MM, MAX_ZOOM_MM]`.
    #[must_use]
    pub const fn invariants_hold(self) -> bool {
        self.distance_mm >= MIN_ZOOM_MM && self.distance_mm <= MAX_ZOOM_MM
    }

    /// Applies a signed millimeter zoom delta using widening `i64` arithmetic and clamps.
    #[must_use]
    pub const fn zoom_by_delta_mm(self, delta_mm: i32) -> Self {
        let next = (self.distance_mm as i64) + (delta_mm as i64);
        let clamped = if next < MIN_ZOOM_MM as i64 {
            MIN_ZOOM_MM
        } else if next > MAX_ZOOM_MM as i64 {
            MAX_ZOOM_MM
        } else {
            next as u32
        };
        Self {
            distance_mm: clamped,
        }
    }
}

/// Clamps a playmat width into `[MIN_PLAYMAT_WIDTH_MM, MAX_PLAYMAT_WIDTH_MM]`.
#[must_use]
pub const fn clamp_playmat_width_mm_pure(requested_mm: u32) -> u32 {
    if requested_mm < MIN_PLAYMAT_WIDTH_MM {
        MIN_PLAYMAT_WIDTH_MM
    } else if requested_mm > MAX_PLAYMAT_WIDTH_MM {
        MAX_PLAYMAT_WIDTH_MM
    } else {
        requested_mm
    }
}

/// Clamps a playmat depth into `[MIN_PLAYMAT_DEPTH_MM, MAX_PLAYMAT_DEPTH_MM]`.
#[must_use]
pub const fn clamp_playmat_depth_mm_pure(requested_mm: u32) -> u32 {
    if requested_mm < MIN_PLAYMAT_DEPTH_MM {
        MIN_PLAYMAT_DEPTH_MM
    } else if requested_mm > MAX_PLAYMAT_DEPTH_MM {
        MAX_PLAYMAT_DEPTH_MM
    } else {
        requested_mm
    }
}

/// Clamps both playmat axes into canonical millimeter bounds.
#[must_use]
pub const fn clamp_playmat_bounds_pure(width_mm: u32, depth_mm: u32) -> PlaymatBoundsMm {
    PlaymatBoundsMm {
        width_mm: clamp_playmat_width_mm_pure(width_mm),
        depth_mm: clamp_playmat_depth_mm_pure(depth_mm),
    }
}

/// Fail-closed validation for playmat width and depth in millimeters.
pub const fn validate_playmat_bounds(
    width_mm: u32,
    depth_mm: u32,
) -> Result<PlaymatBoundsMm, TabletopBoundsError> {
    if width_mm < MIN_PLAYMAT_WIDTH_MM || width_mm > MAX_PLAYMAT_WIDTH_MM {
        return Err(TabletopBoundsError::InvalidPlaymatWidthMm {
            requested: width_mm,
            min: MIN_PLAYMAT_WIDTH_MM,
            max: MAX_PLAYMAT_WIDTH_MM,
        });
    }
    if depth_mm < MIN_PLAYMAT_DEPTH_MM || depth_mm > MAX_PLAYMAT_DEPTH_MM {
        return Err(TabletopBoundsError::InvalidPlaymatDepthMm {
            requested: depth_mm,
            min: MIN_PLAYMAT_DEPTH_MM,
            max: MAX_PLAYMAT_DEPTH_MM,
        });
    }
    Ok(PlaymatBoundsMm { width_mm, depth_mm })
}

/// Clamps a permanent-slot capacity into `[MIN_PERMANENT_SLOT_CAPACITY, MAX_PERMANENT_SLOT_CAPACITY]`.
#[must_use]
pub const fn clamp_permanent_slot_capacity_pure(requested: usize) -> usize {
    if requested < MIN_PERMANENT_SLOT_CAPACITY {
        MIN_PERMANENT_SLOT_CAPACITY
    } else if requested > MAX_PERMANENT_SLOT_CAPACITY {
        MAX_PERMANENT_SLOT_CAPACITY
    } else {
        requested
    }
}

/// Fail-closed validation ensuring `capacity` is valid and `index < capacity`.
pub const fn validate_permanent_slot_index(
    index: usize,
    capacity: usize,
) -> Result<usize, TabletopBoundsError> {
    if capacity < MIN_PERMANENT_SLOT_CAPACITY || capacity > MAX_PERMANENT_SLOT_CAPACITY {
        return Err(TabletopBoundsError::InvalidSlotCapacity {
            requested: capacity,
            min: MIN_PERMANENT_SLOT_CAPACITY,
            max: MAX_PERMANENT_SLOT_CAPACITY,
        });
    }
    if index >= capacity {
        return Err(TabletopBoundsError::SlotIndexOutOfBounds { index, capacity });
    }
    Ok(index)
}

/// Clamps `capacity` into canonical bounds and clamps `index` strictly below it.
#[must_use]
pub const fn clamp_permanent_slot_index_pure(index: usize, capacity: usize) -> usize {
    let eff_cap = clamp_permanent_slot_capacity_pure(capacity);
    let max_idx = eff_cap - 1;
    if index > max_idx { max_idx } else { index }
}

/// Clamps camera zoom distance into `[MIN_ZOOM_MM, MAX_ZOOM_MM]`.
#[must_use]
pub const fn clamp_zoom_mm_pure(requested_mm: u32) -> u32 {
    if requested_mm < MIN_ZOOM_MM {
        MIN_ZOOM_MM
    } else if requested_mm > MAX_ZOOM_MM {
        MAX_ZOOM_MM
    } else {
        requested_mm
    }
}

/// Fail-closed validation for camera zoom distance in millimeters.
pub const fn validate_zoom_mm(requested_mm: u32) -> Result<u32, TabletopBoundsError> {
    if requested_mm < MIN_ZOOM_MM || requested_mm > MAX_ZOOM_MM {
        return Err(TabletopBoundsError::InvalidZoomMm {
            requested: requested_mm,
            min: MIN_ZOOM_MM,
            max: MAX_ZOOM_MM,
        });
    }
    Ok(requested_mm)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_playmat_dimensions_and_zoom_bounds() {
        let width_mm: u32 = kani::any();
        let depth_mm: u32 = kani::any();
        let zoom_mm: u32 = kani::any();
        let delta_mm: i32 = kani::any();

        let mat = clamp_playmat_bounds_pure(width_mm, depth_mm);
        assert!(mat.invariants_hold());
        let min_area = (MIN_PLAYMAT_WIDTH_MM as u64) * (MIN_PLAYMAT_DEPTH_MM as u64);
        let max_area = (MAX_PLAYMAT_WIDTH_MM as u64) * (MAX_PLAYMAT_DEPTH_MM as u64);
        let area = mat.area_sq_mm();
        assert!(area >= min_area && area <= max_area);
        assert!(mat.max_card_columns() >= MIN_PLAYMAT_WIDTH_MM / CARD_WIDTH_MM);
        assert!(mat.max_card_rows() >= MIN_PLAYMAT_DEPTH_MM / CARD_HEIGHT_MM);

        let valid_mat = validate_playmat_bounds(width_mm, depth_mm);
        let mat_ok = width_mm >= MIN_PLAYMAT_WIDTH_MM
            && width_mm <= MAX_PLAYMAT_WIDTH_MM
            && depth_mm >= MIN_PLAYMAT_DEPTH_MM
            && depth_mm <= MAX_PLAYMAT_DEPTH_MM;
        assert!(valid_mat.is_ok() == mat_ok);

        let clamped_zoom = TabletopCameraZoomMm {
            distance_mm: clamp_zoom_mm_pure(zoom_mm),
        };
        assert!(clamped_zoom.invariants_hold());
        let adjusted = clamped_zoom.zoom_by_delta_mm(delta_mm);
        assert!(adjusted.invariants_hold());
        assert!(
            validate_zoom_mm(zoom_mm).is_ok() == (zoom_mm >= MIN_ZOOM_MM && zoom_mm <= MAX_ZOOM_MM)
        );
    }

    #[kani::proof]
    fn proof_permanent_slot_index_strictly_below_capacity() {
        let index: usize = kani::any();
        let capacity: usize = kani::any();

        let eff_cap = clamp_permanent_slot_capacity_pure(capacity);
        assert!(eff_cap >= MIN_PERMANENT_SLOT_CAPACITY && eff_cap <= MAX_PERMANENT_SLOT_CAPACITY);

        let clamped_idx = clamp_permanent_slot_index_pure(index, capacity);
        assert!(clamped_idx < eff_cap);

        let valid = validate_permanent_slot_index(index, capacity);
        let ok = capacity >= MIN_PERMANENT_SLOT_CAPACITY
            && capacity <= MAX_PERMANENT_SLOT_CAPACITY
            && index < capacity;
        assert!(valid.is_ok() == ok);
        if ok {
            assert!(valid == Ok(index));
        }
    }
}

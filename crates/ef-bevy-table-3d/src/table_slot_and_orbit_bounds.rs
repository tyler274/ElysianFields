//! Pure-integer slot-grid index bounds (`row < rows`, `col < cols`), camera
//! orbit pitch clamping (`-850..=850` decidegrees) and yaw wrapping
//! (`0..3_600` decidegrees), and card elevation clamping (`0..=2_000` mm) for
//! `ef-bevy-table-3d`.

/// Maximum allowed tabletop slot-grid rows.
pub const MAX_TABLE_GRID_ROWS: u16 = 64;

/// Maximum allowed tabletop slot-grid columns.
pub const MAX_TABLE_GRID_COLS: u16 = 64;

/// Minimum allowed camera orbit pitch in decidegrees (`-85.0 deg`).
pub const MIN_ORBIT_PITCH_DDEG: i32 = -850;

/// Maximum allowed camera orbit pitch in decidegrees (`+85.0 deg`).
pub const MAX_ORBIT_PITCH_DDEG: i32 = 850;

/// Full-circle yaw modulus in decidegrees (`360.0 deg`).
pub const YAW_FULL_CIRCLE_DDEG: i32 = 3_600;

/// Minimum allowed card elevation above the table plane in millimeters.
pub const MIN_CARD_ELEVATION_MM: u32 = 0;

/// Maximum allowed card elevation above the table plane in millimeters.
pub const MAX_CARD_ELEVATION_MM: u32 = 2_000;

/// Number of unconditional Kani proof harnesses in this module.
pub const TABLE_3D_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded tabletop slot-grid validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table3dBoundsError {
    /// Grid had zero rows or zero columns.
    EmptyGrid,
    /// Grid dimension exceeded `MAX_TABLE_GRID_ROWS` or `MAX_TABLE_GRID_COLS`.
    GridDimensionExceeded {
        /// Requested row count.
        rows: u16,
        /// Requested column count.
        cols: u16,
    },
    /// Slot coordinate fell outside `0..rows` or `0..cols`.
    SlotOutOfBounds {
        /// Requested row index.
        row: u16,
        /// Requested column index.
        col: u16,
        /// Grid row count.
        rows: u16,
        /// Grid column count.
        cols: u16,
    },
}

/// Validated zero-based slot coordinate on a tabletop grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSlotCoord {
    /// Row index (`< rows`).
    pub row: u16,
    /// Column index (`< cols`).
    pub col: u16,
}

/// Bounded integer camera orbit pose and card elevation snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableOrbitPoseBounded {
    /// Orbit pitch clamped to `[-850, 850]` decidegrees.
    pub pitch_ddeg: i32,
    /// Orbit yaw wrapped into `0..3_600` decidegrees.
    pub yaw_ddeg: i32,
    /// Card elevation clamped to `0..=2_000` mm.
    pub elevation_mm: u32,
}

impl TableOrbitPoseBounded {
    /// Constructs a strictly bounded orbit pose from arbitrary raw values.
    #[must_use]
    pub const fn from_raw_clamped(pitch_ddeg: i32, yaw_ddeg: i32, elevation_mm: u32) -> Self {
        Self {
            pitch_ddeg: clamp_orbit_pitch_ddeg_pure(pitch_ddeg),
            yaw_ddeg: wrap_orbit_yaw_ddeg_pure(yaw_ddeg),
            elevation_mm: clamp_card_elevation_mm_pure(elevation_mm),
        }
    }

    /// Returns `true` when every field lies strictly inside canonical bounds.
    #[must_use]
    pub const fn is_within_bounds(self) -> bool {
        self.pitch_ddeg >= MIN_ORBIT_PITCH_DDEG
            && self.pitch_ddeg <= MAX_ORBIT_PITCH_DDEG
            && self.yaw_ddeg >= 0
            && self.yaw_ddeg < YAW_FULL_CIRCLE_DDEG
            && self.elevation_mm <= MAX_CARD_ELEVATION_MM
    }
}

/// Validates `(row, col)` strictly inside `(rows, cols)` and returns the flat
/// row-major slot index (`< rows * cols`).
///
/// # Errors
///
/// Returns [`Table3dBoundsError::EmptyGrid`] when `rows == 0 || cols == 0`,
/// [`Table3dBoundsError::GridDimensionExceeded`] when dimensions exceed caps,
/// or [`Table3dBoundsError::SlotOutOfBounds`] when `row >= rows || col >= cols`.
pub const fn validate_slot_grid_coord_pure(
    row: u16,
    col: u16,
    rows: u16,
    cols: u16,
) -> Result<usize, Table3dBoundsError> {
    if rows == 0 || cols == 0 {
        return Err(Table3dBoundsError::EmptyGrid);
    }
    if rows > MAX_TABLE_GRID_ROWS || cols > MAX_TABLE_GRID_COLS {
        return Err(Table3dBoundsError::GridDimensionExceeded { rows, cols });
    }
    if row >= rows || col >= cols {
        return Err(Table3dBoundsError::SlotOutOfBounds {
            row,
            col,
            rows,
            cols,
        });
    }
    Ok((row as usize) * (cols as usize) + (col as usize))
}

/// Clamps `(row, col)` into a bounded grid, returning `None` when the grid is
/// empty.
#[must_use]
pub const fn clamp_slot_grid_coord_pure(
    row: u16,
    col: u16,
    rows: u16,
    cols: u16,
) -> Option<TableSlotCoord> {
    if rows == 0 || cols == 0 {
        return None;
    }
    let eff_rows = if rows > MAX_TABLE_GRID_ROWS {
        MAX_TABLE_GRID_ROWS
    } else {
        rows
    };
    let eff_cols = if cols > MAX_TABLE_GRID_COLS {
        MAX_TABLE_GRID_COLS
    } else {
        cols
    };
    let clamped_row = if row >= eff_rows { eff_rows - 1 } else { row };
    let clamped_col = if col >= eff_cols { eff_cols - 1 } else { col };
    Some(TableSlotCoord {
        row: clamped_row,
        col: clamped_col,
    })
}

/// Clamps camera orbit pitch into
/// `[MIN_ORBIT_PITCH_DDEG, MAX_ORBIT_PITCH_DDEG]` (`-850..=850` decidegrees).
#[must_use]
pub const fn clamp_orbit_pitch_ddeg_pure(raw_pitch_ddeg: i32) -> i32 {
    if raw_pitch_ddeg < MIN_ORBIT_PITCH_DDEG {
        MIN_ORBIT_PITCH_DDEG
    } else if raw_pitch_ddeg > MAX_ORBIT_PITCH_DDEG {
        MAX_ORBIT_PITCH_DDEG
    } else {
        raw_pitch_ddeg
    }
}

/// Wraps camera orbit yaw into `0..YAW_FULL_CIRCLE_DDEG` (`0..3_600` decidegrees)
/// using Euclidean remainder.
#[must_use]
pub const fn wrap_orbit_yaw_ddeg_pure(raw_yaw_ddeg: i32) -> i32 {
    raw_yaw_ddeg.rem_euclid(YAW_FULL_CIRCLE_DDEG)
}

/// Clamps card elevation into
/// `[MIN_CARD_ELEVATION_MM, MAX_CARD_ELEVATION_MM]` (`0..=2_000` mm).
#[must_use]
pub const fn clamp_card_elevation_mm_pure(raw_mm: u32) -> u32 {
    if raw_mm > MAX_CARD_ELEVATION_MM {
        MAX_CARD_ELEVATION_MM
    } else {
        raw_mm
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_slot_grid_coord_and_flat_index_bounds() {
        let row: u16 = kani::any();
        let col: u16 = kani::any();
        let rows: u16 = kani::any();
        let cols: u16 = kani::any();

        match validate_slot_grid_coord_pure(row, col, rows, cols) {
            Ok(flat) => {
                assert!(rows > 0 && cols > 0);
                assert!(rows <= MAX_TABLE_GRID_ROWS && cols <= MAX_TABLE_GRID_COLS);
                assert!(row < rows && col < cols);
                let total = (rows as usize) * (cols as usize);
                assert!(flat < total);
                assert_eq!(flat, (row as usize) * (cols as usize) + (col as usize));
            }
            Err(Table3dBoundsError::EmptyGrid) => {
                assert!(rows == 0 || cols == 0);
            }
            Err(Table3dBoundsError::GridDimensionExceeded { .. }) => {
                assert!(rows > 0 && cols > 0);
                assert!(rows > MAX_TABLE_GRID_ROWS || cols > MAX_TABLE_GRID_COLS);
            }
            Err(Table3dBoundsError::SlotOutOfBounds { .. }) => {
                assert!(rows > 0 && cols > 0);
                assert!(rows <= MAX_TABLE_GRID_ROWS && cols <= MAX_TABLE_GRID_COLS);
                assert!(row >= rows || col >= cols);
            }
        }

        match clamp_slot_grid_coord_pure(row, col, rows, cols) {
            Some(coord) => {
                assert!(rows > 0 && cols > 0);
                let eff_rows = if rows > MAX_TABLE_GRID_ROWS {
                    MAX_TABLE_GRID_ROWS
                } else {
                    rows
                };
                let eff_cols = if cols > MAX_TABLE_GRID_COLS {
                    MAX_TABLE_GRID_COLS
                } else {
                    cols
                };
                assert!(coord.row < eff_rows && coord.col < eff_cols);
            }
            None => assert!(rows == 0 || cols == 0),
        }
    }

    #[kani::proof]
    fn kani_orbit_pitch_yaw_and_elevation_bounds() {
        let raw_pitch: i32 = kani::any();
        let raw_yaw: i32 = kani::any();
        let raw_elev: u32 = kani::any();

        let pose = TableOrbitPoseBounded::from_raw_clamped(raw_pitch, raw_yaw, raw_elev);
        assert!(pose.is_within_bounds());
        assert_eq!(
            clamp_orbit_pitch_ddeg_pure(pose.pitch_ddeg),
            pose.pitch_ddeg
        );
        assert_eq!(wrap_orbit_yaw_ddeg_pure(pose.yaw_ddeg), pose.yaw_ddeg);
        assert_eq!(
            clamp_card_elevation_mm_pure(pose.elevation_mm),
            pose.elevation_mm
        );
    }
}

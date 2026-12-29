use ef_bevy_table_3d::{
    MAX_CARD_ELEVATION_MM, MAX_ORBIT_PITCH_DDEG, MAX_TABLE_GRID_COLS, MAX_TABLE_GRID_ROWS,
    MIN_ORBIT_PITCH_DDEG, TABLE_3D_BOUNDS_KANI_HARNESS_COUNT, Table3dBoundsError,
    TableOrbitPoseBounded, TableSlotCoord, YAW_FULL_CIRCLE_DDEG, clamp_card_elevation_mm_pure,
    clamp_orbit_pitch_ddeg_pure, clamp_slot_grid_coord_pure, validate_slot_grid_coord_pure,
    wrap_orbit_yaw_ddeg_pure,
};

#[test]
fn slot_grid_validation_and_clamping() {
    assert_eq!(TABLE_3D_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(validate_slot_grid_coord_pure(2, 3, 4, 5), Ok(13));
    assert_eq!(
        validate_slot_grid_coord_pure(0, 0, 0, 4),
        Err(Table3dBoundsError::EmptyGrid)
    );
    assert_eq!(
        validate_slot_grid_coord_pure(0, 0, MAX_TABLE_GRID_ROWS + 1, 4),
        Err(Table3dBoundsError::GridDimensionExceeded {
            rows: MAX_TABLE_GRID_ROWS + 1,
            cols: 4,
        })
    );
    assert_eq!(
        validate_slot_grid_coord_pure(4, 2, 4, 5),
        Err(Table3dBoundsError::SlotOutOfBounds {
            row: 4,
            col: 2,
            rows: 4,
            cols: 5,
        })
    );
    assert_eq!(clamp_slot_grid_coord_pure(1, 1, 0, 4), None);
    assert_eq!(
        clamp_slot_grid_coord_pure(999, 999, MAX_TABLE_GRID_ROWS + 5, MAX_TABLE_GRID_COLS + 5),
        Some(TableSlotCoord {
            row: MAX_TABLE_GRID_ROWS - 1,
            col: MAX_TABLE_GRID_COLS - 1,
        })
    );
}

#[test]
fn orbit_pitch_yaw_and_elevation_bounds() {
    assert_eq!(clamp_orbit_pitch_ddeg_pure(-1_200), MIN_ORBIT_PITCH_DDEG);
    assert_eq!(clamp_orbit_pitch_ddeg_pure(1_200), MAX_ORBIT_PITCH_DDEG);
    assert_eq!(wrap_orbit_yaw_ddeg_pure(-90), YAW_FULL_CIRCLE_DDEG - 90);
    assert_eq!(wrap_orbit_yaw_ddeg_pure(3_600), 0);
    assert!(wrap_orbit_yaw_ddeg_pure(i32::MIN) >= 0);
    assert!(wrap_orbit_yaw_ddeg_pure(i32::MIN) < YAW_FULL_CIRCLE_DDEG);
    assert_eq!(clamp_card_elevation_mm_pure(9_999), MAX_CARD_ELEVATION_MM);

    let pose = TableOrbitPoseBounded::from_raw_clamped(-999, -15, 5_000);
    assert!(pose.is_within_bounds());
    assert_eq!(pose.pitch_ddeg, MIN_ORBIT_PITCH_DDEG);
    assert_eq!(pose.yaw_ddeg, 3_585);
    assert_eq!(pose.elevation_mm, MAX_CARD_ELEVATION_MM);
}

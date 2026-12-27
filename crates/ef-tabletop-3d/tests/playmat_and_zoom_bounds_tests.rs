#![forbid(unsafe_code)]

use ef_tabletop_3d::{
    CARD_HEIGHT_MM, CARD_WIDTH_MM, DEFAULT_PLAYMAT_DEPTH_MM, DEFAULT_PLAYMAT_WIDTH_MM,
    DEFAULT_ZOOM_MM, MAX_PERMANENT_SLOT_CAPACITY, MAX_PLAYMAT_DEPTH_MM, MAX_PLAYMAT_WIDTH_MM,
    MAX_ZOOM_MM, MIN_PERMANENT_SLOT_CAPACITY, MIN_PLAYMAT_DEPTH_MM, MIN_PLAYMAT_WIDTH_MM,
    MIN_ZOOM_MM, PlaymatBoundsMm, TABLETOP_3D_BOUNDS_KANI_HARNESS_COUNT, TabletopBoundsError,
    TabletopCameraZoomMm, clamp_permanent_slot_capacity_pure, clamp_permanent_slot_index_pure,
    clamp_playmat_bounds_pure, clamp_zoom_mm_pure, validate_permanent_slot_index,
    validate_playmat_bounds, validate_zoom_mm,
};

#[test]
fn playmat_dimensions_and_camera_zoom_clamp_and_validate() {
    assert_eq!(TABLETOP_3D_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(CARD_WIDTH_MM, 63);
    assert_eq!(CARD_HEIGHT_MM, 88);

    let defaults = PlaymatBoundsMm::default();
    assert!(defaults.invariants_hold());
    assert_eq!(defaults.width_mm, DEFAULT_PLAYMAT_WIDTH_MM);
    assert_eq!(defaults.depth_mm, DEFAULT_PLAYMAT_DEPTH_MM);
    assert_eq!(defaults.area_sq_mm(), 610 * 355);
    assert_eq!(defaults.max_card_columns(), 9);
    assert_eq!(defaults.max_card_rows(), 4);

    let clamped = clamp_playmat_bounds_pure(10, 99_999);
    assert!(clamped.invariants_hold());
    assert_eq!(clamped.width_mm, MIN_PLAYMAT_WIDTH_MM);
    assert_eq!(clamped.depth_mm, MAX_PLAYMAT_DEPTH_MM);

    assert_eq!(
        validate_playmat_bounds(299, 355),
        Err(TabletopBoundsError::InvalidPlaymatWidthMm {
            requested: 299,
            min: MIN_PLAYMAT_WIDTH_MM,
            max: MAX_PLAYMAT_WIDTH_MM,
        })
    );
    assert_eq!(
        validate_playmat_bounds(610, 1_601),
        Err(TabletopBoundsError::InvalidPlaymatDepthMm {
            requested: 1_601,
            min: MIN_PLAYMAT_DEPTH_MM,
            max: MAX_PLAYMAT_DEPTH_MM,
        })
    );
    assert_eq!(validate_playmat_bounds(610, 355), Ok(defaults));

    assert_eq!(clamp_zoom_mm_pure(0), MIN_ZOOM_MM);
    assert_eq!(clamp_zoom_mm_pure(99_999), MAX_ZOOM_MM);
    let zoom = TabletopCameraZoomMm::default();
    assert_eq!(zoom.distance_mm, DEFAULT_ZOOM_MM);
    assert_eq!(zoom.zoom_by_delta_mm(i32::MIN).distance_mm, MIN_ZOOM_MM);
    assert_eq!(zoom.zoom_by_delta_mm(i32::MAX).distance_mm, MAX_ZOOM_MM);
    assert_eq!(zoom.zoom_by_delta_mm(-200).distance_mm, 700);

    assert_eq!(
        validate_zoom_mm(149),
        Err(TabletopBoundsError::InvalidZoomMm {
            requested: 149,
            min: MIN_ZOOM_MM,
            max: MAX_ZOOM_MM,
        })
    );
    assert_eq!(validate_zoom_mm(1_200), Ok(1_200));
}

#[test]
fn permanent_slot_index_enforces_strict_upper_bound() {
    assert_eq!(
        clamp_permanent_slot_capacity_pure(0),
        MIN_PERMANENT_SLOT_CAPACITY
    );
    assert_eq!(
        clamp_permanent_slot_capacity_pure(10_000),
        MAX_PERMANENT_SLOT_CAPACITY
    );

    assert_eq!(clamp_permanent_slot_index_pure(99, 0), 0);
    assert_eq!(clamp_permanent_slot_index_pure(10, 10), 9);
    assert_eq!(clamp_permanent_slot_index_pure(4, 16), 4);
    assert_eq!(
        clamp_permanent_slot_index_pure(usize::MAX, usize::MAX),
        MAX_PERMANENT_SLOT_CAPACITY - 1
    );

    assert_eq!(
        validate_permanent_slot_index(0, 0),
        Err(TabletopBoundsError::InvalidSlotCapacity {
            requested: 0,
            min: MIN_PERMANENT_SLOT_CAPACITY,
            max: MAX_PERMANENT_SLOT_CAPACITY,
        })
    );
    assert_eq!(
        validate_permanent_slot_index(12, 12),
        Err(TabletopBoundsError::SlotIndexOutOfBounds {
            index: 12,
            capacity: 12,
        })
    );
    assert_eq!(validate_permanent_slot_index(11, 12), Ok(11));
}

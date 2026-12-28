//! G144 audit QA tests for `ef-tabletop-3d` covering non-finite endpoint
//! sanitization in `sample_targeting_arc`, hand-fan safety, and integer bounds.

#![forbid(unsafe_code)]

use bevy::prelude::Vec3;
use ef_tabletop_3d::{
    MAX_PLAYMAT_DEPTH_MM, MAX_PLAYMAT_WIDTH_MM, MAX_ZOOM_MM, MIN_ZOOM_MM, TabletopBoundsError,
    TabletopCameraZoomMm, clamp_playmat_bounds_pure, compute_hand_fan_transforms,
    sample_targeting_arc, validate_permanent_slot_index, validate_zoom_mm,
};

#[test]
fn targeting_arc_and_hand_fan_sanitize_non_finite_endpoints() {
    let arc_nan = sample_targeting_arc(
        Vec3::new(f32::NAN, 1.0, 0.0),
        Vec3::new(0.0, f32::INFINITY, 2.0),
        f32::NAN,
        9,
    );
    assert_eq!(arc_nan.len(), 9);
    assert!(arc_nan.iter().all(|p| p.is_finite()));
    assert_eq!(arc_nan[0], Vec3::ZERO);
    assert_eq!(arc_nan[8], Vec3::ZERO);

    let single_nan =
        sample_targeting_arc(Vec3::new(f32::NEG_INFINITY, 0.0, 0.0), Vec3::ONE, 0.5, 1);
    assert_eq!(single_nan, vec![Vec3::ZERO]);

    let fan = compute_hand_fan_transforms(5, Vec3::new(f32::NAN, 0.0, f32::INFINITY), f32::NAN);
    assert_eq!(fan.len(), 5);
    assert!(
        fan.iter().all(|tf| tf.translation.is_finite()
            && tf.rotation.is_finite()
            && tf.scale.is_finite())
    );
}

#[test]
fn playmat_slot_and_camera_zoom_bounds_fail_closed() {
    let clamped = clamp_playmat_bounds_pure(u32::MAX, u32::MAX);
    assert_eq!(clamped.width_mm, MAX_PLAYMAT_WIDTH_MM);
    assert_eq!(clamped.depth_mm, MAX_PLAYMAT_DEPTH_MM);

    assert_eq!(
        validate_permanent_slot_index(4, 4),
        Err(TabletopBoundsError::SlotIndexOutOfBounds {
            index: 4,
            capacity: 4
        })
    );
    assert!(validate_permanent_slot_index(3, 4).is_ok());

    assert!(validate_zoom_mm(MIN_ZOOM_MM - 1).is_err());
    let zoom = TabletopCameraZoomMm::default().zoom_by_delta_mm(i32::MAX);
    assert_eq!(zoom.distance_mm, MAX_ZOOM_MM);
    let zoom_min = zoom.zoom_by_delta_mm(i32::MIN);
    assert_eq!(zoom_min.distance_mm, MIN_ZOOM_MM);
}

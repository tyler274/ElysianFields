#![forbid(unsafe_code)]

use ef_gpu_offscreen::{
    CanonicalDiffScene, MAX_OFFSCREEN_DIMENSION, OffscreenError, evaluate_scene_pixel,
    render_cpu_reference, validate_dimensions,
};

#[test]
fn evaluate_scene_pixel_guards_zero_dimensions() {
    for scene in CanonicalDiffScene::ALL {
        assert_eq!(evaluate_scene_pixel(scene, 0, 0, 0, 64), [0, 0, 0, 0]);
        assert_eq!(evaluate_scene_pixel(scene, 0, 0, 64, 0), [0, 0, 0, 0]);
        assert_eq!(evaluate_scene_pixel(scene, 0, 0, 0, 0), [0, 0, 0, 0]);
    }
}

#[test]
fn render_cpu_reference_rejects_zero_dimensions() {
    for scene in CanonicalDiffScene::ALL {
        assert!(render_cpu_reference(scene, 0, 16).is_err());
        assert!(render_cpu_reference(scene, 16, 0).is_err());
    }
}

#[test]
fn validate_dimensions_rejects_out_of_range_axes() {
    assert!(matches!(
        validate_dimensions(0, 64),
        Err(OffscreenError::InvalidDimensions {
            width: 0,
            height: 64
        })
    ));
    assert!(matches!(
        validate_dimensions(MAX_OFFSCREEN_DIMENSION + 1, 64),
        Err(OffscreenError::InvalidDimensions { .. })
    ));
    assert_eq!(
        validate_dimensions(64, 64).expect("valid dims"),
        64 * 64 * 4
    );
}

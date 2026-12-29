//! Integration tests for VRM stage camera distance/FOV clamping and active
//! stage-light pool caps in `ef-vrm-stage`.

use ef_vrm_stage::{
    DEFAULT_STAGE_CAMERA_DISTANCE_MM, DEFAULT_STAGE_CAMERA_FOV_DDEG, DEFAULT_STAGE_LIGHT_CAP,
    MAX_STAGE_CAMERA_DISTANCE_MM, MAX_STAGE_CAMERA_FOV_DDEG, MAX_STAGE_LIGHTS,
    MIN_STAGE_CAMERA_DISTANCE_MM, MIN_STAGE_CAMERA_FOV_DDEG, StageBoundsError, StageCameraParams,
    StageLightPoolState, VRM_STAGE_BOUNDS_KANI_HARNESS_COUNT, clamp_active_stage_lights_pure,
    clamp_stage_camera_distance_mm_pure, clamp_stage_camera_fov_ddeg_pure,
    clamp_stage_camera_params_pure, clamp_stage_light_cap_pure, validate_active_stage_lights_pure,
    validate_stage_camera_params_pure,
};

#[test]
fn camera_distance_and_fov_clamp_and_validate() {
    assert_eq!(VRM_STAGE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        clamp_stage_camera_distance_mm_pure(0),
        MIN_STAGE_CAMERA_DISTANCE_MM
    );
    assert_eq!(
        clamp_stage_camera_distance_mm_pure(DEFAULT_STAGE_CAMERA_DISTANCE_MM),
        DEFAULT_STAGE_CAMERA_DISTANCE_MM
    );
    assert_eq!(
        clamp_stage_camera_distance_mm_pure(u32::MAX),
        MAX_STAGE_CAMERA_DISTANCE_MM
    );

    assert_eq!(
        clamp_stage_camera_fov_ddeg_pure(0),
        MIN_STAGE_CAMERA_FOV_DDEG
    );
    assert_eq!(
        clamp_stage_camera_fov_ddeg_pure(DEFAULT_STAGE_CAMERA_FOV_DDEG),
        DEFAULT_STAGE_CAMERA_FOV_DDEG
    );
    assert_eq!(
        clamp_stage_camera_fov_ddeg_pure(u32::MAX),
        MAX_STAGE_CAMERA_FOV_DDEG
    );

    let default_cam = StageCameraParams::default();
    assert_eq!(
        validate_stage_camera_params_pure(default_cam),
        Ok(default_cam)
    );
    assert_eq!(
        clamp_stage_camera_params_pure(StageCameraParams {
            distance_mm: 99_999,
            fov_ddeg: 10,
        }),
        StageCameraParams {
            distance_mm: MAX_STAGE_CAMERA_DISTANCE_MM,
            fov_ddeg: MIN_STAGE_CAMERA_FOV_DDEG,
        }
    );
    assert_eq!(
        validate_stage_camera_params_pure(StageCameraParams {
            distance_mm: 100,
            fov_ddeg: 450,
        }),
        Err(StageBoundsError::CameraDistanceOutOfBounds { distance_mm: 100 })
    );
    assert_eq!(
        validate_stage_camera_params_pure(StageCameraParams {
            distance_mm: 4_500,
            fov_ddeg: 1_000,
        }),
        Err(StageBoundsError::CameraFovOutOfBounds { fov_ddeg: 1_000 })
    );
}

#[test]
fn stage_light_pool_enforces_cap_and_underflow_guards() {
    assert_eq!(clamp_stage_light_cap_pure(0), 1);
    assert_eq!(
        clamp_stage_light_cap_pure(DEFAULT_STAGE_LIGHT_CAP),
        DEFAULT_STAGE_LIGHT_CAP
    );
    assert_eq!(clamp_stage_light_cap_pure(u32::MAX), MAX_STAGE_LIGHTS);
    assert_eq!(clamp_active_stage_lights_pure(20, 8), 8);
    assert_eq!(
        validate_active_stage_lights_pure(9, 8),
        Err(StageBoundsError::StageLightCapExceeded { active: 9, cap: 8 })
    );

    let mut pool = StageLightPoolState::new(2);
    assert_eq!(
        pool.release_one_pure(),
        Err(StageBoundsError::StageLightReleaseUnderflow)
    );
    pool = pool.acquire_one_pure().expect("light 1 fits");
    pool = pool.acquire_one_pure().expect("light 2 fits");
    assert_eq!(
        pool.acquire_one_pure(),
        Err(StageBoundsError::StageLightCapExceeded { active: 2, cap: 2 })
    );
    pool = pool.release_one_pure().expect("release light 2");
    assert_eq!(pool.active_lights, 1);
    pool = pool.release_one_pure().expect("release light 1");
    assert_eq!(pool.active_lights, 0);
}

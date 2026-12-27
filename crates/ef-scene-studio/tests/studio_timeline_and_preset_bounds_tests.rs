use ef_scene_studio::{
    MAX_CAMERA_FOV_DDEG, MAX_PRESETS, MAX_TIMELINE_MS, MIN_CAMERA_FOV_DDEG,
    SCENE_DOC_SCHEMA_VERSION, STUDIO_SCENE_SCHEMA_VERSION, StudioBoundError,
    clamp_camera_fov_ddeg_pure, clamp_preset_slot_pure, clamp_timeline_ms_pure,
    validate_camera_fov_ddeg_pure, validate_preset_slot_pure, validate_timeline_ms_pure,
};

#[test]
fn timeline_duration_and_camera_fov_clamp_and_validate() {
    assert_eq!(STUDIO_SCENE_SCHEMA_VERSION, SCENE_DOC_SCHEMA_VERSION);
    assert_eq!(clamp_timeline_ms_pure(0), 0);
    assert_eq!(clamp_timeline_ms_pure(u32::MAX), MAX_TIMELINE_MS);
    assert_eq!(validate_timeline_ms_pure(5_000), Ok(5_000));
    assert_eq!(
        validate_timeline_ms_pure(MAX_TIMELINE_MS + 1),
        Err(StudioBoundError::TimelineDurationExceeded {
            duration_ms: MAX_TIMELINE_MS + 1,
        })
    );

    assert_eq!(clamp_camera_fov_ddeg_pure(0), MIN_CAMERA_FOV_DDEG);
    assert_eq!(clamp_camera_fov_ddeg_pure(9_999), MAX_CAMERA_FOV_DDEG);
    assert_eq!(validate_camera_fov_ddeg_pure(450), Ok(450));
    assert_eq!(
        validate_camera_fov_ddeg_pure(100),
        Err(StudioBoundError::CameraFovOutOfRange { fov_ddeg: 100 })
    );
    assert_eq!(
        validate_camera_fov_ddeg_pure(960),
        Err(StudioBoundError::CameraFovOutOfRange { fov_ddeg: 960 })
    );
}

#[test]
fn preset_slot_index_bounds_fail_closed() {
    assert_eq!(clamp_preset_slot_pure(10, 0), 0);
    assert_eq!(clamp_preset_slot_pure(10, 4), 3);
    assert_eq!(clamp_preset_slot_pure(999, 999), MAX_PRESETS - 1);

    assert_eq!(validate_preset_slot_pure(3, 4), Ok(3));
    assert_eq!(
        validate_preset_slot_pure(0, 0),
        Err(StudioBoundError::InvalidPresetCount { preset_count: 0 })
    );
    assert_eq!(
        validate_preset_slot_pure(0, MAX_PRESETS + 1),
        Err(StudioBoundError::InvalidPresetCount {
            preset_count: MAX_PRESETS + 1,
        })
    );
    assert_eq!(
        validate_preset_slot_pure(4, 4),
        Err(StudioBoundError::PresetIndexOutOfRange {
            preset_index: 4,
            preset_count: 4,
        })
    );
}

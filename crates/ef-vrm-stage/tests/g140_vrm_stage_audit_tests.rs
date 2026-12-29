//! Security, bounds, and determinism regression tests for `ef-vrm-stage`.

#![forbid(unsafe_code)]

use bevy::prelude::Vec3;
use ef_stage3d_core::CameraShot;
use ef_vrm_stage::{
    MAX_STAGE_LIGHTS, MIN_STAGE_CAMERA_DISTANCE_MM, MIN_STAGE_CAMERA_FOV_DDEG, StageBoundsError,
    StageCameraParams, StageCameraRig, StageLightPoolState, StageTheaterError, VoiceboxEndpoint,
    clamp_stage_camera_params_pure, validate_stage_camera_params_pure,
};

#[test]
fn voicebox_endpoint_rejects_control_and_whitespace_injection() {
    let invalid_urls = [
        "http://127.0.0.1:8080/synth\r\nX-Injected: 1",
        "http://localhost:8000/a\nb",
        "http://127.0.0.1:8080/synth\0tail",
        "http://127.0.0.1:8080/with space",
        "http://[::1]:9000/tab\there",
        "http://127.0.0.1:8080/esc\x1b[31m",
    ];

    for url in invalid_urls {
        let err = VoiceboxEndpoint::parse_loopback(url)
            .expect_err("control or whitespace character in URL must be rejected");
        assert!(
            matches!(err, StageTheaterError::NonLoopbackVoiceboxEndpoint(_)),
            "unexpected error variant for {url:?}: {err:?}"
        );
    }

    let ok = VoiceboxEndpoint::parse_loopback("http://127.0.0.1:8080/synth?format=wav")
        .expect("clean loopback URL should parse");
    assert_eq!(ok.host(), "127.0.0.1");
    assert_eq!(ok.port(), Some(8080));
}

#[test]
fn camera_rig_sanitizes_non_finite_targets() {
    let mut rig = StageCameraRig::default();
    let shots = [
        CameraShot::NarratorOverlook,
        CameraShot::WideEstablish,
        CameraShot::MediumTwoShot,
        CameraShot::CloseupDialogue,
        CameraShot::DramaticPush,
    ];
    let bad_targets = [
        Vec3::new(f32::NAN, 1.0, 2.0),
        Vec3::new(1.0, f32::INFINITY, 2.0),
        Vec3::new(1.0, 2.0, f32::NEG_INFINITY),
        Vec3::new(f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
    ];

    for shot in shots {
        for bad in bad_targets {
            rig.apply_shot(shot, bad);
            assert!(
                rig.position.is_finite(),
                "position must remain finite for {shot:?} with target {bad:?}"
            );
            assert!(
                rig.look_at.is_finite(),
                "look_at must remain finite for {shot:?} with target {bad:?}"
            );
            assert!(rig.fov_deg.is_finite() && rig.fov_deg > 0.0);
        }
    }

    // Per-component sanitization preserves valid finite axes.
    rig.apply_shot(CameraShot::WideEstablish, Vec3::new(f32::NAN, 2.0, -3.0));
    let mut baseline = StageCameraRig::default();
    baseline.apply_shot(CameraShot::WideEstablish, Vec3::new(0.0, 2.0, -3.0));
    assert_eq!(rig.position, baseline.position);
    assert_eq!(rig.look_at, baseline.look_at);
}

#[test]
fn camera_and_light_pool_pure_bounds_smoke() {
    let clamped = clamp_stage_camera_params_pure(StageCameraParams {
        distance_mm: 0,
        fov_ddeg: 0,
    });
    assert_eq!(clamped.distance_mm, MIN_STAGE_CAMERA_DISTANCE_MM);
    assert_eq!(clamped.fov_ddeg, MIN_STAGE_CAMERA_FOV_DDEG);
    assert_eq!(validate_stage_camera_params_pure(clamped), Ok(clamped));
    assert!(matches!(
        validate_stage_camera_params_pure(StageCameraParams {
            distance_mm: 0,
            fov_ddeg: MIN_STAGE_CAMERA_FOV_DDEG,
        }),
        Err(StageBoundsError::CameraDistanceOutOfBounds { distance_mm: 0 })
    ));

    let mut pool = StageLightPoolState::new(MAX_STAGE_LIGHTS.saturating_add(5));
    assert_eq!(pool.light_cap, MAX_STAGE_LIGHTS);
    assert!(matches!(
        pool.release_one_pure(),
        Err(StageBoundsError::StageLightReleaseUnderflow)
    ));
    for _ in 0..MAX_STAGE_LIGHTS {
        pool = pool.acquire_one_pure().expect("slot should be available");
    }
    assert!(matches!(
        pool.acquire_one_pure(),
        Err(StageBoundsError::StageLightCapExceeded { .. })
    ));
}

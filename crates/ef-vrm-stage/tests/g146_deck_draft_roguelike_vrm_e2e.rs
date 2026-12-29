//! G146 E2E coverage for `ef-vrm-stage`: BiDi/invisible URL rejection and
//! extreme finite/non-finite camera target clamping.

#![forbid(unsafe_code)]

use bevy::prelude::Vec3;
use ef_stage3d_core::CameraShot;
use ef_vrm_stage::rig::MAX_STAGE_TARGET_COORD_M;
use ef_vrm_stage::{StageCameraRig, StageTheaterError, VoiceboxEndpoint};

#[test]
fn voicebox_rejects_invisible_and_camera_clamps_extreme_targets() {
    for bad in [
        "http://127.0.0.1:8080/\u{200B}tts",
        "http://127.0.0.1:8080/\u{202E}tts",
        "http://localhost:8080/tts?q=\u{FEFF}a",
        "http://[::1]:8080/tts\u{00AD}",
    ] {
        let err = VoiceboxEndpoint::parse_loopback(bad)
            .expect_err("invisible/bidi char in URL must be rejected");
        assert!(matches!(
            err,
            StageTheaterError::NonLoopbackVoiceboxEndpoint(_)
        ));
    }

    let mut rig = StageCameraRig::default();
    let shots = [
        CameraShot::NarratorOverlook,
        CameraShot::WideEstablish,
        CameraShot::MediumTwoShot,
        CameraShot::CloseupDialogue,
        CameraShot::DramaticPush,
    ];
    let extreme_targets = [
        Vec3::new(1.0e25, -1.0e25, f32::MAX),
        Vec3::new(f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
    ];
    let max_pos = MAX_STAGE_TARGET_COORD_M + 20.0;
    for shot in shots {
        for target in extreme_targets {
            rig.apply_shot(shot, target);
            assert!(rig.position.is_finite() && rig.look_at.is_finite());
            assert!(rig.position.x.abs() <= max_pos);
            assert!(rig.position.y.abs() <= max_pos);
            assert!(rig.position.z.abs() <= max_pos);
            assert!(rig.look_at.x.abs() <= max_pos);
            assert!(rig.look_at.y.abs() <= max_pos);
            assert!(rig.look_at.z.abs() <= max_pos);
            assert!(rig.fov_deg.is_finite() && rig.fov_deg > 0.0);
        }
    }
}

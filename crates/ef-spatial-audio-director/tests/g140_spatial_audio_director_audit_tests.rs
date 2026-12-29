//! Regression tests for `ef-spatial-audio-director` audit hardening:
//! O(1) `wrap_angle_pi` on huge finite angles, `MAX_MIX_DURATION_MS` OOM guard,
//! overflowing relative source-distance rejection, and Commercial narrator UUID preservation.
#![forbid(unsafe_code)]

use std::f32::consts::PI;

use ef_spatial_audio_director::{
    AttenuationModel, CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, ListenerPose,
    MAX_MIX_DURATION_MS, SpatialAudioError, SpatialMixerConfig, Vec3, WorldAlbum,
    compute_spatial_pan, compute_vbap_51_gains, wrap_angle_pi,
};

#[test]
fn wrap_angle_pi_and_vbap_terminate_in_constant_time_for_huge_finite_angles() {
    for angle in [
        1.0e20_f32,
        -1.0e20_f32,
        1.0e30_f32,
        f32::MAX,
        f32::MIN,
        f32::NAN,
        f32::INFINITY,
    ] {
        let wrapped = wrap_angle_pi(angle);
        assert!(wrapped.is_finite());
        assert!((-PI..=PI).contains(&wrapped), "wrapped={wrapped}");

        let vbap = compute_vbap_51_gains(angle);
        assert!(vbap.iter().all(|g| g.is_finite() && *g >= 0.0));
        let energy: f32 = vbap.iter().map(|g| g * g).sum();
        assert!((energy - 1.0).abs() < 1e-3, "energy={energy}");
    }
}

#[test]
fn spatial_pan_rejects_overflowing_relative_distance_and_mixer_caps_duration() {
    let listener = ListenerPose {
        position: Vec3::new(-f32::MAX, 0.0, 0.0),
        ..ListenerPose::default()
    };
    let err = compute_spatial_pan(
        &listener,
        Vec3::new(f32::MAX, 0.0, 0.0),
        &AttenuationModel::default(),
        24_000,
    );
    assert!(matches!(
        err,
        Err(SpatialAudioError::InvalidSourcePosition { .. })
    ));

    let mut cfg =
        SpatialMixerConfig::showcase_default(WorldAlbum::Jvi, DistributionProfile::Commercial);
    cfg.total_duration_ms = MAX_MIX_DURATION_MS + 1;
    assert!(matches!(
        cfg.validate(),
        Err(SpatialAudioError::InvalidMixerConfig { .. })
    ));
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}

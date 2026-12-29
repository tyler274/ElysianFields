#![forbid(unsafe_code)]

//! G141.24 QA suite for `ef-spatial-audio-director`:
//! stereo/VBAP 5.1 energy and symmetry, Woodworth ITD bounds, listener and
//! extreme coordinate guards, non-diegetic narrator and limiter safety, and
//! deterministic end-to-end mix/report rendering.

use std::f32::consts::{FRAC_PI_2, PI};

use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile};
use ef_audio_playback_bridge::HsrAudioManifestBundle;
use ef_spatial_audio_director::{
    AttenuationModel, ListenerPose, MAX_ITD_SECONDS, SpatialAudioError, SpatialMixerConfig,
    SpeakerLayout, StageZone, Vec3, build_spatial_audio_report, compute_air_absorption_gain,
    compute_itd_seconds, compute_spatial_pan, compute_spatial_pan_doppler_free,
    compute_spatial_pan_non_diegetic, compute_stereo_gains, compute_vbap_51_gains, peak_limit,
    stage_zone_position,
};

#[test]
fn stereo_vbap51_and_woodworth_itd_symmetry_energy_and_bounds() {
    for deg in -180..=180 {
        let az = (deg as f32).to_radians();
        let st = compute_stereo_gains(az);
        let st_neg = compute_stereo_gains(-az);
        assert!(st[0].is_finite() && st[1].is_finite());
        assert!(
            (0.0..=1.0).contains(&st[0]) && (0.0..=1.0).contains(&st[1]),
            "deg={deg} st={st:?}"
        );
        let st_energy = st[0] * st[0] + st[1] * st[1];
        assert!(
            (st_energy - 1.0).abs() < 1.0e-4,
            "deg={deg} st_energy={st_energy}"
        );
        assert!(
            (st[0] - st_neg[1]).abs() < 1.0e-4,
            "stereo L/R mirror mismatch at {deg}"
        );
        assert!(
            (st[1] - st_neg[0]).abs() < 1.0e-4,
            "stereo R/L mirror mismatch at {deg}"
        );

        let vbap = compute_vbap_51_gains(az);
        let vbap_neg = compute_vbap_51_gains(-az);
        assert!(vbap.iter().all(|g| g.is_finite() && *g >= 0.0));
        assert_eq!(vbap[3], 0.0, "point sources must not drive LFE");
        let vbap_energy: f32 = vbap.iter().map(|g| g * g).sum();
        assert!(
            (vbap_energy - 1.0).abs() < 1.0e-3,
            "deg={deg} vbap_energy={vbap_energy}"
        );
        // Mirror pairs: FL(0)<->FR(1), C(2)<->C(2), RL(4)<->RR(5).
        assert!((vbap[0] - vbap_neg[1]).abs() < 1.0e-3);
        assert!((vbap[2] - vbap_neg[2]).abs() < 1.0e-3);
        assert!((vbap[4] - vbap_neg[5]).abs() < 1.0e-3);

        let itd = compute_itd_seconds(az);
        let itd_neg = compute_itd_seconds(-az);
        assert!(itd.is_finite());
        assert!(itd.abs() <= MAX_ITD_SECONDS);
        assert!(
            (itd + itd_neg).abs() < 1.0e-6,
            "ITD must be odd-symmetric at {deg}"
        );
    }

    // Right ear leads when source is at +90 deg; left ear leads at -90 deg.
    let itd_right = compute_itd_seconds(FRAC_PI_2);
    let itd_left = compute_itd_seconds(-FRAC_PI_2);
    assert!(itd_right > 0.000_5 && itd_right <= 0.000_700);
    assert!((-0.000_700..-0.000_5).contains(&itd_left));
    assert_eq!(compute_itd_seconds(0.0), 0.0);
    assert!(compute_itd_seconds(PI).abs() < 1.0e-6);

    let st_pos90 = compute_stereo_gains(FRAC_PI_2);
    let st_neg90 = compute_stereo_gains(-FRAC_PI_2);
    assert_eq!(st_pos90[0], 0.0);
    assert_eq!(st_neg90[1], 0.0);
    assert!((st_pos90[1] - 1.0).abs() < 1.0e-6);
    assert!((st_neg90[0] - 1.0).abs() < 1.0e-6);

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let st = compute_stereo_gains(bad);
        assert!(st[0].is_finite() && st[1].is_finite());
        assert_eq!(compute_itd_seconds(bad), 0.0);
    }
}

#[test]
fn listener_orientation_vertical_zenith_and_non_finite_huge_coords() {
    let default_att = AttenuationModel::default();
    let bad_listeners = [
        ListenerPose {
            position: Vec3::new(f32::NAN, 0.0, 0.0),
            ..ListenerPose::default()
        },
        ListenerPose {
            forward: Vec3::ZERO,
            ..ListenerPose::default()
        },
        ListenerPose {
            up: Vec3::new(0.0, 0.0, -1.0), // collinear with default forward (0, 0, -1)
            ..ListenerPose::default()
        },
        ListenerPose {
            up: Vec3::new(f32::INFINITY, 0.0, 0.0),
            ..ListenerPose::default()
        },
    ];
    for listener in bad_listeners {
        assert!(matches!(
            compute_spatial_pan(&listener, Vec3::new(0.0, 0.0, -3.0), &default_att, 24_000),
            Err(SpatialAudioError::InvalidListener { .. })
        ));
    }

    let listener = ListenerPose::default();
    assert!(matches!(
        compute_spatial_pan(&listener, Vec3::new(0.0, 0.0, -3.0), &default_att, 0),
        Err(SpatialAudioError::InvalidSpeakerLayout { .. })
    ));

    let bad_atts = [
        AttenuationModel {
            min_distance_m: 0.0,
            ..default_att
        },
        AttenuationModel {
            max_distance_m: 1.0,
            min_distance_m: 2.0,
            ..default_att
        },
        AttenuationModel {
            rolloff: -0.5,
            ..default_att
        },
        AttenuationModel {
            min_gain: 0.8,
            max_gain: 0.5,
            ..default_att
        },
    ];
    for att in bad_atts {
        assert!(matches!(
            compute_spatial_pan(&listener, Vec3::new(0.0, 0.0, -3.0), &att, 24_000),
            Err(SpatialAudioError::InvalidAttenuationConfig { .. })
        ));
    }

    // Coincident source yields zero distance, azimuth, elevation, and ITD.
    let coincident = compute_spatial_pan(&listener, Vec3::ZERO, &default_att, 24_000)
        .expect("coincident source valid");
    assert_eq!(coincident.distance_m, 0.0);
    assert_eq!(coincident.azimuth_rad, 0.0);
    assert_eq!(coincident.itd_seconds, 0.0);
    assert_eq!(coincident.attenuation_gain, default_att.max_gain);

    // Zenith source (+Y) avoids atan2 instability and reports +PI/2 elevation.
    let zenith = compute_spatial_pan(&listener, Vec3::new(0.0, 5.0, 0.0), &default_att, 24_000)
        .expect("zenith source valid");
    assert_eq!(zenith.azimuth_rad, 0.0);
    assert!((zenith.elevation_rad - FRAC_PI_2).abs() < 1.0e-5);

    // Behind listener flag flips accurately.
    let behind = compute_spatial_pan(&listener, Vec3::new(0.0, 0.0, 4.0), &default_att, 24_000)
        .expect("behind source valid");
    assert!(behind.is_behind_listener);

    // Large finite coordinate (1e18 m) stays finite and clamps cleanly to min_gain.
    let far_finite = compute_spatial_pan_doppler_free(
        &listener,
        Vec3::new(1.0e18, 0.0, 0.0),
        Vec3::new(500.0, 0.0, 0.0),
        &default_att,
        24_000,
    )
    .expect("1e18 source remains finite");
    assert!(far_finite.attenuation_gain.is_finite());
    assert_eq!(far_finite.attenuation_gain, default_att.min_gain);
    assert_eq!(far_finite.air_absorption_gain, 0.55);
    assert_eq!(far_finite.doppler_shift_ratio, 1.0);

    // Coordinate at 1e20 m overflows f32 Euclidean length to Inf and fails closed.
    assert!(matches!(
        compute_spatial_pan(&listener, Vec3::new(1.0e20, 0.0, 0.0), &default_att, 24_000),
        Err(SpatialAudioError::InvalidSourcePosition { .. })
    ));
}

#[test]
fn non_diegetic_narrator_peak_limiter_and_attenuation_monotonicity() {
    let nd = compute_spatial_pan_non_diegetic();
    assert_eq!(nd.distance_m, 0.0);
    assert_eq!(nd.azimuth_rad, 0.0);
    assert_eq!(nd.attenuation_gain, 1.0);
    assert_eq!(nd.air_absorption_gain, 1.0);
    assert_eq!(nd.itd_seconds, 0.0);
    assert_eq!(nd.itd_samples, 0);
    assert_eq!(nd.doppler_shift_ratio, 1.0);
    assert!(!nd.is_behind_listener);
    assert_eq!(stage_zone_position(StageZone::OffstageNarrator), Vec3::ZERO);

    let ceiling = 0.95_f32;
    for sample in [
        0.0_f32,
        0.5,
        -0.5,
        1.0,
        -2.5,
        100.0,
        -100.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        let (limited, engaged) = peak_limit(sample, ceiling);
        assert!(limited.is_finite());
        assert!(limited.abs() <= ceiling);
        if !sample.is_finite() || sample.abs() >= 1.0 {
            assert!(engaged, "sample={sample} must engage limiter");
        }
    }

    let att = AttenuationModel::default();
    assert_eq!(att.gain_for_distance(-5.0), att.min_gain);
    let mut prev = f32::INFINITY;
    for d in [0.0_f32, 1.0, 1.5, 5.0, 15.0, 40.0, 500.0, 1.0e20] {
        let gain = att.gain_for_distance(d);
        let air = compute_air_absorption_gain(d, att.max_distance_m);
        assert!(gain.is_finite() && (att.min_gain..=att.max_gain).contains(&gain));
        assert!(air.is_finite() && (0.55..=1.0).contains(&air));
        assert!(gain <= prev + 1.0e-6);
        prev = gain;
    }
    assert_eq!(att.gain_for_distance(f32::NAN), att.min_gain);
    assert_eq!(att.gain_for_distance(f32::INFINITY), att.min_gain);
}

#[test]
fn spatial_mix_and_report_are_deterministic_and_pass_all_invariants() {
    assert_eq!(SpeakerLayout::Stereo.channel_count(), 2);
    assert_eq!(SpeakerLayout::Quad.channel_count(), 4);
    assert_eq!(SpeakerLayout::Surround51.channel_count(), 6);
    assert_eq!(
        SpeakerLayout::Surround51.channel_labels(),
        &["FL", "FR", "C", "LFE", "RL", "RR"]
    );

    let bundle = HsrAudioManifestBundle::embedded_default();
    let cfg =
        SpatialMixerConfig::showcase_default(bundle.world_album, DistributionProfile::Commercial);

    let r1 =
        build_spatial_audio_report(&bundle, "doomsday_beast", &cfg).expect("report 1 must succeed");
    let r2 =
        build_spatial_audio_report(&bundle, "doomsday_beast", &cfg).expect("report 2 must succeed");

    assert!(
        r1.all_invariants_passed,
        "invariants={:?}",
        r1.invariant_checks
    );
    assert_eq!(r1.stereo_wav_fnv1a_checksum, r2.stereo_wav_fnv1a_checksum);
    assert_eq!(r1.surround_fnv1a_checksum, r2.surround_fnv1a_checksum);
    assert_eq!(r1.spatial_digest, r2.spatial_digest);
    assert_eq!(r1.metrics.stereo_clipped_samples, 0);
    assert_eq!(r1.metrics.surround_clipped_samples, 0);
    assert_eq!(r1.metrics.nan_or_inf_samples, 0);
    assert_eq!(r1.metrics.doppler_max_deviation, 0.0);

    // Every non-commercial cloned voice must fall back to the canonical narrator ID.
    for res in &r1.voice_resolutions {
        if res.non_commercial_only {
            assert!(res.fallback_applied);
            assert_eq!(res.resolved_profile_id, CANONICAL_NARRATOR_FALLBACK_ID);
        }
    }
}

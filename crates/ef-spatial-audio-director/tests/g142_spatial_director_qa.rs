//! G142.43 QA test suite for `ef-spatial-audio-director`:
//! - 3D stereo equal-power and VBAP 5.1 surround pan symmetry & energy conservation
//! - Distance attenuation, air absorption, Woodworth ITD, and thunder delay bounds
//! - Non-finite / collinear listener, source, attenuation, and mixer config guards
//! - Emitter pool cap bounds and deterministic Commercial spatial mix plan digests

#![forbid(unsafe_code)]

use std::f32::consts::PI;

use ef_spatial_audio_director::{
    ActiveEmitterPoolState, AttenuationModel, CANONICAL_NARRATOR_FALLBACK_ID,
    DEFAULT_SAMPLE_RATE_HZ, DistributionProfile, HsrAudioManifestBundle, ListenerPose,
    MAX_ACTIVE_EMITTERS, MAX_ATTENUATION_GAIN_BPS, MAX_ITD_SECONDS, MAX_LIGHTNING_DISTANCE_M,
    MAX_MIX_DURATION_MS, MAX_THUNDER_DELAY_MS, MIN_ACTIVE_EMITTERS, SPEED_OF_SOUND_INT_MPS,
    SpatialAudioBoundsError, SpatialAudioError, SpatialMixerConfig, Vec3, WorldAlbum,
    clamp_active_emitters, clamp_attenuation_gain_bps, clamp_max_active_emitters,
    compute_air_absorption_gain, compute_itd_seconds, compute_spatial_pan,
    compute_spatial_pan_doppler_free, compute_spatial_pan_non_diegetic, compute_stereo_gains,
    compute_vbap_51_gains, peak_limit, render_spatial_mix, scale_gain_by_attenuation_bps,
    thunder_delay_ms_checked, thunder_delay_ms_clamped, validate_attenuation_gain_bps,
    wrap_angle_pi,
};

#[test]
fn stereo_vbap_and_itd_preserve_energy_symmetry_and_bounds() {
    for step in -18..=18 {
        let az = (step as f32 / 18.0) * PI;
        let [l, r] = compute_stereo_gains(az);
        assert!(l.is_finite() && (0.0..=1.0).contains(&l));
        assert!(r.is_finite() && (0.0..=1.0).contains(&r));
        assert!((l * l + r * r - 1.0).abs() < 1e-5);

        let [lm, rm] = compute_stereo_gains(-az);
        assert!((l - rm).abs() < 1e-5);
        assert!((r - lm).abs() < 1e-5);

        let g51 = compute_vbap_51_gains(az);
        assert_eq!(g51[3], 0.0, "LFE must remain zero for point sources");
        let energy: f32 = g51.iter().map(|g| g * g).sum();
        assert!(
            (energy - 1.0).abs() < 1e-4,
            "VBAP 5.1 energy drift at az={az}: {energy}"
        );
        for &g in &g51 {
            assert!(g.is_finite() && (0.0..=1.0).contains(&g));
        }

        let itd = compute_itd_seconds(az);
        let itd_neg = compute_itd_seconds(-az);
        assert!(itd.is_finite() && (-MAX_ITD_SECONDS..=MAX_ITD_SECONDS).contains(&itd));
        assert!((itd + itd_neg).abs() < 1e-7, "ITD must be odd-symmetric");
    }

    for non_finite in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(wrap_angle_pi(non_finite), 0.0);
        assert_eq!(compute_itd_seconds(non_finite), 0.0);
        let [l, r] = compute_stereo_gains(non_finite);
        assert!((l - r).abs() < 1e-6);
        let g51 = compute_vbap_51_gains(non_finite);
        assert!(g51.iter().all(|g| g.is_finite()));
    }

    let non_diegetic = compute_spatial_pan_non_diegetic();
    assert_eq!(non_diegetic.distance_m, 0.0);
    assert_eq!(non_diegetic.attenuation_gain, 1.0);
    assert_eq!(non_diegetic.itd_seconds, 0.0);
    assert_eq!(non_diegetic.doppler_shift_ratio, 1.0);
    assert!(!non_diegetic.is_behind_listener);
}

#[test]
fn attenuation_air_absorption_and_thunder_delay_bounds_hold() {
    let model = AttenuationModel::default();
    assert_eq!(model.validate(), Ok(()));

    let mut prev_gain = f32::INFINITY;
    let mut prev_air = f32::INFINITY;
    for d in [0.0_f32, 0.5, 1.5, 5.0, 15.0, 40.0, 100.0] {
        let g = model.gain_for_distance(d);
        let air = compute_air_absorption_gain(d, model.max_distance_m);
        assert!(g.is_finite() && (model.min_gain..=model.max_gain).contains(&g));
        assert!(air.is_finite() && (0.55..=1.0).contains(&air));
        assert!(g <= prev_gain + 1e-6);
        assert!(air <= prev_air + 1e-6);
        prev_gain = g;
        prev_air = air;
    }

    for non_finite_or_neg in [-1.0_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let g = model.gain_for_distance(non_finite_or_neg);
        assert!(g.is_finite() && (model.min_gain..=model.max_gain).contains(&g));
        let air = compute_air_absorption_gain(non_finite_or_neg, model.max_distance_m);
        assert!(air.is_finite() && (0.55..=1.0).contains(&air));
    }

    assert_eq!(SPEED_OF_SOUND_INT_MPS, 343);
    assert_eq!(thunder_delay_ms_checked(0), Ok(0));
    assert_eq!(thunder_delay_ms_checked(343), Ok(1_000));
    assert_eq!(thunder_delay_ms_checked(686), Ok(2_000));
    assert_eq!(
        thunder_delay_ms_checked(MAX_LIGHTNING_DISTANCE_M),
        Ok(MAX_THUNDER_DELAY_MS)
    );
    assert_eq!(
        thunder_delay_ms_checked(MAX_LIGHTNING_DISTANCE_M + 1),
        Err(SpatialAudioBoundsError::LightningDistanceOutOfRange {
            distance_m: MAX_LIGHTNING_DISTANCE_M + 1,
            max_distance_m: MAX_LIGHTNING_DISTANCE_M,
        })
    );
    assert_eq!(thunder_delay_ms_clamped(u64::MAX), MAX_THUNDER_DELAY_MS);
}

#[test]
fn listener_source_and_limiter_reject_non_finite_and_invalid_inputs() {
    let valid_listener = ListenerPose::default();
    let valid_att = AttenuationModel::default();

    let bad_listeners = [
        ListenerPose {
            position: Vec3::new(f32::NAN, 0.0, 0.0),
            ..valid_listener
        },
        ListenerPose {
            forward: Vec3::ZERO,
            ..valid_listener
        },
        ListenerPose {
            up: Vec3::ZERO,
            ..valid_listener
        },
        ListenerPose {
            forward: Vec3::Y,
            up: Vec3::Y,
            ..valid_listener
        },
    ];
    for listener in bad_listeners {
        assert!(matches!(
            listener.validate(),
            Err(SpatialAudioError::InvalidListener { .. })
        ));
    }

    for bad_pos in [
        Vec3::new(f32::NAN, 0.0, -1.0),
        Vec3::new(f32::INFINITY, 0.0, -1.0),
        Vec3::new(f32::MAX, 0.0, -f32::MAX),
    ] {
        assert!(matches!(
            compute_spatial_pan(&valid_listener, bad_pos, &valid_att, DEFAULT_SAMPLE_RATE_HZ),
            Err(SpatialAudioError::InvalidSourcePosition { .. })
        ));
    }

    assert!(matches!(
        compute_spatial_pan(&valid_listener, Vec3::new(0.0, 0.0, -3.0), &valid_att, 0),
        Err(SpatialAudioError::InvalidSpeakerLayout { .. })
    ));

    // Doppler-free invariant holds even at extreme velocity.
    let pan = compute_spatial_pan_doppler_free(
        &valid_listener,
        Vec3::new(2.0, 0.0, -3.0),
        Vec3::new(900.0, 0.0, -900.0),
        &valid_att,
        DEFAULT_SAMPLE_RATE_HZ,
    )
    .expect("doppler-free pan computes");
    assert_eq!(pan.doppler_shift_ratio, 1.0);

    for bad_att in [
        AttenuationModel {
            min_distance_m: 0.0,
            ..valid_att
        },
        AttenuationModel {
            max_distance_m: 1.0,
            min_distance_m: 2.0,
            ..valid_att
        },
        AttenuationModel {
            rolloff: -0.5,
            ..valid_att
        },
        AttenuationModel {
            min_gain: 0.8,
            max_gain: 0.5,
            ..valid_att
        },
        AttenuationModel {
            max_gain: f32::NAN,
            ..valid_att
        },
    ] {
        assert!(matches!(
            bad_att.validate(),
            Err(SpatialAudioError::InvalidAttenuationConfig { .. })
        ));
    }

    for non_finite in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(peak_limit(non_finite, 0.98), (0.0, true));
    }
    let (hot_pos, eng_pos) = peak_limit(50.0, 0.95);
    assert!(eng_pos && hot_pos.is_finite() && hot_pos <= 0.95 && hot_pos > 0.0);
    let (hot_neg, eng_neg) = peak_limit(-50.0, 0.95);
    assert!(eng_neg && hot_neg.is_finite() && (-0.95..0.0).contains(&hot_neg));
}

#[test]
fn emitter_pool_and_gain_bps_bounds_fail_closed() {
    assert_eq!(clamp_max_active_emitters(0), MIN_ACTIVE_EMITTERS);
    assert_eq!(clamp_max_active_emitters(u32::MAX), MAX_ACTIVE_EMITTERS);
    assert_eq!(clamp_active_emitters(999, 8), 8);

    assert_eq!(
        clamp_attenuation_gain_bps(u32::MAX),
        MAX_ATTENUATION_GAIN_BPS
    );
    assert_eq!(
        validate_attenuation_gain_bps(MAX_ATTENUATION_GAIN_BPS + 1),
        Err(SpatialAudioBoundsError::GainOutOfRangeBps {
            gain_bps: MAX_ATTENUATION_GAIN_BPS + 1,
        })
    );
    assert_eq!(scale_gain_by_attenuation_bps(8_000, 5_000), 4_000);
    assert_eq!(
        scale_gain_by_attenuation_bps(u32::MAX, u32::MAX),
        MAX_ATTENUATION_GAIN_BPS
    );

    let mut pool = ActiveEmitterPoolState::new(3);
    assert_eq!(
        pool.release_one(),
        Err(SpatialAudioBoundsError::NoActiveEmitterToRelease)
    );
    for _ in 0..3 {
        pool = pool.acquire_one().expect("slot available");
    }
    assert_eq!(
        pool.acquire_one(),
        Err(SpatialAudioBoundsError::EmitterCapExceeded {
            active: 4,
            max_emitters: 3,
        })
    );
    for _ in 0..3 {
        pool = pool.release_one().expect("slot active");
    }
    assert_eq!(pool.active, 0);
}

#[test]
fn spatial_mix_plan_config_guards_and_commercial_render_are_deterministic() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let boss_id = bundle
        .boss_transitions
        .keys()
        .next()
        .expect("embedded bundle has a boss transition")
        .clone();

    let mut cfg =
        SpatialMixerConfig::showcase_default(WorldAlbum::Hss, DistributionProfile::Commercial);
    cfg.total_duration_ms = 500;
    cfg.phase_transition_ms = 180;
    cfg.crossfade_duration_ms = 160;
    cfg.actor_cues.truncate(2);
    cfg.actor_cues[0].start_ms = 20;
    cfg.actor_cues[0].duration_ms = 120;
    cfg.actor_cues[1].start_ms = 200;
    cfg.actor_cues[1].duration_ms = 150;

    let mut bad_dur = cfg.clone();
    bad_dur.total_duration_ms = MAX_MIX_DURATION_MS + 1;
    assert!(matches!(
        bad_dur.validate(),
        Err(SpatialAudioError::InvalidMixerConfig { .. })
    ));

    let mut bad_ceiling = cfg.clone();
    bad_ceiling.limiter_ceiling = 1.0;
    assert!(matches!(
        bad_ceiling.validate(),
        Err(SpatialAudioError::InvalidMixerConfig { .. })
    ));

    let mut bad_cue_pos = cfg.clone();
    bad_cue_pos.actor_cues[1].position = Vec3::new(f32::NAN, 1.0, -2.0);
    assert!(matches!(
        bad_cue_pos.validate(),
        Err(SpatialAudioError::InvalidSourcePosition { .. })
    ));

    let mix_a = render_spatial_mix(&bundle, &boss_id, &cfg).expect("render mix a");
    let mix_b = render_spatial_mix(&bundle, &boss_id, &cfg).expect("render mix b");

    assert_eq!(mix_a.stereo_wav_bytes, mix_b.stereo_wav_bytes);
    assert_eq!(
        mix_a.stereo_wav_fnv1a_checksum,
        mix_b.stereo_wav_fnv1a_checksum
    );
    assert_eq!(mix_a.surround_fnv1a_checksum, mix_b.surround_fnv1a_checksum);
    assert_eq!(mix_a.metrics.stereo_clipped_samples, 0);
    assert_eq!(mix_a.metrics.surround_clipped_samples, 0);
    assert_eq!(mix_a.metrics.nan_or_inf_samples, 0);
    assert_eq!(mix_a.metrics.doppler_max_deviation, 0.0);
    assert!(mix_a.metrics.stereo_peak_amplitude <= cfg.limiter_ceiling);
    assert!(mix_a.metrics.surround_peak_amplitude <= cfg.limiter_ceiling);
    assert!(mix_a.fallback_count >= 1);
    for res in &mix_a.voice_resolutions {
        if res.non_commercial_only {
            assert_eq!(res.resolved_profile_id, CANONICAL_NARRATOR_FALLBACK_ID);
            assert!(res.offline_asset_path.is_none());
            assert!(res.fallback_applied);
        }
    }
}

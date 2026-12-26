//! Integration tests for `ef-spatial-audio-director`.

use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI};

use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DEFAULT_DUCK_ATTENUATION_DB, DistributionProfile, MusicState,
    WorldAlbum, db_to_linear,
};
use ef_audio_playback_bridge::{
    DEFAULT_BITS_PER_SAMPLE, DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, HsrAudioManifestBundle,
    parse_and_verify_wav_header,
};
use ef_spatial_audio_director::{
    AttenuationModel, DEFAULT_LIMITER_CEILING, ListenerPose, MAX_ITD_SECONDS, SpatialActorCue,
    SpatialAudioDirectorReport, SpatialAudioError, SpatialCueBus, SpatialMixerConfig,
    SpeakerLayout, Vec3, build_spatial_audio_report, compute_air_absorption_gain,
    compute_itd_seconds, compute_spatial_pan, compute_spatial_pan_doppler_free,
    compute_spatial_pan_non_diegetic, compute_stereo_gains, compute_vbap_51_gains, peak_limit,
    render_spatial_mix, run_spatial_audio_director_showcase,
    run_spatial_audio_director_showcase_json, stage_zone_position, stage_zone_position_with_pan,
};
use ef_stage3d_core::{BeatEntry, BeatKind, CameraShot, Mood, Pace, StageZone, VocalFx};

#[test]
fn stereo_panning_symmetry_and_equal_power() {
    let center = compute_stereo_gains(0.0);
    assert!((center[0] - center[1]).abs() < 1.0e-5);
    assert!((center[0] * center[0] + center[1] * center[1] - 1.0).abs() < 1.0e-5);

    let left = compute_stereo_gains(-FRAC_PI_2);
    let right = compute_stereo_gains(FRAC_PI_2);
    assert!((left[0] - 1.0).abs() < 1.0e-5);
    assert!(left[1].abs() < 1.0e-5);
    assert!(right[0].abs() < 1.0e-5);
    assert!((right[1] - 1.0).abs() < 1.0e-5);

    for deg in -180..=180 {
        let rad = (deg as f32).to_radians();
        let g_pos = compute_stereo_gains(rad);
        let g_neg = compute_stereo_gains(-rad);
        assert!((g_pos[0] - g_neg[1]).abs() < 1.0e-4, "deg={deg}");
        assert!((g_pos[1] - g_neg[0]).abs() < 1.0e-4, "deg={deg}");
        let power = g_pos[0] * g_pos[0] + g_pos[1] * g_pos[1];
        assert!((power - 1.0).abs() < 1.0e-4, "deg={deg} power={power}");
        assert!(g_pos[0].is_finite() && g_pos[1].is_finite());
    }
}

#[test]
fn vbap_51_surround_symmetry_cardinals_and_energy() {
    // Front center -> C only.
    let c = compute_vbap_51_gains(0.0);
    assert!((c[2] - 1.0).abs() < 1.0e-5);
    assert!(c[0] + c[1] + c[3] + c[4] + c[5] < 1.0e-5);

    // Exact speaker azimuths activate only that speaker.
    let fl = compute_vbap_51_gains((-30.0_f32).to_radians());
    let fr = compute_vbap_51_gains((30.0_f32).to_radians());
    let rl = compute_vbap_51_gains((-110.0_f32).to_radians());
    let rr = compute_vbap_51_gains((110.0_f32).to_radians());
    assert!((fl[0] - 1.0).abs() < 1.0e-4);
    assert!((fr[1] - 1.0).abs() < 1.0e-4);
    assert!((rl[4] - 1.0).abs() < 1.0e-4);
    assert!((rr[5] - 1.0).abs() < 1.0e-4);

    // Rear center splits equally across RL and RR.
    let rear = compute_vbap_51_gains(PI);
    assert!((rear[4] - rear[5]).abs() < 1.0e-4);
    assert!(rear[0] + rear[1] + rear[2] + rear[3] < 1.0e-4);

    // Full 360-degree mirror symmetry, zero LFE, unit power, zero NaN.
    for deg in -180..=180 {
        let rad = (deg as f32).to_radians();
        let gp = compute_vbap_51_gains(rad);
        let gn = compute_vbap_51_gains(-rad);
        assert!((gp[0] - gn[1]).abs() < 1.0e-4, "FL/FR symmetry deg={deg}");
        assert!((gp[2] - gn[2]).abs() < 1.0e-4, "C symmetry deg={deg}");
        assert!((gp[4] - gn[5]).abs() < 1.0e-4, "RL/RR symmetry deg={deg}");
        assert_eq!(gp[3], 0.0, "LFE must remain 0.0 for point sources");
        let power: f32 = gp.iter().map(|g| g * g).sum();
        assert!((power - 1.0).abs() < 1.0e-3, "deg={deg} power={power}");
        assert!(gp.iter().all(|g| g.is_finite() && *g >= 0.0));
    }
}

#[test]
fn listener_orientation_rotates_source_azimuth() {
    let atten = AttenuationModel::default();
    // Listener rotated 90 degrees right (facing +X).
    let listener = ListenerPose {
        position: Vec3::ZERO,
        forward: Vec3::new(1.0, 0.0, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0),
    };
    // Source at +X is now directly in front (C = 1.0).
    let front = compute_spatial_pan(&listener, Vec3::new(5.0, 0.0, 0.0), &atten, 24_000)
        .expect("valid pose");
    assert!(front.azimuth_rad.abs() < 1.0e-4);
    assert!((front.surround_gains[2] - 1.0).abs() < 1.0e-4);
    assert!(!front.is_behind_listener);

    // Source at -X is now behind listener (rear speakers active).
    let behind = compute_spatial_pan(&listener, Vec3::new(-5.0, 0.0, 0.0), &atten, 24_000)
        .expect("valid pose");
    assert!(behind.is_behind_listener);
    assert!(behind.surround_gains[4] > 0.5 && behind.surround_gains[5] > 0.5);

    // Source at +Z is to the listener's right when facing +X.
    let right = compute_spatial_pan(&listener, Vec3::new(0.0, 0.0, 5.0), &atten, 24_000)
        .expect("valid pose");
    assert!((right.azimuth_rad - FRAC_PI_2).abs() < 1.0e-4);
    assert!(right.itd_seconds > 0.0);
    assert!(right.stereo_gains[1] > 0.99);
}

#[test]
fn itd_odd_symmetry_and_physical_bounds() {
    assert_eq!(compute_itd_seconds(0.0), 0.0);
    assert!(compute_itd_seconds(PI).abs() < 1.0e-5);
    assert!(compute_itd_seconds(-PI).abs() < 1.0e-5);

    for deg in -180..=180 {
        let rad = (deg as f32).to_radians();
        let pos = compute_itd_seconds(rad);
        let neg = compute_itd_seconds(-rad);
        assert!((pos + neg).abs() < 1.0e-6, "deg={deg}");
        assert!(pos.is_finite());
        assert!(pos.abs() <= MAX_ITD_SECONDS);
    }
    assert!(compute_itd_seconds(-FRAC_PI_2) < -0.000_5);
    assert!(compute_itd_seconds(FRAC_PI_2) > 0.000_5);
}

#[test]
fn attenuation_is_monotonic_clamped_and_nan_safe() {
    let model = AttenuationModel {
        min_distance_m: 1.5,
        max_distance_m: 30.0,
        rolloff: 1.0,
        min_gain: 0.08,
        max_gain: 0.95,
    };
    model.validate().expect("valid attenuation model");

    // Near-field clamp prevents singularity.
    assert!((model.gain_for_distance(0.0) - 0.95).abs() < 1.0e-5);
    assert!((model.gain_for_distance(0.5) - 0.95).abs() < 1.0e-5);

    let mut prev = model.gain_for_distance(0.0);
    for step in 1..=400 {
        let d = step as f32 * 0.1;
        let g = model.gain_for_distance(d);
        assert!(g.is_finite());
        assert!(g <= prev + 1.0e-6, "non-monotonic at d={d}: {g} > {prev}");
        assert!((model.min_gain..=model.max_gain).contains(&g));
        prev = g;
    }

    // Beyond max_distance stays clamped and finite.
    assert!((model.gain_for_distance(1_000.0) - model.gain_for_distance(30.0)).abs() < 1.0e-6);
    assert!(model.gain_for_distance(f32::NAN).is_finite());
    assert!(model.gain_for_distance(f32::INFINITY).is_finite());
    assert!(model.gain_for_distance(-5.0).is_finite());

    // Air absorption is also monotonic and bounded.
    assert!((compute_air_absorption_gain(0.0, 40.0) - 1.0).abs() < 1.0e-5);
    assert!(compute_air_absorption_gain(20.0, 40.0) < compute_air_absorption_gain(5.0, 40.0));
    assert!(compute_air_absorption_gain(f32::NAN, 40.0).is_finite());
}

#[test]
fn doppler_free_stage3d_stability_ignores_velocity() {
    let listener = ListenerPose::default();
    let atten = AttenuationModel::default();
    let pos = Vec3::new(-3.0, 1.6, -4.0);

    let static_res =
        compute_spatial_pan_doppler_free(&listener, pos, Vec3::ZERO, &atten, 24_000).unwrap();
    let fast_res = compute_spatial_pan_doppler_free(
        &listener,
        pos,
        Vec3::new(300.0, -50.0, 290.0),
        &atten,
        24_000,
    )
    .unwrap();

    assert_eq!(static_res.doppler_shift_ratio, 1.0);
    assert_eq!(fast_res.doppler_shift_ratio, 1.0);
    assert_eq!(static_res, fast_res);
}

#[test]
fn non_diegetic_narrator_and_stage_zone_helpers() {
    let nd = compute_spatial_pan_non_diegetic();
    assert_eq!(nd.distance_m, 0.0);
    assert_eq!(nd.attenuation_gain, 1.0);
    assert_eq!(nd.itd_seconds, 0.0);
    assert_eq!(nd.doppler_shift_ratio, 1.0);
    assert!((nd.surround_gains[2] - 1.0).abs() < 1.0e-5);

    assert_eq!(stage_zone_position(StageZone::OffstageNarrator), Vec3::ZERO);
    assert!(stage_zone_position(StageZone::StageLeft).x < 0.0);
    assert!(stage_zone_position(StageZone::StageRight).x > 0.0);
    assert!(stage_zone_position(StageZone::Upstage).z < stage_zone_position(StageZone::Center).z);
    assert_eq!(
        stage_zone_position_with_pan(StageZone::OffstageNarrator, 0.9),
        Vec3::ZERO
    );
    assert!(
        stage_zone_position_with_pan(StageZone::Center, -0.8).x
            < stage_zone_position_with_pan(StageZone::Center, 0.8).x
    );
}

#[test]
fn stage3d_beat_converts_to_spatial_actor_cue() {
    let beat = BeatEntry {
        audio_cue_id: "beat-42".to_owned(),
        chapter_id: "ch-01".to_owned(),
        scene_id: "sc-01".to_owned(),
        speaker: "stelle".to_owned(),
        is_frame_narrator: false,
        kind: BeatKind::Dialogue,
        stage_zone: StageZone::StageLeft,
        stereo_pan: -0.6,
        camera_shot: CameraShot::MediumTwoShot,
        lighting_mood: "cool_amber".to_owned(),
        mood: Mood::Suspicion,
        intensity: 3,
        pace: Pace::Normal,
        pause_ms: 150,
        nv_tags: vec!["sigh".to_owned()],
        facial_expression: "neutral".to_owned(),
        blendshape_hint: BTreeMap::new(),
        vocal_fx: VocalFx::None,
        text: "Something hums beneath the floor.".to_owned(),
        omnivoice_performance_text: None,
        qwen_performance_text: None,
        qwen_instruct: None,
    };
    let cue = SpatialActorCue::from_stage3d_beat(&beat, 400, 600, 220.0);
    assert_eq!(cue.cue_id, "beat-42");
    assert_eq!(cue.speaker_id, "stelle");
    assert!(!cue.non_diegetic);
    assert!(cue.position.x < 0.0);
    assert_eq!(cue.bus, SpatialCueBus::Voice);
}

#[test]
fn validation_rejects_invalid_listener_source_and_attenuation() {
    let atten = AttenuationModel::default();
    let bad_listener = ListenerPose {
        position: Vec3::ZERO,
        forward: Vec3::new(0.0, 1.0, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0), // collinear
    };
    assert!(matches!(
        compute_spatial_pan(&bad_listener, Vec3::new(0.0, 0.0, -2.0), &atten, 24_000),
        Err(SpatialAudioError::InvalidListener { .. })
    ));

    let zero_forward = ListenerPose {
        forward: Vec3::ZERO,
        ..ListenerPose::default()
    };
    assert!(matches!(
        compute_spatial_pan(&zero_forward, Vec3::new(0.0, 0.0, -2.0), &atten, 24_000),
        Err(SpatialAudioError::InvalidListener { .. })
    ));

    let nan_source = Vec3::new(f32::NAN, 0.0, -2.0);
    assert!(matches!(
        compute_spatial_pan(&ListenerPose::default(), nan_source, &atten, 24_000),
        Err(SpatialAudioError::InvalidSourcePosition { .. })
    ));

    let bad_atten = AttenuationModel {
        min_distance_m: 0.01,
        ..AttenuationModel::default()
    };
    assert!(matches!(
        compute_spatial_pan(
            &ListenerPose::default(),
            Vec3::new(0.0, 0.0, -2.0),
            &bad_atten,
            24_000
        ),
        Err(SpatialAudioError::InvalidAttenuationConfig { .. })
    ));

    assert!(matches!(
        compute_spatial_pan(
            &ListenerPose::default(),
            Vec3::new(0.0, 0.0, -2.0),
            &atten,
            0
        ),
        Err(SpatialAudioError::InvalidSpeakerLayout { .. })
    ));
}

#[test]
fn peak_limiter_prevents_clipping_and_sanitizes_non_finite() {
    for &raw in &[-10.0_f32, -2.5, -1.0, -0.5, 0.0, 0.5, 1.0, 2.5, 10.0] {
        let (limited, _) = peak_limit(raw, DEFAULT_LIMITER_CEILING);
        assert!(limited.is_finite());
        assert!(limited.abs() <= DEFAULT_LIMITER_CEILING);
    }
    let (quiet, engaged_q) = peak_limit(0.25, DEFAULT_LIMITER_CEILING);
    assert_eq!(quiet, 0.25);
    assert!(!engaged_q);

    let (loud, engaged_l) = peak_limit(3.0, DEFAULT_LIMITER_CEILING);
    assert!(engaged_l);
    assert!(loud < DEFAULT_LIMITER_CEILING && loud > 0.72);

    let (nan_out, nan_eng) = peak_limit(f32::NAN, DEFAULT_LIMITER_CEILING);
    assert_eq!(nan_out, 0.0);
    assert!(nan_eng);

    let (inf_out, inf_eng) = peak_limit(f32::NEG_INFINITY, DEFAULT_LIMITER_CEILING);
    assert_eq!(inf_out, 0.0);
    assert!(inf_eng);
}

#[test]
fn phase_transition_crossfade_and_voice_ducking_in_full_mix() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let config =
        SpatialMixerConfig::showcase_default(bundle.world_album, DistributionProfile::Commercial);
    let mix = render_spatial_mix(&bundle, "doomsday_beast", &config).expect("render mix");

    // Equal-power crossfade sum remains ~1.0.
    assert!(mix.metrics.crossfade_power_min >= 0.999);
    assert!(mix.metrics.crossfade_power_max <= 1.001);

    // Phase 1 -> Phase 2 cue events emitted cleanly.
    assert!(mix.music_events.len() >= 2);
    assert!(matches!(
        &mix.music_events[0],
        ef_audio_director::MusicCueEvent::StartTrack {
            state: MusicState::BossPhaseOne,
            ..
        }
    ));
    assert!(mix.music_events.iter().any(|ev| matches!(
        ev,
        ef_audio_director::MusicCueEvent::BeatSyncedCrossfade {
            from: MusicState::BossPhaseOne,
            to: MusicState::BossPhaseTwoTransition,
            ..
        }
    )));

    // Voice ducking reaches -6.0 dB and recovers to 1.0.
    let expected_duck = db_to_linear(DEFAULT_DUCK_ATTENUATION_DB);
    assert!((mix.metrics.ducking_gain_min - expected_duck).abs() < 0.015);
    assert!((mix.metrics.ducking_gain_max - 1.0).abs() < 0.005);
    assert!((mix.metrics.ducking_db_min - DEFAULT_DUCK_ATTENUATION_DB).abs() < 0.1);

    // Valid WAV header and zero clipping / NaN.
    let hdr = parse_and_verify_wav_header(&mix.stereo_wav_bytes).expect("valid wav");
    assert_eq!(hdr.audio_format, 1);
    assert_eq!(hdr.channels, DEFAULT_CHANNELS);
    assert_eq!(hdr.bits_per_sample, DEFAULT_BITS_PER_SAMPLE);
    assert_eq!(hdr.sample_rate_hz, DEFAULT_SAMPLE_RATE_HZ);
    assert_eq!(mix.metrics.stereo_clipped_samples, 0);
    assert_eq!(mix.metrics.surround_clipped_samples, 0);
    assert_eq!(mix.metrics.nan_or_inf_samples, 0);
    assert_eq!(mix.metrics.doppler_max_deviation, 0.0);
    assert_eq!(mix.metrics.layout, SpeakerLayout::Surround51);
    assert_eq!(mix.metrics.channel_count, 6);
}

#[test]
fn extreme_bus_gain_never_clips_stereo_or_surround() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let mut config =
        SpatialMixerConfig::showcase_default(bundle.world_album, DistributionProfile::Commercial);
    for cue in &mut config.actor_cues {
        cue.gain = 6.0; // overdrive input hard into soft-knee limiter
    }
    let mix = render_spatial_mix(&bundle, "doomsday_beast", &config).expect("render mix");
    assert!(mix.metrics.limiter_engaged_samples > 0);
    assert_eq!(mix.metrics.stereo_clipped_samples, 0);
    assert_eq!(mix.metrics.surround_clipped_samples, 0);
    assert_eq!(mix.metrics.nan_or_inf_samples, 0);
    assert!(mix.metrics.stereo_peak_amplitude <= config.limiter_ceiling);
    assert!(mix.metrics.surround_peak_amplitude <= config.limiter_ceiling);
}

#[test]
fn commercial_gate_substitutes_backed_clones_with_aha_narrator() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let config =
        SpatialMixerConfig::showcase_default(WorldAlbum::Hss, DistributionProfile::Commercial);
    let mix = render_spatial_mix(&bundle, "doomsday_beast", &config).expect("commercial render");

    assert!(mix.commercial_gate_report.passed);
    assert_eq!(mix.fallback_count, 3);
    for res in &mix.voice_resolutions {
        if res.non_commercial_only {
            assert!(res.fallback_applied);
            assert_eq!(res.resolved_profile_id, CANONICAL_NARRATOR_FALLBACK_ID);
            assert!(res.offline_asset_path.is_none());
        }
    }
}

#[test]
fn commercial_gate_fails_closed_on_unbacked_cloned_voice() {
    let mut bundle = HsrAudioManifestBundle::embedded_default();
    let stelle = bundle.cast.get_mut("stelle").expect("stelle in bundle");
    stelle.design_prompt = String::new();
    stelle.fallback_voice_id = String::new();

    let config =
        SpatialMixerConfig::showcase_default(bundle.world_album, DistributionProfile::Commercial);
    let err = render_spatial_mix(&bundle, "doomsday_beast", &config)
        .expect_err("must fail closed under Commercial");
    assert!(matches!(
        err,
        SpatialAudioError::CommercialGateBlocked { blocked_count, .. } if blocked_count >= 1
    ));
}

#[test]
fn non_commercial_profile_allows_cloned_voices_without_fallback() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let config = SpatialMixerConfig::showcase_default(
        bundle.world_album,
        DistributionProfile::NonCommercial,
    );
    let mix = render_spatial_mix(&bundle, "doomsday_beast", &config).expect("nc render");

    assert!(mix.commercial_gate_report.passed);
    assert_eq!(mix.fallback_count, 0);
    assert!(mix.commercial_gate_report.attribution_required_count >= 3);
}

#[test]
fn spatial_rms_tracks_left_vs_right_actor_placement() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let mut left_cfg =
        SpatialMixerConfig::showcase_default(bundle.world_album, DistributionProfile::Commercial);
    left_cfg.total_duration_ms = 600;
    left_cfg.phase_transition_ms = 300;
    left_cfg.crossfade_duration_ms = 100;
    left_cfg.music_p1_position = Vec3::new(0.0, 0.0, -3.0);
    left_cfg.music_p2_position = Vec3::new(0.0, 0.0, -3.0);
    left_cfg.actor_cues = vec![SpatialActorCue {
        cue_id: "solo-left".to_owned(),
        speaker_id: "stelle".to_owned(),
        stage_zone: StageZone::StageLeft,
        position: Vec3::new(-4.0, 1.6, -1.0),
        end_position: None,
        non_diegetic: false,
        start_ms: 0,
        duration_ms: 600,
        fundamental_hz: 240.0,
        bus: SpatialCueBus::Voice,
        gain: 0.7,
    }];
    let left_mix = render_spatial_mix(&bundle, "doomsday_beast", &left_cfg).expect("left mix");
    assert!(left_mix.metrics.left_channel_rms > left_mix.metrics.right_channel_rms * 1.2);
    assert!(left_mix.metrics.surround_channel_rms[0] > left_mix.metrics.surround_channel_rms[1]);

    let mut right_cfg = left_cfg.clone();
    right_cfg.actor_cues[0].cue_id = "solo-right".to_owned();
    right_cfg.actor_cues[0].stage_zone = StageZone::StageRight;
    right_cfg.actor_cues[0].position = Vec3::new(4.0, 1.6, -1.0);
    let right_mix = render_spatial_mix(&bundle, "doomsday_beast", &right_cfg).expect("right mix");
    assert!(right_mix.metrics.right_channel_rms > right_mix.metrics.left_channel_rms * 1.2);
    assert!(right_mix.metrics.surround_channel_rms[1] > right_mix.metrics.surround_channel_rms[0]);
}

#[test]
fn missing_voice_speaker_returns_error() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let mut config =
        SpatialMixerConfig::showcase_default(bundle.world_album, DistributionProfile::Commercial);
    config.actor_cues = vec![SpatialActorCue {
        cue_id: "ghost-vo".to_owned(),
        speaker_id: "unknown_character".to_owned(),
        stage_zone: StageZone::Center,
        position: stage_zone_position(StageZone::Center),
        end_position: None,
        non_diegetic: false,
        start_ms: 0,
        duration_ms: 200,
        fundamental_hz: 200.0,
        bus: SpatialCueBus::Voice,
        gain: 0.3,
    }];
    let err = render_spatial_mix(&bundle, "doomsday_beast", &config)
        .expect_err("unknown voice speaker must fail");
    assert!(matches!(err, SpatialAudioError::VoiceBridge(_)));
}

#[test]
fn invalid_mixer_config_is_rejected() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let mut config =
        SpatialMixerConfig::showcase_default(bundle.world_album, DistributionProfile::Commercial);
    config.limiter_ceiling = 1.2;
    assert!(matches!(
        render_spatial_mix(&bundle, "doomsday_beast", &config),
        Err(SpatialAudioError::InvalidMixerConfig { .. })
    ));

    let mut config2 =
        SpatialMixerConfig::showcase_default(bundle.world_album, DistributionProfile::Commercial);
    config2.phase_transition_ms = config2.total_duration_ms;
    assert!(matches!(
        render_spatial_mix(&bundle, "doomsday_beast", &config2),
        Err(SpatialAudioError::InvalidMixerConfig { .. })
    ));
}

#[test]
fn deterministic_checksums_and_digest_across_runs() {
    let r1 = run_spatial_audio_director_showcase();
    let r2 = run_spatial_audio_director_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.stereo_wav_fnv1a_checksum, r2.stereo_wav_fnv1a_checksum);
    assert_eq!(r1.surround_fnv1a_checksum, r2.surround_fnv1a_checksum);
    assert_eq!(r1.spatial_digest, r2.spatial_digest);
    assert!(r1.all_invariants_passed);
    assert_eq!(r1.invariant_checks.len(), 7);
}

#[test]
fn showcase_json_roundtrips_cleanly() {
    let json = run_spatial_audio_director_showcase_json();
    let parsed: SpatialAudioDirectorReport =
        serde_json::from_str(&json).expect("valid showcase JSON");
    assert!(parsed.all_invariants_passed);
    assert_eq!(parsed.boss_id, "doomsday_beast");
    assert_eq!(parsed.fallback_count, 3);
    assert_eq!(parsed.metrics.stereo_clipped_samples, 0);
    assert_eq!(parsed.metrics.surround_clipped_samples, 0);
    assert_eq!(parsed.metrics.nan_or_inf_samples, 0);
    assert_eq!(parsed.metrics.doppler_max_deviation, 0.0);

    let bundle = HsrAudioManifestBundle::embedded_default();
    let cfg =
        SpatialMixerConfig::showcase_default(WorldAlbum::Hss, DistributionProfile::Commercial);
    let direct = build_spatial_audio_report(&bundle, "doomsday_beast", &cfg).expect("report");
    assert_eq!(parsed.spatial_digest, direct.spatial_digest);
}

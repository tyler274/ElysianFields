#![forbid(unsafe_code)]

use ef_audio_playback_bridge::{
    SPEED_OF_SOUND_MPS, SpatialCueRequest, SpatialGameplayCue, parse_and_verify_wav_header,
    spatial_distance_lowpass_hz, spatial_propagation_delay_s, synthesize_spatial_gameplay_cue,
};

#[test]
fn spatial_gameplay_cues_synthesize_valid_wav_with_panning_and_peak_limit() {
    let cues = [
        SpatialGameplayCue::CardPlay,
        SpatialGameplayCue::ManaTap,
        SpatialGameplayCue::CombatAttack,
        SpatialGameplayCue::CombatBlock,
        SpatialGameplayCue::SpellStackResolve,
        SpatialGameplayCue::LightningThunder {
            distance_meters: 343.0,
        },
    ];

    for cue in cues {
        let req_r = SpatialCueRequest::new(cue, [8.0, 0.0, -2.0]);
        let res_a = synthesize_spatial_gameplay_cue(&req_r).expect("synthesize right");
        let res_b = synthesize_spatial_gameplay_cue(&req_r).expect("synthesize repeat");
        assert_eq!(res_a.digest_fnv1a64, res_b.digest_fnv1a64);
        assert!(res_a.peak_abs.is_finite() && res_a.peak_abs <= 1.0);
        assert!(
            res_a
                .pcm_samples
                .iter()
                .all(|pair| pair[0].is_finite() && pair[1].is_finite())
        );
        let header = parse_and_verify_wav_header(&res_a.wav_bytes).expect("valid wav header");
        assert_eq!(header.sample_rate_hz, res_a.sample_rate_hz);
        assert_eq!(header.channels, 2);

        // Source on right (+X): right ear leads (0 ITD), left ear delayed (> 0 ITD).
        assert_eq!(res_a.itd_right_samples, 0.0);
        assert!(res_a.itd_left_samples > 0.0);
        assert!(res_a.gain_right >= res_a.gain_left);
    }
}

#[test]
fn thunder_delay_matches_343_mps_and_distance_lpf_rolls_off_monotonically() {
    for dist in [1.0_f32, 343.0, 1_029.0, 3_430.0] {
        let expected_s = dist / SPEED_OF_SOUND_MPS;
        let delay = spatial_propagation_delay_s(dist);
        assert!((delay - expected_s).abs() < 1.0e-5);

        let req = SpatialCueRequest::new(
            SpatialGameplayCue::LightningThunder {
                distance_meters: dist,
            },
            [dist, 50.0, 0.0],
        );
        let res = synthesize_spatial_gameplay_cue(&req).expect("thunder synthesis");
        assert!((res.propagation_delay_s - expected_s).abs() < 1.0e-5);
        assert!(res.peak_abs <= 1.0);
    }

    let lpf_near = spatial_distance_lowpass_hz(2.0);
    let lpf_mid = spatial_distance_lowpass_hz(50.0);
    let lpf_far = spatial_distance_lowpass_hz(2_000.0);
    assert!(lpf_near > lpf_mid && lpf_mid > lpf_far);
    assert!(lpf_far >= 250.0);
}

#[test]
fn extreme_non_finite_positions_and_distances_stay_finite_and_bounded() {
    for val in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0e25, f32::MAX] {
        let req = SpatialCueRequest {
            cue: SpatialGameplayCue::LightningThunder {
                distance_meters: val,
            },
            source_pos: [val, -val, val],
            listener_pos: [0.0, f32::NAN, 0.0],
            listener_forward: [val, 0.0, 0.0],
            sample_rate_hz: 24_000,
            reduced_motion: true,
            seed: 99,
        };
        let res = synthesize_spatial_gameplay_cue(&req).expect("extreme thunder ok");
        assert!(res.distance_meters.is_finite());
        assert!(res.propagation_delay_s.is_finite());
        assert!(res.lowpass_cutoff_hz.is_finite());
        assert!(res.gain_left.is_finite() && res.gain_right.is_finite());
        assert!(res.peak_abs.is_finite() && res.peak_abs <= 1.0);
        assert!(parse_and_verify_wav_header(&res.wav_bytes).is_ok());

        let card_req = SpatialCueRequest {
            cue: SpatialGameplayCue::SpellStackResolve,
            ..req
        };
        let card_res = synthesize_spatial_gameplay_cue(&card_req).expect("extreme spell ok");
        assert!(card_res.peak_abs.is_finite() && card_res.peak_abs <= 1.0);
        assert!(
            card_res
                .pcm_samples
                .iter()
                .all(|pair| pair[0].is_finite() && pair[1].is_finite())
        );
    }
}

//! G143.24 QA suite for `ef-spatial-audio-director`:
//! - Equal-power stereo/VBAP 5.1 gain & attenuation NaN/Inf resilience
//! - Commercial narrator fallback preservation in `run_spatial_audio_director_showcase`
//! - Speed-of-sound thunder delay exactness and overflow-safe clamping
//! - Deterministic `SpatialAudioDirectorReport` parity

#![forbid(unsafe_code)]

use ef_spatial_audio_director::{
    AttenuationModel, CANONICAL_NARRATOR_FALLBACK_ID, MAX_LIGHTNING_DISTANCE_M,
    MAX_THUNDER_DELAY_MS, SpatialAudioBoundsError, compute_air_absorption_gain,
    compute_itd_seconds, compute_stereo_gains, compute_vbap_51_gains, peak_limit,
    run_spatial_audio_director_showcase, thunder_delay_ms_checked, thunder_delay_ms_clamped,
};

#[test]
fn non_finite_inputs_sanitize_cleanly_across_pan_attenuation_and_limiter() {
    let att = AttenuationModel::default();
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let [l, r] = compute_stereo_gains(bad);
        assert!(l.is_finite() && (0.0..=1.0).contains(&l));
        assert!(r.is_finite() && (0.0..=1.0).contains(&r));

        let g51 = compute_vbap_51_gains(bad);
        assert!(g51.iter().all(|g| g.is_finite() && (0.0..=1.0).contains(g)));

        assert_eq!(compute_itd_seconds(bad), 0.0);
        let g = att.gain_for_distance(bad);
        assert!(g.is_finite() && (att.min_gain..=att.max_gain).contains(&g));
        let air = compute_air_absorption_gain(bad, att.max_distance_m);
        assert!(air.is_finite() && (0.55..=1.0).contains(&air));
        assert_eq!(peak_limit(bad, 0.98), (0.0, true));
    }
}

#[test]
fn thunder_delay_matches_343_mps_and_saturates_at_ceiling() {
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
fn spatial_director_showcase_preserves_narrator_uuid_and_determinism() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    let rep_a = run_spatial_audio_director_showcase();
    let rep_b = run_spatial_audio_director_showcase();
    assert_eq!(rep_a, rep_b);
    assert!(rep_a.all_invariants_passed);
    assert!(rep_a.commercial_gate_report.passed);
    assert!(rep_a.fallback_count >= 1);
    assert_eq!(rep_a.metrics.nan_or_inf_samples, 0);
    assert_eq!(rep_a.metrics.stereo_clipped_samples, 0);
    assert_eq!(rep_a.metrics.surround_clipped_samples, 0);
}

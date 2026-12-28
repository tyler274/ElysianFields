#![forbid(unsafe_code)]
//! G146 raytraced acoustic propagation delay (`343 m/s`), Doppler/muffle
//! NaN/Inf safety, and headphone ITD/energy clamping E2E suite for
//! `bevy-raytraced-audio`.

use bevy_raytraced_audio::{
    MAX_HEADPHONE_ITD_US, MAX_MUFFLE_CUTOFF_HZ, MIN_MUFFLE_CUTOFF_HZ, SPEED_OF_SOUND_MPS, Vec3,
    compute_acoustic_energy_split_pure, compute_clamped_itd_us_pure, compute_doppler_ratio,
    compute_muffle_cutoff_from_loss, compute_propagation_delay_s, is_acoustic_energy_conserved_bps,
};

#[test]
fn g146_propagation_delay_doppler_and_muffle_are_physical_and_finite() {
    assert_eq!(SPEED_OF_SOUND_MPS, 343.0);
    let d1 = compute_propagation_delay_s(343.0);
    let d2 = compute_propagation_delay_s(1_029.0);
    let d3 = compute_propagation_delay_s(3_430.0);
    assert!((d1 - 1.0).abs() < 1e-4);
    assert!((d2 - 3.0).abs() < 1e-4);
    assert!((d3 - 10.0).abs() < 1e-4);
    assert!(d1 < d2 && d2 < d3);

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -500.0] {
        let delay = compute_propagation_delay_s(bad);
        assert!(delay.is_finite() && delay >= 0.0);
    }

    let doppler = compute_doppler_ratio(
        Vec3::new(f32::NAN, 0.0, 10.0),
        Vec3::new(0.0, 0.0, -10_000.0),
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, f32::INFINITY),
    );
    assert!(doppler.is_finite() && (0.5..=2.0).contains(&doppler));

    let open = compute_muffle_cutoff_from_loss(0.0);
    let shut = compute_muffle_cutoff_from_loss(1.0);
    assert!(open >= shut);
    assert!(shut >= MIN_MUFFLE_CUTOFF_HZ && open <= MAX_MUFFLE_CUTOFF_HZ);
    let nan_cut = compute_muffle_cutoff_from_loss(f32::NAN);
    assert!(
        nan_cut.is_finite() && (MIN_MUFFLE_CUTOFF_HZ..=MAX_MUFFLE_CUTOFF_HZ).contains(&nan_cut)
    );
}

#[test]
fn g146_headphone_itd_clamps_and_room_energy_conserves_bps() {
    let itd_zero = compute_clamped_itd_us_pure(0);
    let itd_max = compute_clamped_itd_us_pure(180_000);
    assert_eq!(itd_zero, 0);
    assert_eq!(itd_max, MAX_HEADPHONE_ITD_US);

    assert!(is_acoustic_energy_conserved_bps(3_000, 4_000));
    assert!(!is_acoustic_energy_conserved_bps(6_000, 5_000));

    let split =
        compute_acoustic_energy_split_pure(10_000, 3_000, 4_000).expect("conserved energy split");
    assert_eq!(
        split.reflected_units + split.absorbed_units + split.transmitted_units,
        split.incident_units
    );
    assert!(compute_acoustic_energy_split_pure(10_000, 6_000, 5_000).is_none());
}

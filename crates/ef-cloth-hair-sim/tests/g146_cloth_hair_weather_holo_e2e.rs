#![forbid(unsafe_code)]
//! G146 120 Hz hosiery/IPC barrier stability and denier/skindentation clamping
//! E2E suite for `ef-cloth-hair-sim`.

use ef_cloth_hair_sim::{
    DENIER_MAX, DENIER_MIN, GARTER_MAX_STRAIN_BPS, GARTER_MAX_STRETCH_BPS, HOSIERY_BPS_MAX,
    HosieryOpticalParams, HosieryPreset, IPC_MAX_DHAT_UM, IPC_MIN_DHAT_UM, clamp_denier,
    clamp_garter_strain_bps, clamp_garter_stretch_bps, clamp_ipc_dhat_um,
    evaluate_denier_base_opacity_bps, evaluate_hosiery_transmittance,
};

#[test]
fn g146_hosiery_ipc_and_transmittance_stay_bounded_and_finite() {
    assert_eq!(clamp_denier(0), DENIER_MIN);
    assert_eq!(clamp_denier(u16::MAX), DENIER_MAX);
    assert_eq!(clamp_garter_strain_bps(u32::MAX), GARTER_MAX_STRAIN_BPS);
    assert_eq!(clamp_garter_stretch_bps(u32::MAX), GARTER_MAX_STRETCH_BPS);
    assert_eq!(clamp_ipc_dhat_um(0), IPC_MIN_DHAT_UM);
    assert_eq!(clamp_ipc_dhat_um(u32::MAX), IPC_MAX_DHAT_UM);

    let o_sheer = evaluate_denier_base_opacity_bps(DENIER_MIN);
    let o_opaque = evaluate_denier_base_opacity_bps(DENIER_MAX);
    assert!(o_sheer <= o_opaque && o_opaque <= HOSIERY_BPS_MAX);

    let extreme = HosieryOpticalParams {
        denier: f32::NAN,
        rest_thickness: f32::INFINITY,
        extinction_sigma: f32::NEG_INFINITY,
        ..HosieryPreset::Denier15SheerSilk.optical_params()
    };
    let sample = evaluate_hosiery_transmittance(f32::NAN, f32::INFINITY, &extreme);
    assert!(sample.transmittance.is_finite() && (0.0..=1.0).contains(&sample.transmittance));
    assert!(sample.opacity.is_finite() && (0.0..=1.0).contains(&sample.opacity));
}

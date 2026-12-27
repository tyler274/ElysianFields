//! Integration tests for IPC barrier thickness bounds, garter-strap seam clamps,
//! and monotonic `10..=120` denier opacity curves.

use ef_cloth_hair_sim::{
    DENIER_MAX, DENIER_MIN, GARTER_MAX_EDGE_BULGE_UM, GARTER_MAX_SKINDENT_UM,
    GARTER_MAX_STRAIN_BPS, GARTER_MAX_STRETCH_BPS, HOSIERY_BPS_MAX, HOSIERY_IPC_KANI_HARNESS_COUNT,
    IPC_MAX_BARRIER_ENERGY_BPS, IPC_MAX_DHAT_UM, IPC_MAX_OFFSET_UM, IPC_MIN_DHAT_UM,
    IpcBarrierError, IpcBarrierParams, IpcClearanceState, clamp_denier,
    compute_ipc_barrier_energy_bps, evaluate_denier_base_opacity_bps,
    evaluate_denier_opacity_with_grazing_bps, evaluate_garter_seam, evaluate_ipc_clearance,
    validate_ipc_barrier_params,
};

#[test]
fn ipc_barrier_validates_bounds_and_decreases_monotonically() {
    assert_eq!(HOSIERY_IPC_KANI_HARNESS_COUNT, 2);

    let ok = IpcBarrierParams {
        d_hat_um: 500,
        thickness_offset_um: 100,
    };
    assert_eq!(validate_ipc_barrier_params(ok), Ok(()));
    assert!(matches!(
        validate_ipc_barrier_params(IpcBarrierParams {
            d_hat_um: IPC_MIN_DHAT_UM - 1,
            thickness_offset_um: 0,
        }),
        Err(IpcBarrierError::InvalidDhat { .. })
    ));
    assert!(matches!(
        validate_ipc_barrier_params(IpcBarrierParams {
            d_hat_um: IPC_MAX_DHAT_UM + 1,
            thickness_offset_um: 0,
        }),
        Err(IpcBarrierError::InvalidDhat { .. })
    ));
    assert!(matches!(
        validate_ipc_barrier_params(IpcBarrierParams {
            d_hat_um: 500,
            thickness_offset_um: IPC_MAX_OFFSET_UM + 1,
        }),
        Err(IpcBarrierError::InvalidOffset { .. })
    ));

    assert_eq!(
        evaluate_ipc_clearance(100, ok),
        IpcClearanceState::ContactBlocked
    );
    assert_eq!(
        evaluate_ipc_clearance(300, ok),
        IpcClearanceState::WithinBarrierActive
    );
    assert_eq!(
        evaluate_ipc_clearance(600, ok),
        IpcClearanceState::SafeClear
    );

    let e_pen = compute_ipc_barrier_energy_bps(50, ok);
    let e_near = compute_ipc_barrier_energy_bps(150, ok);
    let e_mid = compute_ipc_barrier_energy_bps(350, ok);
    let e_far = compute_ipc_barrier_energy_bps(700, ok);
    assert_eq!(e_pen, IPC_MAX_BARRIER_ENERGY_BPS);
    assert!(e_pen >= e_near && e_near >= e_mid && e_mid >= e_far);
    assert_eq!(e_far, 0);
}

#[test]
fn garter_seam_clamps_extreme_tension_stretch_and_skindentation() {
    let max_eval = evaluate_garter_seam(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(max_eval.clamped_strain_bps, GARTER_MAX_STRAIN_BPS);
    assert_eq!(max_eval.clamped_stretch_bps, GARTER_MAX_STRETCH_BPS);
    assert_eq!(max_eval.skindentation_um, GARTER_MAX_SKINDENT_UM);
    assert_eq!(max_eval.edge_bulge_um, GARTER_MAX_EDGE_BULGE_UM);

    let zero_eval = evaluate_garter_seam(0, 0, 5_000);
    assert_eq!(zero_eval.skindentation_um, 0);
    assert_eq!(zero_eval.edge_bulge_um, 0);
}

#[test]
fn denier_curve_is_monotonic_across_10_to_120_and_grazing_angle() {
    assert_eq!(clamp_denier(0), DENIER_MIN);
    assert_eq!(clamp_denier(999), DENIER_MAX);

    let mut prev_base = 0;
    for d in DENIER_MIN..=DENIER_MAX {
        let base = evaluate_denier_base_opacity_bps(d);
        assert!(base >= prev_base);
        assert!(base <= HOSIERY_BPS_MAX);
        prev_base = base;

        let head_on = evaluate_denier_opacity_with_grazing_bps(d, HOSIERY_BPS_MAX);
        let mid_angle = evaluate_denier_opacity_with_grazing_bps(d, 5_000);
        let grazing = evaluate_denier_opacity_with_grazing_bps(d, 0);
        assert_eq!(head_on, base);
        assert!(grazing >= mid_angle && mid_angle >= head_on);
        assert!(grazing <= HOSIERY_BPS_MAX);
    }
}

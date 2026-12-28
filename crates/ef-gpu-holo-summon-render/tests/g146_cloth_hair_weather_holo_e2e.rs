#![forbid(unsafe_code)]
//! G146 holographic summon pass budget, foil bloom layer, opacity blending,
//! and WGSL descriptor bounds E2E suite for `ef-gpu-holo-summon-render` (CPU-only).

use ef_gpu_holo_summon_render::{
    MAX_FOIL_BLOOM_LAYERS, MAX_HOLO_FRAME_BUDGET_US, MIN_FOIL_BLOOM_LAYERS,
    MIN_HOLO_FRAME_BUDGET_US, OPACITY_BPS_SCALE, allocate_holo_pass_budget_pure,
    blend_opacity_bps_pure, clamp_foil_bloom_layers_pure, clamp_holo_frame_budget_us_pure,
    clamp_opacity_bps_pure, validate_capture_dims, validate_scene11_shader,
};

#[test]
fn g146_holo_pass_budget_and_layer_bounds_conserve_and_clamp() {
    assert_eq!(clamp_holo_frame_budget_us_pure(0), MIN_HOLO_FRAME_BUDGET_US);
    assert_eq!(
        clamp_holo_frame_budget_us_pure(u32::MAX),
        MAX_HOLO_FRAME_BUDGET_US
    );
    assert_eq!(clamp_foil_bloom_layers_pure(0), MIN_FOIL_BLOOM_LAYERS);
    assert_eq!(
        clamp_foil_bloom_layers_pure(u16::MAX),
        MAX_FOIL_BLOOM_LAYERS
    );
    assert_eq!(clamp_opacity_bps_pure(u16::MAX), OPACITY_BPS_SCALE);

    let alloc = allocate_holo_pass_budget_pure(1_000, 4_000, 5_000);
    assert!(alloc.allocated_after_us <= alloc.frame_budget_us);
    assert_eq!(alloc.granted_us + alloc.deferred_us, 5_000);

    let blended = blend_opacity_bps_pure(OPACITY_BPS_SCALE, OPACITY_BPS_SCALE);
    assert_eq!(blended, OPACITY_BPS_SCALE);

    assert!(validate_capture_dims(0, 256).is_err());
    assert!(validate_capture_dims(256, 256).is_ok());
    validate_scene11_shader().expect("scene 11 WGSL validates");
}

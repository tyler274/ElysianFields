use ef_gpu_holo_summon_render::{
    DEFAULT_HOLO_FRAME_BUDGET_US, DEFAULT_HOLO_RENDER_SIZE, MAX_FOIL_BLOOM_LAYERS,
    MAX_HOLO_FRAME_BUDGET_US, MAX_HOLO_RENDER_DIM, MIN_FOIL_BLOOM_LAYERS, MIN_HOLO_FRAME_BUDGET_US,
    OPACITY_BPS_SCALE, SCENE11_DEFAULT_SIZE, allocate_holo_pass_budget_pure,
    blend_opacity_bps_pure, clamp_foil_bloom_layers_pure, clamp_holo_frame_budget_us_pure,
    clamp_opacity_bps_pure, push_foil_bloom_layers_pure,
};

#[test]
fn holo_pass_budget_allocation_clamps_and_conserves_time() {
    assert_eq!(DEFAULT_HOLO_RENDER_SIZE, SCENE11_DEFAULT_SIZE);
    const { assert!(DEFAULT_HOLO_RENDER_SIZE <= MAX_HOLO_RENDER_DIM) };
    assert_eq!(clamp_holo_frame_budget_us_pure(0), MIN_HOLO_FRAME_BUDGET_US);
    assert_eq!(
        clamp_holo_frame_budget_us_pure(u32::MAX),
        MAX_HOLO_FRAME_BUDGET_US
    );

    let first = allocate_holo_pass_budget_pure(3_000, DEFAULT_HOLO_FRAME_BUDGET_US, 600);
    assert_eq!(first.allocated_after_us, 3_600);
    assert_eq!(first.granted_us, 600);
    assert_eq!(first.deferred_us, 0);

    let overflow = allocate_holo_pass_budget_pure(
        first.allocated_after_us,
        DEFAULT_HOLO_FRAME_BUDGET_US,
        1_000,
    );
    assert_eq!(overflow.allocated_after_us, DEFAULT_HOLO_FRAME_BUDGET_US);
    assert_eq!(overflow.granted_us, 400);
    assert_eq!(overflow.deferred_us, 600);
    assert_eq!(overflow.granted_us + overflow.deferred_us, 1_000);
}

#[test]
fn foil_bloom_layer_stack_clamps_and_conserves_counts() {
    assert_eq!(clamp_foil_bloom_layers_pure(0), MIN_FOIL_BLOOM_LAYERS);
    assert_eq!(clamp_foil_bloom_layers_pure(999), MAX_FOIL_BLOOM_LAYERS);

    let out = push_foil_bloom_layers_pure(3, 4, 5);
    assert_eq!(out.cap, 4);
    assert_eq!(out.active_after, 4);
    assert_eq!(out.granted, 1);
    assert_eq!(out.rejected, 4);
    assert_eq!(out.granted + out.rejected, 5);
}

#[test]
fn opacity_bps_clamp_and_porter_duff_blend_stay_bounded() {
    assert_eq!(clamp_opacity_bps_pure(20_000), OPACITY_BPS_SCALE);
    assert_eq!(blend_opacity_bps_pure(0, 4_000), 4_000);
    assert_eq!(
        blend_opacity_bps_pure(OPACITY_BPS_SCALE, 2_000),
        OPACITY_BPS_SCALE
    );
    assert_eq!(blend_opacity_bps_pure(5_000, 5_000), 7_500);
    assert_eq!(blend_opacity_bps_pure(30_000, 30_000), OPACITY_BPS_SCALE);
}

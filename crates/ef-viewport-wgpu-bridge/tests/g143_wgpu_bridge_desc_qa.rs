//! G143 QA tests for `ef-viewport-wgpu-bridge` descriptor validation,
//! WebGPU resource gating, and surface/frame-pacing bounds.

#![forbid(unsafe_code)]

use ef_render_viewport_plan::{PlatformRenderTarget, plan_viewport_render_graph};
use ef_viewport_wgpu_bridge::{
    BindGroupEntryDesc, BindGroupLayoutDesc, BindResourceKind, BridgeError, ColorAttachmentDesc,
    MAX_SURFACE_DIM, MAX_TARGET_FPS, MIN_TARGET_FPS, SurfacePacingBoundsError, TextureFormatDesc,
    checked_surface_pixel_count_pure, clamp_surface_size_pure, clamp_target_fps_pure,
    compile_pass_descriptors, frame_budget_us_for_fps_pure, is_frame_within_pacing_budget_pure,
    validate_pass_descriptors, validate_surface_size_pure,
};

#[test]
fn surface_sizing_and_frame_pacing_bounds_enforce_webgpu_caps() {
    assert_eq!(clamp_surface_size_pure(0, u32::MAX), (1, MAX_SURFACE_DIM));
    assert!(matches!(
        validate_surface_size_pure(0, 100),
        Err(SurfacePacingBoundsError::ZeroSurfaceDim { axis: 'W' })
    ));
    assert!(matches!(
        validate_surface_size_pure(100, MAX_SURFACE_DIM + 1),
        Err(SurfacePacingBoundsError::SurfaceDimTooLarge { axis: 'H', .. })
    ));
    assert_eq!(
        checked_surface_pixel_count_pure(MAX_SURFACE_DIM, MAX_SURFACE_DIM),
        Ok((MAX_SURFACE_DIM as u64) * (MAX_SURFACE_DIM as u64))
    );

    assert_eq!(clamp_target_fps_pure(0), MIN_TARGET_FPS);
    assert_eq!(clamp_target_fps_pure(u32::MAX), MAX_TARGET_FPS);
    let b60 = frame_budget_us_for_fps_pure(60);
    let b120 = frame_budget_us_for_fps_pure(120);
    assert!(b60 > b120);
    assert!(is_frame_within_pacing_budget_pure(b60, 60));
    assert!(!is_frame_within_pacing_budget_pure(b60 + 1, 60));
}

#[test]
fn compiled_pass_graphs_validate_cleanly_across_all_platforms() {
    for target in PlatformRenderTarget::ALL {
        let plan = plan_viewport_render_graph(target, 1280, 720, 2);
        let compiled = compile_pass_descriptors(&plan).expect("compile succeeds");
        assert!(!compiled.passes.is_empty());
        assert!(validate_pass_descriptors(target, &compiled.passes).is_ok());
    }
}

#[test]
fn pass_descriptor_validator_rejects_duplicates_bad_formats_and_webgpu_rt() {
    let plan = plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1);
    let mut compiled = compile_pass_descriptors(&plan).expect("compile succeeds");

    // Duplicate pass id rejected.
    let mut dup = compiled.passes.clone();
    dup.push(dup[0].clone());
    assert!(matches!(
        validate_pass_descriptors(PlatformRenderTarget::BrowserWebGpuPbr, &dup),
        Err(BridgeError::DuplicatePassId(_))
    ));

    // Non-finite pass timing rejected.
    let mut bad_time = compiled.passes.clone();
    bad_time[0].estimated_ms = f32::NAN;
    assert!(matches!(
        validate_pass_descriptors(PlatformRenderTarget::BrowserWebGpuPbr, &bad_time),
        Err(BridgeError::InvalidPassTiming { .. })
    ));

    // Depth format inside color attachment rejected.
    let mut bad_fmt = compiled.passes.clone();
    bad_fmt[0].color_attachments.push(ColorAttachmentDesc {
        label: "wrong_fmt".to_string(),
        format: TextureFormatDesc::Depth32Float,
        clear_on_load: true,
        store_result: true,
        width: 64,
        height: 64,
    });
    assert!(matches!(
        validate_pass_descriptors(PlatformRenderTarget::BrowserWebGpuPbr, &bad_fmt),
        Err(BridgeError::IncompatibleAttachmentFormat { .. })
    ));

    // Hardware ray-tracing AccelerationStructure rejected on BrowserWebGpuPbr.
    compiled.passes[0]
        .bind_group_layouts
        .push(BindGroupLayoutDesc {
            group: 99,
            label: "rt_only".to_string(),
            entries: vec![BindGroupEntryDesc {
                binding: 0,
                label: "tlas".to_string(),
                resource_kind: BindResourceKind::AccelerationStructure,
            }],
        });
    assert!(matches!(
        validate_pass_descriptors(PlatformRenderTarget::BrowserWebGpuPbr, &compiled.passes),
        Err(BridgeError::WebGpuIncompatibleResource { .. })
    ));
}

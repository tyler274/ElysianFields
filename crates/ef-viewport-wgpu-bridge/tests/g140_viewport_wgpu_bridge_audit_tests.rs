#![forbid(unsafe_code)]

//! Deep audit regression tests verifying WebGPU surface dimension upper bounds,
//! attachment dimension upper bounds, framed graph digest collision resistance,
//! and finite total pass timing checks.

use ef_render_viewport_plan::{
    PlatformRenderTarget, RenderPassKind, RenderPassNode, plan_viewport_render_graph,
};
use ef_viewport_wgpu_bridge::{
    BridgeError, ColorAttachmentDesc, DepthAttachmentDesc, MAX_SURFACE_DIM, RenderPassDescriptor,
    TextureFormatDesc, compile_pass_descriptors, validate_pass_descriptors,
};

#[test]
fn compile_rejects_dimensions_above_max_surface_dim() {
    let mut plan = plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1);
    plan.width = MAX_SURFACE_DIM + 1;
    assert_eq!(
        compile_pass_descriptors(&plan),
        Err(BridgeError::InvalidDimensions {
            width: MAX_SURFACE_DIM + 1,
            height: 720,
        })
    );

    plan.width = 1280;
    plan.height = u32::MAX;
    assert_eq!(
        compile_pass_descriptors(&plan),
        Err(BridgeError::InvalidDimensions {
            width: 1280,
            height: u32::MAX,
        })
    );
}

#[test]
fn validator_rejects_attachments_above_max_surface_dim() {
    let bad_color = RenderPassDescriptor {
        pass_id: "oversize_color".to_owned(),
        kind: RenderPassKind::GBufferAndCardSlabs,
        label: "Oversize Color".to_owned(),
        color_attachments: vec![ColorAttachmentDesc {
            label: "c0".to_owned(),
            format: TextureFormatDesc::Rgba8UnormSrgb,
            clear_on_load: true,
            store_result: true,
            width: MAX_SURFACE_DIM + 1,
            height: 64,
        }],
        depth_attachment: None,
        bind_group_layouts: Vec::new(),
        dispatch_groups: None,
        estimated_ms: 0.5,
        vram_mb: 4,
    };
    assert_eq!(
        validate_pass_descriptors(PlatformRenderTarget::DesktopHardwareRt, &[bad_color]),
        Err(BridgeError::InvalidAttachmentDimensions {
            pass_id: "oversize_color".to_owned(),
            label: "c0".to_owned(),
            width: MAX_SURFACE_DIM + 1,
            height: 64,
        })
    );

    let bad_depth = RenderPassDescriptor {
        pass_id: "oversize_depth".to_owned(),
        kind: RenderPassKind::GBufferAndCardSlabs,
        label: "Oversize Depth".to_owned(),
        color_attachments: Vec::new(),
        depth_attachment: Some(DepthAttachmentDesc {
            label: "d0".to_owned(),
            format: TextureFormatDesc::Depth32Float,
            clear_on_load: true,
            write_enabled: true,
            width: 64,
            height: MAX_SURFACE_DIM + 1,
        }),
        bind_group_layouts: Vec::new(),
        dispatch_groups: None,
        estimated_ms: 0.5,
        vram_mb: 4,
    };
    assert_eq!(
        validate_pass_descriptors(PlatformRenderTarget::DesktopHardwareRt, &[bad_depth]),
        Err(BridgeError::InvalidAttachmentDimensions {
            pass_id: "oversize_depth".to_owned(),
            label: "d0".to_owned(),
            width: 64,
            height: MAX_SURFACE_DIM + 1,
        })
    );
}

#[test]
fn compile_rejects_total_estimated_ms_overflow_to_infinity() {
    let mut plan = plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 640, 360, 1);
    plan.passes = vec![
        RenderPassNode {
            pass_id: "p1".to_owned(),
            kind: RenderPassKind::ShadowOrBvhBuild,
            estimated_ms: f32::MAX,
            vram_mb: 1,
            depends_on: Vec::new(),
        },
        RenderPassNode {
            pass_id: "p2".to_owned(),
            kind: RenderPassKind::ClothHairAndHosierySim,
            estimated_ms: f32::MAX,
            vram_mb: 1,
            depends_on: vec!["p1".to_owned()],
        },
    ];
    assert!(matches!(
        compile_pass_descriptors(&plan),
        Err(BridgeError::InvalidPassTiming { .. })
    ));
}

#[test]
fn graph_digest_distinguishes_prefix_boundary_shifts() {
    let mut plan_a =
        plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 640, 360, 1);
    plan_a.passes = vec![RenderPassNode {
        pass_id: "ab".to_owned(),
        kind: RenderPassKind::ShadowOrBvhBuild,
        estimated_ms: 1.0,
        vram_mb: 1,
        depends_on: Vec::new(),
    }];

    let mut plan_b = plan_a.clone();
    plan_b.passes[0].pass_id = "a".to_owned();

    let ga = compile_pass_descriptors(&plan_a).expect("plan_a compiles");
    let gb = compile_pass_descriptors(&plan_b).expect("plan_b compiles");
    assert_ne!(ga.graph_digest, gb.graph_digest);
}

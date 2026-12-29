//! Headless-validated render-pass descriptors, bind-group layouts, and
//! 16-byte-aligned stockings/fishnets shader parameter blocks ready for live
//! graphics backend binding.
//!
//! Zero GPU device, surface, or swapchain initialization occurs in this crate.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod descriptors;
pub mod hosiery_uniforms;
pub mod surface_and_frame_pacing_bounds;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    SelectViewportTargetCommand, SetHosieryWeaveCommand, ViewportPassDescriptorResource,
    ViewportWgpuBridgeBevyPlugin, ViewportWgpuSystemSet, extract_pass_format_summary,
    to_bevy_texture_format,
};

use ef_render_viewport_plan::{
    HosieryWeaveKind, ViewportPlanError, plan_all_platform_viewports_showcase,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use descriptors::{
    BindGroupEntryDesc, BindGroupLayoutDesc, BindResourceKind, ColorAttachmentDesc,
    CompiledGpuPassGraph, DepthAttachmentDesc, RenderPassDescriptor, TextureFormatDesc,
    compile_pass_descriptors, validate_pass_descriptors,
};
pub use hosiery_uniforms::{
    HOSIERY_UNIFORM_BLOCK_SIZE, HosieryUniformBlock, build_hosiery_uniform_block, weave_mode_id,
};
pub use surface_and_frame_pacing_bounds::{
    DEFAULT_TARGET_FPS, MAX_SURFACE_DIM, MAX_TARGET_FPS, MICROS_PER_SECOND, MIN_SURFACE_DIM,
    MIN_TARGET_FPS, SurfacePacingBoundsError, VIEWPORT_WGPU_BOUNDS_KANI_HARNESS_COUNT,
    checked_surface_pixel_count_pure, clamp_surface_dim_pure, clamp_surface_size_pure,
    clamp_target_fps_pure, frame_budget_us_for_fps_pure, is_frame_within_pacing_budget_pure,
    validate_surface_size_pure,
};

/// Typed errors emitted by descriptor validation and shader uniform packing.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum BridgeError {
    /// Upstream render-graph DAG or hosiery specification validation failed.
    #[error(transparent)]
    PlanValidation(#[from] ViewportPlanError),
    /// Viewport dimensions were zero.
    #[error("viewport dimensions must be non-zero, got {width}x{height}")]
    InvalidDimensions {
        /// Invalid viewport width.
        width: u32,
        /// Invalid viewport height.
        height: u32,
    },
    /// Two descriptors reused the same `pass_id`.
    #[error("duplicate render pass descriptor id: {0}")]
    DuplicatePassId(String),
    /// A pass declared the same bind-group index more than once.
    #[error("render pass '{pass_id}' declares duplicate bind group {group}")]
    DuplicateBindGroup {
        /// Pass owning the duplicate group.
        pass_id: String,
        /// Duplicated bind-group index.
        group: u32,
    },
    /// A bind group declared the same binding slot more than once.
    #[error("render pass '{pass_id}' group {group} declares duplicate binding {binding}")]
    DuplicateBinding {
        /// Pass owning the duplicate binding.
        pass_id: String,
        /// Bind-group index containing the collision.
        group: u32,
        /// Colliding binding slot index.
        binding: u32,
    },
    /// A required identifier or label was empty or whitespace-only.
    #[error("descriptor label must not be empty: {context}")]
    EmptyLabel {
        /// Field category that failed validation.
        context: &'static str,
    },
    /// A compute dispatch specified a zero dimension in X, Y, or Z.
    #[error("render pass '{pass_id}' has zero dispatch dimension: {dispatch:?}")]
    ZeroDispatchDimension {
        /// Pass declaring the invalid dispatch size.
        pass_id: String,
        /// Invalid `[x, y, z]` dispatch tuple.
        dispatch: [u32; 3],
    },
    /// A color or depth attachment specified zero width or height.
    #[error("render pass '{pass_id}' attachment '{label}' has invalid dimensions {width}x{height}")]
    InvalidAttachmentDimensions {
        /// Pass owning the attachment.
        pass_id: String,
        /// Attachment label.
        label: String,
        /// Invalid width.
        width: u32,
        /// Invalid height.
        height: u32,
    },
    /// A color slot used a depth format or a depth slot used a color format.
    #[error("render pass '{pass_id}' attachment '{label}' uses incompatible format {}", format.label())]
    IncompatibleAttachmentFormat {
        /// Pass owning the attachment.
        pass_id: String,
        /// Attachment label.
        label: String,
        /// Incompatible texture format.
        format: TextureFormatDesc,
    },
    /// Pass timing estimate was negative or non-finite.
    #[error("render pass '{pass_id}' has invalid estimated_ms: {estimated_ms}")]
    InvalidPassTiming {
        /// Pass declaring the invalid timing.
        pass_id: String,
        /// Invalid timing value.
        estimated_ms: f32,
    },
    /// A resource kind unsupported on browser WebGPU targets was bound on that target.
    #[error(
        "render pass '{pass_id}' binding {binding} uses WebGPU-incompatible resource {}",
        resource_kind.label()
    )]
    WebGpuIncompatibleResource {
        /// Pass declaring the incompatible binding.
        pass_id: String,
        /// Binding slot index.
        binding: u32,
        /// Disallowed resource kind.
        resource_kind: BindResourceKind,
    },
    /// Projected screen coverage passed to uniform packing was non-finite or non-positive.
    #[error("distance_coverage_px must be finite and > 0.0, got {0}")]
    InvalidCoveragePx(f32),
    /// A derived hosiery uniform field violated finiteness or packing invariants.
    #[error("invalid hosiery uniform block: {0}")]
    InvalidHosieryUniform(&'static str),
}

/// Consolidated headless descriptor bridge report across all three target platforms
/// and all four canonical hosiery weave families.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WgpuBridgeReport {
    /// Compiled Desktop hardware RT descriptor graph (`1920x1080`, 2 heroes).
    pub desktop: CompiledGpuPassGraph,
    /// Compiled Mobile/handheld hybrid RT descriptor graph (`1280x720`, 2 heroes).
    pub mobile: CompiledGpuPassGraph,
    /// Compiled browser WebGPU PBR descriptor graph (`1280x720`, 1 hero).
    pub webgpu: CompiledGpuPassGraph,
    /// Packed uniform parameter blocks for each canonical [`HosieryWeaveKind`].
    pub hosiery_uniforms: Vec<HosieryUniformBlock>,
    /// Whether the browser descriptor graph passed all WebGPU compatibility gates.
    pub all_webgpu_checks_passed: bool,
    /// Byte size of each packed [`HosieryUniformBlock`].
    pub hosiery_uniform_bytes: usize,
    /// Deterministic FNV-1a 64-bit digest summarizing all compiled graphs and uniform blocks.
    pub report_digest: u64,
}

/// Build the full cross-platform pass descriptor showcase report and hosiery uniform blocks.
#[must_use]
pub fn build_wgpu_pass_descriptors_showcase() -> WgpuBridgeReport {
    let showcase = plan_all_platform_viewports_showcase();

    let desktop = compile_pass_descriptors(&showcase.desktop)
        .expect("desktop showcase viewport plan must compile");
    let mobile = compile_pass_descriptors(&showcase.mobile)
        .expect("mobile showcase viewport plan must compile");
    let webgpu = compile_pass_descriptors(&showcase.webgpu)
        .expect("browser showcase viewport plan must compile");

    let mut hosiery_uniforms = Vec::with_capacity(HosieryWeaveKind::ALL.len());
    for weave in HosieryWeaveKind::ALL {
        let spec = weave.default_spec();
        let block = build_hosiery_uniform_block(&spec, spec.max_screen_coverage_px)
            .expect("default hosiery weave spec must pack cleanly");
        hosiery_uniforms.push(block);
    }

    let all_webgpu_checks_passed = webgpu.webgpu_compatible
        && desktop.execution_order.len() == desktop.passes.len()
        && mobile.execution_order.len() == mobile.passes.len()
        && webgpu.execution_order.len() == webgpu.passes.len();

    let hosiery_uniform_bytes = HOSIERY_UNIFORM_BLOCK_SIZE;
    let report_digest = compute_showcase_digest(
        &[
            desktop.graph_digest,
            mobile.graph_digest,
            webgpu.graph_digest,
        ],
        &hosiery_uniforms,
        all_webgpu_checks_passed,
    );

    WgpuBridgeReport {
        desktop,
        mobile,
        webgpu,
        hosiery_uniforms,
        all_webgpu_checks_passed,
        hosiery_uniform_bytes,
        report_digest,
    }
}

fn compute_showcase_digest(
    graph_digests: &[u64],
    uniforms: &[HosieryUniformBlock],
    all_webgpu_checks_passed: bool,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };

    for &digest in graph_digests {
        mix(&mut hash, &digest.to_le_bytes());
    }
    for block in uniforms {
        mix(&mut hash, &block.as_bytes());
    }
    mix(&mut hash, &[u8::from(all_webgpu_checks_passed)]);
    hash
}

#[cfg(test)]
mod tests {
    use ef_render_viewport_plan::{
        HosieryPassSpec, PlatformRenderTarget, RenderPassKind, RenderPassNode,
        plan_viewport_render_graph,
    };

    use super::*;

    #[test]
    fn showcase_compiles_all_platforms_deterministically() {
        let first = build_wgpu_pass_descriptors_showcase();
        let second = build_wgpu_pass_descriptors_showcase();

        assert_eq!(first, second);
        assert_eq!(first.report_digest, second.report_digest);
        assert_ne!(first.report_digest, 0);
        assert!(first.all_webgpu_checks_passed);
        assert_eq!(first.hosiery_uniform_bytes, 48);
        assert_eq!(first.hosiery_uniforms.len(), HosieryWeaveKind::ALL.len());
    }

    #[test]
    fn desktop_graph_has_ten_passes_and_dedicated_hosiery_pass() {
        let plan =
            plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 2);
        let graph = compile_pass_descriptors(&plan).expect("desktop compile");

        assert_eq!(graph.passes.len(), 10);
        assert_eq!(graph.execution_order.len(), 10);
        assert!(!graph.webgpu_compatible);
        assert!(
            graph
                .passes
                .iter()
                .any(|p| p.kind == RenderPassKind::StockingsFishnetsMicroNormal)
        );
        assert!(
            graph
                .passes
                .iter()
                .any(|p| p.kind == RenderPassKind::NeuralRadianceCache)
        );
    }

    #[test]
    fn mobile_graph_has_eight_passes_and_half_res_path_trace() {
        let plan = plan_viewport_render_graph(PlatformRenderTarget::MobileHybridRt, 1280, 720, 2);
        let graph = compile_pass_descriptors(&plan).expect("mobile compile");

        assert_eq!(graph.passes.len(), 8);
        let pt = graph
            .passes
            .iter()
            .find(|p| p.kind == RenderPassKind::PathTraceAndRestir)
            .expect("mobile path trace pass");
        assert_eq!(pt.dispatch_groups, Some([80, 45, 1]));
    }

    #[test]
    fn webgpu_graph_has_seven_passes_and_zero_acceleration_structures() {
        let plan = plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1);
        let graph = compile_pass_descriptors(&plan).expect("webgpu compile");

        assert_eq!(graph.passes.len(), 7);
        assert!(graph.webgpu_compatible);
        for pass in &graph.passes {
            for layout in &pass.bind_group_layouts {
                for entry in &layout.entries {
                    assert_ne!(entry.resource_kind, BindResourceKind::AccelerationStructure);
                }
            }
        }
    }

    #[test]
    fn compile_respects_topological_order_when_input_is_reversed() {
        let mut plan =
            plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1);
        let expected_graph = compile_pass_descriptors(&plan).expect("baseline compile");
        plan.passes.reverse();
        let reversed_graph = compile_pass_descriptors(&plan).expect("reversed compile");

        assert_eq!(
            expected_graph.execution_order,
            reversed_graph.execution_order
        );
        assert_eq!(expected_graph.graph_digest, reversed_graph.graph_digest);
    }

    #[test]
    fn compile_rejects_zero_viewport_dimensions() {
        let mut plan =
            plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1);
        plan.width = 0;

        let err = compile_pass_descriptors(&plan).expect_err("zero width must fail");
        assert_eq!(
            err,
            BridgeError::InvalidDimensions {
                width: 0,
                height: 720
            }
        );
    }

    #[test]
    fn compile_rejects_cyclic_render_graph() {
        let mut plan =
            plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1);
        plan.passes = vec![
            RenderPassNode {
                pass_id: "a".to_owned(),
                kind: RenderPassKind::ShadowOrBvhBuild,
                estimated_ms: 1.0,
                vram_mb: 8,
                depends_on: vec!["b".to_owned()],
            },
            RenderPassNode {
                pass_id: "b".to_owned(),
                kind: RenderPassKind::ClothHairAndHosierySim,
                estimated_ms: 1.0,
                vram_mb: 8,
                depends_on: vec!["a".to_owned()],
            },
        ];

        let err = compile_pass_descriptors(&plan).expect_err("cycle must fail");
        assert!(matches!(err, BridgeError::PlanValidation(_)));
    }

    #[test]
    fn validator_rejects_duplicate_bindings() {
        let pass = RenderPassDescriptor {
            pass_id: "dup_bind".to_owned(),
            kind: RenderPassKind::ClothHairAndHosierySim,
            label: "Duplicate Bind Test".to_owned(),
            color_attachments: Vec::new(),
            depth_attachment: None,
            bind_group_layouts: vec![BindGroupLayoutDesc {
                group: 0,
                label: "group0".to_owned(),
                entries: vec![
                    BindGroupEntryDesc {
                        binding: 1,
                        label: "first".to_owned(),
                        resource_kind: BindResourceKind::UniformBuffer,
                    },
                    BindGroupEntryDesc {
                        binding: 1,
                        label: "second".to_owned(),
                        resource_kind: BindResourceKind::SampledTexture2d,
                    },
                ],
            }],
            dispatch_groups: Some([1, 1, 1]),
            estimated_ms: 0.5,
            vram_mb: 4,
        };

        let err = validate_pass_descriptors(PlatformRenderTarget::DesktopHardwareRt, &[pass])
            .expect_err("duplicate binding must fail");
        assert_eq!(
            err,
            BridgeError::DuplicateBinding {
                pass_id: "dup_bind".to_owned(),
                group: 0,
                binding: 1,
            }
        );
    }

    #[test]
    fn validator_rejects_duplicate_bind_groups() {
        let pass = RenderPassDescriptor {
            pass_id: "dup_group".to_owned(),
            kind: RenderPassKind::ClothHairAndHosierySim,
            label: "Duplicate Group Test".to_owned(),
            color_attachments: Vec::new(),
            depth_attachment: None,
            bind_group_layouts: vec![
                BindGroupLayoutDesc {
                    group: 2,
                    label: "g2_a".to_owned(),
                    entries: Vec::new(),
                },
                BindGroupLayoutDesc {
                    group: 2,
                    label: "g2_b".to_owned(),
                    entries: Vec::new(),
                },
            ],
            dispatch_groups: Some([2, 2, 1]),
            estimated_ms: 0.5,
            vram_mb: 4,
        };

        let err = validate_pass_descriptors(PlatformRenderTarget::DesktopHardwareRt, &[pass])
            .expect_err("duplicate group must fail");
        assert_eq!(
            err,
            BridgeError::DuplicateBindGroup {
                pass_id: "dup_group".to_owned(),
                group: 2,
            }
        );
    }

    #[test]
    fn validator_rejects_zero_dispatch_dimensions() {
        let pass = RenderPassDescriptor {
            pass_id: "bad_dispatch".to_owned(),
            kind: RenderPassKind::NeuralRadianceCache,
            label: "Bad Dispatch".to_owned(),
            color_attachments: Vec::new(),
            depth_attachment: None,
            bind_group_layouts: Vec::new(),
            dispatch_groups: Some([8, 0, 1]),
            estimated_ms: 1.0,
            vram_mb: 8,
        };

        let err = validate_pass_descriptors(PlatformRenderTarget::DesktopHardwareRt, &[pass])
            .expect_err("zero dispatch y must fail");
        assert_eq!(
            err,
            BridgeError::ZeroDispatchDimension {
                pass_id: "bad_dispatch".to_owned(),
                dispatch: [8, 0, 1],
            }
        );
    }

    #[test]
    fn validator_rejects_acceleration_structure_on_webgpu() {
        let pass = RenderPassDescriptor {
            pass_id: "rt_on_web".to_owned(),
            kind: RenderPassKind::PathTraceAndRestir,
            label: "RT On Browser".to_owned(),
            color_attachments: Vec::new(),
            depth_attachment: None,
            bind_group_layouts: vec![BindGroupLayoutDesc {
                group: 0,
                label: "rt_group".to_owned(),
                entries: vec![BindGroupEntryDesc {
                    binding: 0,
                    label: "tlas".to_owned(),
                    resource_kind: BindResourceKind::AccelerationStructure,
                }],
            }],
            dispatch_groups: Some([4, 4, 1]),
            estimated_ms: 1.0,
            vram_mb: 16,
        };

        let err = validate_pass_descriptors(PlatformRenderTarget::BrowserWebGpuPbr, &[pass])
            .expect_err("acceleration structure must fail on browser target");
        assert_eq!(
            err,
            BridgeError::WebGpuIncompatibleResource {
                pass_id: "rt_on_web".to_owned(),
                binding: 0,
                resource_kind: BindResourceKind::AccelerationStructure,
            }
        );
    }

    #[test]
    fn validator_rejects_mismatched_color_and_depth_formats() {
        let bad_color = RenderPassDescriptor {
            pass_id: "bad_color".to_owned(),
            kind: RenderPassKind::GBufferAndCardSlabs,
            label: "Depth In Color Slot".to_owned(),
            color_attachments: vec![ColorAttachmentDesc {
                label: "color0".to_owned(),
                format: TextureFormatDesc::Depth32Float,
                clear_on_load: true,
                store_result: true,
                width: 64,
                height: 64,
            }],
            depth_attachment: None,
            bind_group_layouts: Vec::new(),
            dispatch_groups: None,
            estimated_ms: 0.5,
            vram_mb: 2,
        };
        assert!(matches!(
            validate_pass_descriptors(PlatformRenderTarget::DesktopHardwareRt, &[bad_color]),
            Err(BridgeError::IncompatibleAttachmentFormat { .. })
        ));

        let bad_depth = RenderPassDescriptor {
            pass_id: "bad_depth".to_owned(),
            kind: RenderPassKind::GBufferAndCardSlabs,
            label: "Color In Depth Slot".to_owned(),
            color_attachments: Vec::new(),
            depth_attachment: Some(DepthAttachmentDesc {
                label: "depth0".to_owned(),
                format: TextureFormatDesc::Rgba16Float,
                clear_on_load: true,
                write_enabled: true,
                width: 64,
                height: 64,
            }),
            bind_group_layouts: Vec::new(),
            dispatch_groups: None,
            estimated_ms: 0.5,
            vram_mb: 2,
        };
        assert!(matches!(
            validate_pass_descriptors(PlatformRenderTarget::DesktopHardwareRt, &[bad_depth]),
            Err(BridgeError::IncompatibleAttachmentFormat { .. })
        ));
    }

    #[test]
    fn hosiery_uniform_block_is_16_byte_aligned_and_roundtrips_bytes() {
        assert_eq!(std::mem::size_of::<HosieryUniformBlock>(), 48);
        assert_eq!(std::mem::size_of::<HosieryUniformBlock>() % 16, 0);

        for weave in HosieryWeaveKind::ALL {
            let spec = weave.default_spec();
            let block =
                build_hosiery_uniform_block(&spec, spec.max_screen_coverage_px).expect("pack");
            let bytes = block.as_bytes();
            assert_eq!(bytes.len(), HOSIERY_UNIFORM_BLOCK_SIZE);
            assert_eq!(block.pad, 0);
            assert_eq!(block.pad_align, [0, 0]);
            assert_eq!(
                f32::from_le_bytes(bytes[0..4].try_into().expect("denier slice")),
                spec.denier
            );
            assert_eq!(
                u32::from_le_bytes(bytes[20..24].try_into().expect("mode slice")),
                weave_mode_id(weave)
            );
            assert_eq!(&bytes[36..48], &[0_u8; 12]);
        }
    }

    #[test]
    fn hosiery_uniform_builder_boosts_moire_and_mip_bias_at_far_distance() {
        let spec = HosieryWeaveKind::DiamondFishnet.default_spec();
        let near = build_hosiery_uniform_block(&spec, 12.0).expect("near");
        let far = build_hosiery_uniform_block(&spec, 1.5).expect("far");

        assert!(far.mip_bias_ev > near.mip_bias_ev);
        assert!(far.moire_filter_strength >= 0.85);
        assert!(far.moire_filter_strength > near.moire_filter_strength);
    }

    #[test]
    fn hosiery_uniform_builder_rejects_invalid_coverage_and_spec() {
        let spec = HosieryWeaveKind::SheerNylonDenier20.default_spec();
        assert!(matches!(
            build_hosiery_uniform_block(&spec, 0.0),
            Err(BridgeError::InvalidCoveragePx(_))
        ));
        assert!(matches!(
            build_hosiery_uniform_block(&spec, f32::NAN),
            Err(BridgeError::InvalidCoveragePx(_))
        ));

        let invalid_spec = HosieryPassSpec {
            denier: 0.0,
            ..spec
        };
        assert!(matches!(
            build_hosiery_uniform_block(&invalid_spec, 4.0),
            Err(BridgeError::PlanValidation(_))
        ));
    }

    #[test]
    fn texture_format_helpers_and_serde_roundtrip() {
        for fmt in TextureFormatDesc::ALL {
            assert!(fmt.bytes_per_pixel() >= 4);
            assert_ne!(fmt.is_color(), fmt.is_depth());
        }

        let report = build_wgpu_pass_descriptors_showcase();
        let json = serde_json::to_string(&report).expect("serialize report");
        let restored: WgpuBridgeReport = serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(report, restored);
    }
}

//! Validated, backend-agnostic GPU render-pass descriptors, attachment layouts,
//! and bind-group schemas compiled from [`ViewportRenderPlan`].

use std::collections::{BTreeMap, BTreeSet};

use ef_render_viewport_plan::{
    PlatformRenderTarget, RenderPassKind, RenderPassNode, ViewportRenderPlan, validate_pass_dag,
};
use serde::{Deserialize, Serialize};

use crate::BridgeError;
use crate::surface_and_frame_pacing_bounds::MAX_SURFACE_DIM;

/// Canonical pixel formats referenced by render-pass color and depth attachments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TextureFormatDesc {
    /// 8-bit sRGB color output target.
    Rgba8UnormSrgb,
    /// 16-bit floating-point linear HDR color target.
    Rgba16Float,
    /// 32-bit floating-point depth buffer target.
    Depth32Float,
    /// Single-channel 32-bit floating-point scalar target.
    R32Float,
    /// Two-channel 16-bit floating-point motion/gradient target.
    Rg16Float,
}

impl TextureFormatDesc {
    /// Ordered list of every supported attachment format descriptor.
    pub const ALL: [Self; 5] = [
        Self::Rgba8UnormSrgb,
        Self::Rgba16Float,
        Self::Depth32Float,
        Self::R32Float,
        Self::Rg16Float,
    ];

    /// Stable lowercase identifier for diagnostics and deterministic digests.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Rgba8UnormSrgb => "rgba8_unorm_srgb",
            Self::Rgba16Float => "rgba16_float",
            Self::Depth32Float => "depth32_float",
            Self::R32Float => "r32_float",
            Self::Rg16Float => "rg16_float",
        }
    }

    /// Bytes occupied per texel for memory footprint estimation.
    #[must_use]
    pub const fn bytes_per_pixel(self) -> u32 {
        match self {
            Self::Rgba8UnormSrgb | Self::Depth32Float | Self::R32Float | Self::Rg16Float => 4,
            Self::Rgba16Float => 8,
        }
    }

    /// Whether this format represents a depth attachment.
    #[must_use]
    pub const fn is_depth(self) -> bool {
        matches!(self, Self::Depth32Float)
    }

    /// Whether this format represents a color attachment.
    #[must_use]
    pub const fn is_color(self) -> bool {
        !self.is_depth()
    }
}

/// Binding resource categories allowed inside a bind-group layout descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BindResourceKind {
    /// Constant uniform parameter buffer.
    UniformBuffer,
    /// Read-only structured storage buffer.
    StorageBufferReadOnly,
    /// Read-write structured storage buffer.
    StorageBufferReadWrite,
    /// Sampled 2D image view.
    SampledTexture2d,
    /// Writable 2D storage image view.
    StorageTexture2d,
    /// Linear or anisotropic filtering sampler.
    SamplerFiltering,
    /// Hardware ray-tracing acceleration structure (disallowed on browser targets).
    AccelerationStructure,
}

impl BindResourceKind {
    /// Ordered list of every supported bind resource kind.
    pub const ALL: [Self; 7] = [
        Self::UniformBuffer,
        Self::StorageBufferReadOnly,
        Self::StorageBufferReadWrite,
        Self::SampledTexture2d,
        Self::StorageTexture2d,
        Self::SamplerFiltering,
        Self::AccelerationStructure,
    ];

    /// Stable lowercase identifier for diagnostics and deterministic digests.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::UniformBuffer => "uniform_buffer",
            Self::StorageBufferReadOnly => "storage_buffer_ro",
            Self::StorageBufferReadWrite => "storage_buffer_rw",
            Self::SampledTexture2d => "sampled_texture_2d",
            Self::StorageTexture2d => "storage_texture_2d",
            Self::SamplerFiltering => "sampler_filtering",
            Self::AccelerationStructure => "acceleration_structure",
        }
    }

    /// Whether this resource binding is supported under [`PlatformRenderTarget::BrowserWebGpuPbr`].
    #[must_use]
    pub const fn is_webgpu_compatible(self) -> bool {
        !matches!(self, Self::AccelerationStructure)
    }
}

/// Single resource binding entry inside a bind-group layout.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BindGroupEntryDesc {
    /// Zero-based binding slot index unique within its bind group.
    pub binding: u32,
    /// Human-readable resource identifier.
    pub label: String,
    /// Resource category bound at this slot.
    pub resource_kind: BindResourceKind,
}

/// Group of resource bindings sharing a descriptor set index.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BindGroupLayoutDesc {
    /// Descriptor set / bind-group index unique within its pass.
    pub group: u32,
    /// Human-readable layout label.
    pub label: String,
    /// Ordered resource binding entries inside this group.
    pub entries: Vec<BindGroupEntryDesc>,
}

/// Color render-target attachment descriptor for a raster or composite pass.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ColorAttachmentDesc {
    /// Attachment label.
    pub label: String,
    /// Color pixel format.
    pub format: TextureFormatDesc,
    /// Whether the target is cleared at pass start.
    pub clear_on_load: bool,
    /// Whether the target contents are persisted at pass end.
    pub store_result: bool,
    /// Target width in pixels.
    pub width: u32,
    /// Target height in pixels.
    pub height: u32,
}

/// Depth render-target attachment descriptor for a raster pass.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DepthAttachmentDesc {
    /// Attachment label.
    pub label: String,
    /// Depth pixel format (must be [`TextureFormatDesc::Depth32Float`]).
    pub format: TextureFormatDesc,
    /// Whether depth is cleared at pass start.
    pub clear_on_load: bool,
    /// Whether depth writes are enabled during the pass.
    pub write_enabled: bool,
    /// Target width in pixels.
    pub width: u32,
    /// Target height in pixels.
    pub height: u32,
}

/// Complete validated GPU pass descriptor ready for live backend pipeline binding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderPassDescriptor {
    /// Unique pass identifier matching the source [`RenderPassNode`].
    pub pass_id: String,
    /// Semantic render-graph stage.
    pub kind: RenderPassKind,
    /// Human-readable pass label.
    pub label: String,
    /// Color attachments written by this pass (empty for pure compute passes).
    pub color_attachments: Vec<ColorAttachmentDesc>,
    /// Optional depth attachment bound by this pass.
    pub depth_attachment: Option<DepthAttachmentDesc>,
    /// Resource bind-group layouts required by this pass.
    pub bind_group_layouts: Vec<BindGroupLayoutDesc>,
    /// Compute workgroup dispatch dimensions (`[x, y, z]`) when this pass executes as compute.
    pub dispatch_groups: Option<[u32; 3]>,
    /// Estimated wall-clock GPU/CPU time in milliseconds.
    pub estimated_ms: f32,
    /// Tracked VRAM footprint in MiB.
    pub vram_mb: u32,
}

/// Compiled, topologically ordered, and validated GPU pass descriptor graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledGpuPassGraph {
    /// Target rendering platform this descriptor graph was compiled for.
    pub target: PlatformRenderTarget,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
    /// Target frame rate inherited from the plan.
    pub target_fps: u32,
    /// Pass descriptors ordered strictly by deterministic topological execution order.
    pub passes: Vec<RenderPassDescriptor>,
    /// Deterministic topological execution order of `pass_id` values.
    pub execution_order: Vec<String>,
    /// Sum of `estimated_ms` across all compiled passes.
    pub total_estimated_ms: f32,
    /// Sum of `vram_mb` across all compiled passes.
    pub total_vram_mb: u32,
    /// Total number of bind-group resource entries across all passes.
    pub total_bind_entries: usize,
    /// Whether every resource binding in this graph is compatible with browser WebGPU limits.
    pub webgpu_compatible: bool,
    /// Deterministic FNV-1a 64-bit digest over the compiled descriptor graph.
    pub graph_digest: u64,
}

/// Validate a slice of [`RenderPassDescriptor`] items against uniqueness, dimension,
/// format, dispatch, timing, and platform compatibility constraints.
pub fn validate_pass_descriptors(
    target: PlatformRenderTarget,
    passes: &[RenderPassDescriptor],
) -> Result<(), BridgeError> {
    let mut seen_pass_ids = BTreeSet::new();

    for pass in passes {
        if pass.pass_id.trim().is_empty() {
            return Err(BridgeError::EmptyLabel { context: "pass_id" });
        }
        if pass.label.trim().is_empty() {
            return Err(BridgeError::EmptyLabel {
                context: "pass_label",
            });
        }
        if !seen_pass_ids.insert(pass.pass_id.as_str()) {
            return Err(BridgeError::DuplicatePassId(pass.pass_id.clone()));
        }
        if !pass.estimated_ms.is_finite() || pass.estimated_ms < 0.0 {
            return Err(BridgeError::InvalidPassTiming {
                pass_id: pass.pass_id.clone(),
                estimated_ms: pass.estimated_ms,
            });
        }
        if let Some(dispatch) = pass.dispatch_groups
            && (dispatch[0] == 0 || dispatch[1] == 0 || dispatch[2] == 0)
        {
            return Err(BridgeError::ZeroDispatchDimension {
                pass_id: pass.pass_id.clone(),
                dispatch,
            });
        }

        for color in &pass.color_attachments {
            if color.label.trim().is_empty() {
                return Err(BridgeError::EmptyLabel {
                    context: "color_attachment_label",
                });
            }
            if color.width == 0
                || color.height == 0
                || color.width > MAX_SURFACE_DIM
                || color.height > MAX_SURFACE_DIM
            {
                return Err(BridgeError::InvalidAttachmentDimensions {
                    pass_id: pass.pass_id.clone(),
                    label: color.label.clone(),
                    width: color.width,
                    height: color.height,
                });
            }
            if !color.format.is_color() {
                return Err(BridgeError::IncompatibleAttachmentFormat {
                    pass_id: pass.pass_id.clone(),
                    label: color.label.clone(),
                    format: color.format,
                });
            }
        }

        if let Some(depth) = &pass.depth_attachment {
            if depth.label.trim().is_empty() {
                return Err(BridgeError::EmptyLabel {
                    context: "depth_attachment_label",
                });
            }
            if depth.width == 0
                || depth.height == 0
                || depth.width > MAX_SURFACE_DIM
                || depth.height > MAX_SURFACE_DIM
            {
                return Err(BridgeError::InvalidAttachmentDimensions {
                    pass_id: pass.pass_id.clone(),
                    label: depth.label.clone(),
                    width: depth.width,
                    height: depth.height,
                });
            }
            if !depth.format.is_depth() {
                return Err(BridgeError::IncompatibleAttachmentFormat {
                    pass_id: pass.pass_id.clone(),
                    label: depth.label.clone(),
                    format: depth.format,
                });
            }
        }

        let mut seen_groups = BTreeSet::new();
        for layout in &pass.bind_group_layouts {
            if layout.label.trim().is_empty() {
                return Err(BridgeError::EmptyLabel {
                    context: "bind_group_label",
                });
            }
            if !seen_groups.insert(layout.group) {
                return Err(BridgeError::DuplicateBindGroup {
                    pass_id: pass.pass_id.clone(),
                    group: layout.group,
                });
            }

            let mut seen_bindings = BTreeSet::new();
            for entry in &layout.entries {
                if entry.label.trim().is_empty() {
                    return Err(BridgeError::EmptyLabel {
                        context: "bind_entry_label",
                    });
                }
                if !seen_bindings.insert(entry.binding) {
                    return Err(BridgeError::DuplicateBinding {
                        pass_id: pass.pass_id.clone(),
                        group: layout.group,
                        binding: entry.binding,
                    });
                }
                if target == PlatformRenderTarget::BrowserWebGpuPbr
                    && !entry.resource_kind.is_webgpu_compatible()
                {
                    return Err(BridgeError::WebGpuIncompatibleResource {
                        pass_id: pass.pass_id.clone(),
                        binding: entry.binding,
                        resource_kind: entry.resource_kind,
                    });
                }
            }
        }
    }

    Ok(())
}

/// Compile a [`ViewportRenderPlan`] into a topologically ordered and validated
/// [`CompiledGpuPassGraph`].
pub fn compile_pass_descriptors(
    plan: &ViewportRenderPlan,
) -> Result<CompiledGpuPassGraph, BridgeError> {
    if plan.width == 0
        || plan.height == 0
        || plan.width > MAX_SURFACE_DIM
        || plan.height > MAX_SURFACE_DIM
    {
        return Err(BridgeError::InvalidDimensions {
            width: plan.width,
            height: plan.height,
        });
    }

    let execution_order = validate_pass_dag(&plan.passes)?;
    let node_map: BTreeMap<&str, &RenderPassNode> = plan
        .passes
        .iter()
        .map(|node| (node.pass_id.as_str(), node))
        .collect();

    let mut passes = Vec::with_capacity(execution_order.len());
    for pass_id in &execution_order {
        if let Some(node) = node_map.get(pass_id.as_str()) {
            passes.push(lower_pass_node(plan.target, plan.width, plan.height, node));
        }
    }

    validate_pass_descriptors(plan.target, &passes)?;

    let total_estimated_ms: f32 = passes.iter().map(|p| p.estimated_ms).sum();
    if !total_estimated_ms.is_finite() {
        return Err(BridgeError::InvalidPassTiming {
            pass_id: "graph_total".to_owned(),
            estimated_ms: total_estimated_ms,
        });
    }
    let total_vram_mb: u32 = passes
        .iter()
        .fold(0_u32, |acc, p| acc.saturating_add(p.vram_mb));
    let total_bind_entries: usize = passes
        .iter()
        .flat_map(|p| &p.bind_group_layouts)
        .fold(0_usize, |acc, g| acc.saturating_add(g.entries.len()));
    let webgpu_compatible = passes
        .iter()
        .flat_map(|p| &p.bind_group_layouts)
        .flat_map(|g| &g.entries)
        .all(|e| e.resource_kind.is_webgpu_compatible());

    let graph_digest = compute_graph_digest(plan.target, plan.width, plan.height, &passes);

    Ok(CompiledGpuPassGraph {
        target: plan.target,
        width: plan.width,
        height: plan.height,
        target_fps: plan.target_fps,
        passes,
        execution_order,
        total_estimated_ms,
        total_vram_mb,
        total_bind_entries,
        webgpu_compatible,
        graph_digest,
    })
}

fn dispatch_2d(width: u32, height: u32, tile_x: u32, tile_y: u32) -> [u32; 3] {
    [
        width.div_ceil(tile_x).max(1),
        height.div_ceil(tile_y).max(1),
        1,
    ]
}

fn entry(binding: u32, label: &str, resource_kind: BindResourceKind) -> BindGroupEntryDesc {
    BindGroupEntryDesc {
        binding,
        label: label.to_owned(),
        resource_kind,
    }
}

fn group(group: u32, label: &str, entries: Vec<BindGroupEntryDesc>) -> BindGroupLayoutDesc {
    BindGroupLayoutDesc {
        group,
        label: label.to_owned(),
        entries,
    }
}

fn color_att(
    label: &str,
    format: TextureFormatDesc,
    clear_on_load: bool,
    width: u32,
    height: u32,
) -> ColorAttachmentDesc {
    ColorAttachmentDesc {
        label: label.to_owned(),
        format,
        clear_on_load,
        store_result: true,
        width,
        height,
    }
}

fn depth_att(
    label: &str,
    clear_on_load: bool,
    write_enabled: bool,
    width: u32,
    height: u32,
) -> DepthAttachmentDesc {
    DepthAttachmentDesc {
        label: label.to_owned(),
        format: TextureFormatDesc::Depth32Float,
        clear_on_load,
        write_enabled,
        width,
        height,
    }
}

fn lower_pass_node(
    target: PlatformRenderTarget,
    width: u32,
    height: u32,
    node: &RenderPassNode,
) -> RenderPassDescriptor {
    let half_w = (width / 2).max(1);
    let half_h = (height / 2).max(1);
    let uses_hw_rt = target != PlatformRenderTarget::BrowserWebGpuPbr;

    let (label, color_attachments, depth_attachment, bind_group_layouts, dispatch_groups) =
        match node.kind {
            RenderPassKind::ShadowOrBvhBuild => {
                if uses_hw_rt {
                    (
                        "BVH Refit & Shadow Bounds",
                        Vec::new(),
                        None,
                        vec![group(
                            0,
                            "bvh_build_bindings",
                            vec![
                                entry(0, "frame_params", BindResourceKind::UniformBuffer),
                                entry(
                                    1,
                                    "instance_transforms",
                                    BindResourceKind::StorageBufferReadOnly,
                                ),
                                entry(2, "scene_tlas", BindResourceKind::AccelerationStructure),
                                entry(3, "bvh_scratch", BindResourceKind::StorageBufferReadWrite),
                            ],
                        )],
                        Some([16, 1, 1]),
                    )
                } else {
                    (
                        "Shadow Map & Spatial Index",
                        Vec::new(),
                        Some(depth_att("shadow_depth", true, true, half_w, half_h)),
                        vec![group(
                            0,
                            "shadow_index_bindings",
                            vec![
                                entry(0, "frame_params", BindResourceKind::UniformBuffer),
                                entry(
                                    1,
                                    "instance_transforms",
                                    BindResourceKind::StorageBufferReadOnly,
                                ),
                                entry(
                                    2,
                                    "tile_light_lists",
                                    BindResourceKind::StorageBufferReadWrite,
                                ),
                            ],
                        )],
                        None,
                    )
                }
            }
            RenderPassKind::ClothHairAndHosierySim => (
                "XPBD Cloth, Hair & Hosiery Strain",
                Vec::new(),
                None,
                vec![group(
                    0,
                    "xpbd_sim_bindings",
                    vec![
                        entry(0, "sim_params", BindResourceKind::UniformBuffer),
                        entry(
                            1,
                            "collider_capsules",
                            BindResourceKind::StorageBufferReadOnly,
                        ),
                        entry(
                            2,
                            "particle_state",
                            BindResourceKind::StorageBufferReadWrite,
                        ),
                        entry(
                            3,
                            "hosiery_strain",
                            BindResourceKind::StorageBufferReadWrite,
                        ),
                    ],
                )],
                Some([8, 4, 1]),
            ),
            RenderPassKind::GBufferAndCardSlabs => (
                "G-Buffer & 3D Card Slabs",
                vec![
                    color_att(
                        "gbuffer_albedo",
                        TextureFormatDesc::Rgba8UnormSrgb,
                        true,
                        width,
                        height,
                    ),
                    color_att(
                        "gbuffer_normal_hdr",
                        TextureFormatDesc::Rgba16Float,
                        true,
                        width,
                        height,
                    ),
                    color_att(
                        "gbuffer_motion",
                        TextureFormatDesc::Rg16Float,
                        true,
                        width,
                        height,
                    ),
                ],
                Some(depth_att("primary_depth", true, true, width, height)),
                vec![
                    group(
                        0,
                        "camera_scene_bindings",
                        vec![
                            entry(0, "camera_uniforms", BindResourceKind::UniformBuffer),
                            entry(
                                1,
                                "card_slab_instances",
                                BindResourceKind::StorageBufferReadOnly,
                            ),
                        ],
                    ),
                    group(
                        1,
                        "material_bindings",
                        vec![
                            entry(0, "albedo_atlas", BindResourceKind::SampledTexture2d),
                            entry(1, "linear_sampler", BindResourceKind::SamplerFiltering),
                        ],
                    ),
                ],
                None,
            ),
            RenderPassKind::StockingsFishnetsMicroNormal => (
                "Anisotropic Stockings & Fishnets Micro-Normal",
                vec![
                    color_att(
                        "hosiery_radiance",
                        TextureFormatDesc::Rgba16Float,
                        false,
                        width,
                        height,
                    ),
                    color_att(
                        "hosiery_coverage",
                        TextureFormatDesc::R32Float,
                        true,
                        width,
                        height,
                    ),
                ],
                Some(depth_att("primary_depth", false, false, width, height)),
                vec![group(
                    0,
                    "hosiery_micro_normal_bindings",
                    vec![
                        entry(0, "hosiery_uniform_block", BindResourceKind::UniformBuffer),
                        entry(1, "hosiery_strain", BindResourceKind::StorageBufferReadOnly),
                        entry(2, "weave_micro_normal", BindResourceKind::SampledTexture2d),
                        entry(3, "weave_aniso_sampler", BindResourceKind::SamplerFiltering),
                    ],
                )],
                None,
            ),
            RenderPassKind::PathTraceAndRestir => {
                let (pt_w, pt_h) = if target == PlatformRenderTarget::MobileHybridRt {
                    (half_w, half_h)
                } else {
                    (width, height)
                };
                (
                    "Path Trace & ReSTIR Resolve",
                    Vec::new(),
                    None,
                    vec![group(
                        0,
                        "path_trace_bindings",
                        vec![
                            entry(0, "rt_params", BindResourceKind::UniformBuffer),
                            entry(1, "scene_tlas", BindResourceKind::AccelerationStructure),
                            entry(2, "gbuffer_normal_hdr", BindResourceKind::SampledTexture2d),
                            entry(3, "primary_depth", BindResourceKind::SampledTexture2d),
                            entry(
                                4,
                                "reservoir_buffer",
                                BindResourceKind::StorageBufferReadWrite,
                            ),
                            entry(5, "radiance_output", BindResourceKind::StorageTexture2d),
                        ],
                    )],
                    Some(dispatch_2d(pt_w, pt_h, 8, 8)),
                )
            }
            RenderPassKind::NeuralRadianceCache => (
                "Neural Radiance Cache Query & Train",
                Vec::new(),
                None,
                vec![group(
                    0,
                    "nrc_bindings",
                    vec![
                        entry(0, "nrc_params", BindResourceKind::UniformBuffer),
                        entry(
                            1,
                            "training_samples",
                            BindResourceKind::StorageBufferReadWrite,
                        ),
                        entry(2, "nrc_weights", BindResourceKind::StorageBufferReadWrite),
                        entry(3, "radiance_output", BindResourceKind::StorageTexture2d),
                    ],
                )],
                Some(dispatch_2d(width, height, 16, 8)),
            ),
            RenderPassKind::RayReconstructionUpscale => {
                let in_label = if target == PlatformRenderTarget::BrowserWebGpuPbr {
                    "gbuffer_normal_hdr"
                } else {
                    "radiance_output"
                };
                (
                    "Temporal Reconstruction & Upscale",
                    Vec::new(),
                    None,
                    vec![group(
                        0,
                        "upscale_bindings",
                        vec![
                            entry(0, "upscale_params", BindResourceKind::UniformBuffer),
                            entry(1, in_label, BindResourceKind::SampledTexture2d),
                            entry(2, "gbuffer_motion", BindResourceKind::SampledTexture2d),
                            entry(3, "linear_sampler", BindResourceKind::SamplerFiltering),
                            entry(4, "upscaled_hdr", BindResourceKind::StorageTexture2d),
                        ],
                    )],
                    Some(dispatch_2d(width, height, 8, 8)),
                )
            }
            RenderPassKind::VfxAndPathAuras => (
                "VFX Holograms & Path Auras",
                vec![color_att(
                    "hdr_composite",
                    TextureFormatDesc::Rgba16Float,
                    false,
                    width,
                    height,
                )],
                Some(depth_att("primary_depth", false, false, width, height)),
                vec![group(
                    0,
                    "vfx_aura_bindings",
                    vec![
                        entry(0, "vfx_params", BindResourceKind::UniformBuffer),
                        entry(1, "aura_particles", BindResourceKind::StorageBufferReadOnly),
                        entry(2, "upscaled_hdr", BindResourceKind::SampledTexture2d),
                        entry(3, "linear_sampler", BindResourceKind::SamplerFiltering),
                    ],
                )],
                None,
            ),
            RenderPassKind::TacticalClarityOverlayComposite => (
                "Tactical Clarity & HUD Composite",
                vec![color_att(
                    "swapchain_srgb",
                    TextureFormatDesc::Rgba8UnormSrgb,
                    false,
                    width,
                    height,
                )],
                None,
                vec![group(
                    0,
                    "clarity_overlay_bindings",
                    vec![
                        entry(0, "overlay_params", BindResourceKind::UniformBuffer),
                        entry(1, "hdr_composite", BindResourceKind::SampledTexture2d),
                        entry(2, "gbuffer_motion", BindResourceKind::SampledTexture2d),
                        entry(3, "ui_sampler", BindResourceKind::SamplerFiltering),
                    ],
                )],
                None,
            ),
            RenderPassKind::DifferentialGoldenCapture => (
                "Differential Golden Capture Hook",
                Vec::new(),
                None,
                vec![group(
                    0,
                    "golden_capture_bindings",
                    vec![
                        entry(0, "capture_params", BindResourceKind::UniformBuffer),
                        entry(1, "swapchain_srgb", BindResourceKind::SampledTexture2d),
                        entry(
                            2,
                            "readback_stats",
                            BindResourceKind::StorageBufferReadWrite,
                        ),
                    ],
                )],
                Some(dispatch_2d(width, height, 16, 16)),
            ),
        };

    RenderPassDescriptor {
        pass_id: node.pass_id.clone(),
        kind: node.kind,
        label: label.to_owned(),
        color_attachments,
        depth_attachment,
        bind_group_layouts,
        dispatch_groups,
        estimated_ms: node.estimated_ms,
        vram_mb: node.vram_mb,
    }
}

fn compute_graph_digest(
    target: PlatformRenderTarget,
    width: u32,
    height: u32,
    passes: &[RenderPassDescriptor],
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };

    let mix_str = |h: &mut u64, s: &str| {
        mix(h, &(s.len() as u64).to_le_bytes());
        mix(h, s.as_bytes());
    };

    mix_str(&mut hash, target.label());
    mix(&mut hash, &width.to_le_bytes());
    mix(&mut hash, &height.to_le_bytes());
    mix(&mut hash, &(passes.len() as u64).to_le_bytes());
    for pass in passes {
        mix_str(&mut hash, &pass.pass_id);
        mix_str(&mut hash, &pass.label);
        mix(&mut hash, &pass.estimated_ms.to_bits().to_le_bytes());
        mix(&mut hash, &pass.vram_mb.to_le_bytes());
        match pass.dispatch_groups {
            Some(d) => {
                mix(&mut hash, &[1]);
                for dim in d {
                    mix(&mut hash, &dim.to_le_bytes());
                }
            }
            None => mix(&mut hash, &[0]),
        }
        mix(
            &mut hash,
            &(pass.color_attachments.len() as u64).to_le_bytes(),
        );
        for color in &pass.color_attachments {
            mix_str(&mut hash, color.format.label());
            mix(&mut hash, &color.width.to_le_bytes());
            mix(&mut hash, &color.height.to_le_bytes());
        }
        match &pass.depth_attachment {
            Some(depth) => {
                mix(&mut hash, &[1]);
                mix_str(&mut hash, depth.format.label());
                mix(&mut hash, &depth.width.to_le_bytes());
                mix(&mut hash, &depth.height.to_le_bytes());
            }
            None => mix(&mut hash, &[0]),
        }
        mix(
            &mut hash,
            &(pass.bind_group_layouts.len() as u64).to_le_bytes(),
        );
        for layout in &pass.bind_group_layouts {
            mix(&mut hash, &layout.group.to_le_bytes());
            mix(&mut hash, &(layout.entries.len() as u64).to_le_bytes());
            for entry in &layout.entries {
                mix(&mut hash, &entry.binding.to_le_bytes());
                mix_str(&mut hash, entry.resource_kind.label());
            }
        }
    }
    hash
}

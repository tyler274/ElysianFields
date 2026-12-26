//! 6-node deterministic `EfRenderGraph` specification, Kahn topological compiler,
//! and Bevy `0.20.1` schedule-based `RenderGraph` system-set markers.
//!
//! Note: Bevy `0.20.1` replaced the legacy `RenderLabel` node API with the
//! schedule-based [`bevy::render::renderer::RenderGraph`] (`ScheduleLabel`) and
//! [`bevy::render::renderer::RenderGraphSystems`] (`SystemSet`). Each of the six
//! `Ef*Node` markers below derives `SystemSet` for direct native ordering inside
//! Bevy `0.20.1`'s `RenderGraph` schedule.

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::schedule::{IntoScheduleConfigs, Schedule, SystemSet};
use bevy::render::renderer::RenderGraphSystems;
use ef_render_viewport_plan::{
    PlatformRenderTarget, RenderPassKind, ViewportRenderPlan, plan_viewport_render_graph,
};
use ef_viewport_wgpu_bridge::{CompiledGpuPassGraph, compile_pass_descriptors};
use serde::{Deserialize, Serialize};

use crate::RendererError;

/// Canonical 6-node render-graph stages mapped cleanly over the multi-platform
/// passes planned by `ef-render-viewport-plan` and compiled by
/// `ef-viewport-wgpu-bridge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EfRenderNodeKind {
    /// TLAS/BLAS acceleration structure refit and XPBD cloth/hair/hosiery strain prep.
    EfBvhRefitNode,
    /// Primary G-buffer geometry, 3D card slabs, and anti-moiré anisotropic hosiery pass.
    EfGbufferHosieryNode,
    /// Spatiotemporal ReSTIR DI/GI/PT ray-query or hybrid reflection pass.
    EfRestirDiGiNode,
    /// Online Neural Radiance Cache query and training ring update (Desktop RT only).
    EfNrcCacheNode,
    /// Multi-vendor upscaler / ray reconstruction / open SVGF resolve and clarity composite.
    EfUpscalerCompositeNode,
    /// Post-upscale additive VFX, Path auras, and deterministic golden capture hook.
    EfVfxTabletopNode,
}

impl EfRenderNodeKind {
    /// Ordered canonical list of all 6 render-graph nodes.
    pub const ALL: [Self; 6] = [
        Self::EfBvhRefitNode,
        Self::EfGbufferHosieryNode,
        Self::EfRestirDiGiNode,
        Self::EfNrcCacheNode,
        Self::EfUpscalerCompositeNode,
        Self::EfVfxTabletopNode,
    ];

    /// Stable snake_case identifier for reports, profiler tables, and digests.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::EfBvhRefitNode => "ef_bvh_refit_node",
            Self::EfGbufferHosieryNode => "ef_gbuffer_hosiery_node",
            Self::EfRestirDiGiNode => "ef_restir_di_gi_node",
            Self::EfNrcCacheNode => "ef_nrc_cache_node",
            Self::EfUpscalerCompositeNode => "ef_upscaler_composite_node",
            Self::EfVfxTabletopNode => "ef_vfx_tabletop_node",
        }
    }

    /// Upstream [`RenderPassKind`] stages consolidated into this render-graph node.
    #[must_use]
    pub const fn mapped_pass_kinds(self) -> &'static [RenderPassKind] {
        match self {
            Self::EfBvhRefitNode => &[
                RenderPassKind::ShadowOrBvhBuild,
                RenderPassKind::ClothHairAndHosierySim,
            ],
            Self::EfGbufferHosieryNode => &[
                RenderPassKind::GBufferAndCardSlabs,
                RenderPassKind::StockingsFishnetsMicroNormal,
            ],
            Self::EfRestirDiGiNode => &[RenderPassKind::PathTraceAndRestir],
            Self::EfNrcCacheNode => &[RenderPassKind::NeuralRadianceCache],
            Self::EfUpscalerCompositeNode => &[
                RenderPassKind::RayReconstructionUpscale,
                RenderPassKind::TacticalClarityOverlayComposite,
            ],
            Self::EfVfxTabletopNode => &[
                RenderPassKind::VfxAndPathAuras,
                RenderPassKind::DifferentialGoldenCapture,
            ],
        }
    }

    /// Whether this node executes actively on `target`.
    #[must_use]
    pub const fn is_active_on_target(self, target: PlatformRenderTarget) -> bool {
        match self {
            Self::EfNrcCacheNode => matches!(target, PlatformRenderTarget::DesktopHardwareRt),
            Self::EfBvhRefitNode
            | Self::EfGbufferHosieryNode
            | Self::EfRestirDiGiNode
            | Self::EfUpscalerCompositeNode
            | Self::EfVfxTabletopNode => true,
        }
    }

    /// Strict per-node millisecond budget derived from the platform's frame envelope.
    #[must_use]
    pub const fn budget_ms(self, target: PlatformRenderTarget) -> f32 {
        match target {
            PlatformRenderTarget::DesktopHardwareRt => match self {
                Self::EfBvhRefitNode => 2.2,
                Self::EfGbufferHosieryNode => 3.5,
                Self::EfRestirDiGiNode => 4.2,
                Self::EfNrcCacheNode => 2.0,
                Self::EfUpscalerCompositeNode => 2.8,
                Self::EfVfxTabletopNode => 1.9,
            },
            PlatformRenderTarget::MobileHybridRt => match self {
                Self::EfBvhRefitNode => 2.5,
                Self::EfGbufferHosieryNode => 3.8,
                Self::EfRestirDiGiNode => 4.8,
                Self::EfNrcCacheNode => 0.0,
                Self::EfUpscalerCompositeNode => 3.2,
                Self::EfVfxTabletopNode => 2.3,
            },
            PlatformRenderTarget::BrowserWebGpuPbr => match self {
                Self::EfBvhRefitNode => 4.5,
                Self::EfGbufferHosieryNode => 8.0,
                Self::EfRestirDiGiNode => 7.5,
                Self::EfNrcCacheNode => 0.0,
                Self::EfUpscalerCompositeNode => 7.5,
                Self::EfVfxTabletopNode => 5.8,
            },
        }
    }

    /// Canonical upstream dependencies within the 6-node DAG.
    #[must_use]
    pub const fn default_dependencies(self) -> &'static [Self] {
        match self {
            Self::EfBvhRefitNode => &[],
            Self::EfGbufferHosieryNode => &[Self::EfBvhRefitNode],
            Self::EfRestirDiGiNode => &[Self::EfGbufferHosieryNode],
            Self::EfNrcCacheNode => &[Self::EfRestirDiGiNode],
            Self::EfUpscalerCompositeNode => &[Self::EfRestirDiGiNode, Self::EfNrcCacheNode],
            Self::EfVfxTabletopNode => &[Self::EfUpscalerCompositeNode],
        }
    }
}

/// Bevy `0.20.1` `SystemSet` marker for the BVH refit and cloth/hair/hosiery prep node.
#[derive(SystemSet, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EfBvhRefitNode;

/// Bevy `0.20.1` `SystemSet` marker for the G-buffer and anisotropic hosiery node.
#[derive(SystemSet, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EfGbufferHosieryNode;

/// Bevy `0.20.1` `SystemSet` marker for the ReSTIR DI/GI/PT pass node.
#[derive(SystemSet, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EfRestirDiGiNode;

/// Bevy `0.20.1` `SystemSet` marker for the online Neural Radiance Cache node.
#[derive(SystemSet, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EfNrcCacheNode;

/// Bevy `0.20.1` `SystemSet` marker for the upscaler and tactical clarity composite node.
#[derive(SystemSet, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EfUpscalerCompositeNode;

/// Bevy `0.20.1` `SystemSet` marker for post-upscale VFX, auras, and golden capture node.
#[derive(SystemSet, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EfVfxTabletopNode;

/// Parameterized Bevy `0.20.1` `SystemSet` label wrapping [`EfRenderNodeKind`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EfRenderNodeSet(pub EfRenderNodeKind);

/// Configure the 6 `Ef*Node` `SystemSet` markers strictly in topological order
/// inside [`RenderGraphSystems::Render`] on a Bevy `0.20.1` `RenderGraph` schedule.
pub fn configure_bevy_render_graph_sets(schedule: &mut Schedule) {
    schedule.configure_sets(
        (
            EfBvhRefitNode,
            EfGbufferHosieryNode,
            EfRestirDiGiNode,
            EfNrcCacheNode,
            EfUpscalerCompositeNode,
            EfVfxTabletopNode,
        )
            .chain()
            .in_set(RenderGraphSystems::Render),
    );
}

/// Specification for one node inside the compiled 6-node `EfRenderGraph`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EfRenderNodeSpec {
    /// Semantic render-graph node identifier.
    pub node: EfRenderNodeKind,
    /// Stable lowercase diagnostic label.
    pub label: String,
    /// Causal predecessor nodes that must execute before this node.
    pub depends_on: Vec<EfRenderNodeKind>,
    /// Upstream pass IDs from `ef-render-viewport-plan` mapped into this node.
    pub mapped_passes: Vec<String>,
    /// Summed estimated GPU/CPU wall time from upstream planned passes in ms.
    pub estimated_ms: f32,
    /// Strict per-node millisecond budget enforced by [`crate::GpuTimestampProfiler`].
    pub budget_ms: f32,
    /// Summed tracked VRAM footprint across mapped passes in MiB.
    pub vram_mb: u32,
    /// Whether this node executes actively on the target platform.
    pub active: bool,
    /// Whether every underlying pass descriptor satisfies browser WebGPU rules.
    pub webgpu_compatible: bool,
}

/// Deterministically validated and topologically ordered 6-node `EfRenderGraph`.
#[derive(bevy::prelude::Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledEfRenderGraph {
    /// Target deployment architecture.
    pub target: PlatformRenderTarget,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
    /// Node specifications keyed by canonical order.
    pub nodes: Vec<EfRenderNodeSpec>,
    /// Deterministic Kahn topological execution order.
    pub execution_order: Vec<EfRenderNodeKind>,
    /// Total summed pass timing estimate in milliseconds.
    pub total_estimated_ms: f32,
    /// Total summed VRAM footprint in MiB.
    pub total_vram_mb: u32,
    /// Whether the underlying compiled pass graph is browser WebGPU compatible.
    pub webgpu_compatible: bool,
    /// Deterministic FNV-1a 64-bit digest over nodes, edges, and execution order.
    pub graph_digest: u64,
}

/// Build the default 6-node specifications derived from `plan` and `compiled_gpu`.
#[must_use]
pub fn default_ef_render_nodes(
    plan: &ViewportRenderPlan,
    compiled_gpu: &CompiledGpuPassGraph,
) -> Vec<EfRenderNodeSpec> {
    let target = plan.target;
    let mut nodes = Vec::with_capacity(EfRenderNodeKind::ALL.len());

    for kind in EfRenderNodeKind::ALL {
        let mapped_kinds = kind.mapped_pass_kinds();
        let mut mapped_passes = Vec::new();
        let mut estimated_ms = 0.0_f32;
        let mut vram_mb = 0_u32;

        for pass in &compiled_gpu.passes {
            if mapped_kinds.contains(&pass.kind) {
                mapped_passes.push(pass.pass_id.clone());
                estimated_ms += pass.estimated_ms;
                vram_mb = vram_mb.saturating_add(pass.vram_mb);
            }
        }

        let active = kind.is_active_on_target(target) && !mapped_passes.is_empty();
        nodes.push(EfRenderNodeSpec {
            node: kind,
            label: kind.label().to_owned(),
            depends_on: kind.default_dependencies().to_vec(),
            mapped_passes,
            estimated_ms,
            budget_ms: kind.budget_ms(target),
            vram_mb,
            active,
            webgpu_compatible: compiled_gpu.webgpu_compatible,
        });
    }

    nodes
}

/// Compile and validate the full 6-node `EfRenderGraph` for the given target and viewport.
pub fn compile_ef_render_graph(
    target: PlatformRenderTarget,
    width: u32,
    height: u32,
    hero_count: usize,
) -> Result<CompiledEfRenderGraph, RendererError> {
    let plan = plan_viewport_render_graph(target, width, height, hero_count);
    let compiled_gpu = compile_pass_descriptors(&plan)?;
    let nodes = default_ef_render_nodes(&plan, &compiled_gpu);
    compile_ef_render_graph_from_nodes(target, width, height, nodes)
}

/// Validate node uniqueness, edge integrity, and acyclic ordering via deterministic
/// Kahn topological sort with `BTreeSet` tie-breaking.
pub fn compile_ef_render_graph_from_nodes(
    target: PlatformRenderTarget,
    width: u32,
    height: u32,
    nodes: Vec<EfRenderNodeSpec>,
) -> Result<CompiledEfRenderGraph, RendererError> {
    let mut node_map: BTreeMap<EfRenderNodeKind, &EfRenderNodeSpec> = BTreeMap::new();
    for spec in &nodes {
        if node_map.insert(spec.node, spec).is_some() {
            return Err(RendererError::DuplicateNode(spec.node));
        }
    }

    let mut in_degree: BTreeMap<EfRenderNodeKind, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<EfRenderNodeKind, Vec<EfRenderNodeKind>> = BTreeMap::new();
    for &kind in node_map.keys() {
        in_degree.insert(kind, 0);
        dependents.insert(kind, Vec::new());
    }

    for spec in &nodes {
        let mut seen_deps = BTreeSet::new();
        for &dep in &spec.depends_on {
            if !node_map.contains_key(&dep) {
                return Err(RendererError::MissingDependency {
                    node: spec.node,
                    dependency: dep,
                });
            }
            if seen_deps.insert(dep) {
                if let Some(deg) = in_degree.get_mut(&spec.node) {
                    *deg += 1;
                }
                if let Some(list) = dependents.get_mut(&dep) {
                    list.push(spec.node);
                }
            }
        }
    }

    let mut ready: BTreeSet<EfRenderNodeKind> = in_degree
        .iter()
        .filter_map(|(&node, &deg)| (deg == 0).then_some(node))
        .collect();
    let mut execution_order = Vec::with_capacity(nodes.len());

    while let Some(current) = ready.pop_first() {
        execution_order.push(current);
        if let Some(children) = dependents.get(&current) {
            for &child in children {
                if let Some(deg) = in_degree.get_mut(&child) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(child);
                    }
                }
            }
        }
    }

    if execution_order.len() != nodes.len() {
        let cyclic = in_degree
            .into_iter()
            .find_map(|(node, deg)| (deg > 0).then_some(node))
            .unwrap_or(EfRenderNodeKind::EfBvhRefitNode);
        return Err(RendererError::CycleDetected(cyclic));
    }

    let mut ordered_nodes = Vec::with_capacity(execution_order.len());
    let mut total_estimated_ms = 0.0_f32;
    let mut total_vram_mb = 0_u32;
    let mut webgpu_compatible = true;

    for &kind in &execution_order {
        let spec = node_map[&kind].clone();
        total_estimated_ms += spec.estimated_ms;
        total_vram_mb = total_vram_mb.saturating_add(spec.vram_mb);
        webgpu_compatible &= spec.webgpu_compatible;
        ordered_nodes.push(spec);
    }

    let graph_digest = compute_graph_digest(
        target,
        width,
        height,
        &ordered_nodes,
        &execution_order,
        webgpu_compatible,
    );

    Ok(CompiledEfRenderGraph {
        target,
        width,
        height,
        nodes: ordered_nodes,
        execution_order,
        total_estimated_ms,
        total_vram_mb,
        webgpu_compatible,
        graph_digest,
    })
}

fn compute_graph_digest(
    target: PlatformRenderTarget,
    width: u32,
    height: u32,
    nodes: &[EfRenderNodeSpec],
    execution_order: &[EfRenderNodeKind],
    webgpu_compatible: bool,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };

    mix(&mut hash, target.label().as_bytes());
    mix(&mut hash, &width.to_le_bytes());
    mix(&mut hash, &height.to_le_bytes());
    mix(&mut hash, &[u8::from(webgpu_compatible)]);

    for kind in execution_order {
        mix(&mut hash, kind.label().as_bytes());
    }
    for spec in nodes {
        mix(&mut hash, spec.label.as_bytes());
        mix(&mut hash, &[u8::from(spec.active)]);
        mix(&mut hash, &spec.budget_ms.to_bits().to_le_bytes());
        mix(&mut hash, &spec.estimated_ms.to_bits().to_le_bytes());
        mix(&mut hash, &spec.vram_mb.to_le_bytes());
        for dep in &spec.depends_on {
            mix(&mut hash, dep.label().as_bytes());
        }
        for pass_id in &spec.mapped_passes {
            mix(&mut hash, pass_id.as_bytes());
        }
    }

    hash
}

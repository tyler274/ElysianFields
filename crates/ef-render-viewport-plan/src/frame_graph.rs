//! Multi-platform viewport render-graph planner with topological dependency
//! validation, strict frame-time and VRAM budget audits, and automatic anti-moire
//! mip-bias planning for the anisotropic stockings & fishnets pass.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ef_render_pathtrace::{
    CapabilityLevel, FrameGenSupport, FrameTimingSample, GraphicsApiKind, HardwareCapabilities,
    RenderTier, RtFeatureFlags, TargetProfile, TierSelectionPlan, UpscalerBackendKind,
    VramArenaUsage, audit_frame_budget, select_render_tier,
};
use serde::{Deserialize, Serialize};

use crate::ViewportPlanError;
use crate::hosiery_pass::{HosieryFallbackMode, HosieryWeaveKind, compute_anti_moire_mip_bias_ev};

/// Reference 1080p pixel count used to normalize viewport scaling estimates.
const REF_PIXELS_1080P: f32 = 1920.0 * 1080.0;

/// Target deployment rendering architecture for the 3D tabletop viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlatformRenderTarget {
    /// Desktop hardware RT (DLSS/XeSS/FSR + Ray Reconstruction + NRC + dedicated
    /// anti-moire anisotropic weave/sheer stockings & fishnets pass).
    DesktopHardwareRt,
    /// Mobile/handheld hybrid RT with half-resolution reflections and tile-friendly PBR.
    MobileHybridRt,
    /// Browser WebGPU/WASM raster pipeline with screen-space AO and simplified sheen.
    BrowserWebGpuPbr,
}

impl PlatformRenderTarget {
    /// Ordered list of every supported platform render target.
    pub const ALL: [Self; 3] = [
        Self::DesktopHardwareRt,
        Self::MobileHybridRt,
        Self::BrowserWebGpuPbr,
    ];

    /// Stable lowercase label for deterministic digests and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DesktopHardwareRt => "desktop_hardware_rt",
            Self::MobileHybridRt => "mobile_hybrid_rt",
            Self::BrowserWebGpuPbr => "browser_webgpu_pbr",
        }
    }

    /// Target frame rate enforced for this platform envelope.
    #[must_use]
    pub const fn target_fps(self) -> u32 {
        match self {
            Self::DesktopHardwareRt | Self::MobileHybridRt => 60,
            Self::BrowserWebGpuPbr => 30,
        }
    }

    /// Map to the matching budget profile in `ef-render-pathtrace`.
    #[must_use]
    pub const fn to_pathtrace_profile(self) -> TargetProfile {
        match self {
            Self::DesktopHardwareRt => TargetProfile::Desktop60Hz,
            Self::MobileHybridRt => TargetProfile::Handheld60Hz,
            Self::BrowserWebGpuPbr => TargetProfile::MobileWebGpu30Hz,
        }
    }

    /// Hard per-frame time cap in milliseconds.
    #[must_use]
    pub const fn frame_budget_ms(self) -> f32 {
        self.to_pathtrace_profile().target_frame_ms()
    }

    /// Hard tracked VRAM arena budget in MiB.
    #[must_use]
    pub const fn vram_budget_mb(self) -> u32 {
        self.to_pathtrace_profile().max_vram_mb()
    }

    /// Default hosiery shading mode for this platform.
    #[must_use]
    pub const fn hosiery_fallback_mode(self) -> HosieryFallbackMode {
        match self {
            Self::DesktopHardwareRt => HosieryFallbackMode::FullAnisotropicMicroNormal,
            Self::MobileHybridRt => HosieryFallbackMode::HalfResFilteredSheen,
            Self::BrowserWebGpuPbr => HosieryFallbackMode::SimplifiedScreenSpaceSheen,
        }
    }

    /// Representative baseline hardware capabilities for tier/upscaler selection.
    #[must_use]
    pub const fn baseline_capabilities(self) -> HardwareCapabilities {
        match self {
            Self::DesktopHardwareRt => HardwareCapabilities {
                api: GraphicsApiKind::VulkanRayQuery,
                vram_mb: 12_288,
                rt_cores_tier: CapabilityLevel::Full,
                tensor_ml_tier: CapabilityLevel::Full,
                omm_ser_support: CapabilityLevel::Full,
                max_ray_depth: 4,
                supports_frame_gen: FrameGenSupport::HardwareAssisted,
                features: RtFeatureFlags::from_bits(
                    RtFeatureFlags::RAY_QUERY.bits()
                        | RtFeatureFlags::RT_PIPELINE.bits()
                        | RtFeatureFlags::OPACITY_MICROMAPS.bits()
                        | RtFeatureFlags::SHADER_EXECUTION_REORDERING.bits()
                        | RtFeatureFlags::COOPERATIVE_MATRIX.bits()
                        | RtFeatureFlags::FRAME_GEN.bits(),
                ),
            },
            Self::MobileHybridRt => HardwareCapabilities {
                api: GraphicsApiKind::VulkanRayQuery,
                vram_mb: 4_096,
                rt_cores_tier: CapabilityLevel::Basic,
                tensor_ml_tier: CapabilityLevel::Basic,
                omm_ser_support: CapabilityLevel::None,
                max_ray_depth: 2,
                supports_frame_gen: FrameGenSupport::Unavailable,
                features: RtFeatureFlags::RAY_QUERY,
            },
            Self::BrowserWebGpuPbr => HardwareCapabilities {
                api: GraphicsApiKind::WebGpuCompute,
                vram_mb: 1_024,
                rt_cores_tier: CapabilityLevel::None,
                tensor_ml_tier: CapabilityLevel::None,
                omm_ser_support: CapabilityLevel::None,
                max_ray_depth: 1,
                supports_frame_gen: FrameGenSupport::Unavailable,
                features: RtFeatureFlags::NONE,
            },
        }
    }

    /// Select the matching render tier and upscaler plan via `ef-render-pathtrace`.
    #[must_use]
    pub fn tier_selection_plan(self) -> TierSelectionPlan {
        select_render_tier(&self.baseline_capabilities())
    }
}

/// Canonical pass stages in the multi-platform viewport frame graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RenderPassKind {
    /// TLAS/BLAS refit on RT tiers or lightweight shadow/spatial-index build on raster tiers.
    ShadowOrBvhBuild,
    /// Fixed-rate XPBD hair, garment cloth, and hosiery strain extraction.
    ClothHairAndHosierySim,
    /// Primary G-buffer geometry and 3D tabletop card slabs.
    GBufferAndCardSlabs,
    /// Dedicated anti-moire anisotropic weave, sheer nylon, fishnet, and lace micro-normal pass.
    StockingsFishnetsMicroNormal,
    /// Hardware ReSTIR DI/GI/PT or half-resolution hybrid reflection ray trace.
    PathTraceAndRestir,
    /// Online Neural Radiance Cache query and training ring update (Desktop RT only).
    NeuralRadianceCache,
    /// DLSS/XeSS/FSR ray reconstruction or open SVGF temporal resolve.
    RayReconstructionUpscale,
    /// Summon holograms, Path auras, and post-upscale additive VFX.
    VfxAndPathAuras,
    /// Crisp tactical readability overlay, card frames, and accessibility HUD composite.
    TacticalClarityOverlayComposite,
    /// Deterministic differential golden capture hook for offline regression audits.
    DifferentialGoldenCapture,
}

impl RenderPassKind {
    /// Ordered list of all 10 canonical render pass kinds.
    pub const ALL: [Self; 10] = [
        Self::ShadowOrBvhBuild,
        Self::ClothHairAndHosierySim,
        Self::GBufferAndCardSlabs,
        Self::StockingsFishnetsMicroNormal,
        Self::PathTraceAndRestir,
        Self::NeuralRadianceCache,
        Self::RayReconstructionUpscale,
        Self::VfxAndPathAuras,
        Self::TacticalClarityOverlayComposite,
        Self::DifferentialGoldenCapture,
    ];

    /// Stable snake_case identifier used as the canonical `pass_id`.
    #[must_use]
    pub const fn default_pass_id(self) -> &'static str {
        match self {
            Self::ShadowOrBvhBuild => "shadow_or_bvh_build",
            Self::ClothHairAndHosierySim => "cloth_hair_and_hosiery_sim",
            Self::GBufferAndCardSlabs => "gbuffer_and_card_slabs",
            Self::StockingsFishnetsMicroNormal => "stockings_fishnets_micro_normal",
            Self::PathTraceAndRestir => "path_trace_and_restir",
            Self::NeuralRadianceCache => "neural_radiance_cache",
            Self::RayReconstructionUpscale => "ray_reconstruction_upscale",
            Self::VfxAndPathAuras => "vfx_and_path_auras",
            Self::TacticalClarityOverlayComposite => "tactical_clarity_overlay_composite",
            Self::DifferentialGoldenCapture => "differential_golden_capture",
        }
    }
}

/// Single node inside a planned viewport frame graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderPassNode {
    /// Unique identifier for this pass inside the frame graph.
    pub pass_id: String,
    /// Semantic stage represented by this node.
    pub kind: RenderPassKind,
    /// Estimated GPU/CPU wall time contribution in milliseconds.
    pub estimated_ms: f32,
    /// Tracked transient or resident VRAM footprint in MiB.
    pub vram_mb: u32,
    /// Causal predecessor pass identifiers that must execute first.
    pub depends_on: Vec<String>,
}

/// Complete deterministic viewport render-graph plan and budget audit verdict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewportRenderPlan {
    /// Target deployment platform.
    pub target: PlatformRenderTarget,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
    /// Target frames per second.
    pub target_fps: u32,
    /// Topologically ordered pass graph.
    pub passes: Vec<RenderPassNode>,
    /// Sum of `estimated_ms` across all scheduled passes.
    pub total_estimated_ms: f32,
    /// Sum of `vram_mb` across all scheduled passes.
    pub total_vram_mb: u32,
    /// Whether `total_estimated_ms` stays strictly within the platform frame cap.
    pub frame_budget_ok: bool,
    /// Whether `total_vram_mb` and individual arenas stay within platform VRAM caps.
    pub vram_budget_ok: bool,
    /// Whether the dedicated desktop anisotropic stockings/fishnets pass is active.
    pub hosiery_anisotropic_pass_active: bool,
    /// Planned positive anti-moire mip-bias (EV stops) for hosiery/fishnet fetches.
    pub hosiery_mip_bias_ev: f32,
    /// Selected render tier from `ef-render-pathtrace`.
    pub selected_tier: RenderTier,
    /// Recommended fail-soft upscaler / denoiser backend.
    pub recommended_upscaler: UpscalerBackendKind,
    /// Human-readable budget violations when either gate fails.
    pub budget_violations: Vec<String>,
}

/// Validate a frame-graph DAG for duplicate IDs, missing dependencies, self-cycles,
/// and cyclic edges using deterministic Kahn topological sorting.
pub fn validate_pass_dag(passes: &[RenderPassNode]) -> Result<Vec<String>, ViewportPlanError> {
    let mut node_ids: BTreeSet<String> = BTreeSet::new();
    for pass in passes {
        if !node_ids.insert(pass.pass_id.clone()) {
            return Err(ViewportPlanError::DuplicatePassId(pass.pass_id.clone()));
        }
    }

    let mut indegree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for pass in passes {
        indegree.insert(pass.pass_id.clone(), 0);
        dependents.entry(pass.pass_id.clone()).or_default();
    }

    for pass in passes {
        let mut seen_deps: BTreeSet<&str> = BTreeSet::new();
        for dep in &pass.depends_on {
            if dep == &pass.pass_id {
                return Err(ViewportPlanError::CycleDetected(pass.pass_id.clone()));
            }
            if !node_ids.contains(dep) {
                return Err(ViewportPlanError::MissingDependency {
                    pass_id: pass.pass_id.clone(),
                    dependency: dep.clone(),
                });
            }
            if !seen_deps.insert(dep.as_str()) {
                continue;
            }
            dependents
                .entry(dep.clone())
                .or_default()
                .push(pass.pass_id.clone());
            if let Some(deg) = indegree.get_mut(&pass.pass_id) {
                *deg = deg.saturating_add(1);
            }
        }
    }

    let mut ready: VecDeque<String> = indegree
        .iter()
        .filter(|(_, deg)| **deg == 0)
        .map(|(id, _)| id.clone())
        .collect();

    let mut ordered = Vec::with_capacity(passes.len());
    while let Some(id) = ready.pop_front() {
        ordered.push(id.clone());
        if let Some(children) = dependents.get(&id) {
            let mut sorted_children = children.clone();
            sorted_children.sort();
            for child in sorted_children {
                if let Some(deg) = indegree.get_mut(&child) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.push_back(child);
                    }
                }
            }
        }
    }

    if ordered.len() != passes.len() {
        let stuck = indegree
            .into_iter()
            .find(|(_, deg)| *deg > 0)
            .map(|(id, _)| id)
            .unwrap_or_default();
        return Err(ViewportPlanError::CycleDetected(stuck));
    }

    Ok(ordered)
}

/// Plan the deterministic multi-platform viewport render graph for the given resolution
/// and active 3D hero rig count.
#[must_use]
pub fn plan_viewport_render_graph(
    target: PlatformRenderTarget,
    width: u32,
    height: u32,
    hero_3d_count: usize,
) -> ViewportRenderPlan {
    let safe_w = width.max(64);
    let safe_h = height.max(64);
    let pixel_scale = ((safe_w as f32 * safe_h as f32) / REF_PIXELS_1080P).max(0.2);
    let heroes = hero_3d_count as f32;
    let tier_plan = target.tier_selection_plan();

    // Smaller viewport height or higher hero density lowers projected weave coverage per hero.
    let projected_coverage_px =
        ((safe_h as f32 / 1080.0) * 10.0 / (1.0 + 0.18 * (heroes - 1.0).max(0.0))).max(1.0);
    let hosiery_mip_bias_ev = compute_anti_moire_mip_bias_ev(
        HosieryWeaveKind::DiamondFishnet,
        projected_coverage_px,
        hero_3d_count,
    );

    let (passes, hosiery_anisotropic_pass_active) = match target {
        PlatformRenderTarget::DesktopHardwareRt => {
            build_desktop_rt_passes(pixel_scale, hero_3d_count)
        }
        PlatformRenderTarget::MobileHybridRt => {
            build_mobile_hybrid_passes(pixel_scale, hero_3d_count)
        }
        PlatformRenderTarget::BrowserWebGpuPbr => {
            build_webgpu_pbr_passes(pixel_scale, hero_3d_count)
        }
    };

    let dag_ok = validate_pass_dag(&passes).is_ok();
    let total_estimated_ms: f32 = passes.iter().map(|p| p.estimated_ms).sum();
    let total_vram_mb: u32 = passes
        .iter()
        .fold(0_u32, |acc, p| acc.saturating_add(p.vram_mb));

    let (timing, vram) = summarize_for_pathtrace_audit(&passes, total_estimated_ms);
    let report = audit_frame_budget(target.to_pathtrace_profile(), &timing, &vram);

    let mut budget_violations = report.violations;
    if !dag_ok {
        budget_violations.push("render-graph DAG validation failed".to_owned());
    }

    ViewportRenderPlan {
        target,
        width: safe_w,
        height: safe_h,
        target_fps: target.target_fps(),
        passes,
        total_estimated_ms,
        total_vram_mb,
        frame_budget_ok: total_estimated_ms.is_finite() && report.frame_within_budget && dag_ok,
        vram_budget_ok: report.vram_within_budget && total_vram_mb <= target.vram_budget_mb(),
        hosiery_anisotropic_pass_active,
        hosiery_mip_bias_ev,
        selected_tier: tier_plan.tier,
        recommended_upscaler: tier_plan.recommended_upscaler,
        budget_violations,
    }
}

fn build_desktop_rt_passes(pixel_scale: f32, hero_3d_count: usize) -> (Vec<RenderPassNode>, bool) {
    let heroes = hero_3d_count as f32;
    let hero_u32 = u32::try_from(hero_3d_count).unwrap_or(u32::MAX);
    let has_heroes = hero_3d_count > 0;
    let mut passes = Vec::with_capacity(if has_heroes { 10 } else { 9 });

    let id_bvh = RenderPassKind::ShadowOrBvhBuild.default_pass_id();
    let id_sim = RenderPassKind::ClothHairAndHosierySim.default_pass_id();
    let id_gbuff = RenderPassKind::GBufferAndCardSlabs.default_pass_id();
    let id_hose = RenderPassKind::StockingsFishnetsMicroNormal.default_pass_id();
    let id_pt = RenderPassKind::PathTraceAndRestir.default_pass_id();
    let id_nrc = RenderPassKind::NeuralRadianceCache.default_pass_id();
    let id_upscale = RenderPassKind::RayReconstructionUpscale.default_pass_id();
    let id_vfx = RenderPassKind::VfxAndPathAuras.default_pass_id();
    let id_ui = RenderPassKind::TacticalClarityOverlayComposite.default_pass_id();
    let id_diff = RenderPassKind::DifferentialGoldenCapture.default_pass_id();

    passes.push(pass(
        id_bvh,
        RenderPassKind::ShadowOrBvhBuild,
        0.75 + 0.22 * heroes,
        64_u32.saturating_add(hero_u32.saturating_mul(18)),
        &[],
    ));
    passes.push(pass(
        id_sim,
        RenderPassKind::ClothHairAndHosierySim,
        0.35 + 0.45 * heroes,
        16_u32.saturating_add(hero_u32.saturating_mul(12)),
        &[],
    ));
    passes.push(pass(
        id_gbuff,
        RenderPassKind::GBufferAndCardSlabs,
        1.10 * pixel_scale + 0.28 * heroes,
        128_u32.saturating_add(hero_u32.saturating_mul(24)),
        &[id_bvh, id_sim],
    ));

    let pt_deps: Vec<&str> = if has_heroes {
        passes.push(pass(
            id_hose,
            RenderPassKind::StockingsFishnetsMicroNormal,
            0.42 * pixel_scale + 0.36 * heroes,
            40_u32.saturating_add(hero_u32.saturating_mul(16)),
            &[id_gbuff, id_sim],
        ));
        vec![id_bvh, id_gbuff, id_hose]
    } else {
        vec![id_bvh, id_gbuff]
    };

    passes.push(pass(
        id_pt,
        RenderPassKind::PathTraceAndRestir,
        3.20 * pixel_scale + 0.40 * heroes,
        112_u32.saturating_add((pixel_scale * 44.0) as u32),
        &pt_deps,
    ));
    passes.push(pass(
        id_nrc,
        RenderPassKind::NeuralRadianceCache,
        1.25 * pixel_scale.sqrt(),
        40,
        &[id_pt],
    ));
    passes.push(pass(
        id_upscale,
        RenderPassKind::RayReconstructionUpscale,
        1.45 * pixel_scale.sqrt(),
        64_u32.saturating_add((pixel_scale * 32.0) as u32),
        &[id_pt, id_nrc],
    ));
    passes.push(pass(
        id_vfx,
        RenderPassKind::VfxAndPathAuras,
        0.55 * pixel_scale.sqrt() + 0.08 * heroes,
        28,
        &[id_upscale],
    ));
    passes.push(pass(
        id_ui,
        RenderPassKind::TacticalClarityOverlayComposite,
        0.35 + 0.12 * pixel_scale.sqrt(),
        20,
        &[id_vfx, id_gbuff],
    ));
    passes.push(pass(
        id_diff,
        RenderPassKind::DifferentialGoldenCapture,
        0.18 + 0.06 * pixel_scale.sqrt(),
        16,
        &[id_ui],
    ));

    (passes, has_heroes)
}

fn build_mobile_hybrid_passes(
    pixel_scale: f32,
    hero_3d_count: usize,
) -> (Vec<RenderPassNode>, bool) {
    let heroes = hero_3d_count as f32;
    let hero_u32 = u32::try_from(hero_3d_count).unwrap_or(u32::MAX);
    let id_bvh = RenderPassKind::ShadowOrBvhBuild.default_pass_id();
    let id_sim = RenderPassKind::ClothHairAndHosierySim.default_pass_id();
    let id_gbuff = RenderPassKind::GBufferAndCardSlabs.default_pass_id();
    let id_pt = RenderPassKind::PathTraceAndRestir.default_pass_id();
    let id_upscale = RenderPassKind::RayReconstructionUpscale.default_pass_id();
    let id_vfx = RenderPassKind::VfxAndPathAuras.default_pass_id();
    let id_ui = RenderPassKind::TacticalClarityOverlayComposite.default_pass_id();
    let id_diff = RenderPassKind::DifferentialGoldenCapture.default_pass_id();

    let passes = vec![
        pass(
            id_bvh,
            RenderPassKind::ShadowOrBvhBuild,
            0.95 + 0.30 * heroes,
            24_u32.saturating_add(hero_u32.saturating_mul(8)),
            &[],
        ),
        pass(
            id_sim,
            RenderPassKind::ClothHairAndHosierySim,
            0.55 + 0.65 * heroes,
            10_u32.saturating_add(hero_u32.saturating_mul(6)),
            &[],
        ),
        pass(
            id_gbuff,
            RenderPassKind::GBufferAndCardSlabs,
            2.15 * pixel_scale + 0.50 * heroes,
            64_u32.saturating_add(hero_u32.saturating_mul(14)),
            &[id_bvh, id_sim],
        ),
        pass(
            id_pt,
            RenderPassKind::PathTraceAndRestir,
            3.10 * pixel_scale + 0.45 * heroes,
            38_u32.saturating_add((pixel_scale * 24.0) as u32),
            &[id_bvh, id_gbuff],
        ),
        pass(
            id_upscale,
            RenderPassKind::RayReconstructionUpscale,
            1.65 * pixel_scale.sqrt(),
            28_u32.saturating_add((pixel_scale * 16.0) as u32),
            &[id_pt],
        ),
        pass(
            id_vfx,
            RenderPassKind::VfxAndPathAuras,
            0.70 * pixel_scale.sqrt() + 0.12 * heroes,
            16,
            &[id_upscale],
        ),
        pass(
            id_ui,
            RenderPassKind::TacticalClarityOverlayComposite,
            0.45 + 0.15 * pixel_scale.sqrt(),
            12,
            &[id_vfx, id_gbuff],
        ),
        pass(
            id_diff,
            RenderPassKind::DifferentialGoldenCapture,
            0.22 + 0.08 * pixel_scale.sqrt(),
            8,
            &[id_ui],
        ),
    ];

    // Mobile uses tile-friendly half-res filtered sheen inside the G-buffer pass.
    (passes, false)
}

fn build_webgpu_pbr_passes(pixel_scale: f32, hero_3d_count: usize) -> (Vec<RenderPassNode>, bool) {
    let heroes = hero_3d_count as f32;
    let hero_u32 = u32::try_from(hero_3d_count).unwrap_or(u32::MAX);
    let id_bvh = RenderPassKind::ShadowOrBvhBuild.default_pass_id();
    let id_sim = RenderPassKind::ClothHairAndHosierySim.default_pass_id();
    let id_gbuff = RenderPassKind::GBufferAndCardSlabs.default_pass_id();
    let id_upscale = RenderPassKind::RayReconstructionUpscale.default_pass_id();
    let id_vfx = RenderPassKind::VfxAndPathAuras.default_pass_id();
    let id_ui = RenderPassKind::TacticalClarityOverlayComposite.default_pass_id();
    let id_diff = RenderPassKind::DifferentialGoldenCapture.default_pass_id();

    let passes = vec![
        pass(
            id_bvh,
            RenderPassKind::ShadowOrBvhBuild,
            1.40 + 0.45 * heroes,
            12_u32.saturating_add(hero_u32.saturating_mul(5)),
            &[],
        ),
        pass(
            id_sim,
            RenderPassKind::ClothHairAndHosierySim,
            0.85 + 0.90 * heroes,
            6_u32.saturating_add(hero_u32.saturating_mul(4)),
            &[],
        ),
        pass(
            id_gbuff,
            RenderPassKind::GBufferAndCardSlabs,
            5.60 * pixel_scale + 1.15 * heroes,
            24_u32.saturating_add(hero_u32.saturating_mul(6)),
            &[id_bvh, id_sim],
        ),
        pass(
            id_upscale,
            RenderPassKind::RayReconstructionUpscale,
            2.30 * pixel_scale.sqrt(),
            16_u32.saturating_add((pixel_scale * 10.0) as u32),
            &[id_gbuff],
        ),
        pass(
            id_vfx,
            RenderPassKind::VfxAndPathAuras,
            1.15 * pixel_scale.sqrt() + 0.22 * heroes,
            8,
            &[id_upscale],
        ),
        pass(
            id_ui,
            RenderPassKind::TacticalClarityOverlayComposite,
            0.85 + 0.25 * pixel_scale.sqrt(),
            6,
            &[id_vfx, id_gbuff],
        ),
        pass(
            id_diff,
            RenderPassKind::DifferentialGoldenCapture,
            0.40 + 0.12 * pixel_scale.sqrt(),
            4,
            &[id_ui],
        ),
    ];

    // Browser WebGPU uses raster + screen-space AO + simplified sheen without micro-normal pass.
    (passes, false)
}

fn pass(
    pass_id: &str,
    kind: RenderPassKind,
    estimated_ms: f32,
    vram_mb: u32,
    depends_on: &[&str],
) -> RenderPassNode {
    RenderPassNode {
        pass_id: pass_id.to_owned(),
        kind,
        estimated_ms,
        vram_mb,
        depends_on: depends_on.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn summarize_for_pathtrace_audit(
    passes: &[RenderPassNode],
    total_ms: f32,
) -> (FrameTimingSample, VramArenaUsage) {
    let mut bvh_build_ms = 0.0_f32;
    let mut pathtrace_ms = 0.0_f32;
    let mut upscale_ms = 0.0_f32;
    let mut ui_ms = 0.0_f32;

    let mut geometry_mb = 0_u32;
    let mut radiance_cache_mb = 0_u32;
    let mut upscaler_mb = 0_u32;
    let mut textures_mb = 0_u32;

    for node in passes {
        match node.kind {
            RenderPassKind::ShadowOrBvhBuild | RenderPassKind::ClothHairAndHosierySim => {
                bvh_build_ms += node.estimated_ms;
                geometry_mb = geometry_mb.saturating_add(node.vram_mb);
            }
            RenderPassKind::GBufferAndCardSlabs | RenderPassKind::StockingsFishnetsMicroNormal => {
                pathtrace_ms += node.estimated_ms;
                textures_mb = textures_mb.saturating_add(node.vram_mb);
            }
            RenderPassKind::PathTraceAndRestir => {
                pathtrace_ms += node.estimated_ms;
                textures_mb = textures_mb.saturating_add(node.vram_mb);
            }
            RenderPassKind::NeuralRadianceCache => {
                pathtrace_ms += node.estimated_ms;
                radiance_cache_mb = radiance_cache_mb.saturating_add(node.vram_mb);
            }
            RenderPassKind::RayReconstructionUpscale => {
                upscale_ms += node.estimated_ms;
                upscaler_mb = upscaler_mb.saturating_add(node.vram_mb);
            }
            RenderPassKind::VfxAndPathAuras
            | RenderPassKind::TacticalClarityOverlayComposite
            | RenderPassKind::DifferentialGoldenCapture => {
                ui_ms += node.estimated_ms;
                textures_mb = textures_mb.saturating_add(node.vram_mb);
            }
        }
    }

    (
        FrameTimingSample {
            total_ms,
            bvh_build_ms,
            pathtrace_ms,
            upscale_ms,
            ui_ms,
        },
        VramArenaUsage {
            geometry_mb,
            radiance_cache_mb,
            upscaler_mb,
            textures_mb,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_rt_emits_all_ten_passes_with_active_hosiery_pass() {
        let plan =
            plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 2);
        assert_eq!(plan.passes.len(), 10);
        assert_eq!(plan.target_fps, 60);
        assert!(plan.hosiery_anisotropic_pass_active);
        assert!(
            plan.frame_budget_ok,
            "violations: {:?}",
            plan.budget_violations
        );
        assert!(
            plan.vram_budget_ok,
            "violations: {:?}",
            plan.budget_violations
        );
        assert_eq!(plan.selected_tier, RenderTier::Tier3NeuralAssisted);

        let kinds: BTreeSet<RenderPassKind> = plan.passes.iter().map(|p| p.kind).collect();
        for expected in RenderPassKind::ALL {
            assert!(kinds.contains(&expected), "missing pass kind {expected:?}");
        }
    }

    #[test]
    fn desktop_rt_skips_hosiery_pass_when_no_3d_heroes() {
        let plan =
            plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 0);
        assert_eq!(plan.passes.len(), 9);
        assert!(!plan.hosiery_anisotropic_pass_active);
        assert!(
            !plan
                .passes
                .iter()
                .any(|p| p.kind == RenderPassKind::StockingsFishnetsMicroNormal)
        );
        assert!(validate_pass_dag(&plan.passes).is_ok());
    }

    #[test]
    fn mobile_hybrid_rt_omits_nrc_and_fits_budget() {
        let plan = plan_viewport_render_graph(PlatformRenderTarget::MobileHybridRt, 1280, 720, 2);
        assert_eq!(plan.passes.len(), 8);
        assert!(!plan.hosiery_anisotropic_pass_active);
        assert!(
            !plan
                .passes
                .iter()
                .any(|p| p.kind == RenderPassKind::NeuralRadianceCache)
        );
        assert!(
            plan.frame_budget_ok,
            "violations: {:?}",
            plan.budget_violations
        );
        assert!(
            plan.vram_budget_ok,
            "violations: {:?}",
            plan.budget_violations
        );
        assert_eq!(plan.selected_tier, RenderTier::Tier2HybridUpscaled);
    }

    #[test]
    fn webgpu_pbr_omits_rt_and_hosiery_micro_normal_passes() {
        let plan = plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1);
        assert_eq!(plan.passes.len(), 7);
        assert_eq!(plan.target_fps, 30);
        assert!(!plan.hosiery_anisotropic_pass_active);
        assert!(
            !plan
                .passes
                .iter()
                .any(|p| p.kind == RenderPassKind::PathTraceAndRestir)
        );
        assert!(
            !plan
                .passes
                .iter()
                .any(|p| p.kind == RenderPassKind::NeuralRadianceCache)
        );
        assert!(
            !plan
                .passes
                .iter()
                .any(|p| p.kind == RenderPassKind::StockingsFishnetsMicroNormal)
        );
        assert!(
            plan.frame_budget_ok,
            "violations: {:?}",
            plan.budget_violations
        );
        assert!(
            plan.vram_budget_ok,
            "violations: {:?}",
            plan.budget_violations
        );
        assert_eq!(plan.selected_tier, RenderTier::Tier4MobileWebGpu);
    }

    #[test]
    fn dag_validator_rejects_duplicate_missing_self_and_cycle_edges() {
        let dup = vec![
            pass("a", RenderPassKind::ShadowOrBvhBuild, 1.0, 10, &[]),
            pass("a", RenderPassKind::GBufferAndCardSlabs, 1.0, 10, &[]),
        ];
        assert!(matches!(
            validate_pass_dag(&dup),
            Err(ViewportPlanError::DuplicatePassId(_))
        ));

        let missing = vec![pass(
            "a",
            RenderPassKind::GBufferAndCardSlabs,
            1.0,
            10,
            &["ghost"],
        )];
        assert!(matches!(
            validate_pass_dag(&missing),
            Err(ViewportPlanError::MissingDependency { .. })
        ));

        let self_cycle = vec![pass("a", RenderPassKind::ShadowOrBvhBuild, 1.0, 10, &["a"])];
        assert!(matches!(
            validate_pass_dag(&self_cycle),
            Err(ViewportPlanError::CycleDetected(_))
        ));

        let two_cycle = vec![
            pass("a", RenderPassKind::ShadowOrBvhBuild, 1.0, 10, &["b"]),
            pass("b", RenderPassKind::GBufferAndCardSlabs, 1.0, 10, &["a"]),
        ];
        assert!(matches!(
            validate_pass_dag(&two_cycle),
            Err(ViewportPlanError::CycleDetected(_))
        ));
    }

    #[test]
    fn extreme_resolution_and_hero_crowd_fail_budgets() {
        let plan =
            plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 7680, 4320, 32);
        assert!(!plan.frame_budget_ok);
        assert!(!plan.vram_budget_ok);
        assert!(!plan.budget_violations.is_empty());
    }

    #[test]
    fn mip_bias_increases_with_hero_density_and_open_lattices() {
        let low =
            plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 1);
        let high =
            plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 8);
        assert!(high.hosiery_mip_bias_ev > low.hosiery_mip_bias_ev);

        let lace_bias = compute_anti_moire_mip_bias_ev(HosieryWeaveKind::LaceTrim, 4.0, 2);
        let solid_bias = compute_anti_moire_mip_bias_ev(HosieryWeaveKind::OpaqueMicrofiber, 4.0, 2);
        assert!(lace_bias > solid_bias);
    }

    #[test]
    fn plan_generation_is_deterministic_and_serde_round_trips() {
        let first =
            plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 3);
        let second =
            plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 3);
        assert_eq!(first, second);

        let json = serde_json::to_string(&first).expect("serialize plan");
        let decoded: ViewportRenderPlan = serde_json::from_str(&json).expect("deserialize plan");
        assert_eq!(first, decoded);
    }
}

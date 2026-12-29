//! Headless multi-platform viewport render-graph planner with an anti-moire
//! anisotropic stockings/fishnets optical specification, DAG validation, and
//! strict frame-time/VRAM budget enforcement across Desktop RT, Mobile hybrid RT,
//! and browser WebGPU PBR targets.
//!
//! Zero GPU backend or swapchain initialization occurs inside this crate.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod frame_graph;
pub mod hosiery_pass;
pub mod resolution_scale_and_pass_budget_bounds;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::RenderViewportPlanBevyPlugin;

use ef_bevy_table_3d::DEFAULT_CLARITY_TRANSITION_SECS;
use ef_cloth_hair_sim::validate_hosiery_shader;
use ef_diff_render::CanonicalDiffScene;
use ef_rig_anim::{HumanoidSkeleton, extract_cloth_collider_capsules};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use frame_graph::{
    PlatformRenderTarget, RenderPassKind, RenderPassNode, ViewportRenderPlan,
    plan_viewport_render_graph, validate_pass_dag,
};
pub use hosiery_pass::{
    HosieryFallbackMode, HosieryFallbackPlan, HosieryPassEvaluation, HosieryPassSpec,
    HosieryWeaveKind, MAX_ANTI_MOIRE_MIP_BIAS_EV, MAX_DIELECTRIC_FRESNEL,
    NYQUIST_CRITICAL_COVERAGE_PX, adapt_hosiery_spec_for_target, compute_anti_moire_mip_bias_ev,
    evaluate_hosiery_optical_sample, required_moire_filter_floor, validate_hosiery_spec,
};
pub use resolution_scale_and_pass_budget_bounds::{
    MAX_RENDER_DIM_PX, MAX_RESOLUTION_SCALE_BPS, MIN_RENDER_DIM_PX, MIN_RESOLUTION_SCALE_BPS,
    PassBudgetAllocation, RenderDowngradeTier, ScaledViewportDimensions,
    VIEWPORT_BUDGET_KANI_HARNESS_COUNT, align_even_clamped_px_pure, allocate_pass_budgets_pure,
    clamp_resolution_scale_bps_pure, compute_scaled_viewport_pure, target_frame_budget_us_pure,
};

/// Typed errors emitted by frame-graph DAG checks and hosiery optical validation.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ViewportPlanError {
    /// Two frame-graph nodes reused the same pass identifier.
    #[error("duplicate render pass id: {0}")]
    DuplicatePassId(String),
    /// A pass referenced a dependency identifier absent from the graph.
    #[error("render pass '{pass_id}' references missing dependency '{dependency}'")]
    MissingDependency {
        /// Node declaring the invalid dependency.
        pass_id: String,
        /// Missing predecessor identifier.
        dependency: String,
    },
    /// Topological sorting detected a dependency cycle.
    #[error("cycle detected in render-graph DAG involving '{0}'")]
    CycleDetected(String),
    /// A hosiery pass parameter was non-finite or outside its valid domain.
    #[error("invalid hosiery pass specification: {0}")]
    InvalidHosierySpec(&'static str),
    /// Combined Fresnel, sheen, or transmitted reflectance exceeded physical conservation limits.
    #[error("hosiery energy conservation violated: observed {observed:.4} > limit {limit:.4}")]
    EnergyConservationViolated {
        /// Observed energy sum or reflectance.
        observed: f32,
        /// Maximum allowed energy limit.
        limit: f32,
    },
    /// Anti-moire filter strength fell below the Nyquist floor for the projected coverage.
    #[error(
        "insufficient anti-moire filtering for {weave} at {coverage_px:.2}px: observed {observed:.2} < required {required:.2}"
    )]
    InsufficientMoireFiltering {
        /// Weave family identifier.
        weave: &'static str,
        /// Projected screen coverage in pixels.
        coverage_px: f32,
        /// Observed filter strength.
        observed: f32,
        /// Required anti-moire floor.
        required: f32,
    },
}

/// Consolidated multi-platform viewport planning showcase report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultiPlatformRenderReport {
    /// Desktop hardware RT 10-pass plan (`1920x1080`, 2 heroes).
    pub desktop: ViewportRenderPlan,
    /// Mobile/handheld hybrid RT 8-pass plan (`1280x720`, 2 heroes).
    pub mobile: ViewportRenderPlan,
    /// Browser WebGPU PBR 7-pass plan (`1280x720`, 1 hero).
    pub webgpu: ViewportRenderPlan,
    /// Whether all three platform plans satisfied frame-time and VRAM budgets.
    pub all_budgets_ok: bool,
    /// Whether the embedded hosiery shader passed structural validation.
    pub hosiery_shader_valid: bool,
    /// Count of canonical differential scenes linked to golden capture verification.
    pub canonical_diff_scenes: usize,
    /// Count of body contact capsules extracted from the standard VRM humanoid skeleton.
    pub rig_capsule_count: usize,
    /// Camera clarity transition duration synced with `ef-bevy-table-3d`.
    pub clarity_transition_secs: f32,
    /// Deterministic FNV-1a 64-bit digest summarizing all three platform plans.
    pub plans_digest: u64,
}

/// Generate and cross-check viewport render plans for Desktop RT, Mobile hybrid RT,
/// and browser WebGPU PBR targets.
#[must_use]
pub fn plan_all_platform_viewports_showcase() -> MultiPlatformRenderReport {
    let desktop =
        plan_viewport_render_graph(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 2);
    let mobile = plan_viewport_render_graph(PlatformRenderTarget::MobileHybridRt, 1280, 720, 2);
    let webgpu = plan_viewport_render_graph(PlatformRenderTarget::BrowserWebGpuPbr, 1280, 720, 1);

    let all_budgets_ok = desktop.frame_budget_ok
        && desktop.vram_budget_ok
        && mobile.frame_budget_ok
        && mobile.vram_budget_ok
        && webgpu.frame_budget_ok
        && webgpu.vram_budget_ok;

    let hosiery_shader_valid = validate_hosiery_shader().is_ok();
    let canonical_diff_scenes = CanonicalDiffScene::ALL.len();

    let skeleton = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    let rest_local = skeleton.rest_local_map();
    let rig_capsule_count = skeleton
        .compute_world_poses(&rest_local)
        .map(|world| extract_cloth_collider_capsules(&skeleton, &world).len())
        .unwrap_or(0);

    let clarity_transition_secs = DEFAULT_CLARITY_TRANSITION_SECS;
    let plans_digest = compute_report_digest(
        &[&desktop, &mobile, &webgpu],
        hosiery_shader_valid,
        canonical_diff_scenes,
        rig_capsule_count,
    );

    MultiPlatformRenderReport {
        desktop,
        mobile,
        webgpu,
        all_budgets_ok,
        hosiery_shader_valid,
        canonical_diff_scenes,
        rig_capsule_count,
        clarity_transition_secs,
        plans_digest,
    }
}

fn compute_report_digest(
    plans: &[&ViewportRenderPlan],
    hosiery_shader_valid: bool,
    canonical_diff_scenes: usize,
    rig_capsule_count: usize,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };

    for plan in plans {
        mix(&mut hash, plan.target.label().as_bytes());
        mix(&mut hash, &plan.width.to_le_bytes());
        mix(&mut hash, &plan.height.to_le_bytes());
        mix(&mut hash, &plan.target_fps.to_le_bytes());
        mix(&mut hash, &[u8::from(plan.hosiery_anisotropic_pass_active)]);
        mix(&mut hash, &plan.total_vram_mb.to_le_bytes());
        mix(&mut hash, &plan.total_estimated_ms.to_bits().to_le_bytes());
        for node in &plan.passes {
            mix(&mut hash, node.pass_id.as_bytes());
            mix(&mut hash, &node.vram_mb.to_le_bytes());
        }
    }
    mix(&mut hash, &[u8::from(hosiery_shader_valid)]);
    mix(&mut hash, &(canonical_diff_scenes as u64).to_le_bytes());
    mix(&mut hash, &(rig_capsule_count as u64).to_le_bytes());
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn showcase_report_passes_all_budgets_and_integrations() {
        let report = plan_all_platform_viewports_showcase();
        assert!(report.all_budgets_ok);
        assert!(report.hosiery_shader_valid);
        assert_eq!(report.canonical_diff_scenes, 4);
        assert!(report.rig_capsule_count > 0);
        assert!(report.clarity_transition_secs > 0.0);
        assert!(report.desktop.hosiery_anisotropic_pass_active);
        assert!(!report.mobile.hosiery_anisotropic_pass_active);
        assert!(!report.webgpu.hosiery_anisotropic_pass_active);
        assert_ne!(report.plans_digest, 0);
    }

    #[test]
    fn showcase_report_digest_is_deterministic_across_calls() {
        let first = plan_all_platform_viewports_showcase();
        let second = plan_all_platform_viewports_showcase();
        assert_eq!(first, second);
        assert_eq!(first.plans_digest, second.plans_digest);
    }
}

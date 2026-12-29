//! Opt-in Bevy `0.20.1` plugin bridging [`ef_render_pathtrace`](crate) tier selection
//! and frame/VRAM budget audits onto upstream `bevy_solari` (`SolariPlugins`,
//! `SolariLighting`) and `bevy_pbr` fallback execution.

use bevy::app::{App, Plugin, Update};
use bevy::camera::CameraMainTextureUsages;
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::render::RenderApp;
use bevy::render::render_resource::TextureUsages;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::WgpuFeatures;
use bevy::render::view::Msaa;
use bevy::solari::prelude::{SolariLighting, SolariPlugins};

use crate::budgets::{
    FrameBudgetReport, FrameTimingSample, TargetProfile, VramArenaUsage, audit_frame_budget,
};
use crate::tiers::{
    CapabilityLevel, FrameGenSupport, GraphicsApiKind, HardwareCapabilities, RenderTier,
    RtFeatureFlags, TierSelectionPlan, select_render_tier,
};

/// Ordered [`Update`] sets registered by [`RenderPathtraceBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PathtraceSystemSet {
    /// Apply capability probes and update the active [`TierSelectionPlan`].
    SelectTier,
    /// Audit submitted frame/VRAM samples against [`TargetProfile`].
    AuditBudgets,
}

/// Active rendering backend selected by [`RenderPathtraceBevyPlugin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PathtraceBackendMode {
    /// Hardware ray tracing via upstream `bevy_solari` `SolariPlugins`.
    SolariHardwareRt,
    /// Graceful `bevy_pbr` raster/deferred fallback when RT features or `RenderApp` are absent.
    DeferredPbrFallback,
    /// Pure CPU headless simulation with zero GPU initialization.
    HeadlessSoftware,
}

/// ECS message updating host [`HardwareCapabilities`] and re-evaluating the render tier.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdatePathtraceCapabilitiesEvent {
    /// Updated host adapter capabilities.
    pub capabilities: HardwareCapabilities,
    /// Target frame/VRAM budget profile.
    pub target_profile: TargetProfile,
}

/// ECS message submitting a measured frame-timing and VRAM usage snapshot for audit.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct SubmitFrameBudgetSampleEvent {
    /// Pass timings in milliseconds.
    pub timing: FrameTimingSample,
    /// Resident VRAM arena usage in MiB.
    pub vram: VramArenaUsage,
}

/// Canonical ECS resource holding the live capability probe, [`TierSelectionPlan`],
/// `bevy_solari` availability status, and latest budget audit report.
#[derive(Resource, Debug, Clone)]
pub struct PathtraceTierSelector {
    /// Last supplied host hardware capabilities.
    pub capabilities: HardwareCapabilities,
    /// Deterministic tier selection plan derived from `capabilities`.
    pub plan: TierSelectionPlan,
    /// Active target frame/VRAM profile.
    pub target_profile: TargetProfile,
    /// Active rendering backend mode.
    pub backend_mode: PathtraceBackendMode,
    /// Whether upstream `SolariPlugins` was registered into the Bevy `App`.
    pub solari_plugins_active: bool,
    /// Names of missing `WgpuFeatures` preventing hardware `bevy_solari` activation.
    pub missing_wgpu_features: Vec<String>,
    /// Most recent frame/VRAM audit report, if any sample has been submitted.
    pub last_budget_report: Option<FrameBudgetReport>,
    /// Most recent budget audit error string, if any.
    pub last_error: Option<String>,
    /// Total tier or budget updates processed.
    pub update_count: u64,
}

impl Default for PathtraceTierSelector {
    fn default() -> Self {
        let capabilities = HardwareCapabilities {
            api: GraphicsApiKind::SoftwareHeadless,
            vram_mb: 0,
            rt_cores_tier: CapabilityLevel::None,
            tensor_ml_tier: CapabilityLevel::None,
            omm_ser_support: CapabilityLevel::None,
            max_ray_depth: 0,
            supports_frame_gen: FrameGenSupport::Unavailable,
            features: RtFeatureFlags::empty(),
        };
        let plan = select_render_tier(&capabilities);
        Self {
            capabilities,
            plan,
            target_profile: TargetProfile::Desktop60Hz,
            backend_mode: PathtraceBackendMode::HeadlessSoftware,
            solari_plugins_active: false,
            missing_wgpu_features: Vec::new(),
            last_budget_report: None,
            last_error: None,
            update_count: 0,
        }
    }
}

/// Tag component attached to path-traced / Solari camera entities.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathtraceCameraTag {
    /// Active render tier driving camera lighting.
    pub tier: RenderTier,
    /// Whether online NRC is enabled on this camera tier.
    pub enable_nrc: bool,
    /// Maximum ray bounce depth allocated for this camera.
    pub max_bounces: u8,
}

/// Returns the exact upstream [`WgpuFeatures`] required by [`SolariPlugins`].
#[must_use]
pub fn required_solari_features() -> WgpuFeatures {
    SolariPlugins::required_wgpu_features()
}

/// Evaluates [`HardwareCapabilities`] alongside live [`WgpuFeatures`] to select a
/// [`TierSelectionPlan`], [`PathtraceBackendMode`], and any missing feature diagnostics.
#[must_use]
pub fn evaluate_solari_bridge(
    caps: &HardwareCapabilities,
    available_wgpu: WgpuFeatures,
) -> (TierSelectionPlan, PathtraceBackendMode, Vec<String>) {
    let plan = select_render_tier(caps);
    if plan.tier == RenderTier::Tier0Headless {
        return (plan, PathtraceBackendMode::HeadlessSoftware, Vec::new());
    }

    let required = required_solari_features();
    let missing = required.difference(available_wgpu);
    let missing_names: Vec<String> = missing
        .iter_names()
        .map(|(name, _)| name.to_owned())
        .collect();

    let mode = if missing.is_empty()
        && matches!(
            plan.tier,
            RenderTier::Tier1DesktopPathTrace | RenderTier::Tier3NeuralAssisted
        ) {
        PathtraceBackendMode::SolariHardwareRt
    } else {
        PathtraceBackendMode::DeferredPbrFallback
    };

    (plan, mode, missing_names)
}

/// Builds a real upstream `bevy_solari` [`SolariLighting`] component from a [`TierSelectionPlan`].
#[must_use]
pub fn build_solari_lighting(plan: &TierSelectionPlan) -> SolariLighting {
    let restir = matches!(
        plan.tier,
        RenderTier::Tier1DesktopPathTrace | RenderTier::Tier3NeuralAssisted
    );
    let primary_di_samples = match plan.tier {
        RenderTier::Tier3NeuralAssisted => 32,
        RenderTier::Tier1DesktopPathTrace => 16,
        RenderTier::Tier2HybridUpscaled => 8,
        RenderTier::Tier4MobileWebGpu => 4,
        RenderTier::Tier0Headless => 1,
    };
    let secondary_di_samples = (primary_di_samples / 2).max(1);

    SolariLighting {
        restir,
        max_bounces: u32::from(plan.max_bounces.max(1)),
        primary_di_samples,
        secondary_di_samples,
        ..SolariLighting::default()
    }
}

/// Builds the complete camera component tuple for `bevy_solari` + path-trace tier tracking.
#[must_use]
pub fn prepare_pathtrace_camera_bundle(
    plan: &TierSelectionPlan,
) -> (
    SolariLighting,
    CameraMainTextureUsages,
    Msaa,
    PathtraceCameraTag,
) {
    (
        build_solari_lighting(plan),
        CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        Msaa::Off,
        PathtraceCameraTag {
            tier: plan.tier,
            enable_nrc: plan.enable_nrc,
            max_bounces: plan.max_bounces,
        },
    )
}

/// Opt-in Bevy `0.20.1` plugin registering [`PathtraceTierSelector`] and bridging
/// upstream [`SolariPlugins`] cleanly when `RenderApp` + hardware RT features exist.
#[derive(Debug, Default, Clone)]
pub struct RenderPathtraceBevyPlugin {
    /// Initial capability descriptor used during plugin setup.
    pub initial_capabilities: Option<HardwareCapabilities>,
    /// Initial budget target profile.
    pub target_profile: Option<TargetProfile>,
}

impl RenderPathtraceBevyPlugin {
    /// Constructs a plugin pre-configured with explicit hardware capabilities.
    #[must_use]
    pub const fn with_capabilities(
        capabilities: HardwareCapabilities,
        target_profile: TargetProfile,
    ) -> Self {
        Self {
            initial_capabilities: Some(capabilities),
            target_profile: Some(target_profile),
        }
    }
}

impl Plugin for RenderPathtraceBevyPlugin {
    fn build(&self, app: &mut App) {
        let mut selector = PathtraceTierSelector::default();
        if let Some(caps) = self.initial_capabilities {
            selector.capabilities = caps;
            selector.plan = select_render_tier(&caps);
            selector.backend_mode = if selector.plan.tier == RenderTier::Tier0Headless {
                PathtraceBackendMode::HeadlessSoftware
            } else {
                PathtraceBackendMode::DeferredPbrFallback
            };
        }
        if let Some(profile) = self.target_profile {
            selector.target_profile = profile;
        }

        let want_solari = selector.plan.tier != RenderTier::Tier0Headless;
        if !app.world().contains_resource::<PathtraceTierSelector>() {
            app.insert_resource(selector);
        }

        app.add_message::<UpdatePathtraceCapabilitiesEvent>()
            .add_message::<SubmitFrameBudgetSampleEvent>()
            .configure_sets(
                Update,
                (
                    PathtraceSystemSet::SelectTier,
                    PathtraceSystemSet::AuditBudgets,
                ),
            )
            .add_systems(
                Update,
                (apply_capability_updates, sync_pathtrace_cameras)
                    .in_set(PathtraceSystemSet::SelectTier),
            )
            .add_systems(
                Update,
                audit_submitted_frame_budgets.in_set(PathtraceSystemSet::AuditBudgets),
            );

        // Guard SolariPlugins behind RenderApp presence so headless CI apps never panic.
        if want_solari && app.get_sub_app(RenderApp).is_some() {
            app.add_plugins(SolariPlugins);
        }
    }

    fn finish(&self, app: &mut App) {
        let available = app
            .get_sub_app(RenderApp)
            .and_then(|sub| sub.world().get_resource::<RenderDevice>())
            .map(RenderDevice::features);

        let mut selector = app.world_mut().resource_mut::<PathtraceTierSelector>();
        match available {
            Some(features) => {
                let (plan, mode, missing) =
                    evaluate_solari_bridge(&selector.capabilities, features);
                selector.plan = plan;
                selector.backend_mode = mode;
                selector.solari_plugins_active = mode == PathtraceBackendMode::SolariHardwareRt;
                selector.missing_wgpu_features = missing;
            }
            None => {
                selector.solari_plugins_active = false;
                selector.missing_wgpu_features = vec!["RenderDeviceUnavailable".to_owned()];
                selector.backend_mode = if selector.plan.tier == RenderTier::Tier0Headless {
                    PathtraceBackendMode::HeadlessSoftware
                } else {
                    PathtraceBackendMode::DeferredPbrFallback
                };
            }
        }
    }
}

fn apply_capability_updates(
    mut selector: ResMut<PathtraceTierSelector>,
    mut events: MessageReader<UpdatePathtraceCapabilitiesEvent>,
) {
    for event in events.read() {
        let (plan, mode, missing) =
            evaluate_solari_bridge(&event.capabilities, WgpuFeatures::empty());
        selector.capabilities = event.capabilities;
        selector.target_profile = event.target_profile;
        selector.plan = plan;
        if !selector.solari_plugins_active {
            selector.backend_mode = mode;
            selector.missing_wgpu_features = missing;
        }
        selector.update_count = selector.update_count.saturating_add(1);
    }
}

fn sync_pathtrace_cameras(
    selector: Res<PathtraceTierSelector>,
    mut cameras: Query<(&mut PathtraceCameraTag, Option<&mut SolariLighting>)>,
) {
    for (mut tag, solari) in &mut cameras {
        if tag.tier != selector.plan.tier
            || tag.enable_nrc != selector.plan.enable_nrc
            || tag.max_bounces != selector.plan.max_bounces
        {
            tag.tier = selector.plan.tier;
            tag.enable_nrc = selector.plan.enable_nrc;
            tag.max_bounces = selector.plan.max_bounces;
            if let Some(mut lighting) = solari {
                *lighting = build_solari_lighting(&selector.plan);
            }
        }
    }
}

fn audit_submitted_frame_budgets(
    mut selector: ResMut<PathtraceTierSelector>,
    mut events: MessageReader<SubmitFrameBudgetSampleEvent>,
) {
    for event in events.read() {
        let report = audit_frame_budget(selector.target_profile, &event.timing, &event.vram);
        selector.last_error = (!report.passed).then(|| report.violations.join("; "));
        selector.last_budget_report = Some(report);
        selector.update_count = selector.update_count.saturating_add(1);
    }
}

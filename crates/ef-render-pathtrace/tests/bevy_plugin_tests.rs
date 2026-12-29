#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::render::settings::WgpuFeatures;
use ef_render_pathtrace::{
    CapabilityLevel, FrameGenSupport, FrameTimingSample, GraphicsApiKind, HardwareCapabilities,
    PathtraceBackendMode, PathtraceCameraTag, PathtraceTierSelector, RenderPathtraceBevyPlugin,
    RenderTier, RtFeatureFlags, SubmitFrameBudgetSampleEvent, TargetProfile,
    UpdatePathtraceCapabilitiesEvent, VramArenaUsage, evaluate_solari_bridge,
    prepare_pathtrace_camera_bundle, required_solari_features,
};

fn desktop_rt_caps() -> HardwareCapabilities {
    HardwareCapabilities {
        api: GraphicsApiKind::VulkanRayQuery,
        vram_mb: 12_288,
        rt_cores_tier: CapabilityLevel::Full,
        tensor_ml_tier: CapabilityLevel::Full,
        omm_ser_support: CapabilityLevel::Full,
        max_ray_depth: 4,
        supports_frame_gen: FrameGenSupport::HardwareAssisted,
        features: RtFeatureFlags::RAY_QUERY
            .union(RtFeatureFlags::RT_PIPELINE)
            .union(RtFeatureFlags::COOPERATIVE_MATRIX)
            .union(RtFeatureFlags::FRAME_GEN),
    }
}

#[test]
fn headless_app_falls_back_cleanly_without_render_device() {
    let mut app = App::new();
    app.add_plugins(RenderPathtraceBevyPlugin::with_capabilities(
        desktop_rt_caps(),
        TargetProfile::Desktop60Hz,
    ));
    app.finish();
    app.update();

    let selector = app.world().resource::<PathtraceTierSelector>();
    assert_eq!(selector.plan.tier, RenderTier::Tier3NeuralAssisted);
    assert!(!selector.solari_plugins_active);
    assert_eq!(
        selector.backend_mode,
        PathtraceBackendMode::DeferredPbrFallback
    );
    assert!(
        selector
            .missing_wgpu_features
            .iter()
            .any(|f| f == "RenderDeviceUnavailable")
    );
}

#[test]
fn solari_bridge_activates_when_required_wgpu_features_present() {
    let caps = desktop_rt_caps();
    let required = required_solari_features();
    let (plan, mode, missing) = evaluate_solari_bridge(&caps, required);
    assert_eq!(plan.tier, RenderTier::Tier3NeuralAssisted);
    assert_eq!(mode, PathtraceBackendMode::SolariHardwareRt);
    assert!(missing.is_empty());

    let (_plan, fallback_mode, missing_empty) =
        evaluate_solari_bridge(&caps, WgpuFeatures::empty());
    assert_eq!(fallback_mode, PathtraceBackendMode::DeferredPbrFallback);
    assert!(!missing_empty.is_empty());
}

#[test]
fn capability_and_budget_events_sync_camera_and_report() {
    let mut app = App::new();
    app.add_plugins(RenderPathtraceBevyPlugin::default());
    app.finish();
    app.update();

    let initial_plan = app.world().resource::<PathtraceTierSelector>().plan.clone();
    let camera_entity = app
        .world_mut()
        .spawn(prepare_pathtrace_camera_bundle(&initial_plan))
        .id();

    app.world_mut()
        .write_message(UpdatePathtraceCapabilitiesEvent {
            capabilities: desktop_rt_caps(),
            target_profile: TargetProfile::Desktop60Hz,
        });
    app.world_mut().write_message(SubmitFrameBudgetSampleEvent {
        timing: FrameTimingSample {
            total_ms: 11.4,
            bvh_build_ms: 1.5,
            pathtrace_ms: 6.2,
            upscale_ms: 2.1,
            ui_ms: 1.6,
        },
        vram: VramArenaUsage {
            geometry_mb: 96,
            radiance_cache_mb: 32,
            upscaler_mb: 64,
            textures_mb: 256,
        },
    });
    app.update();

    let selector = app.world().resource::<PathtraceTierSelector>();
    assert_eq!(selector.plan.tier, RenderTier::Tier3NeuralAssisted);
    assert!(selector.last_error.is_none());
    let report = selector.last_budget_report.as_ref().expect("budget report");
    assert!(report.frame_within_budget);
    assert!(report.vram_within_budget);
    assert!(report.passed);

    let cam_tag = app
        .world()
        .get::<PathtraceCameraTag>(camera_entity)
        .expect("camera tag");
    assert_eq!(cam_tag.tier, RenderTier::Tier3NeuralAssisted);
    assert!(cam_tag.enable_nrc);
}

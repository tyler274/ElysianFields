#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::render::view::Msaa;
use ef_render_viewport_plan::PlatformRenderTarget;
use ef_upscaler_framegen_bridge::{
    AdvanceUpscalerFrameCommand, BackendCapabilities, FrameGenMode, QualityPreset,
    UpdateUpscalerConfigCommand, UpscalerBackend, UpscalerCameraTag, UpscalerFramegenBevyPlugin,
    UpscalerFramegenConfigResource, build_temporal_camera_usages, recommended_temporal_msaa,
};

#[test]
fn plugin_negotiates_desktop_rtx_and_enforces_restir_off_by_default() {
    let mut app = App::new();
    app.add_plugins(UpscalerFramegenBevyPlugin::default());
    app.update();

    let res = app.world().resource::<UpscalerFramegenConfigResource>();
    assert_eq!(
        res.negotiated.selected,
        UpscalerBackend::DlssRayReconstruction
    );
    assert!(!res.restir_policy.restir_enabled);
    assert!(res.framegen_plan.is_some());
    assert_eq!(recommended_temporal_msaa(), Msaa::Off);
    let _usages = build_temporal_camera_usages();
    assert!(res.last_error.is_none());
}

#[test]
fn advance_frames_updates_halton_jitter_and_camera_tag() {
    let mut app = App::new();
    app.add_plugins(UpscalerFramegenBevyPlugin::default());
    let cam = app
        .world_mut()
        .spawn(UpscalerCameraTag {
            render_width: 0,
            render_height: 0,
            display_width: 0,
            display_height: 0,
            jitter_offset_px: [0.0, 0.0],
            restir_enabled: true,
        })
        .id();

    app.world_mut()
        .write_message(AdvanceUpscalerFrameCommand { frames: 3 });
    app.update();

    let res = app.world().resource::<UpscalerFramegenConfigResource>();
    let tag = app
        .world()
        .entity(cam)
        .get::<UpscalerCameraTag>()
        .expect("camera tag");
    assert_eq!(res.frame_index, 3);
    assert_eq!(tag.display_width, 1920);
    assert_eq!(tag.jitter_offset_px, res.current_jitter.render_offset_px);
    assert!(!tag.restir_enabled);
}

#[test]
fn webgpu_config_falls_back_fail_closed_and_invalid_resolution_errors() {
    let mut app = App::new();
    app.add_plugins(UpscalerFramegenBevyPlugin::default());
    app.world_mut().write_message(UpdateUpscalerConfigCommand {
        requested_backend: UpscalerBackend::Fsr,
        preset: QualityPreset::Performance,
        display_width: 1280,
        display_height: 720,
        capabilities: BackendCapabilities::webgpu_wasm(),
        target_platform: PlatformRenderTarget::BrowserWebGpuPbr,
        requested_framegen: FrameGenMode::Interpolated2x,
        active_light_count: 8,
        force_restir_override: false,
    });
    app.update();

    {
        let res = app.world().resource::<UpscalerFramegenConfigResource>();
        assert_eq!(res.negotiated.selected, UpscalerBackend::WasmTemporal);
        assert_eq!(
            res.framegen_plan.as_ref().expect("fg plan").active_mode,
            FrameGenMode::Disabled
        );
        assert!(res.last_error.is_none());
    }

    app.world_mut().write_message(UpdateUpscalerConfigCommand {
        requested_backend: UpscalerBackend::Native,
        preset: QualityPreset::Quality,
        display_width: 0,
        display_height: 720,
        capabilities: BackendCapabilities::webgpu_wasm(),
        target_platform: PlatformRenderTarget::BrowserWebGpuPbr,
        requested_framegen: FrameGenMode::Disabled,
        active_light_count: 4,
        force_restir_override: false,
    });
    app.update();

    let res = app.world().resource::<UpscalerFramegenConfigResource>();
    assert!(res.last_error.is_some());
    assert_eq!(res.display_width, 1280);
}

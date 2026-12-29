//! Focused audit and regression tests for `ef-bevy-renderer`.

#![forbid(unsafe_code)]

use bevy::app::App;
use ef_bevy_renderer::{
    ActiveUpscalerKind, DoubleBufferedExtractor, EfRenderNodeKind, EfRendererPlugin,
    GpuTimestampProfiler, HardwareExecutionLabel, RendererError, RendererFrameConfig,
    RestirPtEnhancedConfig, build_camera_view_proj, percentile_sorted,
    select_upscaler_for_platform,
};
use ef_render_viewport_plan::PlatformRenderTarget;

#[test]
fn build_camera_view_proj_sanitizes_non_finite_camera_and_aspect() {
    let vp = build_camera_view_proj(
        [f32::NAN, 1.0, f32::INFINITY],
        [0.0, f32::NEG_INFINITY, 0.0],
        f32::INFINITY,
    );
    assert!(vp.iter().all(|v| v.is_finite()));
    assert!(vp[0].abs() > 0.0, "projection x scale must be non-zero");

    let vp_zero_aspect = build_camera_view_proj([0.0, 4.0, 8.0], [0.0, 0.0, 0.0], 0.0);
    assert!(vp_zero_aspect.iter().all(|v| v.is_finite()));
}

#[test]
fn profiler_rejects_sum_overflow_and_handles_nan_quantile() {
    let mut profiler =
        GpuTimestampProfiler::new(PlatformRenderTarget::DesktopHardwareRt, None, 0, 4);
    let err = profiler
        .record_frame(&[
            (EfRenderNodeKind::EfBvhRefitNode, f32::MAX),
            (EfRenderNodeKind::EfGbufferHosieryNode, f32::MAX),
        ])
        .expect_err("sum overflow to Inf must be rejected");
    assert!(matches!(err, RendererError::InvalidTimingSample { .. }));
    assert_eq!(profiler.frames_recorded(), 0);
    assert_eq!(percentile_sorted(&[1.0, 2.0, 3.0], f32::NAN), 1.0);
    assert_eq!(percentile_sorted(&[], 0.5), 0.0);
}

#[test]
fn tier_fallback_restir_clamp_and_zero_viewport_plugin_stay_safe() {
    let ci_cfg = select_upscaler_for_platform(
        PlatformRenderTarget::DesktopHardwareRt,
        HardwareExecutionLabel::HeadlessCi,
    );
    assert_eq!(ci_cfg.active_upscaler, ActiveUpscalerKind::SvgfTaaFallback);
    assert!(ci_cfg.is_fallback());

    let web_cfg = select_upscaler_for_platform(
        PlatformRenderTarget::BrowserWebGpuPbr,
        HardwareExecutionLabel::DesktopRtGpu,
    );
    assert_eq!(web_cfg.active_upscaler, ActiveUpscalerKind::SvgfTaaFallback);
    assert!(!web_cfg.enable_ray_reconstruction);
    assert!(!web_cfg.enable_frame_gen);

    let restir = RestirPtEnhancedConfig::default();
    assert_eq!(restir.clamp_jacobian(f32::NAN), 0.0);
    assert_eq!(restir.clamp_jacobian(f32::INFINITY), 0.0);
    assert_eq!(restir.clamp_jacobian(-999.0), restir.max_jacobian_clamp);

    let mut app = App::new();
    app.add_plugins(EfRendererPlugin {
        width: 0,
        height: 0,
        ..EfRendererPlugin::default()
    });
    app.update();
    let cfg = app.world().resource::<RendererFrameConfig>();
    assert!(cfg.aspect_ratio.is_finite() && cfg.aspect_ratio > 0.0);
    let ext = app.world().resource::<DoubleBufferedExtractor>();
    assert!(
        ext.read_slot()
            .camera_view_proj
            .iter()
            .all(|v| v.is_finite())
    );
}

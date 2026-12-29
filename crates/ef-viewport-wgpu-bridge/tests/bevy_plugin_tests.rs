#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::render::render_resource::TextureFormat;
use ef_render_viewport_plan::{HosieryWeaveKind, PlatformRenderTarget};
use ef_viewport_wgpu_bridge::{
    HOSIERY_UNIFORM_BLOCK_SIZE, SelectViewportTargetCommand, SetHosieryWeaveCommand,
    TextureFormatDesc, ViewportPassDescriptorResource, ViewportWgpuBridgeBevyPlugin,
    extract_pass_format_summary, to_bevy_texture_format,
};

#[test]
fn plugin_compiles_default_desktop_graph_headless() {
    let mut app = App::new();
    app.add_plugins(ViewportWgpuBridgeBevyPlugin::default());
    app.update();

    let res = app.world().resource::<ViewportPassDescriptorResource>();
    assert_eq!(res.target, PlatformRenderTarget::DesktopHardwareRt);
    assert_eq!(res.compiled_graph.passes.len(), 10);
    assert!(res.validation_ok);
    assert!(!res.has_render_app);
    assert!(!res.pbr_plugin_present);
    assert_eq!(
        res.hosiery_uniform.as_bytes().len(),
        HOSIERY_UNIFORM_BLOCK_SIZE
    );
    assert!(res.last_error.is_none());
}

#[test]
fn texture_format_mapping_matches_bevy_render() {
    assert_eq!(
        to_bevy_texture_format(TextureFormatDesc::Rgba8UnormSrgb),
        TextureFormat::Rgba8UnormSrgb
    );
    assert_eq!(
        to_bevy_texture_format(TextureFormatDesc::Rgba16Float),
        TextureFormat::Rgba16Float
    );
    assert_eq!(
        to_bevy_texture_format(TextureFormatDesc::Depth32Float),
        TextureFormat::Depth32Float
    );
    assert_eq!(
        to_bevy_texture_format(TextureFormatDesc::R32Float),
        TextureFormat::R32Float
    );
    assert_eq!(
        to_bevy_texture_format(TextureFormatDesc::Rg16Float),
        TextureFormat::Rg16Float
    );
}

#[test]
fn commands_switch_target_and_repack_hosiery_uniform() {
    let mut app = App::new();
    app.add_plugins(ViewportWgpuBridgeBevyPlugin::default());
    app.world_mut().write_message(SelectViewportTargetCommand {
        target: PlatformRenderTarget::BrowserWebGpuPbr,
        width: 1280,
        height: 720,
        hero_count: 1,
    });
    app.world_mut().write_message(SetHosieryWeaveCommand {
        weave: HosieryWeaveKind::DiamondFishnet,
        coverage_px: 2.0,
    });
    app.update();

    let res = app.world().resource::<ViewportPassDescriptorResource>();
    assert_eq!(res.target, PlatformRenderTarget::BrowserWebGpuPbr);
    assert_eq!(res.compiled_graph.passes.len(), 7);
    assert!(res.compiled_graph.webgpu_compatible);
    assert_eq!(res.hosiery_weave, HosieryWeaveKind::DiamondFishnet);
    assert!(res.hosiery_uniform.moire_filter_strength > 0.0);
    assert!(res.last_error.is_none());
    let summary = extract_pass_format_summary(&res.compiled_graph);
    assert_eq!(summary.len(), 7);
}

#[test]
fn invalid_dimensions_fail_closed_and_record_error() {
    let mut app = App::new();
    app.add_plugins(ViewportWgpuBridgeBevyPlugin::default());
    app.world_mut().write_message(SelectViewportTargetCommand {
        target: PlatformRenderTarget::BrowserWebGpuPbr,
        width: 0,
        height: 720,
        hero_count: 1,
    });
    app.update();

    let res = app.world().resource::<ViewportPassDescriptorResource>();
    assert!(res.last_error.is_some());
    assert_eq!(res.width, 1920);
}

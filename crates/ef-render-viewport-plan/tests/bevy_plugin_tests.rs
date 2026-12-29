#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::Assets;
use bevy::pbr::StandardMaterial;
use ef_render_viewport_plan::bevy_plugin::{
    RenderViewportPlanBevyPlugin, ReplanViewportEvent, UpdateHosierySpecEvent, ViewportBackendMode,
    ViewportPassNodeMarker, ViewportPbrMaterialCache, ViewportRenderPlanState,
};
use ef_render_viewport_plan::{HosieryWeaveKind, PlatformRenderTarget};

#[test]
fn viewport_plan_plugin_syncs_pass_markers_and_pbr_materials_headlessly() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, RenderViewportPlanBevyPlugin));
    app.init_resource::<Assets<StandardMaterial>>();
    app.update();

    let state = app.world().resource::<ViewportRenderPlanState>();
    assert!(state.dag_valid);
    assert!(!state.render_app_available);
    assert_eq!(state.backend_mode, ViewportBackendMode::HeadlessPlanOnly);
    let initial_passes = state.active_plan.passes.len();
    assert_eq!(
        app.world_mut()
            .query::<&ViewportPassNodeMarker>()
            .iter(app.world())
            .count(),
        initial_passes
    );
    assert!(
        app.world()
            .resource::<ViewportPbrMaterialCache>()
            .hosiery_material
            .is_some()
    );

    // Replan to BrowserWebGpuPbr and update hosiery weave.
    app.world_mut().write_message(ReplanViewportEvent {
        target: PlatformRenderTarget::BrowserWebGpuPbr,
        width: 1280,
        height: 720,
        hero_count: 1,
    });
    app.update();

    app.world_mut().write_message(UpdateHosierySpecEvent {
        spec: HosieryWeaveKind::DiamondFishnet.default_spec(),
    });
    app.update();

    let state = app.world().resource::<ViewportRenderPlanState>();
    assert_eq!(state.target, PlatformRenderTarget::BrowserWebGpuPbr);
    assert!(state.dag_valid);
    let cache = app.world().resource::<ViewportPbrMaterialCache>();
    assert_eq!(cache.weave_kind, Some(HosieryWeaveKind::DiamondFishnet));
    assert!(cache.material_build_count >= 2);
}

#![forbid(unsafe_code)]

use bevy::MinimalPlugins;
use bevy::app::SubApp;
use bevy::prelude::App;
use bevy::render::renderer::{RenderGraph, RenderGraphSystems};
use bevy::render::{ExtractSchedule, MainWorld, RenderApp};
use bevy::state::app::StatesPlugin;
use ef_bevy_renderer::{
    DLSS5_RADIANCE_SHADER_STEM, DLSS5_RAY_RECON_SHADER_STEM, EfRendererPlugin,
    NEURAL_COOP_VEC_TILE_WIDTH, NEURAL_FRONTIER_KANI_HARNESS_COUNT, NEURAL_FRONTIER_SHADER_STEM,
    NEURAL_MAX_WORKGROUPS_PER_AXIS, NEURAL_TTB_DVSM_KV_CACHE_BYTES, NeuralFrontierError,
    NeuralFrontierRenderConfig, NeuralFrontierRenderPlugin, NeuralFrontierRenderState,
    NeuralRenderGraphStatus, compute_neural_dispatch_budget,
};
use ef_render_viewport_plan::PlatformRenderTarget;

fn build_synthetic_render_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));

    let mut render_app = SubApp::new();
    render_app.init_schedule(ExtractSchedule);
    let mut render_graph_sched = RenderGraph::base_schedule();
    render_graph_sched.configure_sets(RenderGraphSystems::Render);
    render_app.add_schedule(render_graph_sched);
    render_app.set_extract(|main_world, render_world| {
        let mut main_world_res = MainWorld::default();
        core::mem::swap(&mut *main_world_res, main_world);
        render_world.insert_resource(main_world_res);
        render_world.run_schedule(ExtractSchedule);
        let mut returned = render_world
            .remove_resource::<MainWorld>()
            .expect("main world");
        core::mem::swap(&mut *returned, main_world);
        render_world.run_schedule(RenderGraph);
    });
    app.insert_sub_app(RenderApp, render_app);
    app
}

#[test]
fn headless_without_render_app_reports_honest_status_and_validates_invariants() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, NeuralFrontierRenderPlugin::default()));
    app.update();

    let state = app.world().resource::<NeuralFrontierRenderState>();
    assert_eq!(state.status, NeuralRenderGraphStatus::HeadlessNoRenderApp);
    assert!(!state.render_app_registered);
    assert_eq!(
        state.last_descriptor.mlp_tile_width,
        NEURAL_COOP_VEC_TILE_WIDTH
    );
    assert_eq!(
        state.last_descriptor.budget.kv_cache_bytes,
        NEURAL_TTB_DVSM_KV_CACHE_BYTES
    );
    assert!(state.last_descriptor.budget.finite_verified);

    let bad_kv = NeuralFrontierRenderConfig {
        ttb_dvsm_kv_cache_bytes: 16,
        ..NeuralFrontierRenderConfig::default()
    };
    assert!(matches!(
        compute_neural_dispatch_budget(&bad_kv),
        Err(NeuralFrontierError::NonZeroKvCache { observed_bytes: 16 })
    ));

    let bad_nan = NeuralFrontierRenderConfig {
        hosiery_anisotropy_strength: f32::NAN,
        ..NeuralFrontierRenderConfig::default()
    };
    assert!(matches!(
        compute_neural_dispatch_budget(&bad_nan),
        Err(NeuralFrontierError::InvalidAnisotropyStrength)
    ));

    let clamped = NeuralFrontierRenderConfig {
        width: 100_000,
        height: 100_000,
        ..NeuralFrontierRenderConfig::default()
    };
    let budget = compute_neural_dispatch_budget(&clamped).expect("huge viewport clamps");
    assert_eq!(budget.workgroups_x, NEURAL_MAX_WORKGROUPS_PER_AXIS);
    assert_eq!(budget.workgroups_y, NEURAL_MAX_WORKGROUPS_PER_AXIS);
}

#[test]
fn render_app_extract_resource_syncs_main_world_and_transitions_capability_status() {
    let mut app = build_synthetic_render_app();
    app.add_plugins(EfRendererPlugin::default());
    assert!(app.is_plugin_added::<NeuralFrontierRenderPlugin>());
    app.update();

    {
        let render_app = app.sub_app(RenderApp);
        let state = render_app.world().resource::<NeuralFrontierRenderState>();
        assert!(state.render_app_registered);
        assert_eq!(state.status, NeuralRenderGraphStatus::DeferredPbrFallback);
        assert!(state.extract_ticks >= 1);
        assert!(state.view_node_ticks >= 1);
        assert_eq!(state.last_descriptor.budget.kv_cache_bytes, 0);
        assert_eq!(state.last_descriptor.mlp_tile_width, 8);
    }

    // Mutate main-world config and verify ExtractResource syncs into RenderApp.
    {
        let mut cfg = app.world_mut().resource_mut::<NeuralFrontierRenderConfig>();
        cfg.target = PlatformRenderTarget::DesktopHardwareRt;
        cfg.solari_rt_available = true;
        cfg.width = 1280;
        cfg.height = 720;
    }
    app.update();

    let render_app = app.sub_app(RenderApp);
    let state = render_app.world().resource::<NeuralFrontierRenderState>();
    assert_eq!(
        state.status,
        NeuralRenderGraphStatus::SolariRenderGraphReady
    );
    assert_eq!(state.last_descriptor.budget.workgroups_x, 160);
    assert_eq!(state.last_descriptor.budget.workgroups_y, 90);
    assert!(state.last_error.is_none());
}

#[test]
fn double_registration_is_idempotent_and_rejects_bad_extracted_config_fail_closed() {
    let mut app = build_synthetic_render_app();
    app.add_plugins(NeuralFrontierRenderPlugin::default());
    // Building directly a second time must not panic or duplicate RenderGraph sets.
    let second = NeuralFrontierRenderPlugin::default();
    bevy::prelude::Plugin::build(&second, &mut app);
    app.update();

    app.world_mut()
        .resource_mut::<NeuralFrontierRenderConfig>()
        .ttb_dvsm_kv_cache_bytes = 64;
    app.update();

    let render_app = app.sub_app(RenderApp);
    let state = render_app.world().resource::<NeuralFrontierRenderState>();
    assert_eq!(state.status, NeuralRenderGraphStatus::DeferredPbrFallback);
    assert!(state.last_error.is_some());
}

#[test]
fn invalid_initial_config_records_last_error_and_canonical_shader_stems_are_wired() {
    assert_eq!(NEURAL_FRONTIER_KANI_HARNESS_COUNT, 2);
    assert_eq!(NEURAL_FRONTIER_SHADER_STEM, DLSS5_RADIANCE_SHADER_STEM);
    assert_eq!(
        DLSS5_RADIANCE_SHADER_STEM,
        "dlss5_3d_guided_neural_radiance"
    );
    assert_eq!(
        DLSS5_RAY_RECON_SHADER_STEM,
        "dlss5_neural_ray_reconstruction"
    );

    let invalid = NeuralFrontierRenderConfig {
        ttb_dvsm_kv_cache_bytes: 32,
        hosiery_anisotropy_strength: f32::NAN,
        ..NeuralFrontierRenderConfig::default()
    };
    let state = NeuralFrontierRenderState::from_config(&invalid, true);
    assert_eq!(state.status, NeuralRenderGraphStatus::DeferredPbrFallback);
    assert!(state.last_error.is_some());
    assert!(!state.last_descriptor.budget.finite_verified);
    assert_eq!(
        state.last_descriptor.shader_stem,
        DLSS5_RADIANCE_SHADER_STEM
    );
    assert_eq!(
        state.last_descriptor.ray_recon_shader_stem,
        DLSS5_RAY_RECON_SHADER_STEM
    );

    // Also verify plugin build records last_error when given invalid initial config.
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        NeuralFrontierRenderPlugin { config: invalid },
    ));
    let mounted = app.world().resource::<NeuralFrontierRenderState>();
    assert_eq!(mounted.status, NeuralRenderGraphStatus::DeferredPbrFallback);
    assert!(mounted.last_error.is_some());
}

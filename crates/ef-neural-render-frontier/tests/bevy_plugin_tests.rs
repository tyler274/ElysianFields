#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::render::settings::WgpuFeatures;
use ef_neural_render_frontier::{
    DvsmFastWeightConfig, ForwardRelightPreset, MultiLayerReservoirSplatConfig,
    NeuralFrontierBackendMode, NeuralFrontierCapabilityResource, NeuralRenderFrontierBevyPlugin,
    UpdateNeuralFrontierConfigCommand, ValidateDiffusionManifestCommand,
    build_neural_solari_lighting, evaluate_frontier_solari_bridge,
    required_frontier_solari_features,
};

#[test]
fn plugin_initializes_headless_without_render_app() {
    let mut app = App::new();
    app.add_plugins(NeuralRenderFrontierBevyPlugin::with_solari());
    app.update();

    let res = app.world().resource::<NeuralFrontierCapabilityResource>();
    assert_eq!(
        res.backend_mode,
        NeuralFrontierBackendMode::HeadlessSoftware
    );
    assert!(!res.solari_supported);
    assert_eq!(res.dvsm_kv_cache_bytes, 0);
    assert!(res.dvsm_flops_per_ray > 0);
    assert_eq!(res.coop_vec_tile_width, 8);
}

#[test]
fn solari_bridge_probe_evaluates_required_features() {
    let required = required_frontier_solari_features();
    let (mode_empty, supported_empty, missing_empty) =
        evaluate_frontier_solari_bridge(WgpuFeatures::empty());
    assert_eq!(
        mode_empty,
        NeuralFrontierBackendMode::DeferredPbrNeuralFallback
    );
    assert!(!supported_empty);
    assert!(!missing_empty.is_empty());

    let (mode_full, supported_full, missing_full) = evaluate_frontier_solari_bridge(required);
    assert_eq!(mode_full, NeuralFrontierBackendMode::SolariNeuralAssisted);
    assert!(supported_full);
    assert!(missing_full.is_empty());

    let lighting = build_neural_solari_lighting(false, 2);
    assert!(!lighting.restir);
    assert_eq!(lighting.max_bounces, 2);
}

#[test]
fn nonzero_kv_cache_fails_closed_and_manifest_validates() {
    let mut app = App::new();
    app.add_plugins(NeuralRenderFrontierBevyPlugin::default());

    app.world_mut()
        .write_message(UpdateNeuralFrontierConfigCommand {
            dvsm_config: DvsmFastWeightConfig {
                kv_cache_bytes: 32,
                ..DvsmFastWeightConfig::default()
            },
            splat_config: MultiLayerReservoirSplatConfig::default(),
            probe_wgpu_features: None,
        });
    app.update();

    {
        let res = app.world().resource::<NeuralFrontierCapabilityResource>();
        assert!(res.last_error.is_some());
        assert_eq!(res.dvsm_kv_cache_bytes, 0);
    }

    app.world_mut()
        .write_message(ValidateDiffusionManifestCommand {
            asset_id: "penacony_card_01".to_owned(),
            width: 256,
            height: 358,
            presets: vec![
                ForwardRelightPreset::BelobogTwilight,
                ForwardRelightPreset::PenaconyNeon,
            ],
            diffusion_steps: 12,
            seed: 42,
        });
    app.update();

    let res = app.world().resource::<NeuralFrontierCapabilityResource>();
    assert!(res.last_error.is_none());
    assert!(res.last_manifest_digest.is_some());
    assert_eq!(res.last_manifest_pass_count, 2);
}

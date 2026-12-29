#![cfg(feature = "solari-live")]

use std::collections::BTreeSet;

use bevy::color::ColorToComponents;
use bevy::light::{DirectionalLight, GlobalAmbientLight};
use bevy::prelude::App;
use bevy::render::settings::WgpuFeatures;
use ef_solari_lighting::{
    ActivePlanetarySolariPreset, EfSolariLivePlugin, PlanetaryDestination, SolariCapabilityReport,
    SolariFallbackMode, SolariLiveConfig, SwitchPlanetarySolariPreset,
    apply_reduced_motion_calm_lock, destination_solari_preset, destination_solari_preset_digest,
    inspect_solari_wgpu_support, required_solari_wgpu_features,
};

fn build_headless_solari_app(force_pbr_fallback: bool) -> App {
    let mut app = App::new();
    let config = SolariLiveConfig {
        force_pbr_fallback,
        ..SolariLiveConfig::default()
    };
    app.add_plugins(EfSolariLivePlugin { config });
    app.finish();
    app.world_mut().spawn(DirectionalLight::default());
    app
}

fn assert_approx(actual: f32, expected: f32, label: &str) {
    assert!(
        (actual - expected).abs() < 1.0e-3,
        "{label}: expected {expected}, got {actual}"
    );
}

#[test]
fn all_six_planetary_destinations_switch_deterministically() {
    let mut app = build_headless_solari_app(false);
    let mut seen_digests = BTreeSet::new();
    let mut seen_illuminances = BTreeSet::new();

    for (idx, dest) in PlanetaryDestination::ALL.into_iter().enumerate() {
        app.world_mut()
            .write_message(SwitchPlanetarySolariPreset::new(dest));
        app.update();

        let expected = destination_solari_preset(dest);
        let expected_digest = destination_solari_preset_digest(&expected);
        let active = app.world().resource::<ActivePlanetarySolariPreset>();
        let live_config = app.world().resource::<SolariLiveConfig>();
        let ambient = app.world().resource::<GlobalAmbientLight>();

        assert_eq!(active.destination, dest);
        assert_eq!(active.preset, expected);
        assert!(!active.reduced_motion_locked);
        assert_eq!(active.preset_digest, expected_digest);
        assert_eq!(active.switch_count, (idx + 1) as u64);

        assert_eq!(live_config.active_destination, dest);
        assert!(!live_config.reduced_motion_locked);
        assert!(!live_config.force_pbr_fallback);
        assert_approx(
            live_config.key_illuminance_lux,
            expected.key_illuminance_lux,
            "live_config.key_illuminance_lux",
        );
        assert_eq!(live_config.key_color_rgb, expected.key_sun_rgb);
        assert_approx(
            live_config.exposure_ev,
            expected.bounds.exposure_ev,
            "live_config.exposure_ev",
        );
        assert_approx(
            live_config.contrast,
            expected.bounds.contrast,
            "live_config.contrast",
        );

        let ambient_rgb = ambient.color.to_linear().to_f32_array();
        assert_approx(
            ambient_rgb[0],
            live_config.ambient_color_rgb[0],
            "ambient.r",
        );
        assert_approx(
            ambient_rgb[1],
            live_config.ambient_color_rgb[1],
            "ambient.g",
        );
        assert_approx(
            ambient_rgb[2],
            live_config.ambient_color_rgb[2],
            "ambient.b",
        );
        assert_approx(
            ambient.brightness,
            live_config.ambient_brightness,
            "ambient.brightness",
        );
        let active_digest = active.preset_digest;

        let mut query = app.world_mut().query::<&DirectionalLight>();
        let lights: Vec<&DirectionalLight> = query.iter(app.world()).collect();
        assert_eq!(lights.len(), 1);
        let dir = lights[0];
        assert_approx(
            dir.illuminance,
            expected.key_illuminance_lux,
            "directional.illuminance",
        );
        assert!(dir.shadow_maps_enabled);
        assert!(dir.contact_shadows_enabled);
        let dir_rgb = dir.color.to_linear().to_f32_array();
        assert_approx(dir_rgb[0], expected.key_sun_rgb[0], "directional.r");
        assert_approx(dir_rgb[1], expected.key_sun_rgb[1], "directional.g");
        assert_approx(dir_rgb[2], expected.key_sun_rgb[2], "directional.b");

        assert!(seen_digests.insert(active_digest));
        assert!(seen_illuminances.insert(dir.illuminance.to_bits()));
    }

    assert_eq!(seen_digests.len(), 6);
    assert_eq!(seen_illuminances.len(), 6);
}

#[test]
fn reduced_motion_calm_lock_enforced_across_all_six_destinations() {
    let mut app = build_headless_solari_app(false);

    for dest in PlanetaryDestination::ALL {
        let base = destination_solari_preset(dest);
        let expected_calm = apply_reduced_motion_calm_lock(&base);

        app.world_mut()
            .write_message(SwitchPlanetarySolariPreset::with_reduced_motion(dest, true));
        app.update();

        let active = app.world().resource::<ActivePlanetarySolariPreset>();
        let live_config = app.world().resource::<SolariLiveConfig>();
        let ambient = app.world().resource::<GlobalAmbientLight>();

        assert_eq!(active.destination, dest);
        assert!(active.reduced_motion_locked);
        assert_eq!(active.preset, expected_calm);
        assert_eq!(active.preset.ambient_pulse_hz, 0.0);
        assert_eq!(active.preset.env_rotation_deg_per_sec, 0.0);
        assert_eq!(active.preset.bounds.max_strobe_hz, 0.0);
        assert!(active.preset.bounds.contrast <= active.preset.bounds.max_contrast_calm);
        assert!(active.preset.bounds.max_bloom_intensity <= 0.15);

        assert!(live_config.reduced_motion_locked);
        assert!(!live_config.restir);
        assert_eq!(live_config.max_strobe_hz, 0.0);
        assert!(live_config.max_bloom_intensity <= 0.15);
        assert!(live_config.contrast <= expected_calm.bounds.max_contrast_calm);
        assert_approx(
            ambient.brightness,
            live_config.ambient_brightness,
            "calm ambient.brightness",
        );

        let base_config = SolariLiveConfig::from_planetary_preset(&base, false);
        assert!(
            live_config.ambient_brightness >= base_config.ambient_brightness - 1.0e-3,
            "calm contrast clamp should soften shadows (not darken ambient)"
        );
    }

    // Disengaging calm lock restores nominal preset bounds.
    app.world_mut()
        .write_message(SwitchPlanetarySolariPreset::new(
            PlanetaryDestination::PenaconyDreamscape,
        ));
    app.update();
    let active = app.world().resource::<ActivePlanetarySolariPreset>();
    let live_config = app.world().resource::<SolariLiveConfig>();
    assert!(!active.reduced_motion_locked);
    assert!(!live_config.reduced_motion_locked);
    assert!(live_config.max_strobe_hz > 0.0);
    assert!(live_config.restir);
}

#[test]
fn fallback_mode_preserves_flag_and_still_updates_lights() {
    let mut app = build_headless_solari_app(true);
    let report = app.world().resource::<SolariCapabilityReport>();
    assert!(!report.hardware_rt_supported);
    assert!(!report.solari_plugins_active);
    assert_eq!(
        report.fallback_mode,
        SolariFallbackMode::DeferredPbrFallback
    );

    app.world_mut()
        .write_message(SwitchPlanetarySolariPreset::new(
            PlanetaryDestination::AmphoreusDawn,
        ));
    app.update();

    let expected = destination_solari_preset(PlanetaryDestination::AmphoreusDawn);
    let live_config = app.world().resource::<SolariLiveConfig>();
    let active = app.world().resource::<ActivePlanetarySolariPreset>();
    assert!(live_config.force_pbr_fallback);
    assert!(!live_config.restir);
    assert_eq!(active.destination, PlanetaryDestination::AmphoreusDawn);
    assert_approx(
        live_config.key_illuminance_lux,
        expected.key_illuminance_lux,
        "fallback key_illuminance_lux",
    );

    let mut query = app.world_mut().query::<&DirectionalLight>();
    let dir = query.single(app.world()).expect("single directional light");
    assert_approx(
        dir.illuminance,
        expected.key_illuminance_lux,
        "fallback directional.illuminance",
    );
}

#[test]
fn capability_reporting_stays_intact_for_supported_and_fallback_paths() {
    let required = required_solari_wgpu_features();
    assert!(!required.is_empty());

    let supported = inspect_solari_wgpu_support(required, false);
    assert!(supported.hardware_rt_supported);
    assert!(supported.solari_plugins_active);
    assert!(supported.missing_wgpu_features.is_empty());
    assert_eq!(supported.fallback_mode, SolariFallbackMode::HardwareSolari);

    let forced_fallback = inspect_solari_wgpu_support(required, true);
    assert!(forced_fallback.hardware_rt_supported);
    assert!(!forced_fallback.solari_plugins_active);
    assert_eq!(
        forced_fallback.fallback_mode,
        SolariFallbackMode::DeferredPbrFallback
    );

    let unsupported = inspect_solari_wgpu_support(WgpuFeatures::empty(), false);
    assert!(!unsupported.hardware_rt_supported);
    assert!(!unsupported.solari_plugins_active);
    assert!(!unsupported.missing_wgpu_features.is_empty());
    assert_eq!(
        unsupported.fallback_mode,
        SolariFallbackMode::DeferredPbrFallback
    );

    let headless = build_headless_solari_app(false);
    let report = headless.world().resource::<SolariCapabilityReport>();
    assert_eq!(
        report.fallback_mode,
        SolariFallbackMode::DeferredPbrFallback
    );
    assert_eq!(
        report.missing_wgpu_features,
        vec!["RenderDeviceUnavailable".to_owned()]
    );
}

#[test]
fn plugin_from_planetary_preset_and_same_frame_last_write_wins() {
    let mut app = App::new();
    app.add_plugins(EfSolariLivePlugin::from_planetary_preset(
        PlanetaryDestination::XianzhouLuofu,
        true,
    ));
    app.finish();
    app.world_mut().spawn(DirectionalLight::default());

    let initial = app.world().resource::<ActivePlanetarySolariPreset>();
    assert_eq!(initial.destination, PlanetaryDestination::XianzhouLuofu);
    assert!(initial.reduced_motion_locked);
    assert_eq!(initial.switch_count, 0);

    app.world_mut()
        .write_message(SwitchPlanetarySolariPreset::new(
            PlanetaryDestination::BelobogEternalFreeze,
        ));
    app.world_mut()
        .write_message(SwitchPlanetarySolariPreset::new(
            PlanetaryDestination::AstralExpressCosmos,
        ));
    app.update();

    let after = app.world().resource::<ActivePlanetarySolariPreset>();
    assert_eq!(after.destination, PlanetaryDestination::AstralExpressCosmos);
    assert!(!after.reduced_motion_locked);
    assert_eq!(after.switch_count, 1);
}

#[test]
fn live_presets_and_docs_are_pure_ascii_and_spoiler_free() {
    let forbidden = String::from_utf8(vec![b'n', b'i', b'h', b'i', b'l', b'u', b'x']).unwrap();
    let mut app = build_headless_solari_app(false);

    for dest in PlanetaryDestination::ALL {
        app.world_mut()
            .write_message(SwitchPlanetarySolariPreset::new(dest));
        app.update();

        let active = app.world().resource::<ActivePlanetarySolariPreset>();
        let live_config = app.world().resource::<SolariLiveConfig>();
        let active_json = serde_json::to_string(active).expect("serialize active preset");
        let config_json = serde_json::to_string(live_config).expect("serialize live config");

        assert!(active_json.is_ascii(), "non-ASCII in active preset JSON");
        assert!(config_json.is_ascii(), "non-ASCII in live config JSON");
        assert!(!active_json.to_ascii_lowercase().contains(&forbidden));
        assert!(!config_json.to_ascii_lowercase().contains(&forbidden));
    }

    let doc = include_str!("../../../docs/game/SOLARI_LIVE_PLANETARY_LIGHTING.md");
    assert!(doc.is_ascii(), "documentation must be pure ASCII");
    assert!(!doc.to_ascii_lowercase().contains(&forbidden));
}

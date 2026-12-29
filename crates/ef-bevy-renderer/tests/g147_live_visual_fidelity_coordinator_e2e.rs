//! G147.5 E2E QA suite for `ef-bevy-renderer` unified live 3D visual fidelity coordinator:
//! - Headless Bevy `MinimalPlugins` plugin registration and twin-App determinism
//! - Strict finite clamping under adversarial `NaN`/`Inf`/`1e30`/`-1e30` inputs
//! - Weather wetness monotonicity, GemCAD specular weighting, LDR emissive clamp,
//!   and `0 ms` reduced-motion settle
//! - Direct bridge from `ef_bevy_table_3d::TabletopLiveMaterialDescriptor`

#![forbid(unsafe_code)]

use bevy::MinimalPlugins;
use bevy::prelude::App;
use ef_bevy_renderer::{
    VisualFidelityCoordinatorPlugin, VisualFidelityFrameUniforms, VisualFidelityInput,
};
use ef_bevy_table_3d::{
    BRIDGE_REDUCED_MOTION_FLASH_CAP, TabletopLiveMaterialInput, TabletopMaterialProfileKind,
    build_tabletop_live_material_descriptor,
};

#[test]
fn headless_bevy_plugin_steps_deterministically_across_twin_apps() {
    let run_app = || {
        let mut app = App::new();
        let _ = app
            .add_plugins(MinimalPlugins)
            .add_plugins(VisualFidelityCoordinatorPlugin)
            .insert_resource(VisualFidelityInput {
                rain_intensity: 0.78,
                thunder_distance_m: 686.0,
                lightning_flash: 0.65,
                gem_brilliance: 0.90,
                gem_fire: 0.60,
                gem_scintillation: 0.75,
                intaglio_relief_depth: 0.80,
                is_reverse_intaglio: true,
                ..VisualFidelityInput::default()
            });
        for _ in 0..32 {
            app.update();
        }
        *app.world().resource::<VisualFidelityFrameUniforms>()
    };

    let a = run_app();
    let b = run_app();
    assert!(a.all_finite_and_bounded());
    assert_eq!(a.frame_index, 32);
    assert_eq!(b.frame_index, 32);
    assert_eq!(a.weather.rain_intensity, b.weather.rain_intensity);
    assert_eq!(a.gem.foil_specular_weight, b.gem.foil_specular_weight);
    assert!((a.weather.thunder_delay_ms - 2_000.0).abs() < 1.0e-3);
}

#[test]
fn adversarial_nan_inf_and_extreme_inputs_stay_finite_and_bounded() {
    let poisoned = VisualFidelityInput {
        rain_intensity: f32::NAN,
        thunder_distance_m: 1.0e30,
        lightning_flash: f32::INFINITY,
        gem_brilliance: f32::NEG_INFINITY,
        gem_fire: 1.0e30,
        gem_scintillation: f32::NAN,
        gem_ior: -1.0e30,
        gem_dispersion: f32::INFINITY,
        intaglio_relief_depth: f32::NAN,
        is_reverse_intaglio: true,
        emissive_hdr_rgb: [f32::NAN, 1.0e30, f32::NEG_INFINITY],
        denier: f32::INFINITY,
        sheer_transmission: f32::NAN,
        skindentation_depth_mm: 1.0e30,
        hair_anisotropy_shift: -1.0e30,
        exposure_ev: f32::INFINITY,
        gi_bounce_budget: u8::MAX,
        ldr_safe: true,
        reduced_motion: true,
    };

    let mut u1 = VisualFidelityFrameUniforms::default();
    let mut u2 = VisualFidelityFrameUniforms::default();
    u1.step(f32::NAN, &poisoned);
    u2.step(f32::NAN, &poisoned);
    assert_eq!(u1, u2);
    assert_eq!(u1.digest_u64, u2.digest_u64);
    assert!(u1.all_finite_and_bounded());
    assert!(u1.gem.emissive_rgb.iter().all(|c| *c <= 1.0));
    assert!(u1.weather.effective_flash <= BRIDGE_REDUCED_MOTION_FLASH_CAP);
    assert_eq!(u1.weather.ripple_amp, 0.0);
    assert_eq!(u1.weather.drip_phase_velocity, 0.0);
    assert_eq!(u1.weather.drip_phase, 0.0);
}

#[test]
fn wetness_monotonicity_ldr_clamp_and_tabletop_bridge_hold() {
    let dry = VisualFidelityFrameUniforms::from_input(
        &VisualFidelityInput {
            rain_intensity: 0.0,
            ..VisualFidelityInput::default()
        },
        0.0,
        1.0 / 60.0,
        1,
    );
    let wet = VisualFidelityFrameUniforms::from_input(
        &VisualFidelityInput {
            rain_intensity: 0.9,
            emissive_hdr_rgb: [2.0, 1.0, 0.5],
            ldr_safe: true,
            ..VisualFidelityInput::default()
        },
        0.2,
        1.0 / 60.0,
        2,
    );
    assert!(wet.weather.clearcoat_weight > dry.weather.clearcoat_weight);
    assert!(wet.weather.skin_roughness < dry.weather.skin_roughness);
    assert!(wet.weather.cloth_albedo_scale < dry.weather.cloth_albedo_scale);
    assert!(wet.weather.fog_density > dry.weather.fog_density);
    assert!((wet.gem.emissive_rgb[0] - 1.0).abs() < 1.0e-6);
    assert!((wet.gem.emissive_rgb[1] - 0.5).abs() < 1.0e-6);
    assert!((wet.gem.emissive_rgb[2] - 0.25).abs() < 1.0e-6);

    let desc = build_tabletop_live_material_descriptor(&TabletopLiveMaterialInput {
        profile_kind: TabletopMaterialProfileKind::IntaglioRelief,
        wetness: 0.65,
        intaglio_relief_um: 1_500,
        is_reverse_intaglio: true,
        reduced_motion: true,
        lightning_flash: 1.0,
        ..TabletopLiveMaterialInput::default()
    });
    let bridged = VisualFidelityFrameUniforms::from_tabletop_live_material(&desc);
    assert!(bridged.all_finite_and_bounded());
    assert!(bridged.gem.is_reverse_intaglio);
    assert_eq!(bridged.weather.ripple_amp, 0.0);
    assert!(bridged.weather.effective_flash <= BRIDGE_REDUCED_MOTION_FLASH_CAP);
}

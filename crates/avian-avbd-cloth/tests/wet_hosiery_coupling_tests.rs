#![forbid(unsafe_code)]
//! Integration tests for wetness-coupled hosiery skindentation, garter-strap
//! tension creep, skin-clinging friction, and jiggle damping.

use avian_avbd_cloth::{
    SkindentationContactBuffer, SkindentationContactVertex, WET_HOSIERY_KANI_HARNESS_COUNT,
    WetHosieryCouplingParams, apply_wet_skindentation_scale, compute_garter_tension_n,
    compute_skindentation_depth_m, compute_wet_effective_mass_kg, compute_wet_hosiery_response,
    compute_wet_jiggle_damping,
};
use bevy_weather_core::CharacterWetnessState;

#[test]
fn wet_hosiery_increases_mass_damping_friction_and_softens_elastic_modulus() {
    assert_eq!(WET_HOSIERY_KANI_HARNESS_COUNT, 3);
    let params = WetHosieryCouplingParams::default();
    let dry = CharacterWetnessState::dry();
    let mut soaked = CharacterWetnessState::dry();
    soaked.bodice_wicking_level = 0.92;
    soaked.skirt_hem_wetness = 0.96;
    soaked.ground_puddle_wetness = 0.85;

    let r_dry = compute_wet_hosiery_response(&dry, 0.22, 0.4, &params);
    let r_wet = compute_wet_hosiery_response(&soaked, 0.22, 0.4, &params);

    assert!(r_wet.stocking_saturation > 0.85);
    assert!(r_wet.effective_mass_kg > r_dry.effective_mass_kg);
    assert!(r_wet.jiggle_damping > r_dry.jiggle_damping);
    assert!(r_wet.skin_friction > r_dry.skin_friction);
    assert!(r_wet.garter_elastic_modulus_scale < r_dry.garter_elastic_modulus_scale);
    assert!(r_wet.garter_tension_n >= r_dry.garter_tension_n);
    assert!(r_wet.garter_tension_n <= params.garter_tension_ceiling_n);
    assert!(r_wet.skindent_depth_m >= r_dry.skindent_depth_m);
    assert!(r_wet.skindent_depth_m <= params.max_skindent_depth_m);
}

#[test]
fn hostile_nan_and_inf_inputs_stay_strictly_bounded() {
    let params = WetHosieryCouplingParams::default();
    let mut bad = CharacterWetnessState::dry();
    bad.skirt_hem_wetness = f32::NAN;
    bad.bodice_wicking_level = f32::INFINITY;
    bad.ground_puddle_wetness = f32::NEG_INFINITY;

    let res = compute_wet_hosiery_response(&bad, f32::NAN, f32::INFINITY, &params);
    assert!(res.effective_mass_kg.is_finite() && res.effective_mass_kg > 0.0);
    assert!(res.jiggle_damping.is_finite() && res.jiggle_damping > 0.0);
    assert!(
        res.garter_tension_n.is_finite() && res.garter_tension_n <= params.garter_tension_ceiling_n
    );
    assert!(
        res.skindent_depth_m.is_finite() && res.skindent_depth_m <= params.max_skindent_depth_m
    );

    assert!(compute_wet_effective_mass_kg(f32::NAN, f32::INFINITY, f32::NAN) >= 0.001);
    assert!(compute_wet_jiggle_damping(f32::NAN, f32::INFINITY, f32::NAN) >= 0.05);
    assert!(compute_garter_tension_n(f32::INFINITY, f32::INFINITY, f32::INFINITY, 18.0) <= 18.0);
    assert!(compute_skindentation_depth_m(f32::INFINITY, 1.0, 18.0, 18.0, 0.0045) <= 0.0045);
}

#[test]
fn skindentation_buffer_scales_and_clamps_under_wet_load() {
    let params = WetHosieryCouplingParams::default();
    let mut soaked = CharacterWetnessState::dry();
    soaked.skirt_hem_wetness = 1.0;
    soaked.bodice_wicking_level = 1.0;
    let res = compute_wet_hosiery_response(&soaked, 0.25, 1.2, &params);

    let mut buf = SkindentationContactBuffer {
        frame_index: 1,
        vertices: vec![
            SkindentationContactVertex {
                pressure: 0.45,
                tangent: [1.0, 0.0, 0.0],
                trough_depth: 0.002,
                bulge_weight: 0.0018,
                area_stretch: 1.02,
                signed_distance_to_strap: -0.002,
            },
            SkindentationContactVertex {
                pressure: 0.95,
                tangent: [0.0, 0.0, 1.0],
                trough_depth: 0.01,
                bulge_weight: 0.009,
                area_stretch: 1.08,
                signed_distance_to_strap: -0.01,
            },
        ],
        peak_pressure: 0.95,
        max_trough_depth: 0.01,
        max_bulge_weight: 0.009,
        net_volume_delta_estimate: -0.0012,
    };
    apply_wet_skindentation_scale(&mut buf, &res, &params);
    assert!(buf.max_trough_depth <= params.max_skindent_depth_m);
    assert!(buf.peak_pressure <= 1.0);
    for v in &buf.vertices {
        assert!(v.trough_depth.is_finite());
        assert!(v.trough_depth >= 0.0);
        assert!(v.trough_depth <= params.max_skindent_depth_m);
        assert!(v.bulge_weight.is_finite());
        assert!(v.bulge_weight <= params.max_skindent_depth_m);
        assert!(v.pressure >= 0.0 && v.pressure <= 1.0);
    }
}

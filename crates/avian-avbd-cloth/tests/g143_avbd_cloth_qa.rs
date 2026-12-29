//! G143 QA tests for `avian-avbd-cloth` solver stability, non-finite dt
//! handling, soft-tissue jiggle reset safety, and wet-hosiery coupling bounds.

#![forbid(unsafe_code)]

use avian_avbd_cloth::{
    AvbdParams, AvbdSolver, ClothPanelSpec, SoftTissueJiggleChain, WetHosieryCouplingParams,
    compute_garter_tension_n, compute_skindentation_depth_m, compute_wet_effective_mass_kg,
    compute_wet_hosiery_response, compute_wet_jiggle_damping,
};
use bevy::math::Vec3;
use bevy_weather_core::CharacterWetnessState;

#[test]
fn avbd_grid_panel_steps_stably_and_ignores_non_finite_dt() {
    let spec = ClothPanelSpec {
        cols: 4,
        rows: 4,
        spacing: 0.08,
        origin: Vec3::new(0.0, 1.2, 0.0),
        vertex_mass: 0.05,
        stretch_stiffness: 1.0e4,
        bend_stiffness: 50.0,
    };
    let (mut solver, _tris) =
        AvbdSolver::grid_panel(spec, AvbdParams::default()).expect("grid panel builds cleanly");
    assert!(solver.step(f32::NAN, &[], None).all_finite);
    assert!(solver.step(-0.01, &[], None).all_finite);

    for _ in 0..20 {
        let stats = solver.step(1.0 / 120.0, &[], None);
        assert!(stats.all_finite);
    }
}

#[test]
fn soft_tissue_jiggle_chain_resets_cleanly_on_non_finite_or_large_dt() {
    let mut chain = SoftTissueJiggleChain::linear_chain(
        "qa_chain",
        Vec3::ZERO,
        Vec3::new(0.0, -0.05, 0.0),
        3,
        0.02,
    );
    assert!(chain.step(f32::NAN));
    assert!(chain.step(f32::INFINITY));
    assert!(chain.step(-0.5));
    assert!(chain.step(10.0));
    assert!(!chain.step(1.0 / 120.0));
    assert!(
        chain
            .nodes
            .iter()
            .all(|n| n.position.is_finite() && n.velocity.is_finite())
    );
}

#[test]
fn wet_hosiery_coupling_stays_finite_monotonic_and_capped() {
    let params = WetHosieryCouplingParams::default();
    assert!(compute_wet_effective_mass_kg(f32::NAN, f32::INFINITY, f32::NAN).is_finite());
    assert!(compute_wet_jiggle_damping(f32::NAN, f32::INFINITY, f32::NAN).is_finite());

    let tension =
        compute_garter_tension_n(f32::MAX, f32::MAX, 1.0, params.garter_tension_ceiling_n);
    assert!(tension.is_finite() && tension <= params.garter_tension_ceiling_n);
    let depth = compute_skindentation_depth_m(
        f32::MAX,
        1.0,
        tension,
        params.garter_tension_ceiling_n,
        params.max_skindent_depth_m,
    );
    assert!(depth.is_finite() && depth <= params.max_skindent_depth_m);

    let dry = compute_wet_hosiery_response(&CharacterWetnessState::dry(), 0.2, 1.0, &params);
    let mut soaked = CharacterWetnessState::dry();
    soaked.skirt_hem_wetness = 1.0;
    soaked.bodice_wicking_level = 1.0;
    soaked.ground_puddle_wetness = 1.0;
    let wet = compute_wet_hosiery_response(&soaked, 0.2, 1.0, &params);
    assert!(wet.effective_mass_kg > dry.effective_mass_kg);
    assert!(wet.jiggle_damping > dry.jiggle_damping);
    assert!(wet.skin_friction > dry.skin_friction);
    assert!(wet.garter_tension_n <= params.garter_tension_ceiling_n);
    assert!(wet.skindent_depth_m <= params.max_skindent_depth_m);
}

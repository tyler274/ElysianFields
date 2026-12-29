#![forbid(unsafe_code)]
//! Regression tests for the G140 audit of `ef-neural-render-frontier`.

use ef_cloth_hair_sim::HosieryPreset;
use ef_neural_render_frontier::lss::MAX_LSS_HOSIERY_CORDS;
use ef_neural_render_frontier::{
    CoopVecBrdfMlp, ForwardRelightPass, ForwardRelightPreset, FrontierError, LssSegment,
    MaterialFibreKind, build_lss_hosiery_cords,
};

#[test]
fn coop_vec_brdf_validate_rejects_overflowing_hidden_dim_without_panic() {
    let mut mlp = CoopVecBrdfMlp::for_material(MaterialFibreKind::SilkFiber);
    // Largest multiple of 8 fits usize, yet multiplying by input_dim (8) overflows usize.
    mlp.hidden_dim = (usize::MAX / 8) * 8;
    assert!(matches!(
        mlp.validate(),
        Err(FrontierError::InvalidConfig(_))
    ));
}

#[test]
fn forward_relight_pass_validate_rejects_overflowing_key_light_dir() {
    let mut pass = ForwardRelightPass::from_preset(ForwardRelightPreset::BelobogTwilight, 42);
    pass.key_light_dir = [f32::MAX, 0.0, 0.0];
    assert!(matches!(
        pass.validate(),
        Err(FrontierError::InvalidManifest(_))
    ));
}

#[test]
fn lss_aabb_rejects_non_finite_overflow_bounds() {
    let seg = LssSegment {
        p0: [f32::MAX, 0.0, 0.0],
        r0: f32::MAX,
        p1: [0.0, 0.0, 0.0],
        r1: 0.1,
        strand_id: 1,
    };
    assert!(matches!(seg.aabb(), Err(FrontierError::NonFiniteOutput(_))));
}

#[test]
fn lss_hosiery_cords_enforces_upper_budget_cap() {
    let err = build_lss_hosiery_cords(
        HosieryPreset::FishnetFine,
        [0.0, 0.0, 0.0],
        0.5,
        MAX_LSS_HOSIERY_CORDS + 1,
        0,
    )
    .expect_err("over-cap cord_count must fail closed");
    assert!(matches!(
        err,
        FrontierError::BudgetExceeded {
            resource: "hosiery_cords",
            requested,
            limit: MAX_LSS_HOSIERY_CORDS,
        } if requested == MAX_LSS_HOSIERY_CORDS + 1
    ));
}

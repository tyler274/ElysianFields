#![forbid(unsafe_code)]

use bevy_wesl_hosiery::{
    SkindentationParams, evaluate_dual_lobe_sheen, evaluate_skindentation_profile,
    evaluate_wetness_albedo,
};

#[test]
fn hosiery_rgb_and_dual_lobe_sheen_clamp_negatives_and_non_finite() {
    let wet = evaluate_wetness_albedo([-1.5, f32::NAN, f32::INFINITY], 0.8, true);
    assert!(
        wet.diffuse_albedo
            .iter()
            .all(|c| c.is_finite() && *c >= 0.0)
    );

    let skin = evaluate_skindentation_profile(
        0.5,
        &SkindentationParams::default(),
        [-0.2, 0.7, 0.6],
        [0.9, -0.4, f32::NAN],
    );
    assert!(skin.sss_tint.iter().all(|c| c.is_finite() && *c >= 0.0));
    assert!(skin.contact_ao.is_finite() && (0.15..=1.0).contains(&skin.contact_ao));

    let sheen = evaluate_dual_lobe_sheen(0.5, 0.1, 0.8, -5.0, -2.0, 0.5);
    assert!(sheen.is_finite() && sheen >= 0.0);
}

#![forbid(unsafe_code)]
//! Regression tests for `ef-diff-render` audit findings.

use ef_diff_render::{
    CanonicalDiffScene, RenderMode, RgbaFrame, oklab_delta_e, render_canonical_scene,
};

#[test]
fn oklab_delta_e_handles_non_finite_and_extreme_values() {
    assert_eq!(oklab_delta_e([f32::NAN, 0.0, 0.0], [0.0, 0.0, 0.0]), 0.0);
    assert_eq!(
        oklab_delta_e([0.0, f32::INFINITY, 0.0], [0.0, 0.0, 0.0]),
        0.0
    );
    let extreme = oklab_delta_e([f32::MAX, 0.0, 0.0], [-f32::MAX, 0.0, 0.0]);
    assert!(extreme.is_finite());
    assert!(extreme > 0.0);
}

#[test]
fn rgba_frame_get_uses_checked_index_math_on_unvalidated_dims() {
    let frame = RgbaFrame {
        width: u32::MAX,
        height: u32::MAX,
        pixels: vec![[1, 2, 3, 4]],
    };
    assert_eq!(frame.get(0, 0), Some([1, 2, 3, 4]));
    assert_eq!(frame.get(10, u32::MAX - 1), None);
}

#[test]
fn boss_summon_extreme_perturbation_tonemaps_without_nan() {
    let (srgb, _hdr) = render_canonical_scene(
        CanonicalDiffScene::BossSummonVfxBloom,
        RenderMode::Tier1PathTrace,
        8,
        f32::MAX,
    )
    .expect("extreme perturbation renders cleanly");
    assert_eq!(srgb.pixels.len(), 64);
    for px in &srgb.pixels {
        assert_eq!(px[3], 255);
    }
}

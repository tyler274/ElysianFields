#![forbid(unsafe_code)]
//! Regression tests for the G140 audit of `ef-board-clarity-governor`.

use ef_arena_table_ux::{
    Board3dBudget, NormalizedRect, TacticalClarityMode, build_battlefield_layout,
};
use ef_arena_telemetry_hud::WCAG_AA_MIN_CONTRAST_X100;
use ef_board_clarity_governor::{
    BRIGHT_SUMMON_BACKDROP_HEX, DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION, HaloTargetRole,
    SummonSilhouetteInput, clamp_summon_silhouettes, select_contrast_halo_for_backdrop,
};
use ef_mtg_rules::PlayerId;

#[test]
fn contrast_halo_sanitizes_non_finite_and_negative_stroke_width() {
    for bad_stroke in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -3.0] {
        let spec = select_contrast_halo_for_backdrop(
            HaloTargetRole::CardTitle,
            'W',
            "sun",
            "#F8FAFC",
            BRIGHT_SUMMON_BACKDROP_HEX,
            WCAG_AA_MIN_CONTRAST_X100,
            bad_stroke,
        )
        .expect("halo spec");
        assert!(spec.halo_stroke_px.is_finite());
        assert_eq!(spec.halo_stroke_px, 0.0);
    }
}

#[test]
fn occlusion_clamping_handles_non_finite_silhouette_bounds_cleanly() {
    let layout = build_battlefield_layout(
        PlayerId(1),
        &[],
        &ef_arena_table_ux::cluster_permanents(
            &[],
            &Board3dBudget::default(),
            TacticalClarityMode::Cinematic3d,
        ),
        ef_arena_table_ux::CameraFocusTarget::Overview,
    );
    let silhouettes = [SummonSilhouetteInput {
        silhouette_id: 99,
        label: "NonFinite".to_owned(),
        bounds: NormalizedRect {
            x: f32::NAN,
            y: 0.0,
            width: f32::INFINITY,
            height: 1.0,
        },
        requested_opacity: f32::NAN,
        requested_elevation: f32::INFINITY,
        is_priority_target: true,
    }];
    let report = clamp_summon_silhouettes(
        &layout,
        TacticalClarityMode::Cinematic3d,
        false,
        &silhouettes,
        DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION,
    )
    .expect("occlusion report");
    assert!(report.peak_zone_occlusion_fraction.is_finite());
    assert!(report.all_within_occlusion_budget);
    assert_eq!(report.silhouettes[0].overlap_fraction, 0.0);
    assert_eq!(report.silhouettes[0].clamped_opacity, 0.0);
    assert_eq!(report.silhouettes[0].clamped_elevation, 0.0);
}

#[test]
fn board_clarity_governor_src_tree_is_pure_ascii() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(&src_dir).expect("read src dir") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let bytes = std::fs::read(&path).expect("read rs file");
            assert!(
                bytes.is_ascii(),
                "non-ASCII byte detected in {}",
                path.display()
            );
        }
    }
}

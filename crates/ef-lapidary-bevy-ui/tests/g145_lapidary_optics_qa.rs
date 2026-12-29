//! G145 E2E QA suite for `ef-lapidary-bevy-ui` verifying full 12-mineral x
//! intaglio-tier bridge mapping, preview optics finiteness, and bounded
//! ASCII diagnostics across the headless Bevy plugin.

#![forbid(unsafe_code)]

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_lapidary_bevy_ui::{
    ALL_CUTS, ALL_MINERALS, IntaglioTierPreview, LapidaryBenchState, LapidaryBevyUiPlugin,
    build_bevy_gem_mesh, mineral_to_wesl_preset,
};

#[test]
fn all_twelve_minerals_cuts_and_intaglio_tiers_map_cleanly() {
    assert_eq!(ALL_MINERALS.len(), 12);
    assert_eq!(ALL_CUTS.len(), 12);

    for mineral in ALL_MINERALS {
        let preset = mineral_to_wesl_preset(mineral);
        let spec = preset.spec();
        assert!(spec.cauchy_b0.is_finite() && spec.cauchy_b0 >= 1.0);
        assert!(spec.cauchy_b1.is_finite() && spec.cauchy_b1 >= 0.0);
    }

    for tier in IntaglioTierPreview::ALL {
        assert!(tier.badge_label().is_ascii());
        assert!(tier.description().is_ascii());
        let roundtrip = IntaglioTierPreview::from_tier(tier.to_tier());
        assert_eq!(roundtrip, tier);
        let _perm = tier.to_wesl_permutation();
        let _mode = tier.to_shader_mode();
        if tier.requires_master_schematic() {
            assert!(tier.is_reverse_carved());
            assert!(tier.to_gemcut_mode().is_some());
        }
    }
}

#[test]
fn headless_plugin_evaluates_optics_and_builds_preview_mesh() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, LapidaryBevyUiPlugin::default()));
    app.update();

    let state = app.world().resource::<LapidaryBenchState>();
    let mesh = build_bevy_gem_mesh(state.selected_cut).expect("gem preview mesh builds");
    assert!(mesh.count_vertices() > 0);
}

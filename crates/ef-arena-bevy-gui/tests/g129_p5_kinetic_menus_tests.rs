//! Headless Bevy `0.20.1` integration tests for `PunkCutout` kinetic
//! desktop menus, starburst strips, slanted `-6 deg` callout rail, theme
//! switching, reduced-motion snap, and `1440x900` viewport fit invariants.

use bevy::prelude::QueryState;
use bevy_kinetic_ui::KineticThemeStyle;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, KineticCalloutRailMarker, KineticForegroundState,
    KineticModeCardMarker, KineticReducedMotionToggleMarker, KineticSpringControl,
    KineticStarburstStripMarker, KineticStyleSelection, KineticThemePillMarker, P5_CRIMSON,
    P5_SLANT_DEG, ReducedMotion, build_headless_arena_app, evaluate_kinetic_viewport_fit,
    p5_menu_palette,
};

#[test]
fn main_menu_spawns_p5_starburst_callout_rail_and_all_seven_mode_cards() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.world_mut()
        .resource_mut::<KineticForegroundState>()
        .set_style(KineticThemeStyle::PunkCutout);
    app.update();

    let world = app.world_mut();
    let mut starburst_q = world.query::<&KineticStarburstStripMarker>();
    assert_eq!(starburst_q.iter(world).count(), 1);

    let mut rail_q = world.query::<&KineticCalloutRailMarker>();
    assert_eq!(rail_q.iter(world).count(), 1);

    let mut card_q = world.query::<(&KineticModeCardMarker, &ArenaButtonAction)>();
    let mut card_indices: Vec<u8> = card_q.iter(world).map(|(m, _)| m.0).collect();
    card_indices.sort_unstable();
    assert_eq!(card_indices, vec![0, 1, 2, 3, 4, 5, 6]);

    let mut theme_pill_q = world.query::<&KineticThemePillMarker>();
    assert_eq!(theme_pill_q.iter(world).count(), 3);

    let mut rm_q = world.query::<&KineticReducedMotionToggleMarker>();
    assert_eq!(rm_q.iter(world).count(), 1);
}

#[test]
fn theme_presets_switch_live_and_reduced_motion_snaps_slant_to_zero() {
    let punk = p5_menu_palette(KineticThemeStyle::PunkCutout);
    let serif = p5_menu_palette(KineticThemeStyle::PainterlySerif);
    let orbit = p5_menu_palette(KineticThemeStyle::StickerOrbit);
    assert_eq!(punk.accent, P5_CRIMSON);
    assert_ne!(punk.accent, serif.accent);
    assert_ne!(punk.accent, orbit.accent);

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.world_mut()
        .resource_mut::<KineticStyleSelection>()
        .set(KineticThemeStyle::PunkCutout);
    app.world_mut().resource_mut::<ReducedMotion>().enabled = false;
    app.update();

    // Standard motion preserves -6 deg slanted callout card styling.
    let slanted_count = {
        let world = app.world_mut();
        let mut q: QueryState<(&KineticModeCardMarker, &KineticSpringControl)> = world.query();
        q.iter(world)
            .filter(|(_, ctrl)| (ctrl.base_skew_deg - P5_SLANT_DEG).abs() < 1.0e-3)
            .count()
    };
    assert_eq!(slanted_count, 7);

    // ReducedMotion snaps slant cleanly to 0 deg and keeps viewport fit clean at 1440x900.
    app.world_mut().resource_mut::<ReducedMotion>().enabled = true;
    app.update();

    let world = app.world_mut();
    let mut ctrl_q = world.query::<&KineticSpringControl>();
    let controls: Vec<&KineticSpringControl> = ctrl_q.iter(world).collect();
    let preset = KineticThemeStyle::PunkCutout.preset();
    let fit = evaluate_kinetic_viewport_fit(1440.0, 900.0, &preset, &controls);
    assert!(fit.is_ok(), "1440x900 viewport fit must pass: {fit:?}");

    let mut card_q = world.query::<(&KineticModeCardMarker, &KineticSpringControl)>();
    for (_, ctrl) in card_q.iter(world) {
        assert_eq!(ctrl.base_skew_deg, 0.0);
    }
}

#[test]
fn desktop_theme_switcher_cycles_all_three_presets_without_restarts() {
    let mut fg = KineticForegroundState::new(KineticThemeStyle::PunkCutout, false);
    assert_eq!(fg.style, KineticThemeStyle::PunkCutout);
    assert_eq!(fg.cycle_style(), KineticThemeStyle::PainterlySerif);
    assert_eq!(fg.cycle_style(), KineticThemeStyle::StickerOrbit);
    assert_eq!(fg.cycle_style(), KineticThemeStyle::PunkCutout);
    assert_eq!(fg.style_switch_count, 3);
}

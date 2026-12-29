//! G144.63 Bevy ECS integration QA tests:
//! 1. Audio Mixer renders the live `Dist: ... m | Delay: ... ms @ 343 m/s | ITD: L ... / R ...`
//!    thunder acoustics readout using canonical `343 m/s` and Woodworth ITD (`head_radius_m <= 0.15 m`),
//!    syncing live from `PendingThunderQueue` / `G144WeatherHudState` (`B0004`-safe, pure ASCII).
//! 2. Cosmetics & Playmats renders the live `P5 / Metaphor / ZZZ` Kinetic Theme summary pill
//!    with `#RRGGBB` palette hex tokens updating dynamically across theme switches (`B0004`-safe,
//!    pure ASCII).

#![forbid(unsafe_code)]

use std::time::Duration;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use bevy_kinetic_ui::KineticThemeStyle;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, CosmeticsThemeSummaryPillMarker,
    CosmeticsThemeSummaryTextMarker, DesktopHubTab, DesktopModeHubResource, KineticForegroundState,
    StemMixerThunderItdReadoutMarker, StemMixerThunderItdStripMarker,
    WOODWORTH_DEFAULT_HEAD_RADIUS_M, WOODWORTH_MAX_HEAD_RADIUS_M, build_headless_arena_app,
    compute_thunder_woodworth_itd_ms, format_cosmetics_kinetic_theme_summary,
    format_thunder_binaural_readout,
};
use ef_raytraced_audio_bevy::PendingThunderQueue;

fn assert_no_b0004_in_subtree(world: &bevy::ecs::world::World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            assert!(
                world.get::<Node>(entity).is_some(),
                "parent entity {entity:?} missing Node (B0004 risk)"
            );
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
    out
}

#[test]
fn audio_mixer_renders_thunder_distance_and_woodworth_itd_readout() {
    // Pure helper bounds & exact 343 m/s + Woodworth ITD checks (matching bevy-binaural-dsp).
    let (d0, delay0, l0, r0) =
        compute_thunder_woodworth_itd_ms(0.0, 0.0, WOODWORTH_DEFAULT_HEAD_RADIUS_M);
    assert_eq!((d0, delay0, l0, r0), (0, 0, 0.0, 0.0));

    let (d1, delay1, l1, r1) =
        compute_thunder_woodworth_itd_ms(1_715.0, -45.0, WOODWORTH_DEFAULT_HEAD_RADIUS_M);
    assert_eq!(d1, 1_715);
    assert_eq!(delay1, 5_000);
    assert_eq!(l1, 0.0);
    assert!(
        (r1 - 0.381).abs() < 0.005,
        "expected ~0.381 ms ITD, got {r1}"
    );

    // Huge / non-finite radius & distance clamp strictly.
    let (d_huge, delay_huge, l_huge, _) = compute_thunder_woodworth_itd_ms(99_999.0, 90.0, 10.0);
    let (_, _, l_max, _) =
        compute_thunder_woodworth_itd_ms(3_430.0, 90.0, WOODWORTH_MAX_HEAD_RADIUS_M);
    assert_eq!(d_huge, 3_430);
    assert_eq!(delay_huge, 10_000);
    assert!((l_huge - l_max).abs() < 1.0e-5);
    assert_eq!(
        compute_thunder_woodworth_itd_ms(f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
        (0, 0, 0.0, 0.0)
    );

    let formatted =
        format_thunder_binaural_readout(1_715.0, -45.0, WOODWORTH_DEFAULT_HEAD_RADIUS_M);
    assert!(formatted.is_ascii());
    assert!(formatted.contains("Dist: 1715 m"));
    assert!(formatted.contains("Delay: 5000 ms @ 343 m/s"));
    assert!(formatted.contains("ITD: L +0.000 ms / R +0.381 ms"));

    // Live ECS check inside Desktop AudioStemMixer panel.
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    let _entry = app
        .world_mut()
        .resource_mut::<PendingThunderQueue>()
        .schedule_thunder_from_bolt_world_pos([343.0, 1.6, 0.0], [0.0, 1.6, 0.0], 0.9, false);
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::AudioStemMixer;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .ui_revision += 1;
    app.update();

    let strip_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<StemMixerThunderItdStripMarker>, With<Node>)>();
        let strip = q.single(app.world()).expect("mixer thunder strip");
        assert_no_b0004_in_subtree(app.world(), strip)
    };
    assert!(strip_texts.iter().all(|t| t.is_ascii()));

    let readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<StemMixerThunderItdReadoutMarker>>();
        q.single(app.world())
            .expect("mixer thunder readout")
            .0
            .clone()
    };
    assert!(readout.contains("Dist: "));
    assert!(readout.contains("Delay: 1000 ms @ 343 m/s"));
    assert!(readout.contains("ITD: L "));
    assert!(readout.contains("/ R "));
}

#[test]
fn cosmetics_panel_renders_kinetic_theme_summary_pill_with_hex_readout() {
    let p5 = format_cosmetics_kinetic_theme_summary(KineticThemeStyle::PunkCutout);
    let metaphor = format_cosmetics_kinetic_theme_summary(KineticThemeStyle::PainterlySerif);
    let zzz = format_cosmetics_kinetic_theme_summary(KineticThemeStyle::StickerOrbit);
    for s in [&p5, &metaphor, &zzz] {
        assert!(s.is_ascii());
        assert!(s.contains("Accent #"));
        assert!(s.contains("Backdrop #"));
        assert!(s.contains("Ink #"));
    }
    assert!(p5.contains("P5 (PunkCutout)"));
    assert!(metaphor.contains("Metaphor (PainterlySerif)"));
    assert!(zzz.contains("ZZZ (StickerOrbit)"));
    assert_ne!(p5, metaphor);
    assert_ne!(metaphor, zzz);

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        app.world_mut()
            .resource_mut::<KineticForegroundState>()
            .set_style(KineticThemeStyle::PunkCutout);
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::CosmeticsPlaymats;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let pill_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<CosmeticsThemeSummaryPillMarker>, With<Node>)>();
        let pill = q.single(app.world()).expect("cosmetics theme pill");
        assert_no_b0004_in_subtree(app.world(), pill)
    };
    assert!(pill_texts.iter().all(|t| t.is_ascii()));

    let rendered_p5 = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<CosmeticsThemeSummaryTextMarker>>();
        q.single(app.world())
            .expect("cosmetics theme text")
            .0
            .clone()
    };
    assert_eq!(rendered_p5, p5);

    // Switch live theme to Metaphor -> readout updates on next rebuild.
    {
        app.world_mut()
            .resource_mut::<KineticForegroundState>()
            .set_style(KineticThemeStyle::PainterlySerif);
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let rendered_metaphor = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<CosmeticsThemeSummaryTextMarker>>();
        q.single(app.world()).expect("updated theme text").0.clone()
    };
    assert_eq!(rendered_metaphor, metaphor);
}

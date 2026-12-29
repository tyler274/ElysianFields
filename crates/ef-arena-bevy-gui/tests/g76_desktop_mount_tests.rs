//! Integration tests for G76 mounted crates in `ef-arena-bevy-gui`.

#![forbid(unsafe_code)]

use ef_arena_bevy_gui::{ArenaGuiLaunchConfig, build_headless_arena_app};
use ef_arena_bevy_gui::{DesktopHubTab, DesktopModeHubResource, G76UxResource};

#[test]
fn g76_desktop_resource_initializes_in_headless_app() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();
    let g76 = app.world().resource::<G76UxResource>();
    assert!(
        !g76.auto_tapper
            .basic_vs_utility_preview
            .highlighted_source_ids
            .is_empty()
    );
    assert!(!g76.arrows_enabled);
    assert_eq!(g76.onboarding_catalog.challenges.len(), 5);
}

#[test]
fn g76_desktop_arrows_have_unique_svg_ids_and_zero_missing_refs() {
    let mut g76 = G76UxResource::default();
    g76.toggle_targeting_arrows();
    assert!(g76.arrows_enabled);
    assert!(!g76.targeting_overlay.arrows.is_empty());
    let (dups, missing) = g76.audit_targeting_svg();
    assert_eq!(dups, 0);
    assert!(missing.is_empty());
    assert!(
        g76.targeting_overlay
            .svg_markup
            .contains("desktop-tabletop-")
    );
}

#[test]
fn g76_desktop_onboarding_mentors_and_skip_toggle() {
    let mut g76 = G76UxResource::default();
    let mentors: Vec<&str> = g76
        .onboarding_catalog
        .challenges
        .iter()
        .map(|c| c.mentor.name.as_str())
        .collect();
    assert_eq!(
        mentors,
        vec!["Gepard", "Dan Heng", "Kafka", "Himeko", "March 7th"]
    );
    let summary = g76.auto_tapper_summary_line();
    assert!(summary.contains("Auto-Tap:"));

    g76.toggle_full_control();
    assert!(g76.auto_tapper_summary_line().contains("FULL CONTROL"));

    let lesson_id = g76.onboarding_catalog.challenges[0].lessons[0]
        .lesson_id
        .clone();
    g76.complete_lesson(&lesson_id);
    assert!(
        g76.onboarding_progress
            .completed_lessons
            .contains(&lesson_id)
    );

    g76.toggle_veteran_skip();
    assert!(g76.veteran_skipped);
    assert_eq!(g76.onboarding_progress.skip_latency_ms, 0);

    let hub = DesktopModeHubResource {
        active_tab: DesktopHubTab::ColorChallenge,
        ..Default::default()
    };
    assert_eq!(hub.active_tab, DesktopHubTab::ColorChallenge);
}

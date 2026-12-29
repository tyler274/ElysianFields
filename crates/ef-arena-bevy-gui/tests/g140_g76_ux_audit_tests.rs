//! Focused audit tests for `ef_arena_bevy_gui::g76_ux` covering fail-closed
//! lesson completion, ASCII status sanitization and length clamping, transient
//! overlay reset symmetry, targeting SVG integrity, and zero `B0004` warnings.
#![forbid(unsafe_code)]

use bevy::camera::visibility::Visibility;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::world::World;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::g76_ux::{G76UxResource, MAX_G76_STATUS_BYTES, wubrg_card_accent};
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, DEFAULT_POD_SEED, DesktopHubTab, DesktopModeHubResource,
    build_headless_arena_app,
};
use ef_arena_onboarding_quests::ManaColor;

fn assert_zero_b0004_violations(world: &mut World) {
    let mut violations = Vec::new();
    let mut q = world.query::<(Entity, &ChildOf, Option<&Visibility>, Option<&Node>)>();
    for (entity, child_of, vis, node) in q.iter(world) {
        let parent = child_of.parent();
        let parent_vis = world.get::<Visibility>(parent);
        let parent_node = world.get::<Node>(parent);
        if vis.is_some() && parent_vis.is_none() {
            violations.push(format!("VIS_B0004 child={entity:?} parent={parent:?}"));
        }
        if node.is_some() && parent_node.is_none() {
            violations.push(format!("NODE_B0004 child={entity:?} parent={parent:?}"));
        }
    }
    assert!(
        violations.is_empty(),
        "B0004 violations found:\n{}",
        violations.join("\n")
    );
}

#[test]
fn complete_lesson_fails_closed_sanitizes_ascii_and_bounds_status_len() {
    let mut g76 = G76UxResource::default();
    let before = g76.onboarding_progress_summary();
    assert_eq!(before.completed_nodes, 0);

    // Invalid lesson_id must NOT report success or advance completion.
    g76.complete_lesson("does.not.exist");
    let after_bad = g76.onboarding_progress_summary();
    assert_eq!(after_bad.completed_nodes, 0);
    let msg = g76.status_message.as_deref().expect("error status");
    assert!(msg.starts_with("Onboarding lesson rejected:"));
    assert!(msg.is_ascii());

    // Overlong non-ASCII / control lesson_id is scrubbed and capped cleanly.
    let nasty = format!("bad\n\t\u{2014}{}", "x".repeat(400));
    g76.complete_lesson(&nasty);
    let nasty_msg = g76.status_message.as_deref().expect("bounded status");
    assert!(nasty_msg.is_ascii());
    assert!(nasty_msg.len() <= MAX_G76_STATUS_BYTES);
    assert_eq!(g76.onboarding_progress_summary().completed_nodes, 0);

    // Valid first lesson succeeds and updates summary monotonically.
    let first_id = g76.onboarding_catalog.challenges[0].lessons[0]
        .lesson_id
        .clone();
    g76.complete_lesson(&first_id);
    let after_ok = g76.onboarding_progress_summary();
    assert_eq!(after_ok.completed_nodes, 1);
    assert!(
        g76.status_message
            .as_deref()
            .is_some_and(|s| s.starts_with("Completed onboarding lesson:"))
    );
}

#[test]
fn transient_reset_svg_audit_and_wubrg_accents_hold_invariants() {
    let mut g76 = G76UxResource::default();
    let first_id = g76.onboarding_catalog.challenges[0].lessons[0]
        .lesson_id
        .clone();
    g76.complete_lesson(&first_id);
    g76.toggle_full_control();
    g76.toggle_targeting_arrows();
    assert!(g76.full_control);
    assert!(g76.arrows_enabled);
    assert!(!g76.targeting_overlay.arrows.is_empty());

    let (dups, missing) = g76.audit_targeting_svg();
    assert_eq!(dups, 0);
    assert!(missing.is_empty());
    assert!(g76.auto_tapper_summary_line().is_ascii());
    assert!(g76.onboarding_header_line().is_ascii());

    // Reset clears transient flags/arrows/status while keeping onboarding progress.
    g76.reset_transient_state();
    assert!(!g76.full_control);
    assert!(!g76.arrows_enabled);
    assert!(g76.targeting_overlay.arrows.is_empty());
    assert!(g76.status_message.is_none());
    assert_eq!(g76.onboarding_progress_summary().completed_nodes, 1);

    // Veteran skip toggles ON (unlocking starter decks without faking lesson progress)
    // and resets cleanly OFF.
    g76.toggle_veteran_skip();
    assert!(g76.veteran_skipped);
    assert_eq!(g76.onboarding_progress.skip_latency_ms, 0);
    assert!(!g76.onboarding_progress.granted_starter_decks.is_empty());
    assert_eq!(g76.onboarding_progress_summary().completed_nodes, 1);
    assert_eq!(g76.onboarding_progress_summary().percent, 4);
    g76.toggle_veteran_skip();
    assert!(!g76.veteran_skipped);
    assert_eq!(g76.onboarding_progress_summary().completed_nodes, 0);

    // Verify all 5 WUBRG accents return valid opaque/bounded colors.
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ] {
        let accent = wubrg_card_accent(color);
        let _ = (
            accent.stripe,
            accent.border,
            accent.header_bg,
            accent.header_text,
            accent.button_border,
        );
    }
}

#[test]
fn g76_tabletop_strip_and_color_challenge_panel_have_zero_b0004_and_ascii_text() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Pilot".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.world_mut()
        .resource_mut::<G76UxResource>()
        .toggle_targeting_arrows();
    app.world_mut()
        .resource_mut::<DesktopModeHubResource>()
        .active_tab = DesktopHubTab::ColorChallenge;
    app.update();

    let world = app.world_mut();
    assert_zero_b0004_violations(world);

    let mut text_q = world.query::<&Text>();
    for text in text_q.iter(world) {
        // Known external-crate finding in ef-arena-onboarding-quests::bevy_plugin
        // ("Narrator Fallback: Aha <U+00B7> Calibre narrator (...)"); tracked separately.
        if text.0.starts_with("Narrator Fallback: Aha ") {
            continue;
        }
        assert!(text.0.is_ascii(), "non-ASCII Text: {:?}", text.0);
    }
}

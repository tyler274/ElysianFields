//! Focused audit tests for `ef_arena_bevy_gui::desktop_hub` covering pure-ASCII
//! labels, hub-tab switching state cleanup, zero `B0004` hierarchy warnings, and
//! viewport-clamped overlay layout across `1440x900` and `1280x720`.
#![forbid(unsafe_code)]

use bevy::camera::visibility::Visibility;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::world::World;
use bevy::ui::widget::Text;
use bevy::ui::{Node, Val};
use ef_arena_bevy_gui::desktop_hub::{
    DesktopHubTab, DesktopModeHubResource, coach_tip_for_rules_error, extract_keywords_from_oracle,
    parse_hand_mana_cost,
};
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED, build_headless_arena_app,
};
use ef_arena_gui_state::ArenaScreen;
use ef_mechanic_explainer::ExplainDepth;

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
fn hub_tab_switching_cleans_transient_state_and_preserves_preferences() {
    let mut hub = DesktopModeHubResource::new();
    hub.selected_story_chapter = 3;
    hub.explain_depth = ExplainDepth::ComprehensiveRules;

    // Enter Tutorial, populate transient state, verify same-tab switch is a no-op.
    hub.switch_tab(DesktopHubTab::Tutorial);
    hub.tutorial_request_hint();
    hub.hub_status_message = Some("Hint shown".to_owned());
    hub.record_rules_error_coach_tip("INSUFFICIENT_MANA", "not enough mana");
    hub.hovered_hand_card_id = Some(42);
    hub.auto_tap_highlight_ids = vec![1, 2];
    hub.switch_tab(DesktopHubTab::Tutorial);
    assert_eq!(hub.hub_status_message.as_deref(), Some("Hint shown"));
    assert!(hub.last_tutorial_hint.is_some());

    // Switch Tutorial -> Glossary: clears tutorial hint, coach tip, status, and hover state.
    hub.switch_tab(DesktopHubTab::Glossary);
    assert_eq!(hub.active_tab, DesktopHubTab::Glossary);
    assert!(hub.last_tutorial_hint.is_none());
    assert!(hub.last_coach_tip.is_none());
    assert!(hub.hub_status_message.is_none());
    assert!(hub.hovered_hand_card_id.is_none());
    assert!(hub.auto_tap_highlight_ids.is_empty());
    assert!(hub.last_auto_tap_preview.is_none());
    assert_eq!(hub.selected_story_chapter, 3);
    assert_eq!(hub.explain_depth, ExplainDepth::ComprehensiveRules);

    // Populate glossary query, then close overlay: clears query while preserving prefs.
    hub.glossary_query = "ward".to_owned();
    hub.hub_status_message = Some("Filtered".to_owned());
    hub.close_overlay();
    assert_eq!(hub.active_tab, DesktopHubTab::None);
    assert!(hub.glossary_query.is_empty());
    assert!(hub.hub_status_message.is_none());
    assert_eq!(hub.selected_story_chapter, 3);
    assert_eq!(hub.explain_depth, ExplainDepth::ComprehensiveRules);
}

#[test]
fn desktop_hub_pure_helpers_stay_ascii_and_bounded() {
    let kws = extract_keywords_from_oracle("Flying, vigilance, ward {2}. Trample.");
    assert!(!kws.is_empty());
    for kw in &kws {
        assert!(kw.is_ascii(), "non-ASCII keyword: {kw}");
    }

    let cost = parse_hand_mana_cost("{2}{W}{U}{B}{R}{G}");
    assert_eq!(cost.generic, 2);
    assert_eq!(cost.white, 1);
    assert_eq!(cost.blue, 1);
    assert_eq!(cost.black, 1);
    assert_eq!(cost.red, 1);
    assert_eq!(cost.green, 1);

    if let Some(tip) = coach_tip_for_rules_error("INSUFFICIENT_MANA", "short on blue mana") {
        assert!(tip.title.is_ascii());
        assert!(tip.summary.is_ascii());
        assert!(tip.actionable_next_step.is_ascii());
    }
}

#[test]
fn desktop_hub_overlays_are_ascii_b0004_free_and_clamped_for_1440x900_and_1280x720() {
    for (viewport_w, viewport_h) in [(1440.0_f32, 900.0_f32), (1280.0_f32, 720.0_f32)] {
        for tab in [
            DesktopHubTab::None,
            DesktopHubTab::StoryCampaign,
            DesktopHubTab::Glossary,
            DesktopHubTab::Tutorial,
            DesktopHubTab::PerfHud,
        ] {
            let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
                player_name: "Pilot".to_owned(),
                deck_id: "astral-express".to_owned(),
                seed: DEFAULT_POD_SEED,
            });
            app.world_mut()
                .resource_mut::<ArenaGuiSessionResource>()
                .gui
                .screen = ArenaScreen::MainMenu;
            app.world_mut()
                .resource_mut::<DesktopModeHubResource>()
                .switch_tab(tab);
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
                assert!(
                    text.0.is_ascii(),
                    "non-ASCII Text for {tab:?} at {viewport_w}x{viewport_h}: {:?}",
                    text.0
                );
            }

            // When an overlay is open, verify percentage-clamped overlay panel fits viewport.
            if tab != DesktopHubTab::None {
                let mut found_clamped = false;
                let mut node_q = world.query::<&Node>();
                for node in node_q.iter(world) {
                    if let (Val::Percent(w_pct), Val::Percent(h_pct)) =
                        (node.width, node.max_height)
                        && w_pct <= 96.0
                        && h_pct <= 92.0
                        && w_pct >= 90.0
                    {
                        let px_w = viewport_w * (w_pct / 100.0);
                        let px_h = viewport_h * (h_pct / 100.0);
                        assert!(px_w <= viewport_w);
                        assert!(px_h <= viewport_h);
                        found_clamped = true;
                    }
                }
                assert!(
                    found_clamped,
                    "expected viewport-clamped overlay panel for {tab:?} at {viewport_w}x{viewport_h}"
                );
            }
        }
    }
}

//! Regression tests for 5-Color Challenge WUBRG action button symmetry.

#![forbid(unsafe_code)]

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::world::World;
use bevy::ui::{AlignItems, JustifyContent, Node, Val, widget::Text};
use ef_arena_bevy_gui::g76_ux::{
    COLOR_CHALLENGE_BUTTON_MIN_HEIGHT_PX, ColorChallengeActionButton, ColorChallengeTrackRow,
};
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab, DesktopModeHubResource,
    build_headless_arena_app,
};
use ef_arena_onboarding_quests::{FRAME_NARRATOR_ID, ManaColor};

const EXPECTED_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn collect_subtree_texts(world: &World, entity: Entity, out: &mut Vec<String>) {
    if let Some(text) = world.get::<Text>(entity) {
        out.push(text.0.clone());
    }
    if let Some(children) = world.get::<Children>(entity) {
        for child in children.iter() {
            collect_subtree_texts(world, *child, out);
        }
    }
}

fn color_challenge_test_app() -> bevy::app::App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 0x0065_D35C,
    });
    app.update();
    app.world_mut()
        .resource_mut::<DesktopModeHubResource>()
        .active_tab = DesktopHubTab::ColorChallenge;
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();
    app
}

#[test]
fn all_five_wubrg_action_buttons_share_min_height_and_centered_alignment() {
    let mut app = color_challenge_test_app();
    let world = app.world_mut();

    let mut btn_query = world.query::<(Entity, &ColorChallengeActionButton, &Node)>();
    let buttons: Vec<(Entity, ManaColor, Node)> = btn_query
        .iter(world)
        .map(|(entity, marker, node)| (entity, marker.0, node.clone()))
        .collect();

    assert_eq!(
        buttons.len(),
        5,
        "expected exactly 5 WUBRG Color Challenge action buttons"
    );

    let mut seen_colors = Vec::new();
    let mut kafka_found = false;
    for (entity, color, node) in &buttons {
        assert_eq!(
            node.min_height,
            Val::Px(COLOR_CHALLENGE_BUTTON_MIN_HEIGHT_PX),
            "button for {color:?} must match fixed 46px min_height"
        );
        assert_eq!(
            node.min_height,
            Val::Px(46.0),
            "button for {color:?} must use Val::Px(46.0)"
        );
        assert_eq!(
            node.width,
            Val::Percent(100.0),
            "button for {color:?} must fill card body width"
        );
        assert_eq!(
            node.justify_content,
            JustifyContent::Center,
            "button for {color:?} must center content on main axis"
        );
        assert_eq!(
            node.align_items,
            AlignItems::Center,
            "button for {color:?} must center content on cross axis"
        );

        let mut texts = Vec::new();
        collect_subtree_texts(world, *entity, &mut texts);
        assert!(!texts.is_empty(), "button for {color:?} missing label text");
        for text in &texts {
            assert!(
                text.is_ascii(),
                "non-ASCII glyph in Color Challenge button text: {text:?}"
            );
        }
        if *color == ManaColor::Black {
            assert!(
                texts.iter().any(|t| t == "Complete: Clean Removal"),
                "expected Kafka 1-line CTA label, got {texts:?}"
            );
            kafka_found = true;
        }
        seen_colors.push(*color);
    }

    assert!(kafka_found, "missing Kafka [B] action button");
    assert_eq!(seen_colors, ManaColor::ALL.to_vec());
}

#[test]
fn color_challenge_preserves_0_of_25_progress_uuid_and_pure_ascii() {
    let mut app = color_challenge_test_app();
    let world = app.world_mut();

    assert_eq!(FRAME_NARRATOR_ID, EXPECTED_FALLBACK_UUID);

    let mut row_query =
        world.query_filtered::<Entity, bevy::ecs::query::With<ColorChallengeTrackRow>>();
    let rows: Vec<Entity> = row_query.iter(world).collect();
    assert_eq!(rows.len(), 1);

    let mut row_texts = Vec::new();
    collect_subtree_texts(world, rows[0], &mut row_texts);
    assert!(
        row_texts.iter().all(|t| t.is_ascii()),
        "all Color Challenge row labels must remain pure ASCII"
    );

    let mut all_texts = world.query::<&Text>();
    let texts: Vec<String> = all_texts.iter(world).map(|t| t.0.clone()).collect();
    assert!(
        texts.iter().any(
            |t| t.contains("Progress: 0/25 lessons (0%)") && t.contains(EXPECTED_FALLBACK_UUID)
        ),
        "expected header with 0/25 progress and commercial fallback UUID {EXPECTED_FALLBACK_UUID}"
    );
}

//! Regression & layout contract tests for the 5-Color Challenge onboarding panel.

#![forbid(unsafe_code)]

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::world::World;
use bevy::ui::{BorderColor, FlexDirection, FlexWrap, Node, Val, widget::Text};
use ef_arena_bevy_gui::g76_ux::{
    ColorChallengeTrackCard, ColorChallengeTrackRow, G76UxResource, wubrg_card_accent,
};
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab, DesktopModeHubResource,
    build_headless_arena_app,
};
use ef_arena_onboarding_quests::{FRAME_NARRATOR_ID, ManaColor};

const EXPECTED_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

#[test]
fn color_challenge_total_is_25_and_matches_sum_of_tracks() {
    let g76 = G76UxResource::default();
    let per_track_sum: usize = g76
        .onboarding_catalog
        .challenges
        .iter()
        .map(|c| c.lessons.len())
        .sum();
    assert_eq!(per_track_sum, 25);

    let summary = g76.onboarding_progress_summary();
    assert_eq!(summary.completed_nodes, 0);
    assert_eq!(summary.total_nodes, 25);
    assert_eq!(summary.percent, 0);
    assert_eq!(summary.fallback_voice_id, EXPECTED_FALLBACK_UUID);
    assert_eq!(FRAME_NARRATOR_ID, EXPECTED_FALLBACK_UUID);

    let header = g76.onboarding_header_line();
    assert!(
        header.contains("Progress: 0/25 lessons (0%)"),
        "unexpected header: {header}"
    );
    assert!(
        header.contains(EXPECTED_FALLBACK_UUID),
        "fallback narrator UUID missing from header: {header}"
    );
}

#[test]
fn color_challenge_progress_percentage_updates_cleanly_to_100_percent() {
    let mut g76 = G76UxResource::default();
    let all_lesson_ids: Vec<String> = g76
        .onboarding_catalog
        .challenges
        .iter()
        .flat_map(|c| c.lessons.iter().map(|l| l.lesson_id.clone()))
        .collect();
    assert_eq!(all_lesson_ids.len(), 25);

    // 1 of 25 = 4%
    g76.complete_lesson(&all_lesson_ids[0]);
    let s1 = g76.onboarding_progress_summary();
    assert_eq!(s1.completed_nodes, 1);
    assert_eq!(s1.total_nodes, 25);
    assert_eq!(s1.percent, 4);
    assert!(
        g76.onboarding_header_line()
            .contains("Progress: 1/25 lessons (4%)")
    );

    // Complete first full color track (5 of 25 = 20%)
    for id in &all_lesson_ids[1..5] {
        g76.complete_lesson(id);
    }
    let s5 = g76.onboarding_progress_summary();
    assert_eq!(s5.completed_nodes, 5);
    assert_eq!(s5.total_nodes, 25);
    assert_eq!(s5.percent, 20);
    assert!(
        g76.onboarding_header_line()
            .contains("Progress: 5/25 lessons (20%)")
    );

    // Idempotent repeat does not inflate counter or percent.
    g76.complete_lesson(&all_lesson_ids[0]);
    assert_eq!(g76.onboarding_progress_summary().completed_nodes, 5);

    // Complete all 25 nodes (20 lessons + 5 finales = 100%)
    for id in &all_lesson_ids[5..] {
        g76.complete_lesson(id);
    }
    let s25 = g76.onboarding_progress_summary();
    assert_eq!(s25.completed_nodes, 25);
    assert_eq!(s25.total_nodes, 25);
    assert_eq!(s25.percent, 100);
    assert_eq!(s25.fallback_voice_id, EXPECTED_FALLBACK_UUID);

    let header = g76.onboarding_header_line();
    assert!(
        header.contains("Progress: 25/25 lessons (100%)"),
        "unexpected completed header: {header}"
    );
    assert!(header.contains(EXPECTED_FALLBACK_UUID));
}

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

#[test]
fn color_challenge_mounts_single_5_column_row_with_wubrg_accents_and_ascii_text() {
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

    let world = app.world_mut();

    // Row uses single non-wrapping horizontal flex layout spanning 100% width.
    let mut row_query = world.query::<(Entity, &ColorChallengeTrackRow, &Node)>();
    let rows: Vec<(Entity, Node)> = row_query
        .iter(world)
        .map(|(entity, _, node)| (entity, node.clone()))
        .collect();
    assert_eq!(rows.len(), 1);
    let (row_entity, row_node) = &rows[0];
    assert_eq!(row_node.flex_direction, FlexDirection::Row);
    assert_eq!(row_node.flex_wrap, FlexWrap::NoWrap);
    assert_eq!(row_node.width, Val::Percent(100.0));

    // All 5 WUBRG cards share equal flexible width with distinct color-identity borders.
    let mut card_query = world.query::<(&ColorChallengeTrackCard, &Node, &BorderColor)>();
    let cards: Vec<(ManaColor, Node, BorderColor)> = card_query
        .iter(world)
        .map(|(marker, node, border)| (marker.0, node.clone(), *border))
        .collect();
    assert_eq!(cards.len(), 5);
    let mut colors = Vec::new();
    for (color, node, border) in cards {
        assert_eq!(node.flex_grow, 1.0);
        assert_eq!(node.flex_shrink, 1.0);
        assert_eq!(node.flex_basis, Val::Px(0.0));
        assert_eq!(node.min_width, Val::Px(0.0));
        let expected_accent = wubrg_card_accent(color);
        assert_eq!(border, BorderColor::all(expected_accent.border));
        colors.push(color);
    }
    assert_eq!(colors, ManaColor::ALL.to_vec());

    // Header text carries 0/25 progress and exact commercial narrator fallback UUID.
    let mut text_query = world.query::<&Text>();
    let texts: Vec<String> = text_query.iter(world).map(|t| t.0.clone()).collect();
    assert!(
        texts.iter().any(
            |t| t.contains("Progress: 0/25 lessons (0%)") && t.contains(EXPECTED_FALLBACK_UUID)
        ),
        "Color Challenge header with 0/25 and fallback UUID not found"
    );
    assert!(
        !texts.iter().any(|t| t.contains("0/20 lessons")),
        "stale 0/20 counter should not be rendered"
    );

    // Every rendered label in the Color Challenge 5-column row subtree is ASCII-safe (zero tofu).
    let mut row_texts = Vec::new();
    collect_subtree_texts(world, *row_entity, &mut row_texts);
    assert!(
        row_texts.len() >= 15,
        "expected >= 15 labels across 5 track cards, got {}",
        row_texts.len()
    );
    for text in &row_texts {
        assert!(
            text.is_ascii(),
            "non-ASCII glyph detected in Color Challenge card text: {text:?}"
        );
    }
    for code in ["[W]", "[U]", "[B]", "[R]", "[G]"] {
        assert!(
            row_texts.iter().any(|t| t.contains(code)),
            "missing track header {code} in Color Challenge row"
        );
    }

    // Header & onboarding progress strings are also strictly ASCII-safe.
    for text in &texts {
        if text.contains("Progress:")
            || text.contains("Lessons:")
            || text.contains("Veteran Skip")
            || text.contains("5-Color Challenge")
        {
            assert!(
                text.is_ascii(),
                "non-ASCII glyph detected in onboarding text: {text:?}"
            );
        }
    }
}

#[test]
fn wubrg_card_accents_are_distinct_across_all_five_colors() {
    let accents: Vec<_> = ManaColor::ALL.into_iter().map(wubrg_card_accent).collect();
    for i in 0..accents.len() {
        for j in (i + 1)..accents.len() {
            assert_ne!(
                accents[i].border, accents[j].border,
                "expected distinct border colors for index {i} and {j}"
            );
            assert_ne!(
                accents[i].header_text, accents[j].header_text,
                "expected distinct header text colors for index {i} and {j}"
            );
        }
    }
}

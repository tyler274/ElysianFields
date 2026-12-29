//! Headless Bevy `0.20.1` integration tests for the Card Hover / Selection Keyword
//! Inspector Strip (`20` core MTG/Commander keywords, word-boundary precision,
//! `1440x900` fit, pure ASCII, and zero `B0004` hierarchy warnings).

#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::ui::widget::Text;
use bevy::ui::{Display, Node, Val};
use ef_arena_bevy_gui::{
    CORE_KEYWORD_COUNT, CORE_KEYWORDS, CoreKeywordId, KEYWORD_INSPECTOR_BOTTOM_PX,
    KEYWORD_INSPECTOR_RIGHT_PX, KEYWORD_INSPECTOR_WIDTH_PX, KeywordInspectorAction,
    KeywordInspectorEntryMarker, KeywordInspectorPanelMarker, KeywordInspectorPlugin,
    KeywordInspectorState, KeywordInspectorStripRootMarker, extract_core_keywords,
};

fn assert_zero_b0004(world: &World) {
    for archetype in world.archetypes().iter() {
        for entity_ref in archetype.entities() {
            let e = entity_ref.id();
            let Some(child_of) = world.get::<ChildOf>(e) else {
                continue;
            };
            let parent = child_of.parent();
            let child_has_vis = world.get::<Visibility>(e).is_some()
                || world.get::<InheritedVisibility>(e).is_some()
                || world.get::<ViewVisibility>(e).is_some();
            let parent_has_vis = world.get::<Visibility>(parent).is_some()
                || world.get::<InheritedVisibility>(parent).is_some()
                || world.get::<ViewVisibility>(parent).is_some();
            assert!(
                !child_has_vis || parent_has_vis,
                "VIS_B0004 child={e:?} parent={parent:?}"
            );
            let child_has_node = world.get::<Node>(e).is_some();
            let parent_has_node = world.get::<Node>(parent).is_some();
            assert!(
                !child_has_node || parent_has_node,
                "NODE_B0004 child={e:?} parent={parent:?}"
            );
        }
    }
}

fn px(val: Val) -> f32 {
    match val {
        Val::Px(v) => v,
        _ => panic!("expected Val::Px, got {val:?}"),
    }
}

#[test]
fn recognizes_all_twenty_core_keywords_with_word_boundary_precision() {
    assert_eq!(CORE_KEYWORD_COUNT, 20);
    assert_eq!(CORE_KEYWORDS.len(), 20);

    let full_text = "Flying, trample, haste, vigilance, lifelink, deathtouch, flash, ward {2}, \
        hexproof, indestructible, menace, first strike, double strike, reach, defender. \
        Scry 2, surveil 1, mill 3, goad target creature, you become the monarch.";
    let found = extract_core_keywords(full_text);
    assert_eq!(found.len(), 20);
    for spec in &CORE_KEYWORDS {
        assert!(
            found.iter().any(|f| f.id == spec.id),
            "missing {}",
            spec.name
        );
        assert!(spec.name.is_ascii());
        assert!(spec.summary.is_ascii());
    }

    // Substring traps must not match.
    let traps = "A flyingfish reaches into a millstone while defenders forward the monarchy.";
    assert!(extract_core_keywords(traps).is_empty());

    // Mixed case punctuation must still match.
    let mixed = "WARD {1}; Menace! (Scry 1.)";
    let mixed_ids: Vec<CoreKeywordId> = extract_core_keywords(mixed)
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(
        mixed_ids,
        vec![
            CoreKeywordId::Ward,
            CoreKeywordId::Menace,
            CoreKeywordId::Scry
        ]
    );
}

#[test]
fn keyword_inspector_plugin_updates_strip_fits_1440x900_and_has_zero_b0004() {
    let mut app = App::new();
    app.add_plugins(KeywordInspectorPlugin);
    app.update();

    let root_node = app
        .world_mut()
        .query_filtered::<&Node, With<KeywordInspectorStripRootMarker>>()
        .single(app.world())
        .expect("KeywordInspectorStripRootMarker");
    assert_eq!(root_node.display, Display::None);
    assert!(px(root_node.right) + px(root_node.width) <= 1440.0);
    assert!(px(root_node.bottom) < 900.0);
    assert_eq!(px(root_node.width), KEYWORD_INSPECTOR_WIDTH_PX);
    assert_eq!(px(root_node.bottom), KEYWORD_INSPECTOR_BOTTOM_PX);
    assert_eq!(px(root_node.right), KEYWORD_INSPECTOR_RIGHT_PX);
    assert_zero_b0004(app.world());

    app.world_mut()
        .write_message(KeywordInspectorAction::InspectCard {
            card_name: "Astral Arbiter".to_owned(),
            rules_text:
                "Flying, vigilance, ward {2}. When it enters, scry 2 and become the monarch."
                    .to_owned(),
        });
    app.update();
    app.update();

    let state = app.world().resource::<KeywordInspectorState>();
    assert!(state.visible);
    assert_eq!(state.matched_keywords.len(), 5);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorEntryMarker>()
            .iter(app.world())
            .count(),
        5
    );
    for t in app.world_mut().query::<&Text>().iter(app.world()) {
        assert!(
            t.0.is_ascii(),
            "non-ASCII keyword inspector text: {:?}",
            t.0
        );
    }
    assert_zero_b0004(app.world());

    app.world_mut().write_message(KeywordInspectorAction::Clear);
    app.update();
    app.update();
    assert!(!app.world().resource::<KeywordInspectorState>().visible);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorPanelMarker>()
            .iter(app.world())
            .count(),
        0
    );
    let node_after = app
        .world_mut()
        .query_filtered::<&Node, With<KeywordInspectorStripRootMarker>>()
        .single(app.world())
        .expect("KeywordInspectorStripRootMarker");
    assert_eq!(node_after.display, Display::None);
    assert_zero_b0004(app.world());
}

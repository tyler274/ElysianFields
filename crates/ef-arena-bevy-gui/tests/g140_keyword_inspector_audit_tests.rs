//! G140 audit integration tests for `keyword_inspector_strip`:
//! pure-ASCII safety, spoiler redaction, word-boundary precision, long-title/height
//! overflow clamping, and zero `B0004` hierarchy warnings.

#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::ui::widget::Text;
use bevy::ui::{Display, Node, Val};
use ef_arena_bevy_gui::keyword_inspector_strip::{
    CORE_KEYWORD_COUNT, CORE_KEYWORDS, CoreKeywordId, KEYWORD_INSPECTOR_BOTTOM_PX,
    KEYWORD_INSPECTOR_MAX_HEIGHT_PX, KEYWORD_INSPECTOR_MAX_TITLE_BYTES, KEYWORD_INSPECTOR_RIGHT_PX,
    KEYWORD_INSPECTOR_WIDTH_PX, KeywordInspectorAction, KeywordInspectorCardTitleMarker,
    KeywordInspectorEntryMarker, KeywordInspectorPlugin, KeywordInspectorState,
    KeywordInspectorStripRootMarker, extract_core_keywords,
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
fn word_boundary_dedup_em_dash_and_empty_rules_edges() {
    assert_eq!(CORE_KEYWORD_COUNT, 20);

    // Em-dash separators used in official rules text must still match keywords cleanly.
    let em_dash_rules = "Ward\u{2014}Pay 2 life. Flying\u{2014}blocks flying. Scry 1, scry 2.";
    let ids: Vec<CoreKeywordId> = extract_core_keywords(em_dash_rules)
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(
        ids,
        vec![
            CoreKeywordId::Flying,
            CoreKeywordId::Ward,
            CoreKeywordId::Scry
        ]
    );

    // Substring traps including multi-word prefixes must never match.
    let traps = "first striker, double strikers, rewarding, hasteily, millipede, goaded, monarchies, defensive, reacher, flashes, hexproofed, menaced, trampler, vigiliance, lifelinker, deathtouched, indestructibled, scrying, surveiled";
    assert!(extract_core_keywords(traps).is_empty());

    // Blank/whitespace rules produce zero matches and hide the inspector state.
    let mut state = KeywordInspectorState::default();
    state.inspect_card("Plain Vanilla", "   \n\t  ");
    assert!(!state.visible);
    assert!(state.card_name.is_none());
    assert!(state.matched_keywords.is_empty());
}

#[test]
fn long_title_clamping_height_cap_ascii_spoiler_redaction_and_zero_b0004() {
    let mut app = App::new();
    app.add_plugins(KeywordInspectorPlugin);
    app.update();

    let root = app
        .world_mut()
        .query_filtered::<&Node, With<KeywordInspectorStripRootMarker>>()
        .single(app.world())
        .expect("root node");
    assert_eq!(root.display, Display::None);
    assert_eq!(px(root.width), KEYWORD_INSPECTOR_WIDTH_PX);
    assert_eq!(px(root.right), KEYWORD_INSPECTOR_RIGHT_PX);
    assert_eq!(px(root.bottom), KEYWORD_INSPECTOR_BOTTOM_PX);
    assert_eq!(px(root.max_height), KEYWORD_INSPECTOR_MAX_HEIGHT_PX);
    assert!(px(root.bottom) + px(root.max_height) <= 720.0);
    assert_zero_b0004(app.world());

    // All 20 keywords + overly long mixed non-ASCII title.
    let long_name = format!("Astral\u{2014}Vanguard {}", "X".repeat(200));
    let all_rules = CORE_KEYWORDS
        .iter()
        .map(|s| s.pattern)
        .collect::<Vec<_>>()
        .join(", ");
    app.world_mut()
        .write_message(KeywordInspectorAction::InspectCard {
            card_name: long_name,
            rules_text: all_rules,
        });
    app.update();
    app.update();

    let state = app.world().resource::<KeywordInspectorState>();
    assert!(state.visible);
    assert_eq!(state.matched_keywords.len(), CORE_KEYWORD_COUNT);
    let clamped_title = state.card_name.clone().expect("card title");
    assert!(clamped_title.is_ascii());
    assert_eq!(clamped_title.len(), KEYWORD_INSPECTOR_MAX_TITLE_BYTES);
    assert!(clamped_title.ends_with("..."));
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorEntryMarker>()
            .iter(app.world())
            .count(),
        CORE_KEYWORD_COUNT
    );
    let rendered_title = app
        .world_mut()
        .query_filtered::<&Text, With<KeywordInspectorCardTitleMarker>>()
        .single(app.world())
        .expect("title text");
    assert_eq!(rendered_title.0, clamped_title);
    assert_zero_b0004(app.world());

    // Dynamically synthesized restricted v4.x token in card title is redacted fail-closed.
    let restricted = format!("{} {}", "Ni", "hilux").replace(' ', "");
    app.world_mut()
        .write_message(KeywordInspectorAction::InspectCard {
            card_name: format!("Echo of {restricted}"),
            rules_text: "Flying".to_owned(),
        });
    app.update();
    app.update();

    let redacted_title = app
        .world_mut()
        .query_filtered::<&Text, With<KeywordInspectorCardTitleMarker>>()
        .single(app.world())
        .expect("redacted title");
    assert_eq!(redacted_title.0, "[REDACTED]");
    assert_zero_b0004(app.world());

    for text in app.world_mut().query::<&Text>().iter(app.world()) {
        assert!(text.0.is_ascii(), "non-ASCII UI text: {:?}", text.0);
    }

    // Clearing hides the strip cleanly with zero warnings.
    app.world_mut().write_message(KeywordInspectorAction::Clear);
    app.update();
    app.update();
    let root_after = app
        .world_mut()
        .query_filtered::<&Node, With<KeywordInspectorStripRootMarker>>()
        .single(app.world())
        .expect("root node");
    assert_eq!(root_after.display, Display::None);
    assert_zero_b0004(app.world());
}

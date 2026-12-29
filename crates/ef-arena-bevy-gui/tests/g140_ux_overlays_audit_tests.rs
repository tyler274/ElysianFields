#![forbid(unsafe_code)]

//! Targeted regression tests for `ef_arena_bevy_gui::ux_overlays` covering
//! Saga chapter parsing, UTF-8-safe hex color parsing, `u8::MAX` seat display
//! safety, keyword tooltip glosses, and zero-`B0004` UI hierarchy hygiene.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::ui::widget::Text;
use bevy::ui::{Node, Pressed};
use ef_arena_bevy_gui::ux_overlays::{
    MAX_KEYWORD_TOOLTIP_CARDS, StackCascadeCountBadge, StackCascadeRoot, keyword_tooltip_gloss,
    parse_saga_chapter_count, resolve_planeswalker_loyalty, roman_chapter_label, saga_lore_count,
    toggle_stack_cascade_expanded,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaClientUxResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    build_headless_arena_app,
};
use ef_arena_client_ux::{ArenaClientUxState, StackCardView};
use ef_arena_gui_state::ArenaScreen;

fn click_button(app: &mut App, predicate: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let target = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, act)| predicate(act))
            .map(|(e, _)| e)
    };
    let Some(entity) = target else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    true
}

fn wait_until(app: &mut App, pred: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        app.update();
        if pred(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for headless Bevy GUI state");
}

fn assert_zero_b0004(world: &mut World) {
    let mut q = world.query::<(Entity, &ChildOf)>();
    for (e, child_of) in q.iter(world) {
        let parent = child_of.parent();
        let child_has_node = world.get::<Node>(e).is_some();
        let parent_has_node = world.get::<Node>(parent).is_some();
        assert!(
            !child_has_node || parent_has_node,
            "NODE_B0004 child={e:?} parent={parent:?}"
        );
    }
}

#[test]
fn saga_chapter_parsing_handles_commas_dashes_and_bounds() {
    assert_eq!(
        parse_saga_chapter_count("Creature - Human", "I - Draw"),
        None
    );
    assert_eq!(
        parse_saga_chapter_count("Enchantment - Saga", "I, II, III - Create a token."),
        Some(3)
    );
    assert_eq!(
        parse_saga_chapter_count(
            "Enchantment - Saga",
            "I \u{2014} Search.\nIV \u{2013} Exile."
        ),
        Some(4)
    );
    assert_eq!(
        parse_saga_chapter_count("Enchantment - Saga", "No chapter lines."),
        Some(3)
    );
    assert_eq!(
        parse_saga_chapter_count("Enchantment - Saga", "VI: Final chapter."),
        Some(6)
    );

    assert_eq!(roman_chapter_label(1), "I");
    assert_eq!(roman_chapter_label(6), "VI");
    assert_eq!(roman_chapter_label(0), "?");
    assert_eq!(roman_chapter_label(7), "?");

    let mut counters = BTreeMap::new();
    counters.insert("LORE".to_owned(), -4);
    assert_eq!(saga_lore_count(&counters), 0);
    counters.insert("LORE".to_owned(), 999);
    assert_eq!(saga_lore_count(&counters), u8::MAX);
    counters.insert("LoYaLtY".to_owned(), 5);
    assert_eq!(
        resolve_planeswalker_loyalty("Planeswalker", Some(3), &counters),
        Some(5)
    );
}

#[test]
fn keyword_gloss_and_stack_toggle_are_pure_ascii_and_deterministic() {
    assert_eq!(MAX_KEYWORD_TOOLTIP_CARDS, 6);
    for kw in [
        "Flying",
        "First Strike",
        "Double Strike",
        "Deathtouch",
        "Lifelink",
        "Vigilance",
        "Trample",
        "Haste",
        "Hexproof",
        "Indestructible",
        "Menace",
        "Reach",
        "Flash",
        "Defender",
        "Shroud",
        "Ward",
        "Transform",
        "Saga",
        "Loyalty",
        "unknown_kw",
    ] {
        let gloss = keyword_tooltip_gloss(kw);
        assert!(gloss.is_ascii());
        assert!(!gloss.is_empty());
    }

    let mut ux = ArenaClientUxState::default();
    let initial = ux.stack_inspector.expanded;
    assert_eq!(toggle_stack_cascade_expanded(&mut ux), !initial);
    assert_eq!(toggle_stack_cascade_expanded(&mut ux), initial);
}

#[test]
fn stack_overlay_handles_multibyte_hex_color_and_max_seat_without_panicking() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 77,
    });
    app.update();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PlaySoloVsBots
    }));
    wait_until(&mut app, |a| {
        a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
    });
    assert!(click_button(&mut app, |a| *a == ArenaButtonAction::KeepHand));
    wait_until(&mut app, |a| {
        let res = a.world().resource::<ArenaGuiSessionResource>();
        res.gui.screen == ArenaScreen::LiveTabletop && res.gui.table.is_some()
    });
    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        ux.0.stack_inspector.expanded = true;
        ux.0.stack_inspector.entries.push(StackCardView {
            rank: 1,
            resolves_next: true,
            stack_id: 1,
            source_object_id: 1,
            label: "Edge Spell".to_owned(),
            controller_seat: u8::MAX,
            controller_color_hex: "\u{00E9}\u{00E9}\u{00E9}".to_owned(),
            controller_color_name: "Blue".to_owned(),
            kind_label: "Instant".to_owned(),
            mana_cost: "{U}".to_owned(),
            oracle_preview: "Draw a card.".to_owned(),
            is_ability: false,
            target_links: Vec::new(),
        });
        ux.0.zone_drawer.open = true;
        ux.0.zone_drawer.target_seat = u8::MAX;
    }
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&StackCascadeRoot>().iter(world).count(), 1);
    assert_eq!(
        world.query::<&StackCascadeCountBadge>().iter(world).count(),
        1
    );
    let texts: Vec<String> = world
        .query::<&Text>()
        .iter(world)
        .map(|t| t.0.clone())
        .collect();
    assert!(texts.iter().any(|t| t.contains("Edge Spell (P256)")));
    assert!(texts.iter().any(|t| t.contains("Zone Drawer: P256")));
    assert_zero_b0004(world);
}

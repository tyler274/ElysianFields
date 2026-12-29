//! Headless Bevy `0.20.1` UI tests for MTG Arena GUI parity overlays (`G95.5`):
//! - Right-side stepped Stack Cascade (dark `[N]` pill, `TOP1` card, stepped back edges,
//!   cyan targeting arc, and `>` / `<` collapse toggle)
//! - Side-by-side DFC `"TRANSFORMS INTO"` hover preview + stacked dark keyword tooltip cards
//! - Saga chapter pip indicator (`[I] [II] [III]`)
//! - Planeswalker loyalty badge (`[LOY N]`)
//! - 100% pure-ASCII verification across rendered labels, source, and parity spec

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use bevy::app::{App, Update};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::world::World;
#[allow(deprecated)]
use bevy::ui::Interaction;
use bevy::ui::{Pressed, widget::Text};
use ef_arena_bevy_gui::ux_overlays::{
    DfcFacePreviewCard, DfcKeywordTooltipCard, DfcKeywordTooltipStack, DfcTransformHeader,
    DfcTransformPreviewRoot, PlaneswalkerLoyaltyBadge, STACK_CASCADE_MAX_BACK_LAYERS,
    SagaChapterPip, SagaChapterPipRow, StackCascadeBackEdge, StackCascadeCardLayer,
    StackCascadeCountBadge, StackCascadeRoot, StackCascadeToggleButton, keyword_tooltip_gloss,
    parse_saga_chapter_count, resolve_planeswalker_loyalty, roman_chapter_label,
    toggle_stack_cascade_expanded, ux_handle_stack_cascade_toggle,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaClientUxResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    build_headless_arena_app,
};
use ef_arena_client_ux::{
    CardFaceView, ClientUxInput, InspectableCardView, InspectedFace, parse_color_identity_pips,
    parse_mana_pips,
};
use ef_arena_gui_state::{ArenaScreen, StackItemView};

const TIMEOUT: Duration = Duration::from_secs(5);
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
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        app.update();
        if pred(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for headless Bevy GUI state");
}

fn start_solo_live_tabletop(seed: u64) -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed,
    });
    app.add_systems(Update, ux_handle_stack_cascade_toggle);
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
    app.update();
    app
}

fn bump_ui(app: &mut App) {
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();
}

#[test]
#[allow(deprecated)]
fn stack_cascade_renders_count_pill_stepped_edges_cyan_arc_and_collapse_toggle() {
    let mut app = start_solo_live_tabletop(1825);
    let stack_items = vec![
        StackItemView {
            stack_id: 101,
            source_object_id: 1,
            label: "Counterspell".to_owned(),
            controller_seat: 1,
            kind_label: "Spell".to_owned(),
            target_labels: vec!["Sol Ring".to_owned()],
            mana_cost: "{U}{U}".to_owned(),
            oracle_preview: "Counter target spell.".to_owned(),
            is_ability: false,
        },
        StackItemView {
            stack_id: 102,
            source_object_id: 2,
            label: "Swords to Plowshares".to_owned(),
            controller_seat: 2,
            kind_label: "Spell".to_owned(),
            target_labels: vec!["Atraxa".to_owned()],
            mana_cost: "{W}".to_owned(),
            oracle_preview: "Exile target creature.".to_owned(),
            is_ability: false,
        },
        StackItemView {
            stack_id: 103,
            source_object_id: 3,
            label: "Rhystic Study Trigger".to_owned(),
            controller_seat: 0,
            kind_label: "Triggered".to_owned(),
            target_labels: Vec::new(),
            mana_cost: String::new(),
            oracle_preview: "Draw a card unless controller pays {1}.".to_owned(),
            is_ability: true,
        },
        StackItemView {
            stack_id: 104,
            source_object_id: 4,
            label: "Sol Ring".to_owned(),
            controller_seat: 0,
            kind_label: "Spell".to_owned(),
            target_labels: Vec::new(),
            mana_cost: "{1}".to_owned(),
            oracle_preview: "Artifact".to_owned(),
            is_ability: false,
        },
        StackItemView {
            stack_id: 105,
            source_object_id: 5,
            label: "Nature's Lore".to_owned(),
            controller_seat: 3,
            kind_label: "Spell".to_owned(),
            target_labels: Vec::new(),
            mana_cost: "{1}{G}".to_owned(),
            oracle_preview: "Search for a Forest card.".to_owned(),
            is_ability: false,
        },
    ];

    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        ux.0.stack_inspector.sync_from_gui_stack(&stack_items, 0);
        ux.0.stack_inspector.expanded = true;
    }
    bump_ui(&mut app);

    {
        let world = app.world_mut();
        let mut roots = world.query::<(Entity, &StackCascadeRoot)>();
        let root_entities: Vec<Entity> = roots.iter(world).map(|(e, _)| e).collect();
        assert_eq!(root_entities.len(), 1);

        let mut badges = world.query::<(Entity, &StackCascadeCountBadge)>();
        let badge_list: Vec<(Entity, usize)> = badges.iter(world).map(|(e, b)| (e, b.0)).collect();
        assert_eq!(badge_list.len(), 1);
        assert_eq!(badge_list[0].1, 5);
        let mut badge_texts = Vec::new();
        collect_subtree_texts(world, badge_list[0].0, &mut badge_texts);
        assert_eq!(badge_texts, vec!["[5]".to_owned()]);

        let mut toggles = world.query::<(Entity, &StackCascadeToggleButton)>();
        let toggle_list: Vec<(Entity, bool)> =
            toggles.iter(world).map(|(e, t)| (e, t.expanded)).collect();
        assert_eq!(toggle_list.len(), 1);
        assert!(toggle_list[0].1);
        let mut toggle_texts = Vec::new();
        collect_subtree_texts(world, toggle_list[0].0, &mut toggle_texts);
        assert_eq!(toggle_texts, vec![">".to_owned()]);

        let mut back_edges = world.query::<&StackCascadeBackEdge>();
        let edge_count = back_edges.iter(world).count();
        assert_eq!(edge_count, STACK_CASCADE_MAX_BACK_LAYERS);

        let mut layers = world.query::<&StackCascadeCardLayer>();
        let layer_list: Vec<(usize, bool)> =
            layers.iter(world).map(|l| (l.rank, l.is_top)).collect();
        assert_eq!(layer_list.len(), 5);
        assert_eq!(layer_list.iter().filter(|(_, is_top)| *is_top).count(), 1);

        let mut root_texts = Vec::new();
        collect_subtree_texts(world, root_entities[0], &mut root_texts);
        assert!(
            root_texts
                .iter()
                .any(|t| t.contains("LIFO Stack (5 item(s) - top resolves next)"))
        );
        assert!(root_texts.iter().any(|t| t.contains("ARC -> Sol Ring")));
        assert!(root_texts.iter().all(|t| t.is_ascii()));
    }

    // Trigger collapse via the real Interaction::Pressed system.
    let toggle_entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &StackCascadeToggleButton)>();
        q.iter(world).next().map(|(e, _)| e).expect("toggle button")
    };
    app.world_mut()
        .entity_mut(toggle_entity)
        .insert(Interaction::Pressed);
    app.update();
    app.update();

    assert!(
        !app.world()
            .resource::<ArenaClientUxResource>()
            .stack_inspector
            .expanded
    );

    {
        let world = app.world_mut();
        let mut toggles = world.query::<(Entity, &StackCascadeToggleButton)>();
        let (btn_e, expanded_flag) = toggles.iter(world).next().expect("collapsed toggle");
        assert!(!expanded_flag.expanded);
        let mut toggle_texts = Vec::new();
        collect_subtree_texts(world, btn_e, &mut toggle_texts);
        assert_eq!(toggle_texts, vec!["<".to_owned()]);

        let mut layers = world.query::<&StackCascadeCardLayer>();
        assert_eq!(layers.iter(world).count(), 0);
        let mut edges = world.query::<&StackCascadeBackEdge>();
        assert_eq!(edges.iter(world).count(), 0);

        let mut badges = world.query::<&StackCascadeCountBadge>();
        assert_eq!(badges.iter(world).next().expect("badge").0, 5);
    }

    // Helper toggle re-expands cleanly.
    let expanded_now = {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        toggle_stack_cascade_expanded(&mut ux.0)
    };
    assert!(expanded_now);
}

#[test]
fn dfc_transforms_into_preview_and_stacked_keyword_tooltip_cards() {
    let mut app = start_solo_live_tabletop(1826);

    let dfc = InspectableCardView {
        object_id: 9501,
        owner_seat: 0,
        controller_seat: 0,
        commander_tax: 0,
        front_face: CardFaceView {
            face_name: "Dawnwatch Scout".to_owned(),
            mana_cost: "{1}{W}".to_owned(),
            mana_value: 2,
            mana_pips: parse_mana_pips("{1}{W}"),
            type_line: "Creature - Human Scout".to_owned(),
            oracle_text: "Flying, vigilance. At end step, transform Dawnwatch Scout.".to_owned(),
            keywords: vec!["Flying".to_owned(), "Vigilance".to_owned()],
            color_identity_pips: parse_color_identity_pips("W"),
            power: Some(2),
            toughness: Some(2),
            loyalty: None,
            flavor_text: String::new(),
            art_key: String::new(),
        },
        back_face: Some(CardFaceView {
            face_name: "Solar Sentinel".to_owned(),
            mana_cost: String::new(),
            mana_value: 2,
            mana_pips: Vec::new(),
            type_line: "Creature - Angel".to_owned(),
            oracle_text: "Flying, lifelink, ward {2}.".to_owned(),
            keywords: vec![
                "Flying".to_owned(),
                "Lifelink".to_owned(),
                "Ward".to_owned(),
            ],
            color_identity_pips: parse_color_identity_pips("W"),
            power: Some(4),
            toughness: Some(4),
            loyalty: None,
            flavor_text: String::new(),
            art_key: String::new(),
        }),
        commander_damage: None,
        counters: BTreeMap::new(),
        rulings_tips: Vec::new(),
    };

    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        let _ = ux.apply(ClientUxInput::PinInspectCard(dfc));
    }
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleTabletopInspector
    }));
    app.update();

    {
        let world = app.world_mut();
        assert_eq!(
            world
                .query::<&DfcTransformPreviewRoot>()
                .iter(world)
                .count(),
            1
        );
        let hdr_e = world
            .query::<(Entity, &DfcTransformHeader)>()
            .iter(world)
            .next()
            .expect("transform header")
            .0;
        let mut hdr_texts = Vec::new();
        collect_subtree_texts(world, hdr_e, &mut hdr_texts);
        assert!(hdr_texts.iter().any(|t| t == "TRANSFORMS INTO"));
        assert!(hdr_texts.iter().any(|t| t == "Front -> Back"));

        let faces: Vec<(bool, bool)> = world
            .query::<&DfcFacePreviewCard>()
            .iter(world)
            .map(|f| (f.is_back, f.is_active))
            .collect();
        assert_eq!(faces, vec![(false, true), (true, false)]);

        assert_eq!(
            world.query::<&DfcKeywordTooltipStack>().iter(world).count(),
            1
        );
        let kws: Vec<String> = world
            .query::<&DfcKeywordTooltipCard>()
            .iter(world)
            .map(|k| k.0.clone())
            .collect();
        // Flying deduplicated across front + back -> 4 cards total
        assert_eq!(kws, vec!["Flying", "Vigilance", "Lifelink", "Ward"]);
        assert!(keyword_tooltip_gloss("Flying").is_ascii());
    }

    // Flip face and confirm active border indicator swaps to back face.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::UxInspectorFlipFace
    }));
    assert_eq!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .card_inspector
            .active_face,
        InspectedFace::Back
    );
    let world = app.world_mut();
    let faces_after: Vec<(bool, bool)> = world
        .query::<&DfcFacePreviewCard>()
        .iter(world)
        .map(|f| (f.is_back, f.is_active))
        .collect();
    assert_eq!(faces_after, vec![(false, false), (true, true)]);

    let preview_root = world
        .query::<(Entity, &DfcTransformPreviewRoot)>()
        .iter(world)
        .next()
        .expect("dfc preview root")
        .0;
    let mut preview_texts = Vec::new();
    collect_subtree_texts(world, preview_root, &mut preview_texts);
    assert!(
        preview_texts.iter().all(|t| t.is_ascii()),
        "non-ASCII in DFC preview: {preview_texts:?}"
    );
    let kw_root = world
        .query::<(Entity, &DfcKeywordTooltipStack)>()
        .iter(world)
        .next()
        .expect("keyword stack root")
        .0;
    let mut kw_texts = Vec::new();
    collect_subtree_texts(world, kw_root, &mut kw_texts);
    assert!(
        kw_texts.iter().all(|t| t.is_ascii()),
        "non-ASCII in keyword tooltip stack: {kw_texts:?}"
    );
}

#[test]
fn saga_chapter_pips_and_planeswalker_loyalty_badge_render_accurately() {
    let mut app = start_solo_live_tabletop(1827);

    // Verify pure helper contracts first.
    let saga_oracle = "I - Scry 2.\nII - Draw a card.\nIII - Create a 4/4 Angel token.";
    assert_eq!(
        parse_saga_chapter_count("Enchantment - Saga", saga_oracle),
        Some(3)
    );
    assert_eq!(roman_chapter_label(1), "I");
    assert_eq!(roman_chapter_label(2), "II");
    assert_eq!(roman_chapter_label(3), "III");

    let mut saga_counters = BTreeMap::new();
    saga_counters.insert("lore".to_owned(), 2);
    let saga = InspectableCardView {
        object_id: 9502,
        owner_seat: 0,
        controller_seat: 0,
        commander_tax: 0,
        front_face: CardFaceView {
            face_name: "Song of Astral Light".to_owned(),
            mana_cost: "{2}{W}".to_owned(),
            mana_value: 3,
            mana_pips: parse_mana_pips("{2}{W}"),
            type_line: "Enchantment - Saga".to_owned(),
            oracle_text: saga_oracle.to_owned(),
            keywords: vec!["Saga".to_owned()],
            color_identity_pips: parse_color_identity_pips("W"),
            power: None,
            toughness: None,
            loyalty: None,
            flavor_text: String::new(),
            art_key: String::new(),
        },
        back_face: None,
        commander_damage: None,
        counters: saga_counters,
        rulings_tips: Vec::new(),
    };

    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        let _ = ux.apply(ClientUxInput::PinInspectCard(saga));
    }
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleTabletopInspector
    }));
    app.update();

    {
        let world = app.world_mut();
        let (row_e, row) = world
            .query::<(Entity, &SagaChapterPipRow)>()
            .iter(world)
            .map(|(e, r)| (e, *r))
            .next()
            .expect("saga row");
        assert_eq!(row.current_lore, 2);
        assert_eq!(row.total_chapters, 3);

        let pips: Vec<(u8, bool, bool)> = world
            .query::<&SagaChapterPip>()
            .iter(world)
            .map(|p| (p.chapter, p.active, p.completed))
            .collect();
        assert_eq!(
            pips,
            vec![
                (1, false, true),  // [I] completed
                (2, true, false),  // [II] active
                (3, false, false), // [III] upcoming
            ]
        );
        let mut row_texts = Vec::new();
        collect_subtree_texts(world, row_e, &mut row_texts);
        assert!(row_texts.iter().any(|t| t == "[I]"));
        assert!(row_texts.iter().any(|t| t == "[II]"));
        assert!(row_texts.iter().any(|t| t == "[III]"));
        assert!(
            row_texts.iter().all(|t| t.is_ascii()),
            "non-ASCII in Saga row: {row_texts:?}"
        );
    }

    // Now inspect a Planeswalker with both starting loyalty (4) and live counter (6).
    let mut pw_counters = BTreeMap::new();
    pw_counters.insert("loyalty".to_owned(), 6);
    assert_eq!(
        resolve_planeswalker_loyalty("Legendary Planeswalker - Stelle", Some(4), &BTreeMap::new()),
        Some(4)
    );
    assert_eq!(
        resolve_planeswalker_loyalty("Legendary Planeswalker - Stelle", Some(4), &pw_counters),
        Some(6)
    );

    let pw = InspectableCardView {
        object_id: 9503,
        owner_seat: 0,
        controller_seat: 0,
        commander_tax: 0,
        front_face: CardFaceView {
            face_name: "Stelle, Trailblazer".to_owned(),
            mana_cost: "{2}{W}{U}".to_owned(),
            mana_value: 4,
            mana_pips: parse_mana_pips("{2}{W}{U}"),
            type_line: "Legendary Planeswalker - Stelle".to_owned(),
            oracle_text: "+1: Draw a card. -3: Exile target nonland permanent.".to_owned(),
            keywords: vec!["Loyalty".to_owned()],
            color_identity_pips: parse_color_identity_pips("WU"),
            power: None,
            toughness: None,
            loyalty: Some(4),
            flavor_text: String::new(),
            art_key: String::new(),
        },
        back_face: None,
        commander_damage: None,
        counters: pw_counters,
        rulings_tips: Vec::new(),
    };

    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        let _ = ux.apply(ClientUxInput::PinInspectCard(pw));
    }
    bump_ui(&mut app);

    let world = app.world_mut();
    let (badge_e, badge_val) = world
        .query::<(Entity, &PlaneswalkerLoyaltyBadge)>()
        .iter(world)
        .next()
        .map(|(e, b)| (e, b.0))
        .expect("planeswalker loyalty badge");
    assert_eq!(badge_val, 6);
    let mut badge_texts = Vec::new();
    collect_subtree_texts(world, badge_e, &mut badge_texts);
    assert_eq!(badge_texts, vec!["[LOY 6]".to_owned()]);
    assert!(badge_texts.iter().all(|t| t.is_ascii()));
}

#[test]
fn parity_spec_and_overlays_are_pure_ascii_and_spoiler_safe() {
    let spec = include_str!("../../../docs/game/MTG_ARENA_GUI_PARITY_SPEC.md");
    let overlays = include_str!("../src/ux_overlays.rs");
    let this_test = include_str!("g95_arena_stack_hover_tests.rs");

    for (name, content) in [
        ("MTG_ARENA_GUI_PARITY_SPEC.md", spec),
        ("ux_overlays.rs", overlays),
        ("g95_arena_stack_hover_tests.rs", this_test),
    ] {
        assert!(content.is_ascii(), "{name} must remain 100% pure ASCII");
    }

    assert!(spec.contains("ZvNnTWRy3xU"));
    assert!(spec.contains("yFKHBqo8kPE"));
    assert!(spec.contains("x=78%"));
    assert!(spec.contains("You Go First"));
    assert!(spec.contains("View Battlefield"));
    assert!(spec.contains("Keep 7"));
    assert!(spec.contains("TRANSFORMS INTO"));
    assert!(spec.contains(EXPECTED_FALLBACK_UUID));
    assert!(!spec.to_ascii_lowercase().contains(concat!("ni", "hilux")));
    assert!(
        !overlays
            .to_ascii_lowercase()
            .contains(concat!("ni", "hilux"))
    );
}

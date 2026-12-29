//! Headless Bevy UI regression tests for G96.3:
//! viewport-bounded scrollable Deckbuilder (gold Commander frame + mini 6-bar curve + CMC groups),
//! MTG Arena Home top nav strip & ember-orange CTA, over-board translucent London Mulligan,
//! two-tier bottom-right priority control (`>>` Pass Turn toggle), and pure ASCII safety.

use bevy::color::Color;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::widget::Text;
use bevy::ui::{BackgroundColor, BorderColor, Node, Overflow, Pressed, Val};
use ef_arena_bevy_gui::ui::{
    BottomPriorityRowMarker, BottomRightDockMarker, COLOR_ARENA_CTA_ORANGE,
    COLOR_ARENA_CTA_ORANGE_BORDER, COLOR_ARENA_KEEP_ORANGE, COLOR_ARENA_MULLIGAN_BLUE,
    COLOR_MULLIGAN_SCRIM, DeckbuilderCatalogColumnMarker, DeckbuilderCommanderFrameMarker,
    DeckbuilderDecklistColumnMarker, DeckbuilderMiniCurveMarker, DeckbuilderRootMarker,
    HomeNavActiveUnderlineMarker, HomeNavTab, HomePrimaryCtaMarker, HomeTopNavBarMarker,
    MulliganScrimMarker, PassTurnToggleMarker,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaClientUxResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    DEFAULT_POD_SEED, build_headless_arena_app,
};
use ef_arena_client_ux::PriorityYieldMode;
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput};

fn collect_subtree_texts(world: &bevy::ecs::world::World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if let Some(txt) = world.get::<Text>(cur) {
            out.push(txt.0.clone());
        }
        if let Some(children) = world.get::<Children>(cur) {
            for ch in children.iter() {
                stack.push(*ch);
            }
        }
    }
    out
}

fn srgb_dist(a: Color, b: Color) -> f32 {
    let a = a.to_srgba();
    let b = b.to_srgba();
    (a.red - b.red).abs() + (a.green - b.green).abs() + (a.blue - b.blue).abs()
}

#[test]
fn deckbuilder_is_viewport_bounded_scrollable_with_commander_frame_curve_and_ascii() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.auto_step_bots = false;
        session.queue_input(ArenaUiInput::OpenDeckbuilder);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let world = app.world_mut();
    let (root_entity, root_node) = world
        .query_filtered::<(Entity, &Node), With<DeckbuilderRootMarker>>()
        .single(world)
        .expect("DeckbuilderRootMarker");
    assert_eq!(root_node.height, Val::Percent(100.0));
    assert_eq!(root_node.max_height, Val::Percent(100.0));
    assert_eq!(root_node.min_height, Val::Px(0.0));
    assert_eq!(root_node.overflow.x, Overflow::clip().x);
    assert_eq!(root_node.overflow.y, Overflow::clip().y);

    let catalog_node = world
        .query_filtered::<&Node, With<DeckbuilderCatalogColumnMarker>>()
        .single(world)
        .expect("DeckbuilderCatalogColumnMarker");
    assert_eq!(catalog_node.overflow.y, Overflow::scroll_y().y);
    assert_eq!(catalog_node.min_height, Val::Px(0.0));
    assert_eq!(catalog_node.max_height, Val::Percent(100.0));

    let decklist_node = world
        .query_filtered::<&Node, With<DeckbuilderDecklistColumnMarker>>()
        .single(world)
        .expect("DeckbuilderDecklistColumnMarker");
    assert_eq!(decklist_node.overflow.y, Overflow::scroll_y().y);
    assert_eq!(decklist_node.min_height, Val::Px(0.0));
    assert_eq!(decklist_node.max_height, Val::Percent(100.0));

    let (cmdr_entity, cmdr_node, cmdr_border) = world
        .query_filtered::<(Entity, &Node, &BorderColor), With<DeckbuilderCommanderFrameMarker>>()
        .single(world)
        .expect("DeckbuilderCommanderFrameMarker");
    assert_eq!(cmdr_node.border.top, Val::Px(2.0));
    assert!(
        cmdr_border.top.to_srgba().red > 0.7 && cmdr_border.top.to_srgba().green > 0.5,
        "Commander frame must have a prominent gold border"
    );
    let cmdr_texts = collect_subtree_texts(world, cmdr_entity);
    assert!(cmdr_texts.iter().any(|t| t == "COMMANDER"));

    let curve_children = world
        .query_filtered::<&Children, With<DeckbuilderMiniCurveMarker>>()
        .single(world)
        .expect("DeckbuilderMiniCurveMarker");
    assert_eq!(
        curve_children.len(),
        6,
        "mini mana curve must render exactly 6 CMC bars (0..4, 5+)"
    );

    let all_texts = collect_subtree_texts(world, root_entity);
    assert!(all_texts.iter().any(|t| t == "Mana Curve"));
    assert!(all_texts.iter().any(|t| t.starts_with("CMC Groups - ")));
    assert!(all_texts.iter().any(|t| t == "Import / Export"));
    for t in &all_texts {
        assert!(t.is_ascii(), "non-ASCII text in Deckbuilder UI: {t:?}");
    }

    // Verify collapsible Import/Export drawer stays viewport-bounded with scroll_y when open.
    let toggle_entity = world
        .query::<(Entity, &ArenaButtonAction)>()
        .iter(world)
        .find_map(|(e, a)| (*a == ArenaButtonAction::ToggleMtgaBox).then_some(e))
        .expect("ToggleMtgaBox button");
    world.entity_mut(toggle_entity).insert(Pressed);
    app.update();
    app.update();

    let drawer_texts = app
        .world_mut()
        .query::<&Text>()
        .iter(app.world())
        .map(|t| t.0.clone())
        .collect::<Vec<_>>();
    assert!(
        drawer_texts
            .iter()
            .any(|t| t.contains("Universal Decklist Import / Export"))
    );
    let scroll_y_count = app
        .world_mut()
        .query::<&Node>()
        .iter(app.world())
        .filter(|n| n.overflow.y == Overflow::scroll_y().y)
        .count();
    assert!(
        scroll_y_count >= 3,
        "catalog, decklist, and open Import/Export drawer must all use Overflow::scroll_y"
    );
}

#[test]
fn home_screen_has_top_nav_amber_underline_ember_cta_and_ascii_labels() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    let world = app.world_mut();
    let (nav_entity, nav_node) = world
        .query_filtered::<(Entity, &Node), With<HomeTopNavBarMarker>>()
        .single(world)
        .expect("HomeTopNavBarMarker");
    assert_eq!(nav_node.width, Val::Percent(100.0));
    assert_eq!(nav_node.flex_shrink, 0.0);

    let nav_texts = collect_subtree_texts(world, nav_entity);
    for tab_label in ["Home", "Decks", "Play Modes", "Story", "Draft"] {
        assert!(
            nav_texts.iter().any(|t| t == tab_label),
            "expected Home top nav tab {tab_label:?}"
        );
    }
    for t in &nav_texts {
        assert!(t.is_ascii(), "non-ASCII text in Home top nav: {t:?}");
    }

    let underline_bg = world
        .query_filtered::<&BackgroundColor, With<HomeNavActiveUnderlineMarker>>()
        .single(world)
        .expect("HomeNavActiveUnderlineMarker");
    let underline_srgba = underline_bg.0.to_srgba();
    assert!(
        underline_srgba.red > 0.85 && underline_srgba.green > 0.50 && underline_srgba.blue < 0.20,
        "active Home nav underline must be amber"
    );

    let (cta_action, cta_bg, cta_border) = world
        .query_filtered::<(&ArenaButtonAction, &BackgroundColor, &BorderColor), With<HomePrimaryCtaMarker>>()
        .single(world)
        .expect("HomePrimaryCtaMarker");
    assert_eq!(*cta_action, ArenaButtonAction::PlaySoloVsBots);
    assert!(srgb_dist(cta_bg.0, COLOR_ARENA_CTA_ORANGE) < 0.01);
    assert!(srgb_dist(cta_border.top, COLOR_ARENA_CTA_ORANGE_BORDER) < 0.01);

    // Clicking the Decks nav tab opens Deckbuilder cleanly.
    let decks_entity = world
        .query::<(Entity, &ArenaButtonAction)>()
        .iter(world)
        .find_map(|(e, a)| (*a == ArenaButtonAction::HomeNavTab(HomeNavTab::Decks)).then_some(e))
        .expect("Decks top nav button");
    world.entity_mut(decks_entity).insert(Pressed);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::Deckbuilder
    );
}

#[test]
fn mulligan_modal_uses_translucent_scrim_you_go_first_and_arena_pill_palette() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.auto_step_bots = false;
        session.queue_input(ArenaUiInput::ClickPlaySoloVsBots);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let world = app.world_mut();
    let (scrim_entity, scrim_bg) = world
        .query_filtered::<(Entity, &BackgroundColor), With<MulliganScrimMarker>>()
        .single(world)
        .expect("MulliganScrimMarker");
    let scrim_alpha = scrim_bg.0.to_srgba().alpha;
    assert!(
        (0.70..0.90).contains(&scrim_alpha),
        "Mulligan scrim alpha {scrim_alpha} must be translucent (< 0.90) so the 3D board shows through"
    );
    assert!(srgb_dist(scrim_bg.0, COLOR_MULLIGAN_SCRIM) < 0.01);

    let scrim_texts = collect_subtree_texts(world, scrim_entity);
    assert!(
        scrim_texts.iter().any(|t| t == "You Go First"),
        "expected 'You Go First' turn-order header in Mulligan overlay"
    );
    for t in &scrim_texts {
        assert!(t.is_ascii(), "non-ASCII text in Mulligan overlay: {t:?}");
    }

    let mut saw_mulligan = false;
    let mut saw_keep = false;
    for (action, bg) in world
        .query::<(&ArenaButtonAction, &BackgroundColor)>()
        .iter(world)
    {
        match action {
            ArenaButtonAction::Mulligan => {
                assert!(
                    srgb_dist(bg.0, COLOR_ARENA_MULLIGAN_BLUE) < 0.01,
                    "Mulligan button must use MTG Arena blue-violet #3B52D9"
                );
                saw_mulligan = true;
            }
            ArenaButtonAction::KeepHand => {
                assert!(
                    srgb_dist(bg.0, COLOR_ARENA_KEEP_ORANGE) < 0.01,
                    "Keep Hand button must use MTG Arena ember-orange #D95B16"
                );
                saw_keep = true;
            }
            _ => {}
        }
    }
    assert!(saw_mulligan && saw_keep);
}

#[test]
fn live_tabletop_bottom_right_priority_control_is_two_tier_with_pass_turn_toggle() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.auto_step_bots = false;
        session.queue_input(ArenaUiInput::ClickPlaySoloVsBots);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ClickKeepHand);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    {
        let table = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .clone()
            .expect("live tabletop snapshot after ClickKeepHand");
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let world = app.world_mut();
    let dock_children: Vec<Entity> = world
        .query_filtered::<&Children, With<BottomRightDockMarker>>()
        .single(world)
        .expect("BottomRightDockMarker")
        .iter()
        .copied()
        .collect();
    assert_eq!(dock_children.len(), 2);

    let (priority_row_entity, priority_row_children): (Entity, Vec<Entity>) = {
        let (entity, children) = world
            .query_filtered::<(Entity, &Children), With<BottomPriorityRowMarker>>()
            .single(world)
            .expect("BottomPriorityRowMarker");
        (entity, children.iter().copied().collect())
    };
    assert_eq!(priority_row_entity, dock_children[1]);
    assert_eq!(priority_row_children.len(), 2);

    let (toggle_entity, toggle_action) = world
        .query_filtered::<(Entity, &ArenaButtonAction), With<PassTurnToggleMarker>>()
        .single(world)
        .expect("PassTurnToggleMarker");
    assert_eq!(*toggle_action, ArenaButtonAction::TogglePassTurn);
    let toggle_texts = collect_subtree_texts(world, toggle_entity);
    assert_eq!(toggle_texts, vec![">>"]);
    assert!(toggle_texts[0].is_ascii());

    let primary_texts = collect_subtree_texts(world, priority_row_children[0]);
    for t in &primary_texts {
        assert!(t.is_ascii(), "non-ASCII text in priority CTA: {t:?}");
    }

    // Pressing `>>` toggles F6 Auto-Pass Until End Step yield mode.
    world.entity_mut(toggle_entity).insert(Pressed);
    app.update();
    app.update();
    assert_eq!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .stack_inspector
            .yield_mode,
        PriorityYieldMode::AutoPassUntilEndStepF6
    );
}

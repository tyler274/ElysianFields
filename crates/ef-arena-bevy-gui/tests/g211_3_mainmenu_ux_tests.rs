#![forbid(unsafe_code)]
//! Integration and UI-structure verification tests for Main Menu UX:
//! - Full-width kinetic hero key-art showcase banner dimensions (no tiny stamp)
//! - Strong typographic hierarchy and primary launch CTA bar prominence
//! - Decluttered progressive-disclosure drawers collapsing by default and expanding on activation
//! - Pure ASCII safety and preservation of all existing Main Menu control contracts

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::name::Name;
use bevy::ecs::query::With;
use bevy::ui::widget::Text;
use bevy::ui::{Node, Overflow, PositionType, Val};
use ef_arena_bevy_gui::arena_polish::ArenaPolishResource;
use ef_arena_bevy_gui::ui::{HomeNavTab, HomePrimaryCtaMarker, HomeTopNavBarMarker};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab,
    DesktopModeHubResource, MainMenuPlayModesSummaryMarker, build_headless_arena_app,
};

fn test_app() -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 0x0211_0003,
    });
    app.update();
    app.update();
    app
}

fn find_named_node(app: &mut App, target: &str) -> (Entity, Node) {
    let world = app.world_mut();
    let mut q = world.query::<(Entity, &Name, &Node)>();
    q.iter(world)
        .find(|(_, name, _)| name.as_str() == target)
        .map(|(e, _, node)| (e, node.clone()))
        .unwrap_or_else(|| panic!("expected named UI node '{target}'"))
}

fn collect_subtree_text(world: &bevy::ecs::world::World, root: Entity, out: &mut Vec<String>) {
    if let Some(text) = world.get::<Text>(root) {
        out.push(text.0.clone());
    }
    if let Some(children) = world.get::<Children>(root) {
        for child in children.iter() {
            collect_subtree_text(world, *child, out);
        }
    }
}

#[test]
fn hero_banner_is_full_width_with_strong_typographic_hierarchy() {
    let mut app = test_app();
    let (banner_entity, banner_node) = find_named_node(&mut app, "main_menu_hero_banner");
    assert_eq!(banner_node.width, Val::Percent(100.0));
    assert_eq!(banner_node.max_width, Val::Px(1280.0));
    assert_eq!(banner_node.height, Val::Px(220.0));
    assert_eq!(banner_node.overflow.x, Overflow::clip().x);

    let (_, backdrop_node) = find_named_node(&mut app, "main_menu_hero_backdrop");
    assert_eq!(backdrop_node.position_type, PositionType::Absolute);
    assert_eq!(backdrop_node.width, Val::Percent(100.0));
    assert_eq!(backdrop_node.height, Val::Percent(100.0));

    let mut texts = Vec::new();
    collect_subtree_text(app.world(), banner_entity, &mut texts);
    assert!(texts.iter().any(|t| t == "ELYSIAN FIELDS"));
    assert!(texts.iter().any(|t| t.contains("COMMANDER EDITION")));
    assert!(texts.iter().all(|t| t.is_ascii()));
}

#[test]
fn primary_cta_bar_and_existing_controls_remain_prominent_and_clickable() {
    let mut app = test_app();
    let (_cta_bar, cta_bar_node) = find_named_node(&mut app, "main_menu_primary_cta_bar");
    assert_eq!(cta_bar_node.width, Val::Percent(100.0));
    assert_eq!(cta_bar_node.overflow.x, Overflow::clip().x);

    let (_deck_sec, deck_node) = find_named_node(&mut app, "main_menu_deck_selector_section");
    assert_eq!(deck_node.width, Val::Percent(100.0));

    let world = app.world_mut();
    let cta_node = world
        .query_filtered::<&Node, With<HomePrimaryCtaMarker>>()
        .single(world)
        .expect("HomePrimaryCtaMarker");
    assert_eq!(cta_node.padding.left, Val::Px(24.0));
    assert_eq!(cta_node.padding.top, Val::Px(10.0));

    let nav_node = world
        .query_filtered::<&Node, With<HomeTopNavBarMarker>>()
        .single(world)
        .expect("HomeTopNavBarMarker");
    assert_eq!(nav_node.overflow.x, Overflow::clip().x);

    assert!(
        world
            .query_filtered::<Entity, With<MainMenuPlayModesSummaryMarker>>()
            .single(world)
            .is_ok()
    );

    let actions: Vec<ArenaButtonAction> = world
        .query::<&ArenaButtonAction>()
        .iter(world)
        .cloned()
        .collect();
    for required in [
        ArenaButtonAction::PlaySoloVsBots,
        ArenaButtonAction::HostPod,
        ArenaButtonAction::JoinPod,
        ArenaButtonAction::OpenLobbyBrowser,
        ArenaButtonAction::OpenDeckbuilder,
        ArenaButtonAction::ToggleDecklistVisibility,
        ArenaButtonAction::HomeNavTab(HomeNavTab::Home),
        ArenaButtonAction::HomeNavTab(HomeNavTab::Decks),
        ArenaButtonAction::HomeNavTab(HomeNavTab::PlayModes),
        ArenaButtonAction::HomeNavTab(HomeNavTab::Story),
        ArenaButtonAction::HomeNavTab(HomeNavTab::Draft),
    ] {
        assert!(actions.contains(&required), "missing {required:?}");
    }
}

#[test]
fn secondary_drawers_collapse_by_default_and_expand_when_activated() {
    let mut app = test_app();

    // Default decluttered state: both drawers bounded cleanly with vertical scroll
    // so lower Mode Hub rows, Smart Bot AI, and row-2 Precons remain reachable.
    let (_hub_ent, hub_collapsed) = find_named_node(&mut app, "main_menu_mode_hub_drawer");
    assert_eq!(hub_collapsed.max_height, Val::Px(132.0));
    assert_eq!(hub_collapsed.overflow.x, Overflow::clip().x);
    assert_eq!(hub_collapsed.overflow.y, Overflow::scroll_y().y);

    let (_exp_ent, exp_collapsed) = find_named_node(&mut app, "main_menu_expansion_drawer");
    assert_eq!(exp_collapsed.max_height, Val::Px(168.0));
    assert_eq!(exp_collapsed.overflow.x, Overflow::clip().x);
    assert_eq!(exp_collapsed.overflow.y, Overflow::scroll_y().y);

    // Expanding mode hub tab reveals full panel height.
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::StoryCampaign;
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();
    let (_hub_ent2, hub_expanded) = find_named_node(&mut app, "main_menu_mode_hub_drawer");
    assert_eq!(hub_expanded.max_height, Val::Auto);

    // Selecting an expansion pack filter expands the expansion vault drawer.
    {
        app.world_mut()
            .resource_mut::<ArenaPolishResource>()
            .selected_pack_filter = Some("EFX".to_owned());
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();
    let (_exp_ent2, exp_expanded) = find_named_node(&mut app, "main_menu_expansion_drawer");
    assert_eq!(exp_expanded.max_height, Val::Auto);
}

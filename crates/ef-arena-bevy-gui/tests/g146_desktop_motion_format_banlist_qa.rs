//! Desktop Bevy GUI QA tests for:
//!
//! 1. Live `Motion: Full / Reduced (0ms)` badge in the Settings/Perf panel backed by existing
//!    accessibility state.
//! 2. Compact `Format: <name> | Deck: <n>/<req>` pill in the Deckbuilder header backed by
//!    existing `session.deckbuilder` state.
//! 3. Compact Lobby banlist override count caption (`House Bans: <n> | Unbans: <n> | Starters:
//!    IMMUNE`).

#![forbid(unsafe_code)]

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    DeckbuilderFormatDeckPillMarker, DesktopHubTab, DesktopModeHubResource,
    LobbyBanlistOverridesCaptionMarker, SettingsMotionBadgeMarker, build_headless_arena_app,
    format_deckbuilder_format_deck_pill, format_lobby_banlist_overrides_caption,
    format_settings_motion_badge,
};
use ef_arena_gui_state::ArenaScreen;

fn collect_subtree_texts_checked(world: &bevy::ecs::world::World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            assert!(
                world.get::<Node>(entity).is_some(),
                "parent entity {entity:?} missing Node (B0004 risk)"
            );
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
    out
}

fn click_action(app: &mut bevy::app::App, action: ArenaButtonAction) {
    let click_ent = app
        .world_mut()
        .spawn((
            action,
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(click_ent);
    app.update();
}

#[test]
fn settings_perf_panel_renders_live_motion_badge_and_toggles() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut hub = app.world_mut().resource_mut::<DesktopModeHubResource>();
        hub.active_tab = DesktopHubTab::PerfHud;
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let badge = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<SettingsMotionBadgeMarker>, With<Node>)>();
        q.single(app.world()).expect("motion badge")
    };
    let initial_texts = collect_subtree_texts_checked(app.world(), badge);
    assert_eq!(
        initial_texts,
        vec![format_settings_motion_badge(false).to_owned()]
    );
    assert!(initial_texts[0].is_ascii());
    assert_eq!(initial_texts[0], "Motion: Full");

    click_action(&mut app, ArenaButtonAction::HubToggleReducedMotion);

    let toggled_badge = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<SettingsMotionBadgeMarker>, With<Node>)>();
        q.single(app.world()).expect("toggled motion badge")
    };
    let toggled_texts = collect_subtree_texts_checked(app.world(), toggled_badge);
    assert_eq!(
        toggled_texts,
        vec![format_settings_motion_badge(true).to_owned()]
    );
    assert!(toggled_texts[0].is_ascii());
    assert_eq!(toggled_texts[0], "Motion: Reduced (0ms)");
}

#[test]
fn deckbuilder_header_renders_format_and_deck_count_pill() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let expected = {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::Deckbuilder;
        session.ui_revision = session.ui_revision.saturating_add(1);
        format_deckbuilder_format_deck_pill(&session)
    };
    assert!(expected.is_ascii());
    assert!(expected.starts_with("Format: "));
    assert!(expected.contains(" | Deck: "));
    assert!(expected.contains('/'));

    app.update();

    let pill = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<DeckbuilderFormatDeckPillMarker>, With<Node>)>();
        q.single(app.world()).expect("format/deck pill")
    };
    let texts = collect_subtree_texts_checked(app.world(), pill);
    assert_eq!(texts, vec![expected]);
}

#[test]
fn lobby_renders_live_banlist_override_counts_caption() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let expected = {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session
            .rule0_draft
            .house_banned_cards
            .insert("Sol Ring".to_owned());
        session
            .rule0_draft
            .unbanned_cards
            .insert("Mana Crypt".to_owned());
        session.ui_revision = session.ui_revision.saturating_add(1);
        format_lobby_banlist_overrides_caption(&session)
    };
    assert_eq!(expected, "House Bans: 1 | Unbans: 1 | Starters: IMMUNE");
    assert!(expected.is_ascii());

    app.update();

    let caption = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<LobbyBanlistOverridesCaptionMarker>>();
        q.single(app.world())
            .expect("lobby banlist overrides caption")
            .0
            .clone()
    };
    assert_eq!(caption, expected);
}

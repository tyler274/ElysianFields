//! G146.38 Bevy ECS integration QA tests:
//!
//! 1. Settings/Perf HUD renders a live `343 m/s` thunder speed-of-sound delay readout backed
//!    directly by `G144WeatherHudState` and `format_thunder_binaural_readout` (`B0004`-safe).
//! 2. Deckbuilder renders pure-ASCII `Lands` and `Nonlands` quick-toggle filter chips that toggle
//!    on/off and clear cleanly on `ResetFilters`.
//! 3. Mulligan modal footer renders the single-line `[K] Keep Hand | [M] Mulligan | [Esc] Close`
//!    shortcut hint (`FlexWrap::NoWrap` + `LineBreak::NoWrap`).

#![forbid(unsafe_code)]

use std::time::Duration;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::text::{LineBreak, TextLayout};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::widget::Text;
use bevy::ui::{FlexWrap, Node};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    DeckbuilderKindFilterChipMarker, DeckbuilderQuickKindFilter, DesktopHubTab,
    DesktopModeHubResource, MULLIGAN_SHORTCUT_HINT, MulliganShortcutHintMarker,
    SettingsThunderDelayStripMarker, SettingsThunderDelayTextMarker, build_headless_arena_app,
    format_settings_thunder_delay_readout,
};
use ef_arena_deckbuilder_ui::DeckbuilderInput;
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
fn settings_perf_hud_renders_live_343_mps_thunder_delay_readout() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::PerfHud;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    click_action(&mut app, ArenaButtonAction::SetThunderDistanceMeters(1_029));

    let strip_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<SettingsThunderDelayStripMarker>, With<Node>)>();
        let strip = q.single(app.world()).expect("settings thunder strip");
        collect_subtree_texts_checked(app.world(), strip)
    };
    assert!(strip_texts.iter().all(|t| t.is_ascii()));

    let expected = format_settings_thunder_delay_readout(
        app.world()
            .get_resource::<ef_arena_bevy_gui::G144WeatherHudState>(),
    );
    let readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<SettingsThunderDelayTextMarker>>();
        q.single(app.world())
            .expect("settings thunder readout")
            .0
            .clone()
    };
    assert_eq!(readout, expected);
    assert!(readout.contains("Dist: 1029 m"));
    assert!(readout.contains("Delay: 3000 ms @ 343 m/s"));
}

#[test]
fn deckbuilder_lands_and_nonlands_chips_toggle_and_reset() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::Deckbuilder;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let mut chip_q = app.world_mut().query_filtered::<(
        Entity,
        &DeckbuilderKindFilterChipMarker,
        &ArenaButtonAction,
    ), With<Node>>();
    let chips: Vec<_> = chip_q
        .iter(app.world())
        .map(|(e, m, a)| (e, m.0, a.clone()))
        .collect();
    assert_eq!(chips.len(), 2);
    for (ent, kind, act) in &chips {
        let texts = collect_subtree_texts_checked(app.world(), *ent);
        assert!(texts.iter().all(|t| t.is_ascii()));
        assert_eq!(*act, ArenaButtonAction::DeckbuilderToggleKindFilter(*kind));
    }

    click_action(
        &mut app,
        ArenaButtonAction::DeckbuilderToggleKindFilter(DeckbuilderQuickKindFilter::Lands),
    );
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder_kind_filter,
        DeckbuilderQuickKindFilter::Lands
    );

    // Clicking active chip again returns to All.
    click_action(
        &mut app,
        ArenaButtonAction::DeckbuilderToggleKindFilter(DeckbuilderQuickKindFilter::Lands),
    );
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder_kind_filter,
        DeckbuilderQuickKindFilter::All
    );

    // Nonlands clears on ResetFilters.
    click_action(
        &mut app,
        ArenaButtonAction::DeckbuilderToggleKindFilter(DeckbuilderQuickKindFilter::Nonlands),
    );
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder_kind_filter,
        DeckbuilderQuickKindFilter::Nonlands
    );
    click_action(
        &mut app,
        ArenaButtonAction::DeckbuilderAction(DeckbuilderInput::ResetFilters),
    );
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder_kind_filter,
        DeckbuilderQuickKindFilter::All
    );
}

#[test]
fn mulligan_modal_footer_renders_single_line_shortcut_hint() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MulliganModal;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let world = app.world_mut();
    let (hint_entity, hint_node) = world
        .query_filtered::<(Entity, &Node), With<MulliganShortcutHintMarker>>()
        .single(world)
        .expect("MulliganShortcutHintMarker");
    assert_eq!(hint_node.flex_wrap, FlexWrap::NoWrap);
    let texts = collect_subtree_texts_checked(world, hint_entity);
    assert_eq!(texts, vec![MULLIGAN_SHORTCUT_HINT.to_owned()]);
    assert!(texts[0].is_ascii());

    let layout = world
        .query_filtered::<&TextLayout, With<Text>>()
        .iter(world)
        .find(|l| l.linebreak == LineBreak::NoWrap)
        .expect("expected NoWrap TextLayout on mulligan hint");
    assert_eq!(layout.linebreak, LineBreak::NoWrap);
}

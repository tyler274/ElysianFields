use accesskit::Live;
use bevy::MinimalPlugins;
use bevy::a11y::AccessibilityNode;
use bevy::app::App;
use bevy::ecs::query::With;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode as BevyKeyCode;
use bevy::input_focus::{FocusCause, InputFocus, InputFocusVisible};
use ef_tabletop_shortcuts_a11y::{
    A11yLiveRegionMarker, A11yPaletteSwatchNode, A11yRadialMenuNode, AnnouncementPriority,
    ColorblindMode, EnqueueAnnouncementEvent, FlushAnnouncementsEvent, KeyChord, KeyCode, MOD_CTRL,
    RadialSector, RadialStickInputEvent, RebindShortcutEvent, ShortcutAction, ShortcutFocusAnchor,
    SwitchColorblindModeEvent, TabletopShortcutsA11yBevyPlugin, TabletopShortcutsA11yState,
    WcagLevel, cycle_focus_anchor,
};

#[test]
fn shortcuts_a11y_plugin_syncs_focus_radial_palette_and_live_region() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TabletopShortcutsA11yBevyPlugin));
    app.update();

    assert!(app.world().contains_resource::<InputFocus>());
    let radial_count = app
        .world_mut()
        .query::<&A11yRadialMenuNode>()
        .iter(app.world())
        .count();
    assert_eq!(radial_count, 8);
    let swatch_count = app
        .world_mut()
        .query::<&A11yPaletteSwatchNode>()
        .iter(app.world())
        .count();
    assert_eq!(swatch_count, 5);

    // Reject conflicting rebind to Space (already PassPriority).
    app.world_mut().write_message(RebindShortcutEvent {
        action: ShortcutAction::Undo,
        chord: KeyChord::plain(KeyCode::Space),
    });
    app.update();
    assert!(
        app.world()
            .resource::<TabletopShortcutsA11yState>()
            .last_error
            .is_some()
    );

    // Valid rebind succeeds.
    app.world_mut().write_message(RebindShortcutEvent {
        action: ShortcutAction::Undo,
        chord: KeyChord::with_modifiers(KeyCode::KeyU, MOD_CTRL),
    });
    app.update();
    let state = app.world().resource::<TabletopShortcutsA11yState>();
    assert!(state.last_error.is_none());
    assert_eq!(
        state.bindings.chord_for(ShortcutAction::Undo),
        Some(KeyChord::with_modifiers(KeyCode::KeyU, MOD_CTRL))
    );

    // Analog stick North maps to PassPriority.
    app.world_mut().write_message(RadialStickInputEvent {
        x_milli: 0,
        y_milli: 900,
        deadzone_milli: 200,
    });
    // Switch to HighContrast (AAA contrast across all 5 swatches).
    app.world_mut().write_message(SwitchColorblindModeEvent {
        mode: ColorblindMode::HighContrast,
    });
    // Assertive announcement updates AccessKit Live::Assertive node.
    app.world_mut().write_message(EnqueueAnnouncementEvent {
        priority: AnnouncementPriority::Assertive,
        category: "priority".to_owned(),
        message: "Your priority to respond.".to_owned(),
        timestamp_ms: 100,
    });
    app.update();

    let state = app.world().resource::<TabletopShortcutsA11yState>();
    assert_eq!(
        state.last_triggered_action,
        Some(ShortcutAction::PassPriority)
    );
    assert_eq!(state.min_palette_wcag, WcagLevel::AAA);

    let live_node = app
        .world_mut()
        .query_filtered::<&AccessibilityNode, With<A11yLiveRegionMarker>>()
        .single(app.world())
        .unwrap();
    assert_eq!(live_node.0.live(), Some(Live::Assertive));
    assert_eq!(live_node.0.label(), Some("Your priority to respond."));
}

#[test]
fn bevy_plugin_all_a11y_nodes_are_ascii_safe_across_all_palettes() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TabletopShortcutsA11yBevyPlugin));
    app.update();

    for mode in [
        ColorblindMode::Default,
        ColorblindMode::Deuteranopia,
        ColorblindMode::Protanopia,
        ColorblindMode::Tritanopia,
        ColorblindMode::HighContrast,
    ] {
        app.world_mut()
            .write_message(SwitchColorblindModeEvent { mode });
        app.update();

        let mut query = app.world_mut().query::<&AccessibilityNode>();
        for node in query.iter(app.world()) {
            if let Some(label) = node.0.label() {
                assert!(
                    label.is_ascii(),
                    "non-ASCII AccessibilityNode label in {mode:?}: {label}"
                );
            }
            if let Some(desc) = node.0.description() {
                assert!(
                    desc.is_ascii(),
                    "non-ASCII AccessibilityNode description in {mode:?}: {desc}"
                );
            }
        }
    }
}

#[test]
fn bevy_plugin_focus_cycling_wraps_and_flushes_at_zero_ms() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TabletopShortcutsA11yBevyPlugin));
    app.insert_resource(ButtonInput::<BevyKeyCode>::default());
    app.update();

    let mut anchors: Vec<_> = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &ShortcutFocusAnchor)>()
        .iter(app.world())
        .map(|(entity, anchor)| (entity, *anchor))
        .collect();
    assert_eq!(anchors.len(), 8);
    anchors.sort_by_key(|(_, anchor)| anchor.tab_order);

    // Forward cycle visits all 8 radial focus anchors and wraps back to index 0.
    let mut current = None;
    let mut visited = Vec::new();
    for _ in 0..8 {
        current = cycle_focus_anchor(&anchors, current, true);
        visited.push(current.unwrap());
    }
    let expected: Vec<_> = anchors.iter().map(|(e, _)| *e).collect();
    assert_eq!(visited, expected);
    assert_eq!(
        cycle_focus_anchor(&anchors, current, true),
        Some(expected[0])
    );
    // Backward wrap from index 0 lands on index 7.
    assert_eq!(
        cycle_focus_anchor(&anchors, Some(expected[0]), false),
        Some(expected[7])
    );

    // Pressing Tab marks InputFocusVisible = true.
    app.world_mut()
        .resource_mut::<ButtonInput<BevyKeyCode>>()
        .press(BevyKeyCode::Tab);
    app.update();
    assert!(app.world().resource::<InputFocusVisible>().0);

    // Focus update + immediate 0 ms flush updates AccessKit live region cleanly.
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(expected[0], FocusCause::Navigated);
    app.world_mut().write_message(EnqueueAnnouncementEvent {
        priority: AnnouncementPriority::Polite,
        category: "nav".to_owned(),
        message: "Focused Pass Priority.".to_owned(),
        timestamp_ms: 10,
    });
    app.world_mut().write_message(FlushAnnouncementsEvent);
    app.update();

    let state = app.world().resource::<TabletopShortcutsA11yState>();
    let active = state.active_announcement.as_ref().expect("flushed entry");
    assert_eq!(active.skip_delay_ms, 0);
    assert!(active.message.is_ascii());
    assert_eq!(RadialSector::ALL.len(), 8);
}

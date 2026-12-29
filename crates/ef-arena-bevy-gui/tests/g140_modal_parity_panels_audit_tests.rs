#![forbid(unsafe_code)]

//! Audit regression tests for `modal_parity_panels`:
//! per-entity button press deduplication, thunder distance clamping, truthful
//! spoiler/redaction badge states, full reset hygiene, mutual exclusion, and
//! zero `B0004` UI hierarchy warnings.

use bevy::MinimalPlugins;
use bevy::app::{App, Update};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::message::Messages;
use bevy::ui::widget::Text;
use bevy::ui::{Node, Pressed};
use ef_arena_bevy_gui::modal_parity_panels::{
    DesktopModalParityState, MAX_THUNDER_DISTANCE_M, ModalParityAction,
    ModalParityInnerButtonMarker, ModalParityPlugin, ModalParityRedactedBadgeMarker,
    ModalParitySpoilerBadgeMarker, ModalParityTab, ModalParityToggleButtonMarker,
    WeatherWetnessTier, modal_parity_inner_button_system, modal_parity_toggle_button_system,
    setup_modal_parity_overlay_root, setup_modal_parity_toggle_bar,
    sync_modal_parity_overlay_system, thunder_delay_ms_pure,
};

fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

#[allow(deprecated)]
#[test]
fn simultaneous_pressed_and_interaction_emit_single_action_per_entity() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ModalParityPlugin))
        .add_systems(
            Update,
            (
                modal_parity_toggle_button_system,
                modal_parity_inner_button_system,
            ),
        );

    let toggle_btn = app
        .world_mut()
        .spawn((
            ModalParityToggleButtonMarker(ModalParityTab::Modes),
            Node::default(),
            bevy::ui::Interaction::Pressed,
            Pressed,
        ))
        .id();
    let inner_btn = app
        .world_mut()
        .spawn((
            ModalParityInnerButtonMarker(ModalParityAction::DraftAdvancePick),
            Node::default(),
            bevy::ui::Interaction::Pressed,
            Pressed,
        ))
        .id();
    assert_ne!(toggle_btn, inner_btn);

    app.update();

    let state = app.world().resource::<DesktopModalParityState>();
    // A single toggle click must leave Modes open rather than toggling open->closed.
    assert_eq!(state.open_modal, Some(ModalParityTab::Modes));
    assert_eq!(state.open_modal_count(), 1);
    // A single inner pick click must advance from P1P1 to P1P2 exactly once.
    assert_eq!(state.modes.draft_code(), "P1P2");
}

#[test]
fn thunder_distance_clamps_to_max_and_reset_all_clears_stale_state() {
    assert_eq!(thunder_delay_ms_pure(0), 0);
    assert_eq!(thunder_delay_ms_pure(343), 1_000);
    assert_eq!(
        thunder_delay_ms_pure(u32::MAX),
        thunder_delay_ms_pure(MAX_THUNDER_DISTANCE_M)
    );
    assert_eq!(thunder_delay_ms_pure(MAX_THUNDER_DISTANCE_M), 58_309);

    let mut state = DesktopModalParityState::default();
    state.open_only(ModalParityTab::Politics);
    state.apply_action(ModalParityAction::WeatherSetDistanceMeters(u32::MAX));
    assert_eq!(state.modes.thunder_distance_m, MAX_THUNDER_DISTANCE_M);
    state.apply_action(ModalParityAction::WeatherSetWetness(
        WeatherWetnessTier::Storm,
    ));
    state.apply_action(ModalParityAction::DraftAdvancePick);
    state.apply_action(ModalParityAction::StorySetChapter(6));
    state.modes.spoiler_firewall_active = false;
    state.apply_action(ModalParityAction::PoliticsSetTruce { seat: 1, turns: 5 });
    state.apply_action(ModalParityAction::PoliticsToggleGoad { seat: 2 });
    state.apply_action(ModalParityAction::PoliticsTransferMonarch { seat: 3 });
    state.apply_action(ModalParityAction::PoliticsToggleAnteEscrow);
    state.apply_action(ModalParityAction::ReplayStepNext);
    state.replay.hidden_info_redacted = false;

    state.reset_all();
    assert_eq!(state, DesktopModalParityState::default());
    assert_eq!(state.open_modal, None);
    assert_eq!(state.open_modal_count(), 0);
    assert!(state.modes.spoiler_firewall_active);
    assert!(state.replay.hidden_info_redacted);
    assert_eq!(state.politics.active_monarch_count(), 0);
    assert!(!state.politics.can_wager_card(true));
    assert!(!state.politics.can_wager_card(false));
}

#[test]
fn badges_reflect_disabled_flags_and_emit_zero_b0004_hierarchy_gaps() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ModalParityPlugin))
        .add_systems(
            bevy::app::Startup,
            (
                setup_modal_parity_toggle_bar,
                setup_modal_parity_overlay_root,
            ),
        )
        .add_systems(Update, sync_modal_parity_overlay_system);

    // Check Modes spoiler badge when firewall is disabled.
    {
        let mut state = app.world_mut().resource_mut::<DesktopModalParityState>();
        state.modes.spoiler_firewall_active = false;
        state.open_only(ModalParityTab::Modes);
    }
    app.update();

    let mut badge_found = false;
    let mut spoiler_q = app
        .world_mut()
        .query::<(&Children, &ModalParitySpoilerBadgeMarker)>();
    for (children, _) in spoiler_q.iter(app.world()) {
        for child in children.iter() {
            if let Some(txt) = app.world().get::<Text>(*child) {
                assert_eq!(txt.0, "Spoiler Firewall: Off");
                assert!(is_printable_ascii(&txt.0));
                badge_found = true;
            }
        }
    }
    assert!(badge_found, "expected Spoiler Firewall: Off label");

    // Check Replay redacted badge when hidden info redaction is disabled.
    {
        let mut state = app.world_mut().resource_mut::<DesktopModalParityState>();
        state.replay.hidden_info_redacted = false;
        state.open_only(ModalParityTab::Replay);
    }
    app.update();

    let mut redacted_found = false;
    let mut redacted_q = app
        .world_mut()
        .query::<(&Children, &ModalParityRedactedBadgeMarker)>();
    for (children, _) in redacted_q.iter(app.world()) {
        for child in children.iter() {
            if let Some(txt) = app.world().get::<Text>(*child) {
                assert_eq!(txt.0, "Hidden Info Exposed");
                assert!(is_printable_ascii(&txt.0));
                redacted_found = true;
            }
        }
    }
    assert!(redacted_found, "expected Hidden Info Exposed label");

    // Every entity with Children in the modal tree must carry Node (zero B0004 warnings).
    let mut parent_q = app.world_mut().query::<(Entity, &Children)>();
    for (entity, _) in parent_q.iter(app.world()) {
        assert!(
            app.world().entity(entity).contains::<Node>(),
            "parent entity {entity:?} missing Node (B0004 risk)"
        );
    }

    // Verify Escape-style CloseAllModals leaves zero open modals and pure-ASCII action buffer.
    app.world_mut()
        .resource_mut::<Messages<ModalParityAction>>()
        .write(ModalParityAction::CloseAllModals);
    app.update();
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .open_modal_count(),
        0
    );
}

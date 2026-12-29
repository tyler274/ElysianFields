//! Headless Bevy `0.20.1` integration tests for `G126LiveSettingsAutopassBridgePlugin`.

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, AutoPassDecision, AutoPassSeatSnapshot, G115UnifiedGuiState,
    G126_MAX_VRAM_BUDGET_MIB, G126GraphicsPipelineMode, G126LiveSettingsAutopassBridgePlugin,
    G126LiveSettingsAutopassState, UpdateG126LiveSettingsCommand, build_headless_arena_app,
};
use ef_mtg_deckbuilder::DecklistVisibility;

#[test]
fn arena_bevy_gui_mounts_g126_live_settings_bridge_and_mirrors_reduced_motion() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    assert!(app.is_plugin_added::<G126LiveSettingsAutopassBridgePlugin>());

    app.world_mut()
        .resource_mut::<G115UnifiedGuiState>()
        .last_reduced_motion = true;
    app.update();

    let state = app.world().resource::<G126LiveSettingsAutopassState>();
    assert!(state.reduced_motion);
    assert_eq!(state.decklist_visibility, DecklistVisibility::Closed);
    assert_eq!(state.restarts_required, 0);
    assert!(state.tick_count >= 1);
    assert_ne!(state.snapshot_digest, 0);
}

#[test]
fn autopass_passes_only_active_zero_action_seat_and_never_passes_opponents() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G126LiveSettingsAutopassBridgePlugin));

    app.world_mut()
        .write_message(UpdateG126LiveSettingsCommand {
            graphics_mode: Some(G126GraphicsPipelineMode::Dlss5NeuralSolari),
            vram_budget_mib: Some(99_999),
            raytraced_audio_enabled: Some(true),
            decklist_visibility: Some(DecklistVisibility::Open),
            autopass_enabled: Some(true),
            full_control_hold: Some(false),
            active_priority_seat: Some(0),
            seat_snapshots: Some(vec![
                AutoPassSeatSnapshot {
                    seat_id: 0,
                    is_priority_holder: true,
                    legal_action_count: 0,
                    has_stack_interrupt: false,
                },
                AutoPassSeatSnapshot {
                    seat_id: 1,
                    is_priority_holder: false,
                    legal_action_count: 3,
                    has_stack_interrupt: false,
                },
                AutoPassSeatSnapshot {
                    seat_id: 2,
                    is_priority_holder: true,
                    legal_action_count: 2,
                    has_stack_interrupt: false,
                },
            ]),
        });
    app.update();

    let state = app.world().resource::<G126LiveSettingsAutopassState>();
    assert_eq!(
        state.graphics_mode,
        G126GraphicsPipelineMode::Dlss5NeuralSolari
    );
    assert_eq!(state.vram_budget_mib, G126_MAX_VRAM_BUDGET_MIB);
    assert_eq!(state.decklist_visibility, DecklistVisibility::Open);
    assert_eq!(state.restarts_required, 0);
    assert_eq!(
        state.seat_decisions,
        vec![
            AutoPassDecision::AutoPassPriority,
            AutoPassDecision::HoldNotPrioritySeat,
            AutoPassDecision::HoldNotPrioritySeat,
        ]
    );

    // Opponent holding priority with legal actions must NEVER auto-pass.
    app.world_mut()
        .write_message(UpdateG126LiveSettingsCommand {
            active_priority_seat: Some(2),
            ..UpdateG126LiveSettingsCommand::default()
        });
    app.update();
    let state = app.world().resource::<G126LiveSettingsAutopassState>();
    assert_eq!(
        state.seat_decisions[2],
        AutoPassDecision::HoldHasLegalActions
    );
}

#[test]
fn live_settings_autopass_digest_is_deterministic_across_fresh_apps() {
    let cmd = UpdateG126LiveSettingsCommand {
        graphics_mode: Some(G126GraphicsPipelineMode::WebGpuCompatible),
        vram_budget_mib: Some(4_096),
        raytraced_audio_enabled: Some(false),
        decklist_visibility: Some(DecklistVisibility::Closed),
        autopass_enabled: Some(true),
        full_control_hold: Some(false),
        active_priority_seat: Some(0),
        seat_snapshots: Some(vec![AutoPassSeatSnapshot {
            seat_id: 0,
            is_priority_holder: true,
            legal_action_count: 0,
            has_stack_interrupt: false,
        }]),
    };

    let mut app_a = App::new();
    app_a.add_plugins((MinimalPlugins, G126LiveSettingsAutopassBridgePlugin));
    app_a.world_mut().write_message(cmd.clone());
    app_a.update();

    let mut app_b = App::new();
    app_b.add_plugins((MinimalPlugins, G126LiveSettingsAutopassBridgePlugin));
    app_b.world_mut().write_message(cmd);
    app_b.update();

    let digest_a = app_a
        .world()
        .resource::<G126LiveSettingsAutopassState>()
        .snapshot_digest;
    let digest_b = app_b
        .world()
        .resource::<G126LiveSettingsAutopassState>()
        .snapshot_digest;
    assert_eq!(digest_a, digest_b);
    assert_ne!(digest_a, 0);
}

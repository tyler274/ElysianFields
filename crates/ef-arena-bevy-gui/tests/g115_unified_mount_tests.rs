//! End-to-end headless Bevy `0.20.1` integration tests verifying the unified G115 mount
//! (`LiveSettingsBevyPlugin`, `LapidaryBevyUiPlugin`, `WeatherCorePlugin`,
//! `RaytracedAudioPlugin`, plus `auto_pass_and_visibility`, `card_anatomy`,
//! `local_llm_persona`, `lapidary_upgrade`, and `arena_touch_controls`).

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::message::Messages;
use bevy::time::TimeUpdateStrategy;
use bevy::transform::components::Transform;
use bevy_weather_core::{
    LightningMotionMode, LightningSystemState, WeatherDirector, WeatherPreset,
};
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, G115UnifiedGuiState, G115UnifiedMountPlugin, build_headless_arena_app,
};
use ef_arena_deckbuilder_ui::CardProvenance;
use ef_commander_lobby::{AutoPassPolicy, DecklistPrivacyMode};
use ef_lapidary_bevy_ui::{AnteWagerModalState, ExtractionSatchelHudState, LapidaryBenchState};
use ef_live_settings::{
    GameSettingsV1, GraphicsPreset, ListeningMode as SettingsListeningMode, LiveSettingsRes,
    SettingsCommandEvent,
};
use ef_mobile_touch_shell::{ExplainerDrawerInput, ExplainerDrawerState};
use ef_mtg_rules::PlayerId;
use ef_raytraced_audio_bevy::{
    AcousticPulseBuffer, HudCompassArc, ListeningMode as AudioListeningMode, PendingThunderQueue,
    SpatialListener, WeatherAudioCouplingState,
};

#[test]
fn unified_mount_ticks_all_mounted_plugins_without_collisions() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        250,
    )));

    // ArenaBevyGuiPlugin must already mount G115UnifiedMountPlugin.
    assert!(app.is_plugin_added::<G115UnifiedMountPlugin>());

    // Spawn a spatial audio listener to verify live settings propagation into RaytracedAudioPlugin.
    let listener_ent = app
        .world_mut()
        .spawn((
            SpatialListener::headphones(),
            Transform::from_xyz(0.0, 1.6, 0.0),
        ))
        .id();

    // Prime Bevy Time and execute one full frame across every mounted subsystem.
    app.update();

    assert!(app.world().contains_resource::<LiveSettingsRes>());
    assert!(app.world().contains_resource::<LapidaryBenchState>());
    assert!(app.world().contains_resource::<ExtractionSatchelHudState>());
    assert!(app.world().contains_resource::<AnteWagerModalState>());
    assert!(app.world().contains_resource::<WeatherDirector>());
    assert!(app.world().contains_resource::<WeatherAudioCouplingState>());
    assert!(app.world().contains_resource::<PendingThunderQueue>());
    assert!(app.world().contains_resource::<AcousticPulseBuffer>());
    assert!(app.world().contains_resource::<HudCompassArc>());
    assert!(app.world().contains_resource::<G115UnifiedGuiState>());

    // Flip zero-restart live settings: reduced_motion = true, SpeakersStereo.
    let mut next_settings = GameSettingsV1::from_preset(GraphicsPreset::High);
    next_settings.ux.reduced_motion = true;
    next_settings.audio.listening_mode = SettingsListeningMode::SpeakersStereo;
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ApplyImmediate(Box::new(
            next_settings,
        )));
    app.update();

    assert_eq!(
        app.world().resource::<LightningSystemState>().motion_mode,
        LightningMotionMode::ReducedMotion
    );
    assert_eq!(
        app.world()
            .get::<SpatialListener>(listener_ent)
            .expect("listener component must exist")
            .listening_mode,
        AudioListeningMode::SpeakersStereo
    );
    assert!(
        app.world()
            .resource::<G115UnifiedGuiState>()
            .last_reduced_motion
    );
    assert_eq!(
        app.world()
            .resource::<G115UnifiedGuiState>()
            .last_listening_mode,
        SettingsListeningMode::SpeakersStereo
    );
    assert!(
        app.world()
            .resource::<G115UnifiedGuiState>()
            .sync_tick_count
            >= 2
    );
}

#[test]
fn weather_thunder_to_audio_compass_and_offline_banter_pipeline_runs_end_to_end() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            250,
        )))
        .add_plugins(G115UnifiedMountPlugin);

    app.world_mut().spawn((
        SpatialListener::headphones(),
        Transform::from_xyz(0.0, 1.6, 0.0),
    ));
    app.update();

    // Switch weather to Thunderstorm and schedule a 343.0 m strike (~1.0 s delay).
    app.world_mut()
        .resource_mut::<WeatherDirector>()
        .snap_to_preset(WeatherPreset::Thunderstorm);
    let _entry = app
        .world_mut()
        .resource_mut::<PendingThunderQueue>()
        .schedule_thunder_from_bolt_world_pos([343.0, 1.6, 0.0], [0.0, 1.6, 0.0], 0.95, false);

    // 3 ticks = 0.75 s -> thunder crack has NOT arrived yet.
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        app.world()
            .resource::<G115UnifiedGuiState>()
            .thunder_cracks_observed,
        0
    );

    // 4th tick = 1.00 s -> ThunderCrackReadyEvent fires -> updates HudCompassArc + banter cue!
    app.update();
    let unified = app.world().resource::<G115UnifiedGuiState>();
    assert_eq!(unified.thunder_cracks_observed, 1);
    assert_eq!(unified.last_weather_preset, WeatherPreset::Thunderstorm);
    let cue = unified
        .last_banter_cue
        .as_ref()
        .expect("offline banter cue must be emitted on thunder arrival");
    assert!(!cue.dialogue_line.is_empty());

    let compass = app.world().resource::<HudCompassArc>();
    assert!(
        compass.indicators().iter().any(|i| i.is_thunder),
        "arriving thunder crack must appear on Deaf/HoH HudCompassArc"
    );
}

#[test]
fn lobby_privacy_card_anatomy_starter_lock_and_mobile_drawer_adapters_work() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            250,
        )))
        .add_plugins(G115UnifiedMountPlugin);
    app.update();

    let mut unified = app.world_mut().resource_mut::<G115UnifiedGuiState>();

    // Non-host cannot weaken lobby privacy; host can.
    assert!(
        unified
            .set_lobby_privacy_mode(
                PlayerId(1),
                PlayerId(0),
                DecklistPrivacyMode::FullOpenDecklists
            )
            .is_err()
    );
    assert!(
        unified
            .set_lobby_privacy_mode(
                PlayerId(0),
                PlayerId(0),
                DecklistPrivacyMode::RevealCommandersOnly
            )
            .is_ok()
    );

    // Auto-pass mode updates both APNAP resolver and mobile toggle state.
    assert!(unified.select_auto_pass_policy(PlayerId(0), AutoPassPolicy::YieldUntilEndOfTurn));
    assert_eq!(
        unified.auto_pass_resolver.policy(PlayerId(0)),
        Some(AutoPassPolicy::YieldUntilEndOfTurn)
    );

    // Card anatomy builds Mana Font glyphs and nested explainer cards.
    let spec = unified.set_card_preview_anatomy(
        "Storm Conduit",
        "{2}{U}{R}",
        "Flying, Haste\n{T}: Deal 2 damage to any target.",
    );
    assert_eq!(spec.title_bar.mana_cost_strip.len(), 3);
    assert!(!spec.explainer_stack.is_empty());

    // Starter-deck lock blocks destructive action on soulbound starter card.
    let badge = unified.check_starter_card_action(CardProvenance::SoulboundStarter, 1);
    assert!(badge.is_locked);

    // Mobile drawer opens cleanly via long-press input controller.
    unified.apply_touch_drawer_input(ExplainerDrawerInput::LongPressCard {
        card_id: 99,
        nested_count: 2,
    });
    assert_eq!(unified.touch_drawer.state, ExplainerDrawerState::Half);
    assert_eq!(unified.touch_drawer.active_card_id, Some(99));
}

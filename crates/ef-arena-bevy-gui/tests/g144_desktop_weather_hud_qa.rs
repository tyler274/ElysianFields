//! G144.1 Bevy ECS integration QA tests for `G144WeatherHudBridgePlugin`:
//! - All 8 `WeatherPreset::ALL` presets cycle through `WeatherDirector`, `G144WeatherHudState`,
//!   and the live Tabletop top-bar `WeatherCycleButtonMarker` / `WeatherHudReadoutMarker`.
//! - `reduced_motion` forces `lightning_flash == 0.0` on `G144WeatherHudState` (and on
//!   `ef_bevy_table_3d::TabletopWeatherGemState` when `feature = "native-window"` is enabled).
//! - Live `PendingThunderQueue` delays display honestly as pure-ASCII `Wx: <Preset> | Thunder: <ms>ms`.
//! - Zero `B0004` warnings (`Node` present on every parent in the weather HUD subtree) and
//!   bounded behavior when optional weather/audio resources are absent.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use bevy_weather_core::{LightningSystemState, WeatherDirector, WeatherPreset};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, G144_MAX_THUNDER_DELAY_MS,
    G144WeatherHudBridgePlugin, G144WeatherHudState, ReducedMotion, WeatherCycleButtonMarker,
    WeatherHudReadoutMarker, build_headless_arena_app, format_weather_hud_readout,
    next_weather_preset, sanitize_unit_f32,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, GuiTableView, LocalPlayerView, PhaseStop, SeatTurnState,
};
use ef_raytraced_audio_bevy::PendingThunderQueue;

fn minimal_table_view() -> GuiTableView {
    GuiTableView {
        turn_number: 1,
        active_seat: 0,
        priority_seat: 0,
        current_phase: PhaseStop::Main1,
        combat_mode: CombatStepMode::None,
        local_player: LocalPlayerView {
            seat: 0,
            player_name: "Stelle".to_owned(),
            deck_name: "Astral Express".to_owned(),
            life: 40,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            mana_pool_summary: String::new(),
            available_mana: 4,
            land_drops_remaining: 1,
            library_count: 92,
            graveyard_count: 0,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::ActiveWithPriority,
        },
        opponents: Vec::new(),
        stack: Vec::new(),
        token_clusters: Vec::new(),
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    }
}

fn assert_no_b0004_in_subtree(world: &bevy::ecs::world::World, root: bevy::ecs::entity::Entity) {
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(children) = world.get::<Children>(entity) {
            assert!(
                world.get::<Node>(entity).is_some(),
                "parent entity {entity:?} inside weather HUD subtree missing Node (B0004 risk)"
            );
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
}

fn current_readout_text(app: &mut App) -> String {
    let mut q = app
        .world_mut()
        .query_filtered::<&Text, With<WeatherHudReadoutMarker>>();
    let texts: Vec<String> = q.iter(app.world()).map(|t| t.0.clone()).collect();
    assert_eq!(
        texts.len(),
        1,
        "expected exactly one WeatherHudReadoutMarker, got {texts:?}"
    );
    texts.into_iter().next().expect("single readout")
}

#[test]
fn weather_cycle_button_rotates_all_eight_presets_and_updates_hud_readout() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(minimal_table_view());
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let mut btn_q = app.world_mut().query_filtered::<(
        bevy::ecs::entity::Entity,
        &ArenaButtonAction,
    ), (With<WeatherCycleButtonMarker>, With<Node>)>();
    let buttons: Vec<_> = btn_q
        .iter(app.world())
        .map(|(e, a)| (e, a.clone()))
        .collect();
    assert_eq!(buttons.len(), 1, "expected one WeatherCycleButtonMarker");
    assert_eq!(buttons[0].1, ArenaButtonAction::CycleWeather);
    assert_no_b0004_in_subtree(app.world(), buttons[0].0);

    let initial_text = current_readout_text(&mut app);
    assert_eq!(initial_text, "Wx: Clear | Thunder: 0ms");
    let initial_digest = app
        .world()
        .resource::<G144WeatherHudState>()
        .snapshot_digest;

    let mut seen_presets = Vec::new();
    let mut seen_digests = std::collections::BTreeSet::new();
    seen_digests.insert(initial_digest);

    for step in 1..=WeatherPreset::ALL.len() {
        let click_ent = app
            .world_mut()
            .spawn((
                ArenaButtonAction::CycleWeather,
                #[allow(deprecated)]
                bevy::ui::Interaction::Pressed,
            ))
            .id();
        app.update();
        app.world_mut().despawn(click_ent);
        // Ensure UI sync reflects latest digest after click + WeatherDirector sync.
        app.update();

        let expected = WeatherPreset::ALL[step % WeatherPreset::ALL.len()];
        assert_eq!(
            app.world().resource::<WeatherDirector>().active_preset,
            expected
        );
        let expected_text = format_weather_hud_readout(expected, 0);
        let digest = {
            let hud = app.world().resource::<G144WeatherHudState>();
            assert_eq!(hud.active_preset, expected);
            assert_eq!(hud.cycle_count, step as u64);
            assert!(hud.hud_readout_ascii.is_ascii());
            assert_eq!(hud.hud_readout_ascii, expected_text);
            hud.snapshot_digest
        };
        let rendered = current_readout_text(&mut app);
        assert_eq!(rendered, expected_text);
        assert!(rendered.is_ascii());
        seen_presets.push(expected);
        seen_digests.insert(digest);
    }

    assert_eq!(seen_presets.len(), 8);
    assert_eq!(seen_presets[7], WeatherPreset::Clear);
    assert_eq!(seen_digests.len(), 8);
    assert_eq!(
        app.world()
            .resource::<G144WeatherHudState>()
            .snapshot_digest,
        initial_digest
    );
}

#[test]
fn reduced_motion_clamps_lightning_flash_to_zero_and_syncs_thunder_delay() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(minimal_table_view());
        session.ui_revision = session.ui_revision.saturating_add(1);
    }

    app.world_mut()
        .resource_mut::<WeatherDirector>()
        .snap_to_preset(WeatherPreset::Thunderstorm);
    {
        let mut lightning = app.world_mut().resource_mut::<LightningSystemState>();
        lightning.active_bolt_age_s = Some(0.08);
        lightning.active_strike_strength = 1.0;
        lightning.last_flash.normalized_intensity = 0.85;
    }
    let _entry = app
        .world_mut()
        .resource_mut::<PendingThunderQueue>()
        .schedule_thunder_from_bolt_world_pos([343.0, 1.6, 0.0], [0.0, 1.6, 0.0], 0.9, false);

    app.update();

    {
        let hud = app.world().resource::<G144WeatherHudState>();
        assert_eq!(hud.active_preset, WeatherPreset::Thunderstorm);
        assert!(!hud.reduced_motion);
        assert!(
            hud.lightning_flash > 0.5,
            "expected active return-stroke flash > 0.5, got {}",
            hud.lightning_flash
        );
        assert!(
            (900..=1_050).contains(&hud.thunder_delay_ms),
            "unexpected thunder delay {}ms",
            hud.thunder_delay_ms
        );
        assert!(
            hud.hud_readout_ascii
                .starts_with("Wx: Thunderstorm | Thunder: ")
        );
        assert!(hud.hud_readout_ascii.ends_with("ms"));
    }

    let rendered_storm = current_readout_text(&mut app);
    assert!(rendered_storm.starts_with("Wx: Thunderstorm | Thunder: "));
    assert!(rendered_storm.is_ascii());

    // Flip reduced motion ON -> lightning_flash must stay strictly 0.0.
    app.world_mut().resource_mut::<ReducedMotion>().enabled = true;
    {
        let mut lightning = app.world_mut().resource_mut::<LightningSystemState>();
        lightning.active_bolt_age_s = Some(0.08);
        lightning.active_strike_strength = 1.0;
    }
    app.update();

    let hud_rm = app.world().resource::<G144WeatherHudState>();
    assert!(hud_rm.reduced_motion);
    assert_eq!(hud_rm.lightning_flash, 0.0);
    assert_eq!(hud_rm.rain_intensity, 1.0);
    assert_eq!(hud_rm.wetness_target, 1.0);
}

#[cfg(feature = "native-window")]
#[test]
fn native_window_tabletop_weather_gem_state_syncs_live() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    app.insert_resource(ef_bevy_table_3d::TabletopWeatherGemState::default());

    app.world_mut()
        .resource_mut::<WeatherDirector>()
        .snap_to_preset(WeatherPreset::Downpour);
    {
        let mut lightning = app.world_mut().resource_mut::<LightningSystemState>();
        lightning.active_bolt_age_s = Some(0.08);
        lightning.active_strike_strength = 1.0;
    }
    app.update();

    let gem = app
        .world()
        .resource::<ef_bevy_table_3d::TabletopWeatherGemState>();
    assert!((gem.rain_intensity - 0.85).abs() < 1.0e-5);
    assert!((gem.storm_wetness - 0.92).abs() < 1.0e-5);
    assert!(gem.lightning_flash > 0.5);
    assert!(!gem.reduced_motion);

    app.world_mut().resource_mut::<ReducedMotion>().enabled = true;
    app.update();

    let gem_rm = app
        .world()
        .resource::<ef_bevy_table_3d::TabletopWeatherGemState>();
    assert_eq!(gem_rm.lightning_flash, 0.0);
    assert!(gem_rm.reduced_motion);
}

#[test]
fn headless_missing_optional_resources_and_pure_helpers_stay_bounded() {
    assert_eq!(sanitize_unit_f32(f32::NAN), 0.0);
    assert_eq!(sanitize_unit_f32(f32::INFINITY), 0.0);
    assert_eq!(sanitize_unit_f32(f32::NEG_INFINITY), 0.0);
    assert_eq!(sanitize_unit_f32(-0.5), 0.0);
    assert_eq!(sanitize_unit_f32(1.5), 1.0);

    assert_eq!(
        format_weather_hud_readout(WeatherPreset::Clear, u32::MAX),
        format!("Wx: Clear | Thunder: {G144_MAX_THUNDER_DELAY_MS}ms")
    );
    assert_eq!(
        next_weather_preset(WeatherPreset::AshStorm),
        WeatherPreset::Clear
    );

    // Standalone plugin runs cleanly even when WeatherDirector, LightningSystemState,
    // and PendingThunderQueue are not inserted.
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(G144WeatherHudBridgePlugin);
    app.update();

    let hud = app.world().resource::<G144WeatherHudState>();
    assert_eq!(hud.active_preset, WeatherPreset::Clear);
    assert_eq!(hud.thunder_delay_ms, 0);
    assert_eq!(hud.lightning_flash, 0.0);
    assert_eq!(hud.hud_readout_ascii, "Wx: Clear | Thunder: 0ms");
    assert_eq!(hud.observed_ticks, 1);

    let mut state = hud.clone();
    assert_eq!(state.cycle_next_preset(None), WeatherPreset::Overcast);
    assert_eq!(state.cycle_count, 1);
    assert_eq!(state.hud_readout_ascii, "Wx: Overcast | Thunder: 0ms");
}

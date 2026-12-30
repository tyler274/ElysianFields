#![cfg(feature = "bevy-plugin")]
//! Headless Bevy `0.20.1` integration tests for `LiveSettingsBevyPlugin`.

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::{App, Update};
use bevy::ecs::message::{MessageReader, Messages};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::ResMut;
use bevy::time::TimeUpdateStrategy;
use ef_live_settings::{
    GameSettingsV1, GraphicsPreset, HardwarePreset, HardwareProfile, LiveSettingsBevyPlugin,
    LiveSettingsRes, LiveSettingsSystems, QualityTier, RevertEvent, SettingsChangedEvent,
    SettingsCommandEvent, SettingsTab, VramStatus, WindowMode,
};

#[derive(Resource, Default)]
struct CollectedChanged {
    events: Vec<SettingsChangedEvent>,
}

fn collect_changed_system(
    mut reader: MessageReader<SettingsChangedEvent>,
    mut collected: ResMut<CollectedChanged>,
) {
    for ev in reader.read() {
        collected.events.push(ev.clone());
    }
}

fn build_app(preset: HardwarePreset) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        // Use 250ms step (matches Bevy Time::<Virtual>::DEFAULT_MAX_DELTA so nothing clamps).
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            250,
        )))
        .add_plugins(LiveSettingsBevyPlugin::new(
            GameSettingsV1::from_preset(GraphicsPreset::High),
            HardwareProfile::from_preset(preset),
        ))
        .init_resource::<CollectedChanged>()
        .add_systems(
            Update,
            collect_changed_system.after(LiveSettingsSystems::ApplyLiveSettings),
        );
    app
}

#[test]
fn flipping_settings_live_requires_zero_restart_and_updates_split_screen_ui_model() {
    let mut app = build_app(HardwarePreset::DesktopRtx4090_24Gb);
    app.update();

    // Verify all 7 tabs and initial 9-segment VRAM bar.
    {
        let res = app.world().resource::<LiveSettingsRes>();
        assert_eq!(res.ui_model.tabs.len(), 7);
        assert_eq!(res.ui_model.tabs, SettingsTab::ALL.to_vec());
        assert_eq!(res.ui_model.vram_bar.segments.len(), 10);
        assert_eq!(res.ui_model.vram_bar.status, VramStatus::Green);
        assert!(!res.ui_model.requires_app_restart);
    }

    // Stage a preview change before applying to verify split-screen delta tooltips.
    let mut candidate = GameSettingsV1::from_preset(GraphicsPreset::Cinematic);
    candidate.graphics.texture_quality = QualityTier::Cinematic;
    candidate.audio.master_db = -3.0;
    candidate.ux.reduced_motion = true;
    candidate.ux.deaf_hoh_audio_visualizer = true;
    candidate.ux.font_scale = 1.25;

    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::StagePreview(Box::new(
            candidate.clone(),
        )));
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::SelectTab(SettingsTab::Weather));
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::SetSplitRatio(0.65));
    app.update();

    {
        let res = app.world().resource::<LiveSettingsRes>();
        assert_eq!(res.ui_model.active_tab, SettingsTab::Weather);
        assert!((res.ui_model.viewport.split_ratio - 0.65).abs() < 1.0e-5);
        assert!(res.ui_model.pending_change_count > 0);
        assert!(!res.ui_model.tooltips.is_empty());
        assert!(!res.ui_model.requires_app_restart);
        assert_ne!(
            res.ui_model.viewport.active_settings,
            res.ui_model.viewport.preview_settings
        );
    }

    // Apply staged live -> emits SettingsChangedEvent with requires_app_restart == false.
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ApplyStaged);
    app.update();

    let collected = app.world().resource::<CollectedChanged>();
    assert_eq!(collected.events.len(), 1);
    assert!(!collected.events[0].requires_app_restart);
    assert!(!collected.events[0].reverted);
    assert!(!collected.events[0].confirmed);
    assert_eq!(collected.events[0].active.audio.master_db, -3.0);
    assert!(collected.events[0].active.ux.reduced_motion);
    assert!(collected.events[0].active.ux.deaf_hoh_audio_visualizer);
    assert_eq!(
        app.world()
            .resource::<LiveSettingsRes>()
            .active
            .graphics
            .preset,
        GraphicsPreset::Cinematic
    );

    // RecommendForTargetFps runs auto-tuner live with zero restart.
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::RecommendForTargetFps(120));
    app.update();
    assert_eq!(app.world().resource::<CollectedChanged>().events.len(), 2);
    assert!(!app.world().resource::<CollectedChanged>().events[1].requires_app_restart);
}

#[test]
fn display_change_arms_15s_revert_guard_and_auto_reverts_on_timeout() {
    let mut app = build_app(HardwarePreset::MidRange_8Gb);
    // Prime Bevy Time (frame 0 initializes the clock with delta = 0).
    app.update();
    let baseline = app.world().resource::<LiveSettingsRes>().active.clone();

    let mut risky = baseline.clone();
    risky.display.width = 2560;
    risky.display.height = 1440;
    risky.display.window_mode = WindowMode::Fullscreen;

    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ApplyImmediate(Box::new(risky)));
    app.update();

    // After first 250ms tick in the same frame where the change was applied: 14.75s remaining.
    {
        let res = app.world().resource::<LiveSettingsRes>();
        assert!(res.revert_guard.is_pending());
        assert!(res.ui_model.revert_banner.visible);
        assert_eq!(res.active.display.width, 2560);
        assert!(
            (res.ui_model.revert_banner.remaining_s - 14.75).abs() < 1.0e-3,
            "expected 14.75s remaining, got {}",
            res.ui_model.revert_banner.remaining_s
        );
    }

    // Step 58 more 250ms ticks (14.75s total) -> still pending (0.25s remaining).
    for _ in 0..58 {
        app.update();
    }
    assert!(
        app.world()
            .resource::<LiveSettingsRes>()
            .revert_guard
            .is_pending()
    );
    assert!(
        app.world()
            .resource::<LiveSettingsRes>()
            .ui_model
            .revert_banner
            .visible
    );

    // Step 1 more 250ms tick (15.0s total) -> auto-reverts back to baseline!
    app.update();
    {
        let res = app.world().resource::<LiveSettingsRes>();
        assert!(!res.revert_guard.is_pending());
        assert!(!res.ui_model.revert_banner.visible);
        assert_eq!(res.active.display.width, baseline.display.width);
        assert_eq!(res.active.display.height, baseline.display.height);
        assert_eq!(res.active.display.window_mode, baseline.display.window_mode);
    }

    let collected = app.world().resource::<CollectedChanged>();
    assert_eq!(collected.events.len(), 2);
    assert!(collected.events[1].reverted);
    assert!(!collected.events[1].requires_app_restart);
}

#[test]
fn confirm_display_keeps_changes_and_invalid_dt_is_safely_rejected() {
    let mut app = build_app(HardwarePreset::MidRange_8Gb);
    let mut risky = app.world().resource::<LiveSettingsRes>().active.clone();
    risky.display.width = 1600;
    risky.display.height = 900;

    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ApplyImmediate(Box::new(risky)));
    app.update();

    let rem_before = app
        .world()
        .resource::<LiveSettingsRes>()
        .revert_guard
        .remaining_seconds()
        .expect("guard must be pending");

    // Directly verify negative / NaN / Inf delta times are rejected without mutating countdown.
    {
        let world = app.world_mut();
        for bad_dt in [f32::NAN, f32::INFINITY, -5.0] {
            let event = world
                .resource_mut::<LiveSettingsRes>()
                .revert_guard
                .tick(bad_dt);
            assert_eq!(event, RevertEvent::InvalidDeltaTime);
        }
    }
    let rem_after = app
        .world()
        .resource::<LiveSettingsRes>()
        .revert_guard
        .remaining_seconds()
        .expect("guard must remain pending after bad dt");
    assert_eq!(rem_before, rem_after);

    // Confirm display change explicitly.
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ConfirmDisplay);
    app.update();

    let res = app.world().resource::<LiveSettingsRes>();
    assert!(!res.revert_guard.is_pending());
    assert!(!res.ui_model.revert_banner.visible);
    assert_eq!(res.active.display.width, 1600);
    assert_eq!(res.active.display.height, 900);

    let collected = app.world().resource::<CollectedChanged>();
    assert!(collected.events.iter().any(|e| e.confirmed));
}

#[test]
fn vram_thrash_surfaces_red_warning_banner_and_reset_recovers_cleanly() {
    let mut app = build_app(HardwarePreset::IntegratedWebGpu_2Gb);
    let mut heavy = GameSettingsV1::from_preset(GraphicsPreset::Cinematic);
    heavy.display.width = 3840;
    heavy.display.height = 2160;
    heavy.display.render_scale = 2.0;

    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::StagePreview(Box::new(heavy)));
    app.update();

    {
        let res = app.world().resource::<LiveSettingsRes>();
        assert_eq!(res.ui_model.vram_bar.status, VramStatus::Red);
        assert!(res.ui_model.warning_banner.is_some());
        assert_eq!(res.ui_model.bottleneck_badge, "VRAM Thrash");
    }

    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ResetDefaults);
    app.update();
    assert_eq!(
        app.world().resource::<LiveSettingsRes>().active,
        GameSettingsV1::default()
    );
}

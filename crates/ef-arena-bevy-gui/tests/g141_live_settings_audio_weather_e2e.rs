//! End-to-end headless Bevy `0.20.1` integration tests covering:
//! 1. Live zero-restart settings, VRAM budget clamping, and neural VRAM estimation.
//! 2. Audio listening mode, reduced motion, and haptics routing across ECS plugins.
//! 3. Weather speed-of-sound (`343 m/s`) thunder delays, surface wetness coupling,
//!    and commercial narrator fallback / queue bounds.

#![forbid(unsafe_code)]

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::message::Messages;
use bevy::time::TimeUpdateStrategy;
use bevy::transform::components::Transform;
use bevy_weather_core::{
    LightningMotionMode, LightningSystemState, WeatherDirector, WeatherPreset,
};
use ef_arena_bevy_gui::g124_progression_audio_bridge::{
    MAX_AUDIO_BPS, MAX_QUEUED_VOICE_CUES, clamp_audio_bps, clamp_thunder_distance_m,
    unit_float_to_bps,
};
use ef_arena_bevy_gui::modal_parity_panels::{
    DesktopModalParityState, MAX_THUNDER_DISTANCE_M, ModalParityAction, WeatherWetnessTier,
    thunder_delay_ms_pure,
};
use ef_arena_bevy_gui::{
    AutoPassDecision, AutoPassSeatSnapshot, DLSS5_ALL_SEMANTIC_CLASSES_MASK,
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS, Dlss5NeuralBackendMode,
    G115UnifiedGuiState, G115UnifiedMountPlugin, G124_COMMERCIAL_FALLBACK_NARRATOR_UUID,
    G124ProgressionAudioBridgePlugin, G124ProgressionAudioBridgeState, G126_MAX_SEAT_SNAPSHOTS,
    G126_MAX_VRAM_BUDGET_MIB, G126_MIN_VRAM_BUDGET_MIB, G126GraphicsPipelineMode,
    G126LiveSettingsAutopassBridgePlugin, G126LiveSettingsAutopassState, G126LiveSettingsFlags,
    G127Dlss5NeuralGuiBridgePlugin, G127Dlss5NeuralGuiState, UpdateDlss5NeuralGuiSettings,
    UpdateG126LiveSettingsCommand, compute_neural_vram_mib, evaluate_arena_autopass,
    format_autopass_hud_badge,
};
use ef_cosmetics_playmats::weather_and_intaglio_showcase::PlaymatWeatherKind;
use ef_live_settings::{
    GameSettingsV1, GraphicsPreset, ListeningMode as SettingsListeningMode, SettingsCommandEvent,
};
use ef_raytraced_audio_bevy::{
    HudCompassArc, ListeningMode as AudioListeningMode, PendingThunderQueue, SpatialListener,
};
use ef_tabletop_audio_haptics::weather_lapidary_spatial_cues::{
    MAX_THUNDER_DISTANCE_M as SPATIAL_MAX_THUNDER_M, SpatialAudioProfile,
};

fn build_e2e_app(step_ms: u64) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            step_ms,
        )))
        .add_plugins(G115UnifiedMountPlugin)
        .add_plugins(G124ProgressionAudioBridgePlugin)
        .add_plugins(G126LiveSettingsAutopassBridgePlugin)
        .add_plugins(G127Dlss5NeuralGuiBridgePlugin);
    app
}

#[test]
fn live_settings_zero_restart_vram_clamping_and_neural_budget_sync() {
    let mut app = build_e2e_app(250);
    app.update();

    // Clamp VRAM below minimum and truncate oversized seat snapshots.
    let too_many_seats: Vec<AutoPassSeatSnapshot> = (0..(G126_MAX_SEAT_SNAPSHOTS + 16))
        .map(|i| AutoPassSeatSnapshot {
            seat_id: (i % 4) as u8,
            is_priority_holder: i == 0,
            legal_action_count: 0,
            has_stack_interrupt: false,
        })
        .collect();
    app.world_mut()
        .resource_mut::<Messages<UpdateG126LiveSettingsCommand>>()
        .write(UpdateG126LiveSettingsCommand {
            graphics_mode: Some(G126GraphicsPipelineMode::Dlss5NeuralSolari),
            vram_budget_mib: Some(0),
            seat_snapshots: Some(too_many_seats),
            ..Default::default()
        });
    app.update();

    let g126 = app.world().resource::<G126LiveSettingsAutopassState>();
    assert_eq!(g126.vram_budget_mib, G126_MIN_VRAM_BUDGET_MIB);
    assert_eq!(g126.seat_snapshots.len(), G126_MAX_SEAT_SNAPSHOTS);
    assert_eq!(g126.seat_decisions.len(), G126_MAX_SEAT_SNAPSHOTS);
    assert_eq!(g126.restarts_required, 0);

    // Clamp VRAM above maximum.
    app.world_mut()
        .resource_mut::<Messages<UpdateG126LiveSettingsCommand>>()
        .write(UpdateG126LiveSettingsCommand {
            vram_budget_mib: Some(u32::MAX),
            ..Default::default()
        });
    app.update();
    assert_eq!(
        app.world()
            .resource::<G126LiveSettingsAutopassState>()
            .vram_budget_mib,
        G126_MAX_VRAM_BUDGET_MIB
    );

    // Neural bridge estimates VRAM, rejects spatial radius halving, and caps flicker on reduced motion.
    app.world_mut()
        .resource_mut::<Messages<UpdateDlss5NeuralGuiSettings>>()
        .write(UpdateDlss5NeuralGuiSettings {
            native_neural_pt_enabled: Some(true),
            native_runtime_available: Some(true),
            artist_style_lock_bps: Some(u16::MAX),
            semantic_classes_enabled_mask: Some(DLSS5_ALL_SEMANTIC_CLASSES_MASK),
            requested_spatial_radius_halving: Some(true),
            temporal_flicker_sensitivity_bps: Some(9_500),
        });
    app.update();

    let g127 = app.world().resource::<G127Dlss5NeuralGuiState>();
    assert_eq!(g127.active_backend, Dlss5NeuralBackendMode::NativeNeuralPt);
    assert_eq!(g127.artist_style_lock_bps, DLSS5_MAX_STYLE_LOCK_BPS);
    assert!(!g127.spatial_radius_halving_allowed);
    assert_eq!(g127.halving_rejections, 1);
    assert_eq!(g127.restarts_required, 0);
    assert_eq!(
        g127.estimated_vram_mib,
        compute_neural_vram_mib(
            true,
            Dlss5NeuralBackendMode::NativeNeuralPt,
            DLSS5_ALL_SEMANTIC_CLASSES_MASK,
        )
    );

    // Flip reduced_motion via LiveSettingsRes and confirm flicker cap engages without restart.
    let mut next_settings = GameSettingsV1::from_preset(GraphicsPreset::High);
    next_settings.ux.reduced_motion = true;
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ApplyImmediate(Box::new(
            next_settings,
        )));
    app.update();
    app.update();

    let g127_after = app.world().resource::<G127Dlss5NeuralGuiState>();
    assert!(g127_after.reduced_motion);
    assert!(g127_after.temporal_flicker_sensitivity_bps <= DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS);
    assert_eq!(g127_after.restarts_required, 0);

    // Full Control takes strict precedence over Auto-Pass in the HUD badge.
    assert_eq!(
        format_autopass_hud_badge(true, true),
        "Full Control / Manual"
    );
    assert_eq!(format_autopass_hud_badge(true, false), "Auto-Pass: ON");
    assert_eq!(format_autopass_hud_badge(false, false), "Auto-Pass: OFF");
}

#[test]
fn live_settings_audio_listening_mode_and_reduced_motion_propagate_to_ecs() {
    let mut app = build_e2e_app(250);
    let listener_ent = app
        .world_mut()
        .spawn((
            SpatialListener::headphones(),
            Transform::from_xyz(0.0, 1.6, 0.0),
        ))
        .id();
    app.update();

    // Switch live settings to SpeakersStereo + reduced_motion = true.
    let mut stereo_rm = GameSettingsV1::from_preset(GraphicsPreset::High);
    stereo_rm.audio.listening_mode = SettingsListeningMode::SpeakersStereo;
    stereo_rm.ux.reduced_motion = true;
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ApplyImmediate(Box::new(stereo_rm)));
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<LightningSystemState>().motion_mode,
        LightningMotionMode::ReducedMotion
    );
    assert_eq!(
        app.world()
            .get::<SpatialListener>(listener_ent)
            .expect("listener")
            .listening_mode,
        AudioListeningMode::SpeakersStereo
    );
    let g124 = app.world().resource::<G124ProgressionAudioBridgeState>();
    assert_eq!(g124.spatial_profile, SpatialAudioProfile::StereoSpeakers);
    assert!(g124.accessibility.reduced_motion);
    assert!(g124.accessibility.reduced_haptics);

    // Toggle back to HeadphonesBinaural + normal motion cleanly without restart.
    let mut hp_normal = GameSettingsV1::from_preset(GraphicsPreset::High);
    hp_normal.audio.listening_mode = SettingsListeningMode::HeadphonesBinaural;
    hp_normal.ux.reduced_motion = false;
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ApplyImmediate(Box::new(hp_normal)));
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<LightningSystemState>().motion_mode,
        LightningMotionMode::Normal
    );
    assert_eq!(
        app.world()
            .get::<SpatialListener>(listener_ent)
            .expect("listener")
            .listening_mode,
        AudioListeningMode::HeadphonesBinaural
    );
    let g124_back = app.world().resource::<G124ProgressionAudioBridgeState>();
    assert_eq!(
        g124_back.spatial_profile,
        SpatialAudioProfile::HeadphoneBinauralHrtf
    );
    assert!(!g124_back.accessibility.reduced_motion);
    assert!(!g124_back.accessibility.reduced_haptics);
}

#[test]
fn audio_haptics_thunder_bounds_queue_cap_and_commercial_gate() {
    // Non-finite and out-of-range float conversion checks.
    assert_eq!(unit_float_to_bps(f32::NAN), 0);
    assert_eq!(unit_float_to_bps(f32::INFINITY), 0);
    assert_eq!(unit_float_to_bps(f32::NEG_INFINITY), 0);
    assert_eq!(unit_float_to_bps(-0.25), 0);
    assert_eq!(unit_float_to_bps(0.5), 5_000);
    assert_eq!(unit_float_to_bps(2.5), u32::from(MAX_AUDIO_BPS));
    assert_eq!(clamp_audio_bps(u16::MAX), MAX_AUDIO_BPS);
    assert_eq!(clamp_thunder_distance_m(u32::MAX), SPATIAL_MAX_THUNDER_M);

    let mut state = G124ProgressionAudioBridgeState {
        is_non_commercial_clone: true,
        ..Default::default()
    };

    // Trigger valid 343 m strike -> ~1000 ms arrival delay and commercial fallback UUID.
    state.trigger_thunder_event("cue-343", 343, 8_000, 150, Some("Storm incoming."));
    let cue = state.thunder_cue.expect("thunder cue populated");
    assert_eq!(cue.arrival_delay_ms, 1_000);
    assert_eq!(
        state.weather_cues[0].voice_uuid,
        G124_COMMERCIAL_FALLBACK_NARRATOR_UUID
    );
    assert!(state.weather_cues[0].used_commercial_fallback);

    // Extreme boundary inputs clamp cleanly without panicking.
    state.trigger_thunder_event("cue-max", u32::MAX, u16::MAX, 0, None);
    assert_eq!(state.thunder_distance_m, SPATIAL_MAX_THUNDER_M);
    assert_eq!(state.thunder_intensity_bps, MAX_AUDIO_BPS);

    // Queue cap enforces MAX_QUEUED_VOICE_CUES bound.
    for idx in 0..(MAX_QUEUED_VOICE_CUES + 12) {
        state.trigger_thunder_event(format!("cue-{idx}"), 686, 5_000, 50, None);
    }
    assert_eq!(state.weather_cues.len(), MAX_QUEUED_VOICE_CUES);

    // Match restart clears transient cues while preserving licensing settings.
    state.reset_for_match_restart();
    assert!(state.thunder_cue.is_none());
    assert!(state.weather_cues.is_empty());
    assert!(state.voice_bundle.is_none());
    assert!(state.is_non_commercial_clone);
}

#[test]
fn weather_thunder_speed_of_sound_delay_and_wetness_coupling_e2e() {
    let mut app = build_e2e_app(250);
    app.world_mut().spawn((
        SpatialListener::headphones(),
        Transform::from_xyz(0.0, 1.6, 0.0),
    ));
    app.update();

    app.world_mut()
        .resource_mut::<WeatherDirector>()
        .snap_to_preset(WeatherPreset::Thunderstorm);
    let _ = app
        .world_mut()
        .resource_mut::<PendingThunderQueue>()
        .schedule_thunder_from_bolt_world_pos([343.0, 1.6, 0.0], [0.0, 1.6, 0.0], 0.9, false);
    let _ = app
        .world_mut()
        .resource_mut::<PendingThunderQueue>()
        .schedule_thunder_from_bolt_world_pos([686.0, 1.6, 0.0], [0.0, 1.6, 0.0], 0.8, false);

    // 3 ticks = 0.75 s: neither strike has arrived.
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        app.world()
            .resource::<G115UnifiedGuiState>()
            .thunder_cracks_observed,
        0
    );
    assert_eq!(
        app.world()
            .resource::<G124ProgressionAudioBridgeState>()
            .weather_input
            .kind,
        PlaymatWeatherKind::ThunderstormPeak
    );

    // 4th tick = 1.00 s: 343 m strike arrives, compass lights up, card wetness reflects storm.
    app.update();
    assert_eq!(
        app.world()
            .resource::<G115UnifiedGuiState>()
            .thunder_cracks_observed,
        1
    );
    assert!(
        app.world()
            .resource::<HudCompassArc>()
            .indicators()
            .iter()
            .any(|i| i.is_thunder)
    );
    let mut unified_mut = app.world_mut().resource_mut::<G115UnifiedGuiState>();
    let storm_spec =
        unified_mut.set_card_preview_anatomy("Bolt Caller", "{1}{R}", "Deal 3 damage.");
    assert_eq!(storm_spec.surface_flags.wetness_bps, 7_500);
    assert!(storm_spec.surface_flags.rain_droplets);

    // Ticks 5..=7 (1.25 s..=1.75 s): 686 m strike still pending.
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        app.world()
            .resource::<G115UnifiedGuiState>()
            .thunder_cracks_observed,
        1
    );

    // 8th tick = 2.00 s: 686 m strike arrives.
    app.update();
    assert_eq!(
        app.world()
            .resource::<G115UnifiedGuiState>()
            .thunder_cracks_observed,
        2
    );

    // Clear weather transitions playmat state and dries card wetness.
    app.world_mut()
        .resource_mut::<WeatherDirector>()
        .snap_to_preset(WeatherPreset::Clear);
    app.update();
    assert_eq!(
        app.world()
            .resource::<G124ProgressionAudioBridgeState>()
            .weather_input
            .kind,
        PlaymatWeatherKind::ClearDay
    );
    let mut unified_clear = app.world_mut().resource_mut::<G115UnifiedGuiState>();
    let clear_spec =
        unified_clear.set_card_preview_anatomy("Bolt Caller", "{1}{R}", "Deal 3 damage.");
    assert_eq!(clear_spec.surface_flags.wetness_bps, 0);
    assert!(!clear_spec.surface_flags.rain_droplets);
}

#[test]
fn modal_parity_weather_delay_wetness_and_chapter_clamping() {
    assert_eq!(thunder_delay_ms_pure(0), 0);
    assert_eq!(thunder_delay_ms_pure(85), 247);
    assert_eq!(thunder_delay_ms_pure(343), 1_000);
    assert_eq!(thunder_delay_ms_pure(686), 2_000);
    assert_eq!(thunder_delay_ms_pure(MAX_THUNDER_DISTANCE_M), 58_309);
    assert_eq!(thunder_delay_ms_pure(u32::MAX), 58_309);

    let mut parity = DesktopModalParityState::default();
    parity.apply_action(ModalParityAction::WeatherSetDistanceMeters(u32::MAX));
    assert_eq!(parity.modes.thunder_distance_m, MAX_THUNDER_DISTANCE_M);

    parity.apply_action(ModalParityAction::WeatherSetWetness(
        WeatherWetnessTier::Wet,
    ));
    assert_eq!(parity.modes.wetness_tier, WeatherWetnessTier::Wet);

    parity.apply_action(ModalParityAction::WeatherStrikeLightning);
    assert_eq!(parity.modes.wetness_tier, WeatherWetnessTier::Storm);
    assert_eq!(parity.modes.thunder_distance_m, 343);
    assert_eq!(parity.modes.thunder_delay_ms(), 1_000);

    parity.apply_action(ModalParityAction::StorySetChapter(0));
    assert_eq!(parity.modes.story_chapter, 1);
    parity.apply_action(ModalParityAction::StorySetChapter(99));
    assert_eq!(parity.modes.story_chapter, 6);
}

#[test]
fn autopass_seat_evaluation_and_snapshot_digest_determinism() {
    let base_flags = G126LiveSettingsFlags {
        raytraced_audio_enabled: true,
        autopass_enabled: true,
        full_control_hold: false,
    };
    let active_empty = AutoPassSeatSnapshot {
        seat_id: 1,
        is_priority_holder: true,
        legal_action_count: 0,
        has_stack_interrupt: false,
    };

    assert_eq!(
        evaluate_arena_autopass(base_flags, 1, active_empty),
        AutoPassDecision::AutoPassPriority
    );
    assert_eq!(
        evaluate_arena_autopass(base_flags, 2, active_empty),
        AutoPassDecision::HoldNotPrioritySeat
    );
    assert_eq!(
        evaluate_arena_autopass(
            G126LiveSettingsFlags {
                autopass_enabled: false,
                ..base_flags
            },
            1,
            active_empty
        ),
        AutoPassDecision::HoldDisabled
    );
    assert_eq!(
        evaluate_arena_autopass(
            G126LiveSettingsFlags {
                full_control_hold: true,
                ..base_flags
            },
            1,
            active_empty
        ),
        AutoPassDecision::HoldFullControl
    );
    assert_eq!(
        evaluate_arena_autopass(
            base_flags,
            1,
            AutoPassSeatSnapshot {
                has_stack_interrupt: true,
                ..active_empty
            }
        ),
        AutoPassDecision::HoldStackInterrupt
    );
    assert_eq!(
        evaluate_arena_autopass(
            base_flags,
            1,
            AutoPassSeatSnapshot {
                legal_action_count: 1,
                ..active_empty
            }
        ),
        AutoPassDecision::HoldHasLegalActions
    );

    let mut a = G126LiveSettingsAutopassState::default();
    let mut b = G126LiveSettingsAutopassState::default();
    let cmd = UpdateG126LiveSettingsCommand {
        graphics_mode: Some(G126GraphicsPipelineMode::DeferredPbr),
        vram_budget_mib: Some(4_096),
        raytraced_audio_enabled: Some(true),
        seat_snapshots: Some(vec![active_empty]),
        active_priority_seat: Some(1),
        ..Default::default()
    };
    a.apply_command(&cmd);
    b.apply_command(&cmd);
    assert_eq!(a.recompute_digest(), b.recompute_digest());

    b.apply_command(&UpdateG126LiveSettingsCommand {
        raytraced_audio_enabled: Some(false),
        ..Default::default()
    });
    assert_ne!(a.snapshot_digest, b.recompute_digest());
}

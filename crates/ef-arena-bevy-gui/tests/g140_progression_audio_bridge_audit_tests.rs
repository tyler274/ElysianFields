#![forbid(unsafe_code)]

//! Audit regression tests for `g124_progression_audio_bridge`:
//! pure-ASCII text, Commercial fallback UUID gating, progression/audio bounds,
//! non-finite weather clamping, bounded voice cue queues, and match restart resets.

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy_weather_core::{WeatherDirector, WeatherPreset};
use ef_arena_bevy_gui::g124_progression_audio_bridge::{
    G124_COMMERCIAL_FALLBACK_NARRATOR_UUID, G124ProgressionAudioBridgePlugin,
    G124ProgressionAudioBridgeState, MAX_AUDIO_BPS, MAX_QUEUED_VOICE_CUES, clamp_audio_bps,
    clamp_thunder_distance_m, unit_float_to_bps,
};
use ef_deck_collection_manager::starter_vault_and_lapidary_stash::{
    GemDesignCategory, LearnedGemDesign, StarterDeckRecord,
};
use ef_tabletop_audio_haptics::weather_lapidary_spatial_cues::{
    LapidaryCueTier, MAX_THUNDER_DISTANCE_M,
};
use ef_voice_emote_director::{DistributionProfile, GemIntaglioTier, PersonaId};

const EXPECTED_COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

#[test]
fn commercial_fallback_uuid_gates_both_thunder_and_lapidary_cues() {
    assert_eq!(
        G124_COMMERCIAL_FALLBACK_NARRATOR_UUID,
        EXPECTED_COMMERCIAL_NARRATOR_UUID
    );

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G124ProgressionAudioBridgePlugin));
    {
        let mut state = app
            .world_mut()
            .resource_mut::<G124ProgressionAudioBridgeState>();
        state.distribution_profile = DistributionProfile::Commercial;
        state.is_non_commercial_clone = true;
        state.active_persona = PersonaId::Kafka;
        state.trigger_thunder_event("thunder-commercial", 343, 8_000, 180, None);
        state.trigger_lapidary_reveal(
            "lapidary-commercial",
            LapidaryCueTier::EssexCrystalMasterwork,
            GemIntaglioTier::EssexCrystalMasterwork,
            None,
        );
    }
    app.update();

    let state = app.world().resource::<G124ProgressionAudioBridgeState>();
    assert_eq!(
        state.showcase_report.fallback_narrator_uuid,
        EXPECTED_COMMERCIAL_NARRATOR_UUID
    );
    assert!(state.showcase_report.blocked_fallback_count >= 1);

    let weather_cue = state.weather_cues.last().expect("weather cue");
    assert_eq!(weather_cue.voice_uuid, EXPECTED_COMMERCIAL_NARRATOR_UUID);
    assert!(weather_cue.used_commercial_fallback);
    assert!(!weather_cue.non_commercial_only_emitted);
    assert!(is_printable_ascii(&weather_cue.line));

    let lapidary_cue = state.lapidary_cues.last().expect("lapidary cue");
    assert_eq!(lapidary_cue.voice_uuid, EXPECTED_COMMERCIAL_NARRATOR_UUID);
    assert!(lapidary_cue.used_commercial_fallback);
    assert!(!lapidary_cue.non_commercial_only_emitted);
    assert!(is_printable_ascii(&lapidary_cue.callout));

    assert!(is_printable_ascii(&state.privacy_badge.label));
    let json = serde_json::to_string(&state.summary()).expect("serialize summary");
    assert!(is_printable_ascii(&json));
}

#[test]
fn audio_and_weather_bounds_reject_non_finite_and_clamp_extremes() {
    assert_eq!(unit_float_to_bps(f32::NAN), 0);
    assert_eq!(unit_float_to_bps(f32::INFINITY), 0);
    assert_eq!(unit_float_to_bps(f32::NEG_INFINITY), 0);
    assert_eq!(unit_float_to_bps(-0.5), 0);
    assert_eq!(unit_float_to_bps(0.0), 0);
    assert_eq!(unit_float_to_bps(0.42), 4_200);
    assert_eq!(unit_float_to_bps(2.5), u32::from(MAX_AUDIO_BPS));

    assert_eq!(clamp_thunder_distance_m(0), 0);
    assert_eq!(clamp_thunder_distance_m(343), 343);
    assert_eq!(clamp_thunder_distance_m(u32::MAX), MAX_THUNDER_DISTANCE_M);

    assert_eq!(clamp_audio_bps(0), 0);
    assert_eq!(clamp_audio_bps(7_500), 7_500);
    assert_eq!(clamp_audio_bps(u16::MAX), MAX_AUDIO_BPS);

    let mut director = WeatherDirector {
        active_preset: WeatherPreset::Thunderstorm,
        ..Default::default()
    };
    director.current.rain_intensity = f32::NAN;
    director.current.fog_density = f32::INFINITY;

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G124ProgressionAudioBridgePlugin));
    app.insert_resource(director);
    {
        let mut state = app
            .world_mut()
            .resource_mut::<G124ProgressionAudioBridgeState>();
        state.weather_input.flash_intensity_bps = u32::MAX;
        state.trigger_thunder_event("extreme-thunder", u32::MAX, u16::MAX, 100, None);
    }
    app.update();

    let state = app.world().resource::<G124ProgressionAudioBridgeState>();
    assert_eq!(state.weather_input.rain_intensity_bps, 0);
    assert_eq!(state.weather_input.fog_density_bps, 0);
    assert_eq!(
        state.weather_input.flash_intensity_bps,
        u32::from(MAX_AUDIO_BPS)
    );
    assert_eq!(state.thunder_distance_m, MAX_THUNDER_DISTANCE_M);
    assert_eq!(state.thunder_intensity_bps, MAX_AUDIO_BPS);
}

#[test]
fn voice_cue_queues_cap_at_max_and_retain_newest_entries() {
    let mut state = G124ProgressionAudioBridgeState::default();
    for i in 0..(MAX_QUEUED_VOICE_CUES + 12) {
        state.trigger_thunder_event(format!("w-{i}"), 343, 5_000, 100, None);
        state.trigger_lapidary_reveal(
            format!("l-{i}"),
            LapidaryCueTier::StandardCut,
            GemIntaglioTier::None,
            None,
        );
    }

    assert_eq!(state.weather_cues.len(), MAX_QUEUED_VOICE_CUES);
    assert_eq!(state.lapidary_cues.len(), MAX_QUEUED_VOICE_CUES);
    assert_eq!(
        state.weather_cues.first().expect("oldest retained").cue_id,
        "w-12"
    );
    assert_eq!(
        state.weather_cues.last().expect("newest retained").cue_id,
        format!("w-{}", MAX_QUEUED_VOICE_CUES + 11)
    );
    assert_eq!(
        state.lapidary_cues.first().expect("oldest retained").cue_id,
        "l-12"
    );
    assert_eq!(
        state.lapidary_cues.last().expect("newest retained").cue_id,
        format!("l-{}", MAX_QUEUED_VOICE_CUES + 11)
    );
}

#[test]
fn match_restart_reset_clears_transient_cues_and_preserves_persistent_vault() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G124ProgressionAudioBridgePlugin));
    {
        let mut state = app
            .world_mut()
            .resource_mut::<G124ProgressionAudioBridgeState>();
        let _ = state
            .lapidary_stash
            .starter_vault
            .register_starter(StarterDeckRecord {
                deck_id: "starter-core-001".to_owned(),
                name: "Core Guard".to_owned(),
                color_identity: "WU".to_owned(),
                card_count: 100,
            });
        let _ = state
            .lapidary_stash
            .design_registry
            .learn_design(LearnedGemDesign {
                design_id: "essex-001".to_owned(),
                name: "Star Dome".to_owned(),
                category: GemDesignCategory::EssexCrystal,
                affects_competitive_stats: false,
            });
        state.accessibility.reduced_motion = true;
        state.accessibility.reduced_haptics = true;
        state.autopass_throttle.last_emitted_ms = Some(4_200);
        state.autopass_throttle.suppressed_count = 7;
        state.trigger_thunder_event("t1", 343, 8_000, 180, None);
        state.trigger_lapidary_reveal(
            "l1",
            LapidaryCueTier::Radiant,
            GemIntaglioTier::FrontSignetIntaglio,
            None,
        );
    }
    app.update();

    let pre_reset_digest = {
        let state = app.world().resource::<G124ProgressionAudioBridgeState>();
        assert_eq!(state.weather_cues.len(), 1);
        assert_eq!(state.lapidary_cues.len(), 1);
        assert!(state.thunder_cue.is_some());
        assert!(state.lapidary_reveal_cue.is_some());
        assert!(state.last_cue_bundle.is_some());
        assert!(state.voice_bundle.is_some());
        state.snapshot_digest
    };

    {
        let mut state = app
            .world_mut()
            .resource_mut::<G124ProgressionAudioBridgeState>();
        state.reset_for_match_restart();
        assert!(state.thunder_cue.is_none());
        assert!(state.lapidary_reveal_cue.is_none());
        assert!(state.last_cue_bundle.is_none());
        assert!(state.weather_cues.is_empty());
        assert!(state.lapidary_cues.is_empty());
        assert!(state.voice_bundle.is_none());
        assert_eq!(state.autopass_throttle.last_emitted_ms, None);
        assert_eq!(state.autopass_throttle.suppressed_count, 0);
        assert!(state.dirty);
        assert_ne!(state.snapshot_digest, pre_reset_digest);

        // Persistent vault and accessibility settings must remain intact.
        assert_eq!(state.lapidary_stash.starter_vault.len(), 1);
        assert_eq!(state.lapidary_stash.design_registry.len(), 1);
        assert!(state.accessibility.reduced_motion);
        assert!(state.accessibility.reduced_haptics);
    }
    app.update();

    let state = app.world().resource::<G124ProgressionAudioBridgeState>();
    assert!(state.voice_bundle.is_some());
    assert!(state.weather_cues.is_empty());
    assert!(state.lapidary_cues.is_empty());
    assert!(!state.dirty);
}

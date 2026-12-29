//! End-to-end headless Bevy `0.20.1` integration tests for `G124ProgressionAudioBridgePlugin`.

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, G115UnifiedGuiState, G124_COMMERCIAL_FALLBACK_NARRATOR_UUID,
    G124ProgressionAudioBridgePlugin, G124ProgressionAudioBridgeState, build_headless_arena_app,
};
use ef_arena_deckbuilder_ui::{CardProvenance, FormatId, Rule0OverridePayload};
use ef_cosmetics_playmats::weather_and_intaglio_showcase::REDUCED_MOTION_FLASH_CAP_BPS;
use ef_deck_collection_manager::starter_vault_and_lapidary_stash::{
    ExtractionOutcome, GemDesignCategory, LearnedGemDesign, StarterDeckRecord,
};
use ef_mtg_deckbuilder::DecklistVisibility;
use ef_tabletop_audio_haptics::weather_lapidary_spatial_cues::LapidaryCueTier;
use ef_voice_emote_director::{DistributionProfile, GemIntaglioTier, PersonaId};

fn populate_bridge_state(state: &mut G124ProgressionAudioBridgeState) {
    let mut rule0 = Rule0OverridePayload::from_format_defaults(FormatId::Commander);
    let _ = rule0.house_banned_cards.insert("sol ring".to_owned());
    state.set_rule0_privacy(rule0, DecklistVisibility::Closed);
    state.set_starter_deck_cards(
        "starter-core-001",
        vec![
            (
                "Command Beacon".to_owned(),
                CardProvenance::SoulboundStarter,
            ),
            ("Iron Gate".to_owned(), CardProvenance::SoulboundStarter),
            ("Foraged Shard".to_owned(), CardProvenance::Extracted),
        ],
    );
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
    state.lapidary_stash.loot_to_satchel("quartz-raw", 4);
    let _ = state
        .lapidary_stash
        .checkout_raid(ExtractionOutcome::Succeeded);

    state.distribution_profile = DistributionProfile::Commercial;
    state.is_non_commercial_clone = true;
    state.active_persona = PersonaId::Kafka;
    state.current_chapter = 4;
    state.weather_input.flash_intensity_bps = 9_500;
    state.trigger_thunder_event("thunder-343m", 343, 8_000, 180, None);
    state.trigger_lapidary_reveal(
        "lapidary-essex",
        LapidaryCueTier::EssexCrystalMasterwork,
        GemIntaglioTier::EssexCrystalMasterwork,
        None,
    );
}

#[test]
fn headless_arena_app_mounts_progression_audio_bridge_and_syncs_reduced_motion() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    assert!(app.is_plugin_added::<G124ProgressionAudioBridgePlugin>());

    app.world_mut()
        .resource_mut::<G115UnifiedGuiState>()
        .last_reduced_motion = true;
    app.world_mut()
        .resource_mut::<G124ProgressionAudioBridgeState>()
        .weather_input
        .flash_intensity_bps = 9_800;
    app.update();

    let state = app.world().resource::<G124ProgressionAudioBridgeState>();
    assert!(state.accessibility.reduced_motion);
    assert!(state.accessibility.reduced_haptics);
    assert!(
        state.showcase_report.weather.lightning_flash_tint_bps <= REDUCED_MOTION_FLASH_CAP_BPS,
        "reduced_motion must cap playmat lightning flash tint"
    );
    assert!(state.tick_count >= 1);
    assert_ne!(state.snapshot_digest, 0);
}

#[test]
fn commercial_gate_thunder_delay_and_book5a_spoiler_firewall_hold_end_to_end() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G124ProgressionAudioBridgePlugin));

    let gated_alias = concat!("ni", "hilux");
    let spoiler_line = format!("Storm echoes of {gated_alias} across the hall.");
    {
        let mut state = app
            .world_mut()
            .resource_mut::<G124ProgressionAudioBridgeState>();
        state.distribution_profile = DistributionProfile::Commercial;
        state.is_non_commercial_clone = true;
        state.active_persona = PersonaId::Kafka;
        state.current_chapter = 4;
        state.trigger_thunder_event("thunder-book4b", 343, 9_000, 180, Some(&spoiler_line));
    }
    app.update();

    let state = app.world().resource::<G124ProgressionAudioBridgeState>();
    assert_eq!(
        state.showcase_report.fallback_narrator_uuid,
        G124_COMMERCIAL_FALLBACK_NARRATOR_UUID
    );
    assert!(state.showcase_report.blocked_fallback_count >= 1);

    let thunder_cue = state.thunder_cue.expect("thunder cue scheduled");
    assert_eq!(thunder_cue.arrival_delay_ms, 1_000);
    let voice_cue = state
        .weather_cues
        .last()
        .expect("weather banter cue scheduled");
    assert_eq!(voice_cue.propagation_delay_ms, 1_000);
    assert_eq!(voice_cue.scheduled_delay_ms, 1_180);
    assert_eq!(voice_cue.voice_uuid, G124_COMMERCIAL_FALLBACK_NARRATOR_UUID);
    assert!(voice_cue.used_commercial_fallback);
    assert!(!voice_cue.non_commercial_only_emitted);
    assert!(voice_cue.spoiler_redacted);
    assert!(!voice_cue.line.to_ascii_lowercase().contains(gated_alias));
}

#[test]
fn starter_vault_privacy_badges_and_fnv1a_digest_are_immutable_and_deterministic() {
    let mut app_a = App::new();
    app_a.add_plugins((MinimalPlugins, G124ProgressionAudioBridgePlugin));
    let mut app_b = App::new();
    app_b.add_plugins((MinimalPlugins, G124ProgressionAudioBridgePlugin));

    populate_bridge_state(
        &mut app_a
            .world_mut()
            .resource_mut::<G124ProgressionAudioBridgeState>(),
    );
    populate_bridge_state(
        &mut app_b
            .world_mut()
            .resource_mut::<G124ProgressionAudioBridgeState>(),
    );

    app_a.update();
    app_b.update();

    let digest_a = app_a
        .world()
        .resource::<G124ProgressionAudioBridgeState>()
        .snapshot_digest;
    let digest_b = app_b
        .world()
        .resource::<G124ProgressionAudioBridgeState>()
        .snapshot_digest;
    assert_eq!(digest_a, digest_b);

    let mut state_a = app_a
        .world_mut()
        .resource_mut::<G124ProgressionAudioBridgeState>();
    assert!(!state_a.privacy_badge.exposes_mainboard_to_opponents);
    assert_eq!(state_a.override_badges.len(), 1);
    assert_eq!(state_a.starter_protection_badge.protected_card_count, 2);
    assert!(state_a.starter_protection_badge.locked_against_ante);
    assert!(
        state_a
            .starter_protection_badge
            .locked_against_extraction_loss
    );
    assert!(
        state_a
            .lapidary_stash
            .starter_vault
            .attempt_remove_starter("starter-core-001")
            .is_err()
    );
    assert_eq!(state_a.lapidary_stash.starter_vault.len(), 1);
    assert_eq!(state_a.lapidary_stash.design_registry.len(), 1);
    assert!(state_a.lapidary_reveal_cue.is_some());
    assert_eq!(state_a.lapidary_cues.len(), 1);
    assert!(state_a.voice_bundle.is_some());

    let summary = state_a.summary();
    assert!(!summary.decklist_exposes_mainboard);
    assert_eq!(summary.protected_starter_cards, 2);
    assert_eq!(summary.thunder_delay_ms, Some(1_000));
    assert_eq!(summary.snapshot_digest, digest_a);
}

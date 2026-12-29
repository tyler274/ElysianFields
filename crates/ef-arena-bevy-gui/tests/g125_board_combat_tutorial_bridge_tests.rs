//! End-to-end headless Bevy `0.20.1` integration tests for
//! `G125BoardCombatTutorialBridgePlugin`.

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, G115UnifiedGuiState, G125BoardCombatTutorialBridgePlugin,
    G125BoardCombatTutorialState, build_headless_arena_app,
};
use ef_arena_board_presets::commander_weather_and_escrow::{
    EscrowTrayStatus, RaidSatchelStatus, SeatEscrowStatus, WeatherPresetKind,
};
use ef_combat_choreography_ux::kinetic_combat_juice::{
    FinisherTier, MAX_HIT_STOP_FRAMES_REDUCED_MOTION, REDUCED_MOTION_MAX_FLASH_BPS,
};
use ef_format_ruleset_engine::DecklistVisibility;
use ef_format_ruleset_engine::rule0_presets_and_diff::{
    HouseOverrideEntry, HouseOverrideOp, Rule0AdminPreset,
};
use ef_interactive_tutorial_flow::commander_onboarding_lessons::OnboardingStepOutcome;
use ef_replay_match_theater::commander_gauntlet_replay::GauntletMetaEvent;

fn configure_state(state: &mut G125BoardCombatTutorialState) {
    state.weather_kind = WeatherPresetKind::LightningSquall;
    state.seat_statuses[0] = SeatEscrowStatus {
        seat: 0,
        escrow_status: EscrowTrayStatus::Locked,
        staked_ante_cards: 1,
        starter_protected_count: 100,
        learned_designs_risked: 0,
        raid_status: RaidSatchelStatus::CarryingRawGems,
        raw_gems_in_satchel: 12,
    };
    state.combat_request.is_commander_lethal = true;
    state.combat_request.thunder_distance_m = 343;
    state.combat_request.finisher_tier = FinisherTier::EssexCrystalMasterwork;
    state.rule0_preset = Rule0AdminPreset::AnteEnabledOptIn;
    state.starter_deck_cards = vec!["Command Beacon".to_owned()];
    state.rule0_overrides = vec![HouseOverrideEntry {
        card_name: "Mana Crypt".to_owned(),
        op: HouseOverrideOp::Ban,
    }];
    state.visibility_override = Some(DecklistVisibility::Closed);
    let outcome = state.submit_onboarding_action(0, "select_smart_auto_pass");
    assert!(matches!(
        outcome,
        OnboardingStepOutcome::StepCompleted { .. }
    ));
    state.dirty = true;
}

#[test]
fn headless_arena_app_mounts_board_combat_tutorial_bridge_and_caps_reduced_motion() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    assert!(app.is_plugin_added::<G125BoardCombatTutorialBridgePlugin>());

    app.world_mut()
        .resource_mut::<G115UnifiedGuiState>()
        .last_reduced_motion = true;
    {
        let mut state = app
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>();
        state.combat_request.is_commander_lethal = true;
        state.combat_request.thunder_distance_m = 343;
    }
    app.update();

    let state = app.world().resource::<G125BoardCombatTutorialState>();
    assert!(state.reduced_motion);
    let bundle = state.board_bundle.as_ref().expect("board bundle built");
    assert!(bundle.weather.reduced_motion_capped);
    let plan = state.combat_plan.as_ref().expect("combat plan built");
    assert_eq!(plan.lightning_cue.thunder_delay_ms, 1_000);
    assert!(plan.lightning_cue.flash_intensity_bps <= REDUCED_MOTION_MAX_FLASH_BPS);
    assert!(plan.hit_stop.total_frames_60hz <= MAX_HIT_STOP_FRAMES_REDUCED_MOTION);
    assert!(state.tick_count >= 1);
    assert_ne!(state.snapshot_digest, 0);
}

#[test]
fn rule0_starter_floor_onboarding_progress_and_gauntlet_replay_verify_end_to_end() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G125BoardCombatTutorialBridgePlugin));
    configure_state(
        &mut app
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>(),
    );
    app.update();

    {
        let mut state = app
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>();
        let diff = state.rule0_diff.as_ref().expect("rule0 diff computed");
        assert!(diff.starter_decks_always_legal);
        assert!(diff.starter_decks_ante_exempt);
        assert_eq!(diff.effective_visibility, DecklistVisibility::Closed);
        assert_eq!(state.onboarding.completed_count(), 1);

        let replay = state
            .run_gauntlet_verification(
                0xC0DE_1252,
                "g125-bridge-room",
                12,
                &[
                    GauntletMetaEvent::AnteWagerLock {
                        turn_number: 1,
                        frame_idx: 0,
                        session_id: 77,
                        enforcement_label: "player_negotiated".to_owned(),
                        seat_count: 4,
                    },
                    GauntletMetaEvent::WeatherThunderCue {
                        turn_number: 2,
                        frame_idx: 1,
                        preset_label: "lightning_squall".to_owned(),
                        thunder_delay_ms: 1_000,
                    },
                ],
                1,
            )
            .expect("gauntlet replay verifies cleanly");
        assert!(replay.integrity.matches_bit_identically);
        assert!(replay.fog_of_war_audit.is_clean());
    }

    app.update();
    let summary = app
        .world()
        .resource::<G125BoardCombatTutorialState>()
        .summary();
    assert!(summary.has_board_bundle);
    assert_eq!(summary.thunder_delay_ms, Some(1_000));
    assert!(summary.rule0_compatibility_hash.is_some());
    assert_eq!(summary.onboarding_completed_steps, 1);
    assert!(summary.gauntlet_replay_verified);
}

#[test]
fn board_combat_tutorial_digest_is_deterministic_across_fresh_apps() {
    let mut app_a = App::new();
    app_a.add_plugins((MinimalPlugins, G125BoardCombatTutorialBridgePlugin));
    let mut app_b = App::new();
    app_b.add_plugins((MinimalPlugins, G125BoardCombatTutorialBridgePlugin));

    configure_state(
        &mut app_a
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>(),
    );
    configure_state(
        &mut app_b
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>(),
    );
    app_a.update();
    app_b.update();

    let digest_a = app_a
        .world()
        .resource::<G125BoardCombatTutorialState>()
        .snapshot_digest;
    let digest_b = app_b
        .world()
        .resource::<G125BoardCombatTutorialState>()
        .snapshot_digest;
    assert_eq!(digest_a, digest_b);
    assert_ne!(digest_a, 0);
}

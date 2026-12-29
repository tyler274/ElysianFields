//! Focused audit and regression tests for `g125_board_combat_tutorial_bridge`.

#![forbid(unsafe_code)]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy_weather_core::{WeatherDirector, WeatherPreset};
use ef_arena_bevy_gui::{
    G125BoardCombatTutorialBridgePlugin, G125BoardCombatTutorialState, sanitize_rain_intensity_bps,
};
use ef_arena_board_presets::commander_weather_and_escrow::{
    EscrowTrayStatus, RaidSatchelStatus, SeatEscrowStatus, WeatherPresetKind,
};
use ef_arena_board_presets::{GroupedTokenStack, SummoningState, TapState};
use ef_combat_choreography_ux::kinetic_combat_juice::{CombatMotionMode, FinisherTier};
use ef_format_ruleset_engine::DecklistVisibility;
use ef_format_ruleset_engine::rule0_presets_and_diff::{
    HouseOverrideEntry, HouseOverrideOp, Rule0AdminPreset,
};
use ef_interactive_tutorial_flow::commander_onboarding_lessons::{
    OnboardingModuleId, OnboardingStepOutcome, default_onboarding_modules,
};

#[test]
fn sanitize_rain_intensity_bps_rejects_non_finite_and_clamps_bounds() {
    assert_eq!(sanitize_rain_intensity_bps(f32::NAN), 0);
    assert_eq!(sanitize_rain_intensity_bps(f32::INFINITY), 0);
    assert_eq!(sanitize_rain_intensity_bps(f32::NEG_INFINITY), 0);
    assert_eq!(sanitize_rain_intensity_bps(-0.5), 0);
    assert_eq!(sanitize_rain_intensity_bps(0.0), 0);
    assert_eq!(sanitize_rain_intensity_bps(0.29), 2_900);
    assert_eq!(sanitize_rain_intensity_bps(0.30), 3_000);
    assert_eq!(sanitize_rain_intensity_bps(0.85), 8_500);
    assert_eq!(sanitize_rain_intensity_bps(1.0), 10_000);
    assert_eq!(sanitize_rain_intensity_bps(2.5), 10_000);

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G125BoardCombatTutorialBridgePlugin));
    let mut director = WeatherDirector {
        active_preset: WeatherPreset::Thunderstorm,
        ..Default::default()
    };
    director.current.rain_intensity = f32::NAN;
    app.insert_resource(director);
    app.update();

    let state = app.world().resource::<G125BoardCombatTutorialState>();
    assert_eq!(state.weather_kind, WeatherPresetKind::LightningSquall);
    assert_eq!(state.combat_request.rain_intensity_bps, 0);

    app.world_mut()
        .resource_mut::<WeatherDirector>()
        .current
        .rain_intensity = f32::INFINITY;
    app.world_mut()
        .resource_mut::<G125BoardCombatTutorialState>()
        .dirty = true;
    app.update();

    let state = app.world().resource::<G125BoardCombatTutorialState>();
    assert_eq!(state.combat_request.rain_intensity_bps, 0);
}

#[test]
fn invalid_viewer_seat_and_rule0_errors_clear_stale_derived_state() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G125BoardCombatTutorialBridgePlugin));
    {
        let mut state = app
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>();
        state.starter_deck_cards = vec!["Sol Ring".to_owned()];
        state.dirty = true;
    }
    app.update();

    {
        let state = app.world().resource::<G125BoardCombatTutorialState>();
        assert!(state.board_bundle.is_some());
        assert!(state.rule0_diff.is_some());
    }

    // Trigger both an invalid viewer seat and a starter-card house ban error.
    {
        let mut state = app
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>();
        state.viewer_seat = 9;
        state.rule0_overrides = vec![HouseOverrideEntry {
            card_name: "Sol Ring".to_owned(),
            op: HouseOverrideOp::Ban,
        }];
        state.dirty = true;
    }
    app.update();

    let state = app.world().resource::<G125BoardCombatTutorialState>();
    assert!(
        state.board_bundle.is_none(),
        "invalid viewer_seat must clear stale board_bundle"
    );
    assert!(
        state.rule0_diff.is_none(),
        "Rule-0 validation error must clear stale rule0_diff"
    );
}

#[test]
fn reset_for_new_match_and_reset_tutorial_track_leave_clean_state() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G125BoardCombatTutorialBridgePlugin));
    {
        let mut state = app
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>();
        state.reduced_motion = true;
        state.weather_kind = WeatherPresetKind::MonsoonStorm;
        state.rule0_preset = Rule0AdminPreset::AnteEnabledOptIn;
        state.starter_deck_cards = vec!["Command Beacon".to_owned()];
        state.seat_statuses[0] = SeatEscrowStatus {
            seat: 0,
            escrow_status: EscrowTrayStatus::Locked,
            staked_ante_cards: 2,
            starter_protected_count: 100,
            learned_designs_risked: 0,
            raid_status: RaidSatchelStatus::CarryingRawGems,
            raw_gems_in_satchel: 7,
        };
        state.token_stacks.push(GroupedTokenStack {
            group_id: "saproling-0".to_owned(),
            owner_seat: 0,
            name: "Saproling".to_owned(),
            power: 1,
            toughness: 1,
            effective_power: 1,
            effective_toughness: 1,
            colors: Vec::new(),
            keywords: Vec::new(),
            tap_state: TapState::Untapped,
            sick_state: SummoningState::Ready,
            counters: Vec::new(),
            counter_badges: Vec::new(),
            count: 5,
            representative_id: "sap-1".to_owned(),
            member_ids: vec!["sap-1".to_owned()],
            expanded: false,
            display_label: "5x Saproling 1/1".to_owned(),
        });
        state.combat_request.is_commander_lethal = true;
        state.combat_request.finisher_tier = FinisherTier::EssexCrystalMasterwork;
        state.combat_request.motion_mode = CombatMotionMode::ReducedMotion;
        state.rule0_overrides = vec![HouseOverrideEntry {
            card_name: "Mana Crypt".to_owned(),
            op: HouseOverrideOp::Ban,
        }];
        state.visibility_override = Some(DecklistVisibility::Closed);
        state.onboarding.starter_decks_intact = 2;
        state.onboarding.learned_designs_retained = 5;
        let outcome = state.submit_onboarding_action(0, "select_smart_auto_pass");
        assert!(matches!(
            outcome,
            OnboardingStepOutcome::StepCompleted { .. }
        ));
        state
            .onboarding
            .skip_module(OnboardingModuleId::AnteStarterAndGemRetention);
        state.dirty = true;
    }
    app.update();

    let digest_after_reset_1 = {
        let mut state = app
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>();
        state.reset_for_new_match();
        assert!(state.dirty);
        assert_eq!(state.tick_count, 0);
        assert!(state.board_bundle.is_none());
        assert!(state.combat_plan.is_none());
        assert!(state.rule0_diff.is_none());
        assert!(state.last_gauntlet_replay.is_none());
        assert!(state.token_stacks.is_empty());
        assert!(state.rule0_overrides.is_empty());
        assert!(state.visibility_override.is_none());
        assert_eq!(state.seat_statuses[0].staked_ante_cards, 0);
        assert_eq!(
            state.combat_request.motion_mode,
            CombatMotionMode::ReducedMotion
        );
        assert!(state.reduced_motion);
        assert_eq!(state.starter_deck_cards, vec!["Command Beacon".to_owned()]);
        assert_eq!(state.onboarding.completed_count(), 1);
        state.snapshot_digest
    };

    // Resetting again yields an identical deterministic digest.
    {
        let mut state = app
            .world_mut()
            .resource_mut::<G125BoardCombatTutorialState>();
        state.reset_for_new_match();
        assert_eq!(state.snapshot_digest, digest_after_reset_1);
    }

    // Re-running update rebuilds fresh bundles cleanly.
    app.update();
    {
        let state = app.world().resource::<G125BoardCombatTutorialState>();
        assert!(state.board_bundle.is_some());
        assert!(state.combat_plan.is_some());
        assert!(state.rule0_diff.is_some());
        assert_eq!(state.tick_count, 1);
    }

    // Resetting the tutorial track clears progress/skips while preserving starters and designs.
    let mut state = app
        .world_mut()
        .resource_mut::<G125BoardCombatTutorialState>();
    state.reset_tutorial_track();
    assert!(state.dirty);
    assert_eq!(state.onboarding.completed_count(), 0);
    assert_eq!(state.onboarding.skipped_modules_mask, 0);
    assert_eq!(state.onboarding.starter_decks_intact, 2);
    assert_eq!(state.onboarding.learned_designs_retained, 5);
}

#[test]
fn plugin_spawns_zero_entities_and_all_labels_are_pure_ascii() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G125BoardCombatTutorialBridgePlugin));
    let before = app.world().entities().len();
    app.update();
    let after = app.world().entities().len();
    assert_eq!(
        before, after,
        "bridge plugin must remain resource-only with zero B0004 UI entities"
    );

    for kind in WeatherPresetKind::ALL {
        assert!(kind.id_slug().is_ascii());
        assert!(kind.display_name().is_ascii());
    }
    for module in default_onboarding_modules() {
        assert!(module.id.title().is_ascii());
        for step in module.steps {
            assert!(step.title.is_ascii());
            assert!(step.prompt.is_ascii());
            assert!(step.expected_action_id.is_ascii());
            assert!(step.retry_hint.is_ascii());
        }
    }
}

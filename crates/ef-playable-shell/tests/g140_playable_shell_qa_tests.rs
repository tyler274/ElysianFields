#![forbid(unsafe_code)]
//! Integration QA tests for `ef-playable-shell`.

use ef_playable_shell::{
    A11yInputMode, AudioDistributionMode, CAMPAIGN_CLEAR_VALID_MASK, ColorVisionPreference,
    CommanderPodConfig, InputRouter, LaunchModeId, LauncherState, LiveShellSettings,
    ModeLaunchResult, NavDirection, PlayableShell, RawInputEvent, RawKey, RenderBudgetTier,
    SAVE_PROFILE_SCHEMA_V1, SaveProfileV1, SaveSlotStore, ShellCommand, ShellError,
    ShellQualityTier, TheaterReplayRequest, VramBudgetStatus, apply_live_settings_hotswap,
    classify_vram_budget, effective_transition_ms, run_playable_shell_showcase,
    run_playable_shell_showcase_json,
};

#[test]
fn startup_defaults_mode_index_mapping_and_full_route_transitions() {
    let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("new shell");
    assert_eq!(shell.state, LauncherState::Title);
    assert_eq!(shell.focused_index, 0);
    assert_eq!(shell.focused_mode(), LaunchModeId::StoryCampaign);
    assert!(!shell.flat_tactical_clarity);
    assert!(shell.launched_history.is_empty());
    assert!(shell.last_budget_check.is_none());
    assert_eq!(shell.profile.schema_version, SAVE_PROFILE_SCHEMA_V1);
    assert_eq!(
        shell.profile.audio_prefs.distribution_mode,
        AudioDistributionMode::Commercial
    );
    assert_eq!(shell.profile.color_vision, ColorVisionPreference::Standard);
    assert!(
        shell
            .profile
            .unlocked_decks
            .contains("starter-astral-express")
    );
    assert_eq!(shell.profile.campaign_clear_bitset, 0);
    assert_eq!(shell.profile.cleared_volume_count(), 0);

    // LaunchModeId round-trip and pure-ASCII labels.
    for (idx, &mode) in LaunchModeId::ALL.iter().enumerate() {
        assert_eq!(mode.index(), idx);
        assert_eq!(LaunchModeId::from_index(idx), Some(mode));
        assert!(!mode.label().is_empty());
        assert!(mode.label().is_ascii());
    }
    assert_eq!(LaunchModeId::from_index(LaunchModeId::ALL.len()), None);
    assert_eq!(LaunchModeId::from_index(usize::MAX), None);

    // Back from Title stays on Title.
    assert_eq!(shell.apply_command(ShellCommand::Back), Ok(None));
    assert_eq!(shell.state, LauncherState::Title);

    // Confirm enters ModeSelect; navigate wraps in both directions.
    assert_eq!(shell.apply_command(ShellCommand::Confirm), Ok(None));
    assert_eq!(shell.state, LauncherState::ModeSelect);
    let _ = shell
        .apply_command(ShellCommand::Navigate(NavDirection::Up))
        .expect("wrap up");
    assert_eq!(shell.focused_mode(), LaunchModeId::TheaterArchive);
    let _ = shell
        .apply_command(ShellCommand::Navigate(NavDirection::Down))
        .expect("wrap down");
    assert_eq!(shell.focused_mode(), LaunchModeId::StoryCampaign);

    // Pause from ModeSelect toggles to ActiveMode on focused mode.
    let _ = shell.apply_command(ShellCommand::OpenPause).expect("pause");
    assert_eq!(
        shell.state,
        LauncherState::Paused {
            return_to: LaunchModeId::StoryCampaign
        }
    );
    let _ = shell
        .apply_command(ShellCommand::OpenPause)
        .expect("unpause");
    assert_eq!(
        shell.state,
        LauncherState::ActiveMode {
            mode: LaunchModeId::StoryCampaign
        }
    );

    // Confirm while already in ActiveMode is a safe no-op.
    assert_eq!(shell.apply_command(ShellCommand::Confirm), Ok(None));

    // Back returns to ModeSelect; Confirm launches the focused mode (CommanderPod).
    let _ = shell.apply_command(ShellCommand::Back).expect("back");
    assert_eq!(shell.state, LauncherState::ModeSelect);
    let _ = shell
        .apply_command(ShellCommand::Navigate(NavDirection::Right))
        .expect("right 1");
    let _ = shell
        .apply_command(ShellCommand::Navigate(NavDirection::Right))
        .expect("right 2");
    assert_eq!(shell.focused_mode(), LaunchModeId::CommanderPod);
    let receipt = shell
        .apply_command(ShellCommand::Confirm)
        .expect("confirm launch")
        .expect("receipt present");
    assert!(matches!(receipt, ModeLaunchResult::CommanderPod { .. }));
    assert_eq!(
        shell.state,
        LauncherState::ActiveMode {
            mode: LaunchModeId::CommanderPod
        }
    );

    // TheaterArchive enters ArchiveReplay and Back returns to ModeSelect.
    let _ = shell
        .launch_default_for_mode(LaunchModeId::TheaterArchive)
        .expect("archive launch");
    assert!(matches!(shell.state, LauncherState::ArchiveReplay { .. }));
    let _ = shell
        .apply_command(ShellCommand::Back)
        .expect("exit replay");
    assert_eq!(shell.state, LauncherState::ModeSelect);
}

#[test]
fn invalid_commands_validation_guards_and_save_profile_rejections() {
    let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
    shell.input_router.cutscene_active = true;

    // Non-zero skip latency fails closed without clearing cutscene_active.
    for bad_ms in [1_u64, 16, u64::MAX] {
        assert_eq!(
            shell.apply_command(ShellCommand::SkipInstant { latency_ms: bad_ms }),
            Err(ShellError::SkipLatencyViolation { latency_ms: bad_ms })
        );
        assert!(shell.input_router.cutscene_active);
    }

    // Mutating InputRouter bindings directly still cannot bypass 0ms skip check.
    let mut router = InputRouter {
        cutscene_active: true,
        ..InputRouter::default()
    };
    let _ = router
        .bindings
        .keyboard
        .insert(RawKey::KeyS, ShellCommand::SkipInstant { latency_ms: 42 });
    assert_eq!(
        router.route_event(RawInputEvent::Keyboard(RawKey::KeyS)),
        Err(ShellError::SkipLatencyViolation { latency_ms: 42 })
    );
    assert!(router.cutscene_active);
    let skip_audit = router.audit_instant_skip_guarantee();
    assert!(!skip_audit.zero_ms_skip_guaranteed);
    assert_eq!(skip_audit.max_skip_latency_ms, 42);

    // Blank player_id rejected.
    let blank_err = SaveProfileV1::new_default("   ").expect_err("blank player_id rejected");
    assert!(matches!(
        blank_err,
        ShellError::InvalidSaveField {
            field: "player_id",
            ..
        }
    ));
    assert!(blank_err.to_string().is_ascii());

    // Stray bits outside CAMPAIGN_CLEAR_VALID_MASK rejected.
    let mut stray = SaveProfileV1::new_default("stelle").expect("profile");
    stray.campaign_clear_bitset = CAMPAIGN_CLEAR_VALID_MASK | (1_u32 << 25);
    assert!(matches!(
        stray.validate_fields(),
        Err(ShellError::InvalidSaveField {
            field: "campaign_clear_bitset",
            ..
        })
    ));

    // All four audio buses reject > 100 and subtitle scale enforces 75..=200.
    let mut prefs_profile = SaveProfileV1::new_default("stelle").expect("profile");
    prefs_profile.audio_prefs.master_volume_pct = 101;
    assert!(prefs_profile.validate_fields().is_err());
    prefs_profile.audio_prefs.master_volume_pct = 100;
    prefs_profile.audio_prefs.voice_volume_pct = 101;
    assert!(prefs_profile.validate_fields().is_err());
    prefs_profile.audio_prefs.voice_volume_pct = 100;
    prefs_profile.audio_prefs.sfx_volume_pct = 101;
    assert!(prefs_profile.validate_fields().is_err());
    prefs_profile.audio_prefs.sfx_volume_pct = 100;
    prefs_profile.audio_prefs.subtitle_scale_pct = 74;
    assert!(prefs_profile.validate_fields().is_err());
    prefs_profile.audio_prefs.subtitle_scale_pct = 201;
    assert!(prefs_profile.validate_fields().is_err());
    prefs_profile.audio_prefs.subtitle_scale_pct = 75;
    assert!(prefs_profile.validate_fields().is_ok());
    prefs_profile.audio_prefs.subtitle_scale_pct = 200;
    assert!(prefs_profile.validate_fields().is_ok());

    // Failed save_atomic rolls back profile.revision and leaves store empty.
    let mut store = SaveSlotStore::new();
    let mut invalid_profile = SaveProfileV1::new_default("stelle").expect("profile");
    invalid_profile.audio_prefs.music_volume_pct = 150;
    assert_eq!(invalid_profile.revision, 0);
    assert!(store.save_atomic(&mut invalid_profile).is_err());
    assert_eq!(invalid_profile.revision, 0);
    assert_eq!(store.commit_count(), 0);
    assert!(matches!(
        store.load_with_recovery(),
        Err(ShellError::SaveUnrecoverable { .. })
    ));

    // Upper Commander pod bracket and unknown Theater Archive volume fail closed.
    assert_eq!(
        shell.launch_commander_pod(CommanderPodConfig {
            power_bracket: 6,
            ..CommanderPodConfig::default()
        }),
        Err(ShellError::InvalidPodBracket { bracket: 6 })
    );
    let unknown_vol = shell.launch_theater_archive(TheaterReplayRequest {
        volume_id: "book-99".to_owned(),
        act_id: "book-99-act-01".to_owned(),
        max_unlocked_book: 5,
        audio_mode: AudioDistributionMode::Commercial,
    });
    assert!(matches!(unknown_vol, Err(ShellError::TheaterArchive(_))));
    assert!(unknown_vol.expect_err("err").to_string().is_ascii());
}

#[test]
fn deterministic_showcase_digest_and_live_settings_boundaries() {
    let report_a = run_playable_shell_showcase().expect("showcase a");
    let report_b = run_playable_shell_showcase().expect("showcase b");
    assert!(report_a.all_checks_passed);
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.report_digest, report_b.report_digest);
    assert_eq!(
        report_a.save_checksum_fnv1a64,
        report_b.save_checksum_fnv1a64
    );

    let json_a = run_playable_shell_showcase_json().expect("json a");
    let json_b = run_playable_shell_showcase_json().expect("json b");
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);

    // Exact VRAM pressure boundaries.
    assert_eq!(classify_vram_budget(0, 0), VramBudgetStatus::RedOverBudget);
    assert_eq!(classify_vram_budget(800, 1_000), VramBudgetStatus::Green);
    assert_eq!(classify_vram_budget(801, 1_000), VramBudgetStatus::Amber);
    assert_eq!(classify_vram_budget(1_000, 1_000), VramBudgetStatus::Amber);
    assert_eq!(
        classify_vram_budget(1_001, 1_000),
        VramBudgetStatus::RedOverBudget
    );

    // Transition clamping honors both accessibility flags across extreme durations.
    assert_eq!(effective_transition_ms(u32::MAX, false, false), u32::MAX);
    assert_eq!(effective_transition_ms(u32::MAX, true, false), 0);
    assert_eq!(effective_transition_ms(u32::MAX, false, true), 0);

    // Live settings hot-swap digest changes on toggle and stays deterministic on repeat.
    let base = LiveShellSettings {
        quality_tier: ShellQualityTier::Ultra,
        vram_budget_mib: 8_192,
        input_mode: A11yInputMode::PointerTouch,
        ..LiveShellSettings::default()
    };
    let (_, r1) = apply_live_settings_hotswap(base);
    let (_, r2) = apply_live_settings_hotswap(base);
    assert_eq!(r1.restarts_required, 0);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.input_mode_label, "POINTER/TOUCH");
    assert_eq!(r1.vram_status, VramBudgetStatus::Amber);

    let toggled = LiveShellSettings {
        skip_transitions_0ms: true,
        ..base
    };
    let (_, r3) = apply_live_settings_hotswap(toggled);
    assert_eq!(r3.effective_transition_ms, 0);
    assert_ne!(r1.digest_hex, r3.digest_hex);
}

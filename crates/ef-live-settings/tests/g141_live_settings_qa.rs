//! Wave G141 QA integration tests for `ef-live-settings`.
//!
//! Covers zero-restart live settings transitions, VRAM budget estimation and
//! clamping across all hardware/tier presets, non-finite float guards, and
//! deterministic checksummed envelopes and hot-reload digests.
#![forbid(unsafe_code)]

use ef_live_settings::{
    CHANGE_FLAG_AUTO_PASS, CHANGE_FLAG_DECKLIST_VIS, CHANGE_FLAG_NEURAL_MODE, CHANGE_FLAG_RT_AUDIO,
    CHANGE_FLAG_STYLE_LOCK, DEFAULT_REVERT_TIMEOUT_S, DecklistVisibility, DisplayRevertGuard,
    Dlss5NeuralMode, GameSettingsV1, GpuVramTier, GraphicsPreset, HardwarePreset, HardwareProfile,
    HotReloadError, HotReloadSettingsSnapshot, MAX_FONT_SCALE, MAX_HOT_RELOAD_STYLE_LOCK_BPS,
    MAX_RENDER_SCALE, MAX_VOLUME_DB, MIN_FONT_SCALE, MIN_RENDER_SCALE, MIN_VOLUME_DB, RevertEvent,
    RevertState, SETTINGS_SCHEMA_VERSION, SettingsEnvelope, SettingsError, VramStatus,
    all_setting_keys, classify_vram_status, estimate_fps, estimate_vram,
    evaluate_dlss5_vram_budget, hot_reload_snapshot_digest, plan_dlss5_hot_reload,
    recommend_settings,
};

#[test]
fn zero_restart_transitions_cover_all_presets_and_hot_reload_flags() {
    assert_eq!(all_setting_keys().len(), 37);

    let presets = [
        GraphicsPreset::Low,
        GraphicsPreset::Medium,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
        GraphicsPreset::Cinematic,
    ];
    for from_p in presets {
        let from = GameSettingsV1::from_preset(from_p);
        for to_p in presets {
            let to = GameSettingsV1::from_preset(to_p);
            let plans = from.requires_restart(&to);
            assert!(
                plans.iter().all(|p| !p.requires_app_restart),
                "expected zero restart across {from_p:?} -> {to_p:?}"
            );
        }
    }

    let base = HotReloadSettingsSnapshot::default();
    let changed = HotReloadSettingsSnapshot {
        neural_mode: Dlss5NeuralMode::Off,
        style_lock_bps: 5_000,
        raytraced_audio_enabled: false,
        auto_pass_enabled: false,
        decklist_visibility: DecklistVisibility::Open,
    };
    let plan = plan_dlss5_hot_reload(&base, &changed, GpuVramTier::Discrete24GiBRtx4090, 0)
        .expect("valid hot reload plan");
    assert!(!plan.restart_required);
    assert_eq!(
        plan.changed_flags,
        CHANGE_FLAG_NEURAL_MODE
            | CHANGE_FLAG_STYLE_LOCK
            | CHANGE_FLAG_RT_AUDIO
            | CHANGE_FLAG_AUTO_PASS
            | CHANGE_FLAG_DECKLIST_VIS
    );

    let bad = HotReloadSettingsSnapshot {
        style_lock_bps: MAX_HOT_RELOAD_STYLE_LOCK_BPS + 1,
        ..base
    };
    assert_eq!(
        plan_dlss5_hot_reload(&bad, &base, GpuVramTier::Discrete8GiB, 0),
        Err(HotReloadError::StyleLockOutOfBounds {
            value: MAX_HOT_RELOAD_STYLE_LOCK_BPS + 1,
        })
    );
    assert_eq!(
        plan_dlss5_hot_reload(&base, &bad, GpuVramTier::Discrete8GiB, 0),
        Err(HotReloadError::StyleLockOutOfBounds {
            value: MAX_HOT_RELOAD_STYLE_LOCK_BPS + 1,
        })
    );
}

#[test]
fn vram_budget_estimation_and_mobile_clamping_hold() {
    let tiers = [
        GpuVramTier::MobileWebGpu,
        GpuVramTier::Discrete8GiB,
        GpuVramTier::Discrete12GiB,
        GpuVramTier::Discrete16GiB,
        GpuVramTier::Discrete24GiBRtx4090,
    ];
    for tier in tiers {
        for extra in [0u32, 4_096, u32::MAX] {
            let dec = evaluate_dlss5_vram_budget(
                tier,
                Dlss5NeuralMode::NativeSolariNeuralPt,
                true,
                extra,
            );
            assert_eq!(dec.usable_budget_mib, tier.usable_budget_mib());
            assert_eq!(
                dec.within_budget,
                dec.estimated_vram_mib <= dec.usable_budget_mib
            );
            if matches!(tier, GpuVramTier::MobileWebGpu) {
                assert!(dec.clamped_for_vram);
                assert_eq!(
                    dec.effective_mode,
                    Dlss5NeuralMode::MobileWebGpuNativePbrFallback
                );
            }
            if extra == u32::MAX {
                assert!(dec.clamped_for_vram);
                assert!(!dec.within_budget);
            }
        }
    }

    let hw_presets = [
        HardwarePreset::DesktopRtx4090_24Gb,
        HardwarePreset::MidRange_8Gb,
        HardwarePreset::Laptop_6Gb,
        HardwarePreset::IntegratedWebGpu_2Gb,
        HardwarePreset::MobileSoc_4Gb,
    ];
    for preset in hw_presets {
        let profile = HardwareProfile::from_preset(preset);
        let rec = recommend_settings(&profile, 60);
        let vram = estimate_vram(&profile, &rec);
        assert_eq!(vram.sum_segments(), vram.total_estimated_mb);
        assert!(vram.usage_ratio.is_finite());

        let fps = estimate_fps(&profile, &rec, &GameSettingsV1::default());
        assert!(fps.estimated_fps.is_finite() && (1.0..=500.0).contains(&fps.estimated_fps));

        let low = classify_vram_status(0, vram.available_budget_mb, profile.is_discrete);
        let over = classify_vram_status(
            vram.available_budget_mb.saturating_add(1),
            vram.available_budget_mb,
            profile.is_discrete,
        );
        assert_eq!(low, VramStatus::Green);
        assert_eq!(over, VramStatus::Red);
    }
}

#[test]
fn non_finite_sanitization_validation_and_revert_guard() {
    let mut bad = GameSettingsV1::default();
    bad.display.render_scale = f32::NAN;
    bad.display.target_fps = 77;
    bad.audio.master_db = f32::INFINITY;
    bad.audio.music_db = f32::NEG_INFINITY;
    bad.audio.sfx_db = f32::NAN;
    bad.audio.voice_db = 999.0;
    bad.audio.weather_db = -999.0;
    bad.ux.font_scale = f32::NAN;
    assert!(bad.validate().is_err());

    let clean = bad.sanitized();
    assert!(clean.validate().is_ok());
    assert!((MIN_RENDER_SCALE..=MAX_RENDER_SCALE).contains(&clean.display.render_scale));
    assert!((MIN_VOLUME_DB..=MAX_VOLUME_DB).contains(&clean.audio.voice_db));
    assert!((MIN_VOLUME_DB..=MAX_VOLUME_DB).contains(&clean.audio.weather_db));
    assert!((MIN_FONT_SCALE..=MAX_FONT_SCALE).contains(&clean.ux.font_scale));

    let mut bad_dim = GameSettingsV1::default();
    bad_dim.display.width = 100;
    assert!(matches!(
        bad_dim.validate(),
        Err(SettingsError::InvalidDimensions { .. })
    ));

    let mut bad_fps = GameSettingsV1::default();
    bad_fps.display.target_fps = 165;
    assert_eq!(
        bad_fps.validate(),
        Err(SettingsError::InvalidTargetFps(165))
    );

    let prev = GameSettingsV1::default();
    let mut cand = prev.clone();
    cand.display.width = 2560;
    cand.display.height = 1440;

    let mut guard = DisplayRevertGuard::new();
    guard.begin_change(prev.clone(), cand.clone());
    assert_eq!(guard.tick(f32::NAN), RevertEvent::InvalidDeltaTime);
    assert_eq!(guard.remaining_seconds(), Some(DEFAULT_REVERT_TIMEOUT_S));
    assert_eq!(guard.confirm(), Some(cand.clone()));
    assert_eq!(guard.state(), &RevertState::Confirmed { active: cand });
    guard.acknowledge();
    assert_eq!(guard.state(), &RevertState::Idle);
}

#[test]
fn settings_envelope_checksum_and_hot_reload_digests_are_deterministic() {
    let settings = GameSettingsV1::from_preset(GraphicsPreset::Ultra);
    let saved_a = settings.save_to_string().expect("save a");
    let saved_b = settings.save_to_string().expect("save b");
    assert_eq!(saved_a, saved_b);
    assert!(saved_a.is_ascii());

    let loaded = GameSettingsV1::load_from_string(&saved_a).expect("load valid envelope");
    assert_eq!(loaded, settings);

    let mut env: SettingsEnvelope = serde_json::from_str(&saved_a).expect("parse envelope");
    env.payload_json.push(' ');
    let tampered = serde_json::to_string(&env).expect("re-serialize tampered");
    assert!(matches!(
        GameSettingsV1::load_from_string(&tampered),
        Err(SettingsError::ChecksumMismatch { .. })
    ));

    env.schema_version = SETTINGS_SCHEMA_VERSION + 1;
    let bad_ver = serde_json::to_string(&env).expect("re-serialize bad version");
    assert!(matches!(
        GameSettingsV1::load_from_string(&bad_ver),
        Err(SettingsError::UnsupportedSchemaVersion { .. })
    ));

    let s1 = HotReloadSettingsSnapshot::default();
    let s2 = HotReloadSettingsSnapshot {
        style_lock_bps: 7_999,
        ..s1
    };
    let s3 = HotReloadSettingsSnapshot {
        decklist_visibility: DecklistVisibility::Open,
        ..s1
    };
    assert_eq!(
        hot_reload_snapshot_digest(&s1),
        hot_reload_snapshot_digest(&s1)
    );
    assert_ne!(
        hot_reload_snapshot_digest(&s1),
        hot_reload_snapshot_digest(&s2)
    );
    assert_ne!(
        hot_reload_snapshot_digest(&s1),
        hot_reload_snapshot_digest(&s3)
    );
}

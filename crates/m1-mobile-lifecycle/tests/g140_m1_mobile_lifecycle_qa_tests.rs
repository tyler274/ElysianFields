//! QA integration tests for `m1-mobile-lifecycle` covering the full 3x4
//! lifecycle transition matrix, suspend/resume render-gate conservation,
//! memory-pressure and timeout bounds, and deterministic state-restore encoding.
#![forbid(unsafe_code)]

use m1_mobile_lifecycle::{
    AppLifecycleEvent, AppLifecycleState, CACHE_RETENTION_BPS_BASE, DEFAULT_RESUME_TIMEOUT_MS,
    LaunchMode, LifecycleBoundsError, LifecycleController, MAX_CACHE_BUDGET_BYTES,
    MAX_RESUME_TIMEOUT_MS, MIN_RESUME_TIMEOUT_MS, MemoryPressureTier, RecordId, RecordIdError,
    RenderTickOutcome, SavedScreenState, ScreenRoute, SignInOrigin, StateCodecError,
    allows_render_in_state_pure, clamp_cache_budget_bytes_pure, clamp_resume_timeout_ms_pure,
    scale_cache_budget_for_pressure_pure, validate_cache_budget_bytes_pure,
    validate_lifecycle_transition_pure, validate_resume_timeout_ms_pure,
};

#[test]
fn exhaustive_lifecycle_transition_matrix_matches_pure_validator_and_preserves_state_on_error() {
    let states = [
        AppLifecycleState::Foreground,
        AppLifecycleState::BackgroundPaused,
        AppLifecycleState::ProcessTerminated,
    ];
    let events = [
        AppLifecycleEvent::EnterBackground,
        AppLifecycleEvent::ResumeForeground,
        AppLifecycleEvent::OsProcessTerminate,
        AppLifecycleEvent::ColdLaunch,
    ];

    for initial in states {
        for event in events {
            let mut ctrl = match initial {
                AppLifecycleState::Foreground => LifecycleController::new_foreground(),
                AppLifecycleState::BackgroundPaused => {
                    let mut c = LifecycleController::new_foreground();
                    c.transition(AppLifecycleEvent::EnterBackground)
                        .expect("enter background");
                    c
                }
                AppLifecycleState::ProcessTerminated => LifecycleController::new_terminated(),
            };
            let before = ctrl.clone();
            let pure_res = validate_lifecycle_transition_pure(initial, event);
            let ctrl_res = ctrl.transition(event);
            assert_eq!(ctrl_res, pure_res, "state={initial:?} event={event:?}");

            match ctrl_res {
                Ok(next) => {
                    assert_eq!(ctrl.state(), next);
                    assert_eq!(ctrl.should_draw(), allows_render_in_state_pure(next));
                }
                Err(err) => {
                    assert_eq!(err.current, initial);
                    assert_eq!(err.event, event);
                    assert_eq!(ctrl, before);
                }
            }
        }
    }

    // Idempotent duplicate callbacks keep counters and state unchanged.
    let mut ctrl = LifecycleController::new_foreground();
    assert_eq!(
        ctrl.tick_render_frame(),
        RenderTickOutcome::Rendered { frame_index: 1 }
    );
    assert_eq!(
        ctrl.transition(AppLifecycleEvent::ResumeForeground),
        Ok(AppLifecycleState::Foreground)
    );
    assert_eq!(ctrl.frames_rendered_total(), 1);
    assert_eq!(ctrl.suppressed_ticks(), 0);
}

#[test]
fn suspend_resume_conservation_memory_pressure_and_timeout_bounds() {
    let mut ctrl = LifecycleController::new_foreground();
    let mut expected_rendered = 0_u64;
    let mut expected_suppressed = 0_u64;

    // Alternating foreground, background, terminate, cold-launch cycle.
    for _ in 0..4 {
        for _ in 0..3 {
            let out = ctrl.tick_render_frame();
            expected_rendered += 1;
            assert_eq!(
                out,
                RenderTickOutcome::Rendered {
                    frame_index: expected_rendered
                }
            );
        }
        ctrl.transition(AppLifecycleEvent::EnterBackground)
            .expect("background");
        assert!(!ctrl.should_draw());
        for _ in 0..5 {
            assert_eq!(
                ctrl.tick_render_frame(),
                RenderTickOutcome::Suppressed {
                    state: AppLifecycleState::BackgroundPaused
                }
            );
            expected_suppressed += 1;
        }
        ctrl.transition(AppLifecycleEvent::OsProcessTerminate)
            .expect("terminate");
        assert!(!ctrl.should_draw());
        for _ in 0..2 {
            assert_eq!(
                ctrl.tick_render_frame(),
                RenderTickOutcome::Suppressed {
                    state: AppLifecycleState::ProcessTerminated
                }
            );
            expected_suppressed += 1;
        }
        ctrl.transition(AppLifecycleEvent::ColdLaunch)
            .expect("cold launch");
        assert!(ctrl.should_draw());
    }

    assert_eq!(ctrl.frames_rendered_total(), expected_rendered);
    assert_eq!(ctrl.suppressed_ticks(), expected_suppressed);
    assert_eq!(ctrl.frames_rendered_while_hidden(), 0);

    // Memory pressure downscaling across boundary inputs.
    for base in [
        0_u64,
        1,
        CACHE_RETENTION_BPS_BASE,
        MAX_CACHE_BUDGET_BYTES,
        u64::MAX,
    ] {
        let clamped = clamp_cache_budget_bytes_pure(base);
        let mut prev = clamped;
        for (idx, tier) in MemoryPressureTier::ALL.iter().enumerate() {
            assert_eq!(tier.pressure_rank() as usize, idx);
            assert_eq!(MemoryPressureTier::from_rank(idx as u8), Some(*tier));
            let scaled = scale_cache_budget_for_pressure_pure(base, *tier);
            assert!(scaled <= prev);
            prev = scaled;
        }
        assert_eq!(prev, 0);
    }
    assert_eq!(MemoryPressureTier::from_rank(4), None);
    assert_eq!(MemoryPressureTier::from_rank(u8::MAX), None);
    assert_eq!(
        validate_cache_budget_bytes_pure(MAX_CACHE_BUDGET_BYTES),
        Ok(MAX_CACHE_BUDGET_BYTES)
    );
    assert!(
        validate_cache_budget_bytes_pure(MAX_CACHE_BUDGET_BYTES + 1)
            .unwrap_err()
            .to_string()
            .is_ascii()
    );

    // Resume timeout exact boundaries.
    for (req, expected_clamp, should_pass) in [
        (0_u32, MIN_RESUME_TIMEOUT_MS, false),
        (MIN_RESUME_TIMEOUT_MS - 1, MIN_RESUME_TIMEOUT_MS, false),
        (MIN_RESUME_TIMEOUT_MS, MIN_RESUME_TIMEOUT_MS, true),
        (DEFAULT_RESUME_TIMEOUT_MS, DEFAULT_RESUME_TIMEOUT_MS, true),
        (MAX_RESUME_TIMEOUT_MS, MAX_RESUME_TIMEOUT_MS, true),
        (MAX_RESUME_TIMEOUT_MS + 1, MAX_RESUME_TIMEOUT_MS, false),
        (u32::MAX, MAX_RESUME_TIMEOUT_MS, false),
    ] {
        assert_eq!(clamp_resume_timeout_ms_pure(req), expected_clamp);
        let res = validate_resume_timeout_ms_pure(req);
        assert_eq!(res.is_ok(), should_pass);
        if let Err(err @ LifecycleBoundsError::InvalidResumeTimeoutMs { .. }) = res {
            assert!(err.to_string().is_ascii());
        }
    }
}

#[test]
fn deterministic_state_restore_codec_and_record_id_bounds_fail_closed() {
    // RecordId exact length and charset guards.
    assert_eq!(RecordId::parse(""), Err(RecordIdError::Empty));
    let max_ok = "A".repeat(128);
    assert_eq!(
        RecordId::parse(&max_ok).expect("128 bytes ok").as_str(),
        max_ok
    );
    assert!(matches!(
        RecordId::parse("A".repeat(129)),
        Err(RecordIdError::TooLong { len: 129, max: 128 })
    ));
    for bad in ["has space", "a/b", "a:b", "rec\u{00e9}"] {
        assert!(matches!(
            RecordId::parse(bad),
            Err(RecordIdError::InvalidCharacter { .. })
        ));
    }

    // Encode is deterministic across repeated calls and survives decode round-trip.
    let rec = RecordId::parse("patient_note-01").expect("valid record id");
    let states = [
        SavedScreenState {
            route: ScreenRoute::Home,
            draft_text: String::new(),
            scroll_offset_px: 0,
            active_record_id: None,
        },
        SavedScreenState {
            route: ScreenRoute::SignIn {
                origin: SignInOrigin::DeepLink {
                    launch_mode: LaunchMode::ColdStart,
                },
            },
            draft_text: "follow-up".to_owned(),
            scroll_offset_px: 120,
            active_record_id: Some(rec.clone()),
        },
        SavedScreenState {
            route: ScreenRoute::Conversation {
                record_id: rec.clone(),
            },
            draft_text: "draft note".to_owned(),
            scroll_offset_px: 480,
            active_record_id: Some(rec),
        },
    ];

    for state in states {
        let b1 = state.encode().expect("encode 1");
        let b2 = state.encode().expect("encode 2");
        assert_eq!(b1, b2);
        let decoded = SavedScreenState::decode(&b1).expect("decode round-trip");
        assert_eq!(decoded, state);

        // Single-bit payload tamper must fail checksum verification.
        let mut tampered = b1.clone();
        tampered[4] ^= 0x01;
        assert!(matches!(
            SavedScreenState::decode(&tampered),
            Err(StateCodecError::ChecksumMismatch { .. })
        ));
    }

    // Truncated input fails closed.
    assert!(matches!(
        SavedScreenState::decode(&[0u8; 4]),
        Err(StateCodecError::TruncatedInput { .. })
    ));
}

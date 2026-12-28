//! G146.4 E2E QA suite for `m1-mobile-lifecycle`:
//! - Android pause/resume/process-death state round-trip idempotency & tamper rejection
//! - Monotonic memory-pressure cache downscaling and resume-timeout bounds
//! - Deep-link route security (control, invisible/bidi, percent/double-encoding rejection)

#![forbid(unsafe_code)]

use m1_mobile_lifecycle::{
    AppLifecycleEvent, AppLifecycleState, DeepLinkError, DeepLinkRoute, LaunchMode,
    MAX_CACHE_BUDGET_BYTES, MAX_RESUME_TIMEOUT_MS, MIN_RESUME_TIMEOUT_MS, MemoryPressureTier,
    RecordId, SavedScreenState, ScreenRoute, SignInOrigin, StateCodecError,
    allows_render_in_state_pure, clamp_resume_timeout_ms_pure,
    scale_cache_budget_for_pressure_pure, validate_lifecycle_transition_pure,
};

#[test]
fn android_lifecycle_transitions_memory_pressure_and_state_restore_hold() {
    assert!(allows_render_in_state_pure(AppLifecycleState::Foreground));
    assert!(!allows_render_in_state_pure(
        AppLifecycleState::BackgroundPaused
    ));
    assert!(!allows_render_in_state_pure(
        AppLifecycleState::ProcessTerminated
    ));

    let paused = validate_lifecycle_transition_pure(
        AppLifecycleState::Foreground,
        AppLifecycleEvent::EnterBackground,
    )
    .expect("enter background");
    let resumed = validate_lifecycle_transition_pure(paused, AppLifecycleEvent::ResumeForeground)
        .expect("resume foreground");
    assert_eq!(resumed, AppLifecycleState::Foreground);

    let terminated =
        validate_lifecycle_transition_pure(paused, AppLifecycleEvent::OsProcessTerminate)
            .expect("os terminate");
    let cold = validate_lifecycle_transition_pure(terminated, AppLifecycleEvent::ColdLaunch)
        .expect("cold launch");
    assert_eq!(cold, AppLifecycleState::Foreground);

    let mut prev_budget = u64::MAX;
    for tier in MemoryPressureTier::ALL {
        let budget = scale_cache_budget_for_pressure_pure(MAX_CACHE_BUDGET_BYTES, tier);
        assert!(budget <= prev_budget);
        prev_budget = budget;
    }
    assert_eq!(prev_budget, 0);
    assert_eq!(clamp_resume_timeout_ms_pure(0), MIN_RESUME_TIMEOUT_MS);
    assert_eq!(
        clamp_resume_timeout_ms_pure(u32::MAX),
        MAX_RESUME_TIMEOUT_MS
    );

    let state = SavedScreenState {
        route: ScreenRoute::RecordDetail {
            record_id: RecordId::parse("rec_42-ok").expect("record id"),
        },
        draft_text: "hello mobile".to_owned(),
        scroll_offset_px: 128,
        active_record_id: Some(RecordId::parse("rec_42-ok").expect("record id")),
    };
    let encoded = state.encode().expect("encode saved state");
    let decoded = SavedScreenState::decode(&encoded).expect("decode saved state");
    assert_eq!(decoded, state);
    assert_eq!(decoded.encode().expect("re-encode"), encoded);

    let mut tampered = encoded;
    let last = tampered.len() - 1;
    tampered[last] ^= 0xff;
    assert!(matches!(
        SavedScreenState::decode(&tampered),
        Err(StateCodecError::ChecksumMismatch { .. })
    ));

    let valid_origin = ScreenRoute::SignIn {
        origin: SignInOrigin::DeepLink {
            launch_mode: LaunchMode::ColdStart,
        },
    };
    let s2 = SavedScreenState {
        route: valid_origin,
        ..SavedScreenState::default()
    };
    assert_eq!(
        SavedScreenState::decode(&s2.encode().expect("enc")).expect("dec"),
        s2
    );
}

#[test]
fn deep_link_parser_rejects_control_bidi_and_percent_encodings() {
    assert!(DeepLinkRoute::parse("curie://vitals").is_ok());
    assert!(DeepLinkRoute::parse("https://dabney.moe/elysianfields/record?id=rec_001").is_ok());
    assert!(DeepLinkRoute::parse("https://evil.invalid/elysianfields/vitals").is_err());
    assert!(DeepLinkRoute::parse("https://dabney.moe/wrong/vitals").is_err());

    for bad in [
        "curie://vitals\u{0000}",
        "curie://vitals\u{0085}",
        "curie://vitals\u{200b}",
        "curie://vitals\u{202e}",
        "curie://vitals\u{2066}",
        "curie://vitals\u{feff}",
    ] {
        assert_eq!(
            DeepLinkRoute::parse(bad),
            Err(DeepLinkError::InvalidControlCharacter),
            "must reject {bad:?}"
        );
    }

    for traversal in [
        "curie://../vitals",
        "curie://%2e%2e/vitals",
        "curie://%252e/vitals",
        "curie://sign-in%2fadmin?token=abcdefghijklmnop",
        "curie://vitals%00",
    ] {
        assert!(
            DeepLinkRoute::parse(traversal).is_err(),
            "must reject {traversal}"
        );
    }
}

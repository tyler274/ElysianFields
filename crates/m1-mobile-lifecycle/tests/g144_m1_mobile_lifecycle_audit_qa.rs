#![forbid(unsafe_code)]
//! G144.92 QA suite for `m1-mobile-lifecycle`.
//!
//! Covers pause/resume idempotency, monotonic memory-pressure cache downscaling,
//! and invisible/bidi plus percent-encoded deep-link hardening.

use m1_mobile_lifecycle::{
    AppLifecycleEvent, AppLifecycleState, DeepLinkError, DeepLinkRoute, LifecycleController,
    MAX_CACHE_BUDGET_BYTES, MAX_RESUME_TIMEOUT_MS, MIN_RESUME_TIMEOUT_MS, MemoryPressureTier,
    clamp_resume_timeout_ms_pure, scale_cache_budget_for_pressure_pure,
};

#[test]
fn lifecycle_idempotency_and_memory_pressure_scaling_hold() {
    let mut ctrl = LifecycleController::new_foreground();
    assert!(ctrl.should_draw());
    assert_eq!(
        ctrl.transition(AppLifecycleEvent::ResumeForeground),
        Ok(AppLifecycleState::Foreground)
    );
    assert_eq!(
        ctrl.transition(AppLifecycleEvent::EnterBackground),
        Ok(AppLifecycleState::BackgroundPaused)
    );
    assert_eq!(
        ctrl.transition(AppLifecycleEvent::EnterBackground),
        Ok(AppLifecycleState::BackgroundPaused)
    );
    assert!(!ctrl.should_draw());

    let mut prev = MAX_CACHE_BUDGET_BYTES;
    for tier in MemoryPressureTier::ALL {
        let scaled = scale_cache_budget_for_pressure_pure(u64::MAX, tier);
        assert!(scaled <= prev);
        prev = scaled;
    }
    assert_eq!(prev, 0);
    assert_eq!(clamp_resume_timeout_ms_pure(0), MIN_RESUME_TIMEOUT_MS);
    assert_eq!(
        clamp_resume_timeout_ms_pure(u32::MAX),
        MAX_RESUME_TIMEOUT_MS
    );
}

#[test]
fn deep_link_parser_rejects_invisible_bidi_and_encoded_traversal() {
    assert!(DeepLinkRoute::parse("https://dabney.moe/elysianfields/vitals").is_ok());

    for bad_ctrl in [
        "https://dabney.moe/elysianfields/vit\u{200B}als",
        "https://dabney.moe/elysianfields/\u{202E}vitals",
        "curie://vitals\u{FEFF}",
        "curie://vitals\u{00AD}",
    ] {
        assert_eq!(
            DeepLinkRoute::parse(bad_ctrl),
            Err(DeepLinkError::InvalidControlCharacter),
            "expected control/bidi reject for {bad_ctrl:?}"
        );
    }

    for bad_trav in [
        "https://dabney.moe/elysianfields/vitals%2fadmin",
        "https://dabney.moe/elysianfields/vitals%5cadmin",
        "https://dabney.moe/elysianfields/%2e%2e",
        "https://dabney.moe/elysianfields/%252e%252e",
        "https://dabney.moe/elysianfields/vitals%00",
    ] {
        assert_eq!(
            DeepLinkRoute::parse(bad_trav),
            Err(DeepLinkError::PathTraversalNotAllowed),
            "expected traversal reject for {bad_trav:?}"
        );
    }
}

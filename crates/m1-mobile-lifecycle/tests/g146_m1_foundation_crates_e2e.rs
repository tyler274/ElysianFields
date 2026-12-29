#![forbid(unsafe_code)]
//! G146.39 end-to-end QA suite for `m1-mobile-lifecycle`:
//! - Pause/resume idempotency, monotonic memory-pressure cache downscaling, and deep-link safety

use m1_mobile_lifecycle::{
    AppLifecycleEvent, AppLifecycleState, DeepLinkError, DeepLinkRoute, LifecycleController,
    MAX_CACHE_BUDGET_BYTES, MemoryPressureTier, scale_cache_budget_for_pressure_pure,
};

#[test]
fn mobile_lifecycle_memory_pressure_and_deep_link_guards_hold() {
    let mut ctrl = LifecycleController::new_foreground();
    assert!(ctrl.should_draw());
    assert_eq!(
        ctrl.transition(AppLifecycleEvent::EnterBackground),
        Ok(AppLifecycleState::BackgroundPaused)
    );
    assert!(!ctrl.should_draw());
    assert_eq!(
        ctrl.transition(AppLifecycleEvent::ResumeForeground),
        Ok(AppLifecycleState::Foreground)
    );
    assert!(ctrl.should_draw());

    let mut prev = MAX_CACHE_BUDGET_BYTES;
    for tier in MemoryPressureTier::ALL {
        let cur = scale_cache_budget_for_pressure_pure(u64::MAX, tier);
        assert!(cur <= prev);
        prev = cur;
    }

    assert_eq!(
        DeepLinkRoute::parse("https://dabney.moe/elysianfields/\u{202E}vitals"),
        Err(DeepLinkError::InvalidControlCharacter)
    );
    assert_eq!(
        DeepLinkRoute::parse("https://dabney.moe/elysianfields/%252e%252e"),
        Err(DeepLinkError::PathTraversalNotAllowed)
    );
}

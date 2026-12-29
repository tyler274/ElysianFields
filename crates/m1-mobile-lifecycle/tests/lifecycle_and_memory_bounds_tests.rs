#![forbid(unsafe_code)]

use m1_mobile_lifecycle::{
    AppLifecycleEvent, AppLifecycleState, DEFAULT_RESUME_TIMEOUT_MS, LifecycleBoundsError,
    MAX_CACHE_BUDGET_BYTES, MAX_RESUME_TIMEOUT_MS, MIN_RESUME_TIMEOUT_MS,
    MOBILE_LIFECYCLE_BOUNDS_KANI_HARNESS_COUNT, MemoryPressureTier, allows_render_in_state_pure,
    clamp_cache_budget_bytes_pure, clamp_resume_timeout_ms_pure,
    scale_cache_budget_for_pressure_pure, validate_cache_budget_bytes_pure,
    validate_lifecycle_transition_pure, validate_resume_timeout_ms_pure,
};

#[test]
fn lifecycle_transitions_and_render_gate_fail_closed() {
    assert_eq!(MOBILE_LIFECYCLE_BOUNDS_KANI_HARNESS_COUNT, 2);

    assert!(allows_render_in_state_pure(AppLifecycleState::Foreground));
    assert!(!allows_render_in_state_pure(
        AppLifecycleState::BackgroundPaused
    ));
    assert!(!allows_render_in_state_pure(
        AppLifecycleState::ProcessTerminated
    ));

    assert_eq!(
        validate_lifecycle_transition_pure(
            AppLifecycleState::Foreground,
            AppLifecycleEvent::EnterBackground
        ),
        Ok(AppLifecycleState::BackgroundPaused)
    );
    assert_eq!(
        validate_lifecycle_transition_pure(
            AppLifecycleState::BackgroundPaused,
            AppLifecycleEvent::ResumeForeground
        ),
        Ok(AppLifecycleState::Foreground)
    );
    assert_eq!(
        validate_lifecycle_transition_pure(
            AppLifecycleState::BackgroundPaused,
            AppLifecycleEvent::OsProcessTerminate
        ),
        Ok(AppLifecycleState::ProcessTerminated)
    );
    assert_eq!(
        validate_lifecycle_transition_pure(
            AppLifecycleState::ProcessTerminated,
            AppLifecycleEvent::ColdLaunch
        ),
        Ok(AppLifecycleState::Foreground)
    );

    assert!(
        validate_lifecycle_transition_pure(
            AppLifecycleState::ProcessTerminated,
            AppLifecycleEvent::ResumeForeground
        )
        .is_err()
    );
    assert!(
        validate_lifecycle_transition_pure(
            AppLifecycleState::ProcessTerminated,
            AppLifecycleEvent::EnterBackground
        )
        .is_err()
    );
    assert!(
        validate_lifecycle_transition_pure(
            AppLifecycleState::Foreground,
            AppLifecycleEvent::ColdLaunch
        )
        .is_err()
    );
}

#[test]
fn memory_pressure_scales_monotonically_and_resume_timeout_clamps() {
    let base = 200 * 1024 * 1024_u64;
    let b_nom = scale_cache_budget_for_pressure_pure(base, MemoryPressureTier::Nominal);
    let b_mod = scale_cache_budget_for_pressure_pure(base, MemoryPressureTier::Moderate);
    let b_sev = scale_cache_budget_for_pressure_pure(base, MemoryPressureTier::Severe);
    let b_crit = scale_cache_budget_for_pressure_pure(base, MemoryPressureTier::Critical);

    assert_eq!(b_nom, base);
    assert!(b_nom >= b_mod);
    assert!(b_mod >= b_sev);
    assert!(b_sev >= b_crit);
    assert_eq!(b_crit, 0);

    assert_eq!(
        clamp_cache_budget_bytes_pure(u64::MAX),
        MAX_CACHE_BUDGET_BYTES
    );
    assert_eq!(
        validate_cache_budget_bytes_pure(MAX_CACHE_BUDGET_BYTES + 1),
        Err(LifecycleBoundsError::InvalidCacheBudgetBytes {
            requested: MAX_CACHE_BUDGET_BYTES + 1,
            max: MAX_CACHE_BUDGET_BYTES,
        })
    );
    assert_eq!(validate_cache_budget_bytes_pure(base), Ok(base));

    assert_eq!(
        MemoryPressureTier::from_rank(0),
        Some(MemoryPressureTier::Nominal)
    );
    assert_eq!(
        MemoryPressureTier::from_rank(3),
        Some(MemoryPressureTier::Critical)
    );
    assert_eq!(MemoryPressureTier::from_rank(4), None);

    assert_eq!(clamp_resume_timeout_ms_pure(0), MIN_RESUME_TIMEOUT_MS);
    assert_eq!(clamp_resume_timeout_ms_pure(99_999), MAX_RESUME_TIMEOUT_MS);
    assert_eq!(
        clamp_resume_timeout_ms_pure(DEFAULT_RESUME_TIMEOUT_MS),
        DEFAULT_RESUME_TIMEOUT_MS
    );
    assert_eq!(
        validate_resume_timeout_ms_pure(99),
        Err(LifecycleBoundsError::InvalidResumeTimeoutMs {
            requested: 99,
            min: MIN_RESUME_TIMEOUT_MS,
            max: MAX_RESUME_TIMEOUT_MS,
        })
    );
    assert_eq!(validate_resume_timeout_ms_pure(5_000), Ok(5_000));
}

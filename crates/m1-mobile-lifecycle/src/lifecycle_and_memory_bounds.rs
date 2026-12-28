#![forbid(unsafe_code)]
//! Pure-integer lifecycle transition validation, monotonic memory-pressure
//! cache-budget downscaling, and resume-timeout bounds for `m1-mobile-lifecycle`.
//!
//! Reuses [`AppLifecycleState`], [`AppLifecycleEvent`], and
//! [`LifecycleTransitionError`] from [`crate::lifecycle`]. Zero floats, zero
//! unordered maps, zero wall-clock APIs, zero PRNG, and `wasm32`-clean.

use std::fmt;

use crate::lifecycle::{AppLifecycleEvent, AppLifecycleState, LifecycleTransitionError};

/// Maximum base cache budget allowed before memory-pressure downscaling (512 MiB).
pub const MAX_CACHE_BUDGET_BYTES: u64 = 512 * 1024 * 1024;

/// Basis-point denominator representing full `100%` cache retention.
pub const CACHE_RETENTION_BPS_BASE: u64 = 10_000;

/// Minimum allowed foreground resume timeout in milliseconds.
pub const MIN_RESUME_TIMEOUT_MS: u32 = 100;

/// Default foreground resume timeout in milliseconds.
pub const DEFAULT_RESUME_TIMEOUT_MS: u32 = 3_000;

/// Maximum allowed foreground resume timeout in milliseconds.
pub const MAX_RESUME_TIMEOUT_MS: u32 = 30_000;

/// Number of unconditional Kani proof harnesses provided by this module.
pub const MOBILE_LIFECYCLE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Ordered OS memory-pressure tiers governing monotonic cache-budget downscaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MemoryPressureTier {
    /// Normal headroom (`100%` retention).
    Nominal = 0,
    /// Elevated OS memory usage (`60%` retention).
    Moderate = 1,
    /// Severe memory pressure (`25%` retention).
    Severe = 2,
    /// Critical termination risk (`0%` retention).
    Critical = 3,
}

impl MemoryPressureTier {
    /// All four tiers ordered from lowest to highest pressure.
    pub const ALL: [Self; 4] = [Self::Nominal, Self::Moderate, Self::Severe, Self::Critical];

    /// Deterministic ordinal rank (`0..=3`).
    #[must_use]
    pub const fn pressure_rank(self) -> u8 {
        match self {
            Self::Nominal => 0,
            Self::Moderate => 1,
            Self::Severe => 2,
            Self::Critical => 3,
        }
    }

    /// Cache retention fraction in basis points (`0..=10_000`).
    #[must_use]
    pub const fn retention_bps(self) -> u32 {
        match self {
            Self::Nominal => 10_000,
            Self::Moderate => 6_000,
            Self::Severe => 2_500,
            Self::Critical => 0,
        }
    }

    /// Decodes a raw tier index (`0..=3`), returning `None` otherwise.
    #[must_use]
    pub const fn from_rank(rank: u8) -> Option<Self> {
        match rank {
            0 => Some(Self::Nominal),
            1 => Some(Self::Moderate),
            2 => Some(Self::Severe),
            3 => Some(Self::Critical),
            _ => None,
        }
    }
}

/// Typed validation errors emitted by fail-closed mobile lifecycle bounds checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleBoundsError {
    /// Invalid state/event transition.
    InvalidTransition(LifecycleTransitionError),
    /// Resume timeout fell outside `[min, max]` milliseconds.
    InvalidResumeTimeoutMs {
        /// Requested resume timeout in milliseconds.
        requested: u32,
        /// Minimum allowed timeout in milliseconds.
        min: u32,
        /// Maximum allowed timeout in milliseconds.
        max: u32,
    },
    /// Base cache budget exceeded `max`.
    InvalidCacheBudgetBytes {
        /// Requested base cache budget in bytes.
        requested: u64,
        /// Maximum allowed base cache budget in bytes.
        max: u64,
    },
}

impl fmt::Display for LifecycleBoundsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTransition(err) => write!(f, "{err}"),
            Self::InvalidResumeTimeoutMs {
                requested,
                min,
                max,
            } => {
                write!(f, "resume timeout {requested}ms outside [{min}, {max}]")
            }
            Self::InvalidCacheBudgetBytes { requested, max } => {
                write!(f, "cache budget {requested} bytes exceeds max {max}")
            }
        }
    }
}

impl std::error::Error for LifecycleBoundsError {}

/// Returns `true` strictly when rendering is permitted (`Foreground` only).
#[must_use]
pub const fn allows_render_in_state_pure(state: AppLifecycleState) -> bool {
    matches!(state, AppLifecycleState::Foreground)
}

/// Fail-closed pure lifecycle transition validator matching [`crate::LifecycleController::transition`].
pub const fn validate_lifecycle_transition_pure(
    current: AppLifecycleState,
    event: AppLifecycleEvent,
) -> Result<AppLifecycleState, LifecycleTransitionError> {
    match (current, event) {
        (AppLifecycleState::Foreground, AppLifecycleEvent::EnterBackground) => {
            Ok(AppLifecycleState::BackgroundPaused)
        }
        (AppLifecycleState::BackgroundPaused, AppLifecycleEvent::ResumeForeground) => {
            Ok(AppLifecycleState::Foreground)
        }
        (
            AppLifecycleState::Foreground | AppLifecycleState::BackgroundPaused,
            AppLifecycleEvent::OsProcessTerminate,
        ) => Ok(AppLifecycleState::ProcessTerminated),
        (AppLifecycleState::ProcessTerminated, AppLifecycleEvent::ColdLaunch) => {
            Ok(AppLifecycleState::Foreground)
        }
        (AppLifecycleState::Foreground, AppLifecycleEvent::ResumeForeground) => {
            Ok(AppLifecycleState::Foreground)
        }
        (AppLifecycleState::BackgroundPaused, AppLifecycleEvent::EnterBackground) => {
            Ok(AppLifecycleState::BackgroundPaused)
        }
        (state, invalid_event) => Err(LifecycleTransitionError {
            current: state,
            event: invalid_event,
        }),
    }
}

/// Clamps a base cache budget into `[0, MAX_CACHE_BUDGET_BYTES]`.
#[must_use]
pub const fn clamp_cache_budget_bytes_pure(requested_bytes: u64) -> u64 {
    if requested_bytes > MAX_CACHE_BUDGET_BYTES {
        MAX_CACHE_BUDGET_BYTES
    } else {
        requested_bytes
    }
}

/// Fail-closed validation for a base cache budget in bytes.
pub const fn validate_cache_budget_bytes_pure(
    requested_bytes: u64,
) -> Result<u64, LifecycleBoundsError> {
    if requested_bytes > MAX_CACHE_BUDGET_BYTES {
        return Err(LifecycleBoundsError::InvalidCacheBudgetBytes {
            requested: requested_bytes,
            max: MAX_CACHE_BUDGET_BYTES,
        });
    }
    Ok(requested_bytes)
}

/// Scales a clamped base cache budget down monotonically for `tier`.
///
/// Higher memory pressure always yields a budget less than or equal to lower pressure.
#[must_use]
pub const fn scale_cache_budget_for_pressure_pure(
    base_budget_bytes: u64,
    tier: MemoryPressureTier,
) -> u64 {
    let clamped = clamp_cache_budget_bytes_pure(base_budget_bytes);
    (clamped * (tier.retention_bps() as u64)) / CACHE_RETENTION_BPS_BASE
}

/// Clamps a foreground resume timeout into `[MIN_RESUME_TIMEOUT_MS, MAX_RESUME_TIMEOUT_MS]`.
#[must_use]
pub const fn clamp_resume_timeout_ms_pure(requested_ms: u32) -> u32 {
    if requested_ms < MIN_RESUME_TIMEOUT_MS {
        MIN_RESUME_TIMEOUT_MS
    } else if requested_ms > MAX_RESUME_TIMEOUT_MS {
        MAX_RESUME_TIMEOUT_MS
    } else {
        requested_ms
    }
}

/// Fail-closed validation for a foreground resume timeout in milliseconds.
pub const fn validate_resume_timeout_ms_pure(
    requested_ms: u32,
) -> Result<u32, LifecycleBoundsError> {
    if requested_ms < MIN_RESUME_TIMEOUT_MS || requested_ms > MAX_RESUME_TIMEOUT_MS {
        return Err(LifecycleBoundsError::InvalidResumeTimeoutMs {
            requested: requested_ms,
            min: MIN_RESUME_TIMEOUT_MS,
            max: MAX_RESUME_TIMEOUT_MS,
        });
    }
    Ok(requested_ms)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_lifecycle_transitions_fail_closed_and_render_gate() {
        let state_idx: u8 = kani::any();
        let event_idx: u8 = kani::any();

        let state = match state_idx % 3 {
            0 => AppLifecycleState::Foreground,
            1 => AppLifecycleState::BackgroundPaused,
            _ => AppLifecycleState::ProcessTerminated,
        };
        let event = match event_idx % 4 {
            0 => AppLifecycleEvent::EnterBackground,
            1 => AppLifecycleEvent::ResumeForeground,
            2 => AppLifecycleEvent::OsProcessTerminate,
            _ => AppLifecycleEvent::ColdLaunch,
        };

        assert!(allows_render_in_state_pure(state) == (state == AppLifecycleState::Foreground));

        let res = validate_lifecycle_transition_pure(state, event);
        match (state, event) {
            (AppLifecycleState::ProcessTerminated, AppLifecycleEvent::ColdLaunch) => {
                assert!(res == Ok(AppLifecycleState::Foreground));
            }
            (AppLifecycleState::ProcessTerminated, _) => {
                assert!(res.is_err());
            }
            (
                AppLifecycleState::Foreground | AppLifecycleState::BackgroundPaused,
                AppLifecycleEvent::ColdLaunch,
            ) => {
                assert!(res.is_err());
            }
            (AppLifecycleState::BackgroundPaused, AppLifecycleEvent::ResumeForeground) => {
                assert!(res == Ok(AppLifecycleState::Foreground));
            }
            (AppLifecycleState::Foreground, AppLifecycleEvent::EnterBackground) => {
                assert!(res == Ok(AppLifecycleState::BackgroundPaused));
            }
            (
                AppLifecycleState::Foreground | AppLifecycleState::BackgroundPaused,
                AppLifecycleEvent::OsProcessTerminate,
            ) => {
                assert!(res == Ok(AppLifecycleState::ProcessTerminated));
            }
            (AppLifecycleState::Foreground, AppLifecycleEvent::ResumeForeground) => {
                assert!(res == Ok(AppLifecycleState::Foreground));
            }
            (AppLifecycleState::BackgroundPaused, AppLifecycleEvent::EnterBackground) => {
                assert!(res == Ok(AppLifecycleState::BackgroundPaused));
            }
        }
    }

    #[kani::proof]
    fn proof_memory_pressure_budget_monotonic_and_timeout_bounds() {
        let base_bytes: u64 = kani::any();
        let rank_a: u8 = kani::any();
        let rank_b: u8 = kani::any();
        let timeout_ms: u32 = kani::any();

        let tier_a = match rank_a % 4 {
            0 => MemoryPressureTier::Nominal,
            1 => MemoryPressureTier::Moderate,
            2 => MemoryPressureTier::Severe,
            _ => MemoryPressureTier::Critical,
        };
        let tier_b = match rank_b % 4 {
            0 => MemoryPressureTier::Nominal,
            1 => MemoryPressureTier::Moderate,
            2 => MemoryPressureTier::Severe,
            _ => MemoryPressureTier::Critical,
        };

        let clamped_base = clamp_cache_budget_bytes_pure(base_bytes);
        assert!(clamped_base <= MAX_CACHE_BUDGET_BYTES);

        let budget_a = scale_cache_budget_for_pressure_pure(base_bytes, tier_a);
        let budget_b = scale_cache_budget_for_pressure_pure(base_bytes, tier_b);
        assert!(budget_a <= clamped_base);
        assert!(budget_b <= clamped_base);

        if tier_a.pressure_rank() <= tier_b.pressure_rank() {
            assert!(budget_b <= budget_a);
        } else {
            assert!(budget_a <= budget_b);
        }

        if tier_a == MemoryPressureTier::Critical {
            assert!(budget_a == 0);
        }

        let clamped_timeout = clamp_resume_timeout_ms_pure(timeout_ms);
        assert!(clamped_timeout >= MIN_RESUME_TIMEOUT_MS);
        assert!(clamped_timeout <= MAX_RESUME_TIMEOUT_MS);
        assert!(
            validate_resume_timeout_ms_pure(timeout_ms).is_ok()
                == (timeout_ms >= MIN_RESUME_TIMEOUT_MS && timeout_ms <= MAX_RESUME_TIMEOUT_MS)
        );
    }
}

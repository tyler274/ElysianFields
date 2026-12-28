//! Pure-integer Bo3 sideboard countdown timer (`120s` cap with auto-lock on expiry),
//! post-sideboard Companion legality check, and exact `60`-min main / `15`-max side /
//! total-card conservation swap auditing.
//!
//! Reuses [`SIDEBOARD_TIMER_MS`], [`SIDEBOARD_TIMER_SECS`], [`CompanionKind`],
//! [`check_companion`], [`LegalityConfig`], [`CardMeta`], [`DeckPool`], and
//! [`crate::digest::fnv1a_64`]. Zero floats, zero unordered maps, zero-Bevy,
//! `wasm32`-clean, and strictly deterministic.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::companion::{CompanionKind, check_companion};
use crate::controller::{SIDEBOARD_TIMER_MS, SIDEBOARD_TIMER_SECS};
use crate::digest::fnv1a_64;
use crate::legality::LegalityConfig;
use crate::types::{CardMeta, DeckPool};

/// Minimum legal Constructed mainboard card count for Best-of-3 play.
pub const BO3_MIN_MAINBOARD_CARDS: u32 = 60;

/// Maximum legal Constructed sideboard card count for Best-of-3 play.
pub const BO3_MAX_SIDEBOARD_CARDS: u32 = 15;

/// Canonical 60-card mainboard + 15-card sideboard pool ceiling.
pub const BO3_TOTAL_POOL_MAX_CARDS: u32 = BO3_MIN_MAINBOARD_CARDS + BO3_MAX_SIDEBOARD_CARDS;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const BO3_AUDIT_KANI_HARNESS_COUNT: usize = 2;

/// Validation error returned by checked Bo3 timer and swap conservation audits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bo3AuditError {
    /// Requested sideboard timer duration is zero or exceeds [`SIDEBOARD_TIMER_SECS`].
    TimerDurationOutOfBounds { secs: u64, max: u64 },
    /// Editing was attempted after the sideboard timer locked.
    TimerLocked,
    /// Swap quantity exceeds cards available in the source zone.
    SwapCountExceedsSource { requested: u32, available: u32 },
    /// Resulting mainboard would drop below [`BO3_MIN_MAINBOARD_CARDS`].
    MainboardBelowMinimum { actual: u32, min: u32 },
    /// Resulting sideboard would exceed [`BO3_MAX_SIDEBOARD_CARDS`].
    SideboardAboveMaximum { actual: u32, max: u32 },
    /// Combined mainboard + sideboard count does not match the registered total.
    PoolConservationMismatch {
        expected_total: u32,
        actual_total: u32,
    },
    /// Companion legality failed after sideboarding.
    CompanionCheckFailed { companion: CompanionKind },
}

/// Lifecycle state of the bounded Bo3 sideboard countdown timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SideboardTimerStatus {
    /// Countdown is active and deck edits remain permitted.
    Active,
    /// Player manually locked their post-sideboard list before expiry.
    LockedManual,
    /// Countdown reached zero and the sideboard automatically locked.
    AutoLockedTimeout,
}

/// Pure-integer countdown timer state capped at [`SIDEBOARD_TIMER_MS`] (`120_000` ms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideboardTimerAuditState {
    /// Remaining countdown time in milliseconds.
    pub remaining_ms: u64,
    /// Initial configured countdown duration in milliseconds (`<= 120_000`).
    pub total_ms: u64,
    /// Current lock status.
    pub status: SideboardTimerStatus,
    /// Monotonic count of tick calls applied.
    pub ticks_processed: u64,
}

impl SideboardTimerAuditState {
    /// Creates a checked active timer, rejecting `0` or durations exceeding `120s`.
    pub fn new(duration_secs: u64) -> Result<Self, Bo3AuditError> {
        if duration_secs == 0 || duration_secs > SIDEBOARD_TIMER_SECS {
            return Err(Bo3AuditError::TimerDurationOutOfBounds {
                secs: duration_secs,
                max: SIDEBOARD_TIMER_SECS,
            });
        }
        let total_ms = duration_secs.saturating_mul(1_000);
        Ok(Self {
            remaining_ms: total_ms,
            total_ms,
            status: SideboardTimerStatus::Active,
            ticks_processed: 0,
        })
    }

    /// Creates a clamped active timer whose duration is bounded to `1..=120s`.
    #[must_use]
    pub const fn new_clamped(duration_secs: u64) -> Self {
        let clamped_secs = if duration_secs == 0 {
            1
        } else if duration_secs > SIDEBOARD_TIMER_SECS {
            SIDEBOARD_TIMER_SECS
        } else {
            duration_secs
        };
        let ms = clamped_secs.saturating_mul(1_000);
        let bounded_ms = if ms > SIDEBOARD_TIMER_MS {
            SIDEBOARD_TIMER_MS
        } else {
            ms
        };
        Self {
            remaining_ms: bounded_ms,
            total_ms: bounded_ms,
            status: SideboardTimerStatus::Active,
            ticks_processed: 0,
        }
    }
}

/// Returns `true` only while the timer is active with strictly positive remaining time.
#[must_use]
pub const fn is_editing_allowed_pure(state: SideboardTimerAuditState) -> bool {
    matches!(state.status, SideboardTimerStatus::Active) && state.remaining_ms > 0
}

/// Advances the sideboard countdown monotonically, auto-locking on expiry.
#[must_use]
pub const fn tick_sideboard_timer_pure(
    state: SideboardTimerAuditState,
    elapsed_ms: u64,
) -> SideboardTimerAuditState {
    if !matches!(state.status, SideboardTimerStatus::Active) {
        return state;
    }
    let next_remaining = state.remaining_ms.saturating_sub(elapsed_ms);
    let next_status = if next_remaining == 0 {
        SideboardTimerStatus::AutoLockedTimeout
    } else {
        SideboardTimerStatus::Active
    };
    SideboardTimerAuditState {
        remaining_ms: next_remaining,
        total_ms: state.total_ms,
        status: next_status,
        ticks_processed: state.ticks_processed.saturating_add(1),
    }
}

/// Manually locks an active timer; locked timers remain unchanged.
#[must_use]
pub const fn manual_lock_timer_pure(state: SideboardTimerAuditState) -> SideboardTimerAuditState {
    if !matches!(state.status, SideboardTimerStatus::Active) {
        return state;
    }
    SideboardTimerAuditState {
        status: SideboardTimerStatus::LockedManual,
        ..state
    }
}

/// Scalar mainboard/sideboard counts paired with the immutable registered total.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bo3SwapCounts {
    /// Current mainboard card count.
    pub main: u32,
    /// Current sideboard card count.
    pub side: u32,
    /// Immutable registered Game-1 combined card count (`main + side`).
    pub registered_total: u32,
}

/// Validates that `main >= 60`, `side <= 15`, and `main + side == registered_total`.
pub const fn validate_bo3_pool_counts_pure(
    main: u32,
    side: u32,
    registered_total: u32,
) -> Result<(), Bo3AuditError> {
    if main < BO3_MIN_MAINBOARD_CARDS {
        return Err(Bo3AuditError::MainboardBelowMinimum {
            actual: main,
            min: BO3_MIN_MAINBOARD_CARDS,
        });
    }
    if side > BO3_MAX_SIDEBOARD_CARDS {
        return Err(Bo3AuditError::SideboardAboveMaximum {
            actual: side,
            max: BO3_MAX_SIDEBOARD_CARDS,
        });
    }
    let Some(actual_total) = main.checked_add(side) else {
        return Err(Bo3AuditError::PoolConservationMismatch {
            expected_total: registered_total,
            actual_total: u32::MAX,
        });
    };
    if actual_total != registered_total {
        return Err(Bo3AuditError::PoolConservationMismatch {
            expected_total: registered_total,
            actual_total,
        });
    }
    Ok(())
}

/// Moves `qty` cards from sideboard into mainboard while enforcing conservation and caps.
pub const fn apply_bo3_swap_in_pure(
    counts: Bo3SwapCounts,
    qty: u32,
) -> Result<Bo3SwapCounts, Bo3AuditError> {
    if let Err(err) =
        validate_bo3_pool_counts_pure(counts.main, counts.side, counts.registered_total)
    {
        return Err(err);
    }
    if qty > counts.side {
        return Err(Bo3AuditError::SwapCountExceedsSource {
            requested: qty,
            available: counts.side,
        });
    }
    let Some(next_main) = counts.main.checked_add(qty) else {
        return Err(Bo3AuditError::PoolConservationMismatch {
            expected_total: counts.registered_total,
            actual_total: u32::MAX,
        });
    };
    let next_side = counts.side - qty;
    if let Err(err) = validate_bo3_pool_counts_pure(next_main, next_side, counts.registered_total) {
        return Err(err);
    }
    Ok(Bo3SwapCounts {
        main: next_main,
        side: next_side,
        registered_total: counts.registered_total,
    })
}

/// Moves `qty` cards from mainboard into sideboard while enforcing `>= 60` main and `<= 15` side.
pub const fn apply_bo3_swap_out_pure(
    counts: Bo3SwapCounts,
    qty: u32,
) -> Result<Bo3SwapCounts, Bo3AuditError> {
    if let Err(err) =
        validate_bo3_pool_counts_pure(counts.main, counts.side, counts.registered_total)
    {
        return Err(err);
    }
    if qty > counts.main {
        return Err(Bo3AuditError::SwapCountExceedsSource {
            requested: qty,
            available: counts.main,
        });
    }
    let next_main = counts.main - qty;
    let Some(next_side) = counts.side.checked_add(qty) else {
        return Err(Bo3AuditError::SideboardAboveMaximum {
            actual: u32::MAX,
            max: BO3_MAX_SIDEBOARD_CARDS,
        });
    };
    if let Err(err) = validate_bo3_pool_counts_pure(next_main, next_side, counts.registered_total) {
        return Err(err);
    }
    Ok(Bo3SwapCounts {
        main: next_main,
        side: next_side,
        registered_total: counts.registered_total,
    })
}

/// Executes a symmetric `qty`-for-`qty` swap between mainboard and sideboard.
pub const fn apply_bo3_swap_pair_pure(
    counts: Bo3SwapCounts,
    qty: u32,
) -> Result<Bo3SwapCounts, Bo3AuditError> {
    if let Err(err) =
        validate_bo3_pool_counts_pure(counts.main, counts.side, counts.registered_total)
    {
        return Err(err);
    }
    if qty > counts.main {
        return Err(Bo3AuditError::SwapCountExceedsSource {
            requested: qty,
            available: counts.main,
        });
    }
    if qty > counts.side {
        return Err(Bo3AuditError::SwapCountExceedsSource {
            requested: qty,
            available: counts.side,
        });
    }
    Ok(counts)
}

/// Computes a deterministic 64-bit digest for [`Bo3SwapCounts`] reusing `ef_core::digest::fnv1a_64`.
#[must_use]
pub fn bo3_counts_digest(counts: Bo3SwapCounts) -> u64 {
    let mut buf = [0u8; 12];
    buf[0..4].copy_from_slice(&counts.main.to_le_bytes());
    buf[4..8].copy_from_slice(&counts.side.to_le_bytes());
    buf[8..12].copy_from_slice(&counts.registered_total.to_le_bytes());
    fnv1a_64(&buf)
}

/// Final action verdict for a post-sideboard audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PostSideboardVerdict {
    /// Post-sideboard list satisfies counts and Companion rules.
    Legal,
    /// Post-sideboard list has issues, but timer is still active for manual fixes.
    IllegalNeedsFix,
    /// Timer expired with an illegal list; revert to the registered Game-1 decklist.
    RevertOnTimeout,
}

/// Complete post-sideboard audit snapshot combining timer lock, count conservation,
/// and Companion legality checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostSideboardAuditReport {
    /// Current timer lock status.
    pub timer_status: SideboardTimerStatus,
    /// Whether manual editing is still allowed.
    pub editing_allowed: bool,
    /// Current mainboard card count.
    pub main_count: u32,
    /// Current sideboard card count.
    pub side_count: u32,
    /// Registered Game-1 combined card count.
    pub registered_total: u32,
    /// Whether `main >= min`, `side <= max`, and `main + side == registered_total`.
    pub counts_conserved: bool,
    /// Whether the declared Companion (if any) passes CR 702.139 checks.
    pub companion_legal: bool,
    /// Companion evaluated during this audit, if any.
    pub companion_checked: Option<CompanionKind>,
    /// Overall audit verdict.
    pub verdict: PostSideboardVerdict,
    /// Deterministic 64-bit digest of this audit snapshot.
    pub audit_digest_u64: u64,
}

/// Audits a seat's post-sideboard deck against timer lock, count conservation, and
/// Companion legality using the crate's existing [`check_companion`] evaluator.
#[must_use]
pub fn audit_post_sideboard_deck(
    timer: SideboardTimerAuditState,
    registered: &DeckPool,
    current: &DeckPool,
    catalog: &BTreeMap<String, CardMeta>,
    companion: Option<CompanionKind>,
    config: LegalityConfig,
) -> PostSideboardAuditReport {
    let main_count = current.mainboard_count();
    let side_count = current.sideboard_count();
    let registered_total = registered
        .mainboard_count()
        .saturating_add(registered.sideboard_count());
    let actual_total = main_count.checked_add(side_count);

    let counts_conserved = main_count >= config.min_mainboard_size
        && side_count <= config.max_sideboard_size
        && actual_total == Some(registered_total);

    let companion_legal = match companion {
        Some(kind) => check_companion(kind, current, catalog, config.min_mainboard_size).is_legal,
        None => true,
    };

    let verdict = if counts_conserved && companion_legal {
        PostSideboardVerdict::Legal
    } else if matches!(timer.status, SideboardTimerStatus::AutoLockedTimeout) {
        PostSideboardVerdict::RevertOnTimeout
    } else {
        PostSideboardVerdict::IllegalNeedsFix
    };

    let mut digest_bytes = [0u8; 16];
    digest_bytes[0..4].copy_from_slice(&main_count.to_le_bytes());
    digest_bytes[4..8].copy_from_slice(&side_count.to_le_bytes());
    digest_bytes[8..12].copy_from_slice(&registered_total.to_le_bytes());
    digest_bytes[12] = match timer.status {
        SideboardTimerStatus::Active => 0,
        SideboardTimerStatus::LockedManual => 1,
        SideboardTimerStatus::AutoLockedTimeout => 2,
    };
    digest_bytes[13] = u8::from(counts_conserved);
    digest_bytes[14] = u8::from(companion_legal);
    digest_bytes[15] = match verdict {
        PostSideboardVerdict::Legal => 0,
        PostSideboardVerdict::IllegalNeedsFix => 1,
        PostSideboardVerdict::RevertOnTimeout => 2,
    };

    PostSideboardAuditReport {
        timer_status: timer.status,
        editing_allowed: is_editing_allowed_pure(timer),
        main_count,
        side_count,
        registered_total,
        counts_conserved,
        companion_legal,
        companion_checked: companion,
        verdict,
        audit_digest_u64: fnv1a_64(&digest_bytes),
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_sideboard_timer_capped_monotonic_and_autolocks() {
        let raw_secs: u64 = kani::any();
        let elapsed_a: u64 = kani::any();
        let elapsed_b: u64 = kani::any();

        let t0 = SideboardTimerAuditState::new_clamped(raw_secs);
        assert!(t0.total_ms <= SIDEBOARD_TIMER_MS);
        assert!(t0.remaining_ms <= t0.total_ms);
        assert!(is_editing_allowed_pure(t0));

        let t1 = tick_sideboard_timer_pure(t0, elapsed_a);
        assert!(t1.remaining_ms <= t0.remaining_ms);
        if t1.remaining_ms == 0 {
            assert!(matches!(t1.status, SideboardTimerStatus::AutoLockedTimeout));
            assert!(!is_editing_allowed_pure(t1));
        }

        let locked = manual_lock_timer_pure(t1);
        assert!(!is_editing_allowed_pure(locked));
        let after_lock = tick_sideboard_timer_pure(locked, elapsed_b);
        assert!(after_lock.remaining_ms == locked.remaining_ms);
        assert!(after_lock.status == locked.status);
    }

    #[kani::proof]
    fn kani_bo3_swap_conserves_total_and_bounds() {
        let main: u32 = kani::any();
        let side: u32 = kani::any();
        let total: u32 = kani::any();
        let qty: u32 = kani::any();

        let counts = Bo3SwapCounts {
            main,
            side,
            registered_total: total,
        };

        if let Ok(next_in) = apply_bo3_swap_in_pure(counts, qty) {
            assert!(next_in.main >= BO3_MIN_MAINBOARD_CARDS);
            assert!(next_in.side <= BO3_MAX_SIDEBOARD_CARDS);
            assert!(next_in.main.saturating_add(next_in.side) == next_in.registered_total);
            assert!(next_in.registered_total == counts.registered_total);
        }

        if let Ok(next_out) = apply_bo3_swap_out_pure(counts, qty) {
            assert!(next_out.main >= BO3_MIN_MAINBOARD_CARDS);
            assert!(next_out.side <= BO3_MAX_SIDEBOARD_CARDS);
            assert!(next_out.main.saturating_add(next_out.side) == next_out.registered_total);
            assert!(next_out.registered_total == counts.registered_total);
        }

        if let Ok(next_pair) = apply_bo3_swap_pair_pure(counts, qty) {
            assert!(next_pair.main >= BO3_MIN_MAINBOARD_CARDS);
            assert!(next_pair.side <= BO3_MAX_SIDEBOARD_CARDS);
            assert!(next_pair.main.saturating_add(next_pair.side) == next_pair.registered_total);
            assert!(next_pair.registered_total == counts.registered_total);
        }
    }
}

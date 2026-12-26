//! Formal verification readiness hooks: pure-Rust executable model checks
//! mirroring future bounded slot-index / upload-budget proofs and deterministic
//! async page/fence lifecycle state-machine transitions.

use serde::{Deserialize, Serialize};

use crate::StreamingError;
use crate::budget::{DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME, MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME};

/// Canonical streaming page lifecycle state machine:
/// `Requested -> InFlight -> Resident -> Pinned(fence) -> Evictable -> Free`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageLifecycleState {
    /// Page requested by GPU feedback decoder; waiting for I/O dispatch.
    Requested,
    /// Async page I/O request is in flight.
    InFlight,
    /// Payload uploaded and resident in a physical slot; not yet bound by a GPU fence.
    Resident,
    /// Bound to in-flight GPU work until `until_fence` completes.
    Pinned {
        /// Minimum completed GPU fence value required before eviction is legal.
        until_fence: u64,
    },
    /// Pin fence completed; slot is eligible for LRU eviction.
    Evictable,
    /// Slot released and available for reuse.
    Free,
}

impl PageLifecycleState {
    /// Stable state name used in diagnostics and transition error reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Requested => "Requested",
            Self::InFlight => "InFlight",
            Self::Resident => "Resident",
            Self::Pinned { .. } => "Pinned",
            Self::Evictable => "Evictable",
            Self::Free => "Free",
        }
    }
}

/// Transition events driving [`PageLifecycleState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageLifecycleEvent {
    /// Dispatch an async read for a `Requested` page.
    DispatchIo,
    /// Complete the async read and upload the tile into a physical slot.
    IoComplete,
    /// Pin the resident slot to GPU work completing at `fence`.
    Pin {
        /// GPU fence value protecting the slot.
        fence: u64,
    },
    /// Observe that GPU execution completed through `completed_fence`.
    FenceCompleted {
        /// Monotonic completed GPU fence value.
        completed_fence: u64,
    },
    /// Reclaim an `Evictable` slot back to `Free`.
    Evict,
    /// Re-request a previously `Free` page.
    ReRequest,
}

impl PageLifecycleEvent {
    /// Stable event name used in diagnostics and transition error reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DispatchIo => "DispatchIo",
            Self::IoComplete => "IoComplete",
            Self::Pin { .. } => "Pin",
            Self::FenceCompleted { .. } => "FenceCompleted",
            Self::Evict => "Evict",
            Self::ReRequest => "ReRequest",
        }
    }
}

/// Enforce a single legal transition of the async/fence page lifecycle state machine.
pub fn transition_page_state(
    state: PageLifecycleState,
    event: PageLifecycleEvent,
) -> Result<PageLifecycleState, StreamingError> {
    match (state, event) {
        (PageLifecycleState::Requested, PageLifecycleEvent::DispatchIo) => {
            Ok(PageLifecycleState::InFlight)
        }
        (PageLifecycleState::InFlight, PageLifecycleEvent::IoComplete) => {
            Ok(PageLifecycleState::Resident)
        }
        (PageLifecycleState::Resident, PageLifecycleEvent::Pin { fence }) => {
            Ok(PageLifecycleState::Pinned { until_fence: fence })
        }
        (PageLifecycleState::Pinned { until_fence }, PageLifecycleEvent::Pin { fence }) => {
            // Pin deadlines are strictly monotonic.
            Ok(PageLifecycleState::Pinned {
                until_fence: until_fence.max(fence),
            })
        }
        (
            PageLifecycleState::Pinned { until_fence },
            PageLifecycleEvent::FenceCompleted { completed_fence },
        ) => {
            if completed_fence >= until_fence {
                Ok(PageLifecycleState::Evictable)
            } else {
                Err(StreamingError::InvalidLifecycleTransition {
                    from: state.label().to_owned(),
                    event: event.label().to_owned(),
                    reason: format!(
                        "completed_fence {completed_fence} < pinned until_fence {until_fence}"
                    ),
                })
            }
        }
        (PageLifecycleState::Evictable, PageLifecycleEvent::Pin { fence }) => {
            // Re-referencing an evictable page re-pins it safely.
            Ok(PageLifecycleState::Pinned { until_fence: fence })
        }
        (PageLifecycleState::Evictable, PageLifecycleEvent::Evict) => Ok(PageLifecycleState::Free),
        (PageLifecycleState::Free, PageLifecycleEvent::ReRequest) => {
            Ok(PageLifecycleState::Requested)
        }
        (from, ev) => Err(StreamingError::InvalidLifecycleTransition {
            from: from.label().to_owned(),
            event: ev.label().to_owned(),
            reason: "transition prohibited by page lifecycle state machine".to_owned(),
        }),
    }
}

/// Checked slot-index bounds verification mirroring bounded model-checking proofs.
pub fn check_slot_index_bounds(
    slot_index: u32,
    pool_capacity: u32,
) -> Result<usize, StreamingError> {
    if slot_index >= pool_capacity {
        return Err(StreamingError::SlotOutOfBounds {
            slot_index,
            capacity: pool_capacity,
        });
    }
    usize::try_from(slot_index).map_err(|_err| StreamingError::ArithmeticOverflow {
        context: "slot index exceeds usize".to_owned(),
    })
}

/// Proof witness summarizing upload budget conservation for a single frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetConservationProof {
    /// Configured hard frame upload limit.
    pub limit_bytes: u64,
    /// Exact checked sum of scheduled upload bytes.
    pub scheduled_bytes: u64,
    /// Exact unspent byte headroom (`limit_bytes - scheduled_bytes`).
    pub remaining_bytes: u64,
    /// Number of scheduled uploads verified.
    pub upload_count: usize,
}

/// Verify upload budget conservation using strictly checked arithmetic.
pub fn check_upload_budget_conservation(
    limit_bytes: u64,
    scheduled_bytes: &[u64],
) -> Result<BudgetConservationProof, StreamingError> {
    let mut sum = 0_u64;
    for &bytes in scheduled_bytes {
        sum = sum
            .checked_add(bytes)
            .ok_or_else(|| StreamingError::ArithmeticOverflow {
                context: "fv upload conservation sum".to_owned(),
            })?;
        if sum > limit_bytes {
            return Err(StreamingError::UploadBudgetExceeded {
                requested_bytes: bytes,
                remaining_bytes: limit_bytes.saturating_sub(sum.saturating_sub(bytes)),
                limit_bytes,
            });
        }
    }
    let remaining_bytes = limit_bytes - sum;
    if sum.checked_add(remaining_bytes) != Some(limit_bytes) {
        return Err(StreamingError::InvariantViolation {
            detail: "upload budget complement failed".to_owned(),
        });
    }
    Ok(BudgetConservationProof {
        limit_bytes,
        scheduled_bytes: sum,
        remaining_bytes,
        upload_count: scheduled_bytes.len(),
    })
}

/// Verify that no entry marked `evicted` in `(pinned_until_fence, evicted)` violates fence safety.
pub fn verify_fence_ordering_model(
    completed_fence: u64,
    slots: &[(u64, bool)],
) -> Result<(), StreamingError> {
    for (idx, &(pinned_until_fence, evicted)) in slots.iter().enumerate() {
        if evicted && pinned_until_fence > completed_fence {
            return Err(StreamingError::UseAfterFreeDetected {
                detail: format!(
                    "model slot {idx} evicted at fence {completed_fence} while pinned until {pinned_until_fence}"
                ),
            });
        }
    }
    Ok(())
}

/// Verify a sequence of lifecycle transitions starting from `initial`.
pub fn verify_lifecycle_trace(
    initial: PageLifecycleState,
    events: &[PageLifecycleEvent],
) -> Result<PageLifecycleState, StreamingError> {
    let mut state = initial;
    for &event in events {
        state = transition_page_state(state, event)?;
    }
    Ok(state)
}

/// Consolidated summary of formal verification readiness model checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FvReadinessReport {
    /// Total executable model checks executed.
    pub checks_run: u32,
    /// Number of checks that passed strictly.
    pub checks_passed: u32,
    /// Whether all bounds, conservation, and lifecycle checks succeeded.
    pub all_passed: bool,
}

/// Execute the full suite of pure-Rust formal verification readiness hooks.
#[must_use]
pub fn run_fv_hook_suite() -> FvReadinessReport {
    let mut checks_run = 0_u32;
    let mut checks_passed = 0_u32;

    let mut record = |ok: bool| {
        checks_run += 1;
        if ok {
            checks_passed += 1;
        }
    };

    // 1. Checked slot index bounds (in-bounds succeeds, equal/above capacity fails).
    record(check_slot_index_bounds(0, 8) == Ok(0) && check_slot_index_bounds(8, 8).is_err());

    // 2. Desktop upload budget conservation.
    record(
        check_upload_budget_conservation(
            DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME,
            &[1024 * 1024, 1024 * 1024, 2 * 1024 * 1024],
        )
        .is_ok_and(|p| p.remaining_bytes == 0),
    );

    // 3. Mobile/WebGPU upload budget overflow rejection.
    record(
        check_upload_budget_conservation(
            MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME,
            &[1024 * 1024, 1024 * 1024],
        )
        .is_err(),
    );

    // 4. Canonical full lifecycle trace (`Requested -> InFlight -> Resident -> Pinned -> Evictable -> Free`).
    record(
        verify_lifecycle_trace(
            PageLifecycleState::Requested,
            &[
                PageLifecycleEvent::DispatchIo,
                PageLifecycleEvent::IoComplete,
                PageLifecycleEvent::Pin { fence: 7 },
                PageLifecycleEvent::FenceCompleted { completed_fence: 7 },
                PageLifecycleEvent::Evict,
            ],
        ) == Ok(PageLifecycleState::Free),
    );

    // 5. Premature fence completion and illegal direct eviction must fail closed.
    let premature = transition_page_state(
        PageLifecycleState::Pinned { until_fence: 9 },
        PageLifecycleEvent::FenceCompleted { completed_fence: 8 },
    );
    let skip_evict = transition_page_state(
        PageLifecycleState::Pinned { until_fence: 9 },
        PageLifecycleEvent::Evict,
    );
    record(premature.is_err() && skip_evict.is_err());

    // 6. Fence ordering model rejects evicting any in-flight slot.
    record(
        verify_fence_ordering_model(5, &[(4, true), (5, true), (6, false)]).is_ok()
            && verify_fence_ordering_model(5, &[(6, true)]).is_err(),
    );

    FvReadinessReport {
        checks_run,
        checks_passed,
        all_passed: checks_run == checks_passed,
    }
}

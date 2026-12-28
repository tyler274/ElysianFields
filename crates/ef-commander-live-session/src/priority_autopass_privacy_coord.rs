//! Live 4-seat Commander session priority coordinator integrating smart auto-pass with
//! stack-interrupt hold overrides, Rule-0 decklist privacy gating, starter-deck safety
//! across Ante/extraction transitions, and deterministic `ef-core` FNV-1a digests.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};

/// Canonical 4-player Commander live session seat count.
pub const LIVE_POD_SEAT_COUNT: usize = 4;

/// Per-seat auto-pass policy used by [`LivePriorityCoordinator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveAutoPassMode {
    /// Auto-pass strictly when the seat has zero legal actions and no stack interrupt.
    #[default]
    SmartAutoPassNoLegalMoves,
    /// Yield priority until end of turn, interrupted by any new stack item.
    YieldUntilEndOfTurn,
    /// Hold every priority window explicitly.
    HoldFullControl,
}

/// Reason a seat auto-passed priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivePassReason {
    /// Seat had zero legal actions under smart auto-pass.
    NoLegalActions,
    /// Seat yielded until end of turn with no stack interrupt.
    YieldedUntilEndOfTurn,
}

/// Reason a seat retained interactive priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveHoldReason {
    /// Seat has at least one legal non-pass action available.
    HasLegalActions,
    /// A new stack item interrupted auto-pass / yield.
    StackInterrupt,
    /// Full Control is enabled for this seat.
    HoldFullControl,
}

/// Evaluation input snapshot for one live seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatPrioritySnapshot {
    /// Zero-based seat index (`0..4`).
    pub seat_id: u8,
    /// Active auto-pass policy for this seat.
    pub mode: LiveAutoPassMode,
    /// Count of legal non-pass plays available to this seat.
    pub legal_action_count: u32,
    /// Whether a new stack item triggered an interrupt override for this seat.
    pub stack_interrupt_pending: bool,
}

/// Priority evaluation result for one seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivePriorityOutcome {
    /// Seat automatically passed priority.
    AutoPass {
        /// Seat index.
        seat_id: u8,
        /// Auto-pass reason.
        reason: LivePassReason,
    },
    /// Seat retained full interactive priority.
    HoldPriority {
        /// Seat index.
        seat_id: u8,
        /// Hold reason.
        reason: LiveHoldReason,
    },
}

/// Pure per-seat priority evaluator shared between runtime and formal Kani proofs.
#[must_use]
pub const fn evaluate_live_seat_priority(snapshot: SeatPrioritySnapshot) -> LivePriorityOutcome {
    match snapshot.mode {
        LiveAutoPassMode::HoldFullControl => LivePriorityOutcome::HoldPriority {
            seat_id: snapshot.seat_id,
            reason: LiveHoldReason::HoldFullControl,
        },
        LiveAutoPassMode::SmartAutoPassNoLegalMoves => {
            if snapshot.stack_interrupt_pending {
                LivePriorityOutcome::HoldPriority {
                    seat_id: snapshot.seat_id,
                    reason: LiveHoldReason::StackInterrupt,
                }
            } else if snapshot.legal_action_count > 0 {
                LivePriorityOutcome::HoldPriority {
                    seat_id: snapshot.seat_id,
                    reason: LiveHoldReason::HasLegalActions,
                }
            } else {
                LivePriorityOutcome::AutoPass {
                    seat_id: snapshot.seat_id,
                    reason: LivePassReason::NoLegalActions,
                }
            }
        }
        LiveAutoPassMode::YieldUntilEndOfTurn => {
            if snapshot.stack_interrupt_pending {
                LivePriorityOutcome::HoldPriority {
                    seat_id: snapshot.seat_id,
                    reason: LiveHoldReason::StackInterrupt,
                }
            } else {
                LivePriorityOutcome::AutoPass {
                    seat_id: snapshot.seat_id,
                    reason: LivePassReason::YieldedUntilEndOfTurn,
                }
            }
        }
    }
}

/// Final outcome of resolving a 4-seat APNAP priority cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivePriorityCycleReport {
    /// Ordered per-seat evaluations in APNAP order starting from `start_seat`.
    pub decisions: Vec<LivePriorityOutcome>,
    /// Seat holding priority, or `None` if every seat auto-passed.
    pub waiting_seat: Option<u8>,
    /// Hold reason for `waiting_seat`, if any.
    pub hold_reason: Option<LiveHoldReason>,
    /// Current stack revision counter.
    pub stack_revision: u64,
    /// Deterministic 16-hex-char FNV-1a 64-bit digest via `ef_core::digest`.
    pub digest_hex: String,
}

/// 4-seat live Commander priority and auto-pass coordinator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivePriorityCoordinator {
    /// Per-seat auto-pass mode.
    pub modes: [LiveAutoPassMode; LIVE_POD_SEAT_COUNT],
    /// Pending stack-interrupt flags per seat (cleared on consumption).
    pub pending_interrupts: [bool; LIVE_POD_SEAT_COUNT],
    /// Monotonic stack revision incremented on every new stack push.
    pub stack_revision: u64,
}

impl Default for LivePriorityCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl LivePriorityCoordinator {
    /// Initializes all 4 seats to `SmartAutoPassNoLegalMoves`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            modes: [LiveAutoPassMode::SmartAutoPassNoLegalMoves; LIVE_POD_SEAT_COUNT],
            pending_interrupts: [false; LIVE_POD_SEAT_COUNT],
            stack_revision: 0,
        }
    }

    /// Updates one seat's auto-pass mode (`seat_id` in `0..4`).
    pub fn set_mode(&mut self, seat_id: u8, mode: LiveAutoPassMode) -> bool {
        let idx = usize::from(seat_id);
        if idx >= LIVE_POD_SEAT_COUNT {
            return false;
        }
        self.modes[idx] = mode;
        true
    }

    /// Records a new stack push by `actor_seat`, waking all other seats for response review.
    pub fn notify_stack_push(&mut self, actor_seat: u8) -> u64 {
        self.stack_revision = self.stack_revision.saturating_add(1);
        for idx in 0..LIVE_POD_SEAT_COUNT {
            if idx != usize::from(actor_seat) {
                self.pending_interrupts[idx] = true;
            }
        }
        self.stack_revision
    }

    /// Clears `YieldUntilEndOfTurn` and pending stack interrupts on turn start.
    pub fn begin_new_turn(&mut self) {
        for idx in 0..LIVE_POD_SEAT_COUNT {
            if self.modes[idx] == LiveAutoPassMode::YieldUntilEndOfTurn {
                self.modes[idx] = LiveAutoPassMode::SmartAutoPassNoLegalMoves;
            }
            self.pending_interrupts[idx] = false;
        }
    }

    /// Evaluates priority across all 4 seats in clockwise APNAP order starting at `start_seat`.
    pub fn resolve_apnap_priority_pass(
        &mut self,
        start_seat: u8,
        legal_action_counts: [u32; LIVE_POD_SEAT_COUNT],
    ) -> LivePriorityCycleReport {
        let start = usize::from(start_seat) % LIVE_POD_SEAT_COUNT;
        let mut decisions = Vec::with_capacity(LIVE_POD_SEAT_COUNT);
        let mut waiting_seat = None;
        let mut hold_reason = None;

        for offset in 0..LIVE_POD_SEAT_COUNT {
            let idx = (start + offset) % LIVE_POD_SEAT_COUNT;
            let interrupted = self.pending_interrupts[idx];
            let outcome = evaluate_live_seat_priority(SeatPrioritySnapshot {
                seat_id: idx as u8,
                mode: self.modes[idx],
                legal_action_count: legal_action_counts[idx],
                stack_interrupt_pending: interrupted,
            });
            self.pending_interrupts[idx] = false;
            if interrupted && self.modes[idx] == LiveAutoPassMode::YieldUntilEndOfTurn {
                self.modes[idx] = LiveAutoPassMode::SmartAutoPassNoLegalMoves;
            }
            decisions.push(outcome);
            if let LivePriorityOutcome::HoldPriority { seat_id, reason } = outcome {
                waiting_seat = Some(seat_id);
                hold_reason = Some(reason);
                break;
            }
        }

        let mut report = LivePriorityCycleReport {
            decisions,
            waiting_seat,
            hold_reason,
            stack_revision: self.stack_revision,
            digest_hex: String::new(),
        };
        let encoded = serde_json::to_vec(&report).unwrap_or_default();
        report.digest_hex = format!("{:016x}", fnv1a_64(&encoded));
        report
    }
}

/// Pure Rule-0 decklist inspection authorization check shared with formal Kani harnesses.
#[must_use]
pub const fn can_inspect_live_decklist(
    is_owner: bool,
    is_host_validator: bool,
    decklists_visible: bool,
) -> bool {
    is_owner || is_host_validator || decklists_visible
}

/// Viewer-safe decklist projection emitted by [`project_live_decklist_view`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveDecklistProjection {
    /// Owning seat identifier.
    pub target_seat: u8,
    /// `true` when hidden decklist card names are withheld.
    pub decklist_redacted: bool,
    /// Total active card count (always visible for table validation fairness).
    pub total_card_count: usize,
    /// Host validation legality result (always visible).
    pub is_validated_legal: bool,
    /// Full card names (`None` whenever unauthorized and `decklists_visible == false`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_card_names: Option<Vec<String>>,
}

/// Projects a seat's decklist for `viewer_seat` (or `None` for spectator).
#[must_use]
pub fn project_live_decklist_view(
    target_seat: u8,
    viewer_seat: Option<u8>,
    is_host_validator: bool,
    decklists_visible: bool,
    is_validated_legal: bool,
    card_names: &[String],
) -> LiveDecklistProjection {
    let is_owner = viewer_seat == Some(target_seat);
    let allowed = can_inspect_live_decklist(is_owner, is_host_validator, decklists_visible);
    if allowed {
        LiveDecklistProjection {
            target_seat,
            decklist_redacted: false,
            total_card_count: card_names.len(),
            is_validated_legal,
            visible_card_names: Some(card_names.to_vec()),
        }
    } else {
        LiveDecklistProjection {
            target_seat,
            decklist_redacted: true,
            total_card_count: card_names.len(),
            is_validated_legal,
            visible_card_names: None,
        }
    }
}

/// Carryover safety snapshot verified across Ante and extraction transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSafetyTransitionState {
    /// Unloseable starter deck count (strictly immutable).
    pub starter_decks_intact: u32,
    /// Permanently learned gem design count (strictly non-decreasing).
    pub permanent_designs_count: u32,
    /// Safe banked shards.
    pub banked_shards: u32,
    /// At-risk pending raid shards.
    pub pending_raid_shards: u32,
}

/// Settles an extraction/Ante transition while unconditionally protecting starter decks
/// and permanent learned gem designs.
#[must_use]
pub const fn settle_live_extraction_transition(
    state: LiveSafetyTransitionState,
    extraction_failed: bool,
) -> LiveSafetyTransitionState {
    let banked_shards = if extraction_failed {
        state.banked_shards
    } else {
        state
            .banked_shards
            .saturating_add(state.pending_raid_shards)
    };
    LiveSafetyTransitionState {
        starter_decks_intact: state.starter_decks_intact,
        permanent_designs_count: state.permanent_designs_count,
        banked_shards,
        pending_raid_shards: 0,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that `SmartAutoPassNoLegalMoves` skips strictly when zero legal actions
    /// exist and no stack interrupt is pending, and that any stack interrupt halts priority.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_auto_pass_skips_only_zero_action_non_interrupting_seats() {
        let seat_id: u8 = kani::any();
        let legal_action_count: u32 = kani::any();
        let stack_interrupt_pending: bool = kani::any();

        let outcome = evaluate_live_seat_priority(SeatPrioritySnapshot {
            seat_id: seat_id & 3,
            mode: LiveAutoPassMode::SmartAutoPassNoLegalMoves,
            legal_action_count,
            stack_interrupt_pending,
        });

        if legal_action_count == 0 && !stack_interrupt_pending {
            assert!(matches!(outcome, LivePriorityOutcome::AutoPass { .. }));
        } else {
            assert!(matches!(outcome, LivePriorityOutcome::HoldPriority { .. }));
        }
    }

    /// Proves that a non-host, non-owner viewer cannot inspect hidden decklists when
    /// `decklists_visible == false`.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_non_host_cannot_inspect_hidden_decklist() {
        let viewer_seat: u8 = kani::any();
        let target_seat: u8 = kani::any();
        let is_host_validator: bool = kani::any();
        let decklists_visible: bool = kani::any();

        let is_owner = viewer_seat == target_seat;
        let allowed = can_inspect_live_decklist(is_owner, is_host_validator, decklists_visible);

        if !is_owner && !is_host_validator && !decklists_visible {
            assert!(!allowed);
        }
    }
}

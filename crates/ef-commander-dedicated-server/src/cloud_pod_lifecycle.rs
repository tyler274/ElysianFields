#![forbid(unsafe_code)]
//! Cloud Run graceful `SIGTERM` drain state machine, deterministic pod handoff
//! digest (reusing `ef_core::digest`), bounded reconnect grace windows, and
//! deterministic idle pod eviction.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `wasm32`-clean, and zero-Bevy.

use std::collections::BTreeMap;

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Hard upper bound on concurrent pod slots tracked per Cloud Run instance.
pub const MAX_POD_SLOTS: usize = 32;
/// Standard Commander pod seat count.
pub const POD_SEAT_COUNT: u8 = 4;
/// Default reconnect grace window in integer ticks.
pub const DEFAULT_RECONNECT_GRACE_TICKS: u64 = 60;
/// Default idle eviction threshold in integer ticks.
pub const DEFAULT_IDLE_EVICT_TICKS: u64 = 300;
/// Default maximum graceful drain duration in integer ticks.
pub const DEFAULT_DRAIN_DEADLINE_TICKS: u64 = 30;

/// Lifecycle phase for a Cloud Run dedicated Commander pod host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodLifecyclePhase {
    /// Normal operation accepting new pod admissions.
    Active,
    /// Graceful `SIGTERM` drain in progress; new admissions are strictly rejected.
    Draining,
    /// Drain completed; deterministic handoff manifest ready for replacement instance.
    HandoffReady,
    /// Pod host has shut down cleanly.
    Terminated,
}

/// Errors emitted by [`CloudPodLifecycleManager`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PodLifecycleError {
    /// Lifecycle configuration contained invalid zero or oversized limits.
    #[error("invalid cloud pod lifecycle config: {reason}")]
    InvalidConfig {
        /// Pure-ASCII reason describing the invalid field.
        reason: &'static str,
    },
    /// Attempted pod admission while the host is draining, handing off, or terminated.
    #[error("pod admission rejected in lifecycle phase {phase:?}")]
    AdmissionRejectedDraining {
        /// Current non-accepting lifecycle phase.
        phase: PodLifecyclePhase,
    },
    /// Active pod count reached `max_pod_slots`.
    #[error("pod slot capacity exceeded ({active}/{max_slots})")]
    PodCapacityExceeded {
        /// Current occupied pod slot count.
        active: usize,
        /// Configured slot ceiling.
        max_slots: usize,
    },
    /// Attempted to register a pod ID that already exists.
    #[error("duplicate pod id {pod_id}")]
    DuplicatePodId {
        /// Colliding pod identifier.
        pod_id: u64,
    },
    /// Referenced pod ID is not registered.
    #[error("unknown pod id {pod_id}")]
    UnknownPodId {
        /// Missing pod identifier.
        pod_id: u64,
    },
    /// Seat index fell outside `0..4`.
    #[error("invalid pod seat {seat}; expected 0..{POD_SEAT_COUNT}")]
    InvalidSeat {
        /// Invalid seat index.
        seat: u8,
    },
    /// Tick moved backward relative to the manager clock.
    #[error("non-monotonic lifecycle tick: prev={prev_tick}, got={got_tick}")]
    NonMonotonicTick {
        /// Previous observed tick.
        prev_tick: u64,
        /// Incoming regressive tick.
        got_tick: u64,
    },
    /// Requested lifecycle phase transition violates forward-only ordering.
    #[error("invalid lifecycle phase transition: {from:?} -> {to:?}")]
    InvalidPhaseTransition {
        /// Source lifecycle phase.
        from: PodLifecyclePhase,
        /// Rejected destination phase.
        to: PodLifecyclePhase,
    },
    /// Seat tried to reconnect when it was not marked disconnected.
    #[error("seat {seat} on pod {pod_id} is not disconnected")]
    SeatNotDisconnected {
        /// Target pod identifier.
        pod_id: u64,
        /// Target seat index.
        seat: u8,
    },
    /// Seat reconnect arrived after the bounded grace window expired.
    #[error(
        "reconnect grace expired for pod {pod_id} seat {seat}: expired_at={expired_at_tick}, now={now_tick}"
    )]
    ReconnectGraceExpired {
        /// Target pod identifier.
        pod_id: u64,
        /// Target seat index.
        seat: u8,
        /// Last allowed tick inclusive.
        expired_at_tick: u64,
        /// Current tick when reconnect arrived.
        now_tick: u64,
    },
}

/// Configuration for [`CloudPodLifecycleManager`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudPodLifecycleConfig {
    /// Maximum concurrent pods (`1..=MAX_POD_SLOTS`).
    pub max_pod_slots: usize,
    /// Grace ticks a disconnected seat has to reconnect before expiring.
    pub reconnect_grace_ticks: u64,
    /// Idle ticks with zero connected seats before a pod becomes evictable.
    pub idle_evict_ticks: u64,
    /// Maximum drain ticks before forcing `Draining -> HandoffReady`.
    pub drain_deadline_ticks: u64,
}

impl Default for CloudPodLifecycleConfig {
    fn default() -> Self {
        Self {
            max_pod_slots: MAX_POD_SLOTS,
            reconnect_grace_ticks: DEFAULT_RECONNECT_GRACE_TICKS,
            idle_evict_ticks: DEFAULT_IDLE_EVICT_TICKS,
            drain_deadline_ticks: DEFAULT_DRAIN_DEADLINE_TICKS,
        }
    }
}

impl CloudPodLifecycleConfig {
    /// Validates all lifecycle bounds fail-closed.
    pub fn validate(&self) -> Result<(), PodLifecycleError> {
        if self.max_pod_slots == 0 || self.max_pod_slots > MAX_POD_SLOTS {
            return Err(PodLifecycleError::InvalidConfig {
                reason: "max_pod_slots must be in 1..=MAX_POD_SLOTS",
            });
        }
        if self.reconnect_grace_ticks == 0 {
            return Err(PodLifecycleError::InvalidConfig {
                reason: "reconnect_grace_ticks must be >= 1",
            });
        }
        if self.idle_evict_ticks == 0 {
            return Err(PodLifecycleError::InvalidConfig {
                reason: "idle_evict_ticks must be >= 1",
            });
        }
        if self.drain_deadline_ticks == 0 {
            return Err(PodLifecycleError::InvalidConfig {
                reason: "drain_deadline_ticks must be >= 1",
            });
        }
        Ok(())
    }
}

/// Tracked state of one hosted Commander pod slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedPodSlot {
    /// Unique pod identifier.
    pub pod_id: u64,
    /// Monotonic authoritative state sequence number.
    pub state_seq: u64,
    /// 4-bit mask of currently connected seats.
    pub connected_seats_mask: u8,
    /// 4-bit mask of disconnected seats currently inside reconnect grace.
    pub disconnected_seats_mask: u8,
    /// Per-seat disconnect tick (`Some(tick)` iff disconnected).
    pub disconnect_ticks: [Option<u64>; POD_SEAT_COUNT as usize],
    /// Last tick with connected activity or creation.
    pub last_activity_tick: u64,
}

/// Compact deterministic entry exported inside [`PodHandoffManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodHandoffEntry {
    /// Unique pod identifier.
    pub pod_id: u64,
    /// Latest authoritative state sequence number.
    pub state_seq: u64,
    /// 4-bit connected seat mask.
    pub connected_seats_mask: u8,
    /// 4-bit disconnected seat mask.
    pub disconnected_seats_mask: u8,
    /// Last tick of activity.
    pub last_activity_tick: u64,
}

/// Deterministic handoff manifest produced during graceful Cloud Run shutdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodHandoffManifest {
    /// Host lifecycle phase when the manifest was captured.
    pub phase: PodLifecyclePhase,
    /// Tick at which the manifest was captured.
    pub captured_at_tick: u64,
    /// Active pod entries ordered canonically by ascending `pod_id`.
    pub pods: Vec<PodHandoffEntry>,
    /// Canonical 16-char lowercase hex FNV-1a 64-bit digest over manifest contents.
    pub handoff_digest_hex: String,
}

/// Pure admission predicate shared between runtime logic and Kani proofs.
///
/// Permits new pod admission strictly when `phase == Active`, `active_pods < max_slots`,
/// and `max_slots <= MAX_POD_SLOTS`.
#[must_use]
pub const fn can_admit_pod(phase: PodLifecyclePhase, active_pods: usize, max_slots: usize) -> bool {
    matches!(phase, PodLifecyclePhase::Active)
        && max_slots > 0
        && max_slots <= MAX_POD_SLOTS
        && active_pods < max_slots
}

/// Pure forward-only phase transition validator shared between runtime and Kani proofs.
#[must_use]
pub const fn is_valid_phase_transition(from: PodLifecyclePhase, to: PodLifecyclePhase) -> bool {
    matches!(
        (from, to),
        (PodLifecyclePhase::Active, PodLifecyclePhase::Draining)
            | (PodLifecyclePhase::Draining, PodLifecyclePhase::HandoffReady)
            | (PodLifecyclePhase::Draining, PodLifecyclePhase::Terminated)
            | (
                PodLifecyclePhase::HandoffReady,
                PodLifecyclePhase::Terminated
            )
    )
}

/// Pure reconnect grace window check (inclusive upper bound, overflow-safe).
#[must_use]
pub const fn is_within_reconnect_grace(
    disconnect_tick: u64,
    grace_ticks: u64,
    now_tick: u64,
) -> bool {
    now_tick >= disconnect_tick && now_tick.saturating_sub(disconnect_tick) <= grace_ticks
}

/// Pure idle eviction eligibility check (requires zero connected seats).
#[must_use]
pub const fn is_pod_idle_evictable(
    last_activity_tick: u64,
    idle_evict_ticks: u64,
    now_tick: u64,
    connected_seats_mask: u8,
) -> bool {
    connected_seats_mask == 0
        && now_tick >= last_activity_tick
        && now_tick.saturating_sub(last_activity_tick) >= idle_evict_ticks
}

fn compute_handoff_digest_hex(
    phase: PodLifecyclePhase,
    captured_at_tick: u64,
    pods: &[PodHandoffEntry],
) -> String {
    let phase_tag: u8 = match phase {
        PodLifecyclePhase::Active => 0,
        PodLifecyclePhase::Draining => 1,
        PodLifecyclePhase::HandoffReady => 2,
        PodLifecyclePhase::Terminated => 3,
    };
    let mut h = FNV1A_OFFSET_BASIS_64;
    h = fnv1a_64_update(h, b"EF-CLOUD-POD-HANDOFF-V1\0");
    h = fnv1a_64_update(h, &[phase_tag]);
    h = fnv1a_64_update(h, &captured_at_tick.to_le_bytes());
    h = fnv1a_64_update(h, &(pods.len() as u64).to_le_bytes());
    for pod in pods {
        h = fnv1a_64_update(h, &pod.pod_id.to_le_bytes());
        h = fnv1a_64_update(h, &pod.state_seq.to_le_bytes());
        h = fnv1a_64_update(h, &[pod.connected_seats_mask, pod.disconnected_seats_mask]);
        h = fnv1a_64_update(h, &pod.last_activity_tick.to_le_bytes());
    }
    format!("{h:016x}")
}

/// Deterministic Cloud Run pod lifecycle and graceful drain controller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudPodLifecycleManager {
    config: CloudPodLifecycleConfig,
    phase: PodLifecyclePhase,
    now_tick: u64,
    drain_started_tick: Option<u64>,
    pods: BTreeMap<u64, ManagedPodSlot>,
}

impl CloudPodLifecycleManager {
    /// Creates a new lifecycle manager in [`PodLifecyclePhase::Active`].
    pub fn new(config: CloudPodLifecycleConfig) -> Result<Self, PodLifecycleError> {
        config.validate()?;
        Ok(Self {
            config,
            phase: PodLifecyclePhase::Active,
            now_tick: 0,
            drain_started_tick: None,
            pods: BTreeMap::new(),
        })
    }

    /// Returns the active lifecycle phase.
    #[must_use]
    pub const fn phase(&self) -> PodLifecyclePhase {
        self.phase
    }

    /// Returns the number of currently tracked pod slots.
    #[must_use]
    pub fn pod_count(&self) -> usize {
        self.pods.len()
    }

    /// Returns the active manager configuration.
    #[must_use]
    pub const fn config(&self) -> &CloudPodLifecycleConfig {
        &self.config
    }

    fn advance_clock(&mut self, tick: u64) -> Result<(), PodLifecycleError> {
        if tick < self.now_tick {
            return Err(PodLifecycleError::NonMonotonicTick {
                prev_tick: self.now_tick,
                got_tick: tick,
            });
        }
        self.now_tick = tick;
        Ok(())
    }

    /// Admits a new Commander pod with `connected_seats_mask` restricted to `0..4`.
    pub fn admit_pod(
        &mut self,
        pod_id: u64,
        connected_seats_mask: u8,
        now_tick: u64,
    ) -> Result<(), PodLifecycleError> {
        self.advance_clock(now_tick)?;
        if !matches!(self.phase, PodLifecyclePhase::Active) {
            return Err(PodLifecycleError::AdmissionRejectedDraining { phase: self.phase });
        }
        if self.pods.contains_key(&pod_id) {
            return Err(PodLifecycleError::DuplicatePodId { pod_id });
        }
        if !can_admit_pod(self.phase, self.pods.len(), self.config.max_pod_slots) {
            return Err(PodLifecycleError::PodCapacityExceeded {
                active: self.pods.len(),
                max_slots: self.config.max_pod_slots,
            });
        }
        let slot = ManagedPodSlot {
            pod_id,
            state_seq: 0,
            connected_seats_mask: connected_seats_mask & 0x0F,
            disconnected_seats_mask: 0,
            disconnect_ticks: [None; POD_SEAT_COUNT as usize],
            last_activity_tick: now_tick,
        };
        let _prev = self.pods.insert(pod_id, slot);
        Ok(())
    }

    /// Marks `seat` on `pod_id` as disconnected and starts its reconnect grace timer.
    pub fn mark_seat_disconnected(
        &mut self,
        pod_id: u64,
        seat: u8,
        now_tick: u64,
    ) -> Result<(), PodLifecycleError> {
        if seat >= POD_SEAT_COUNT {
            return Err(PodLifecycleError::InvalidSeat { seat });
        }
        self.advance_clock(now_tick)?;
        let Some(slot) = self.pods.get_mut(&pod_id) else {
            return Err(PodLifecycleError::UnknownPodId { pod_id });
        };
        let bit = 1u8 << seat;
        slot.connected_seats_mask &= !bit;
        slot.disconnected_seats_mask |= bit;
        slot.disconnect_ticks[seat as usize] = Some(now_tick);
        Ok(())
    }

    /// Attempts to reconnect `seat` to `pod_id`, failing closed if outside the grace window.
    pub fn try_reconnect_seat(
        &mut self,
        pod_id: u64,
        seat: u8,
        now_tick: u64,
    ) -> Result<(), PodLifecycleError> {
        if seat >= POD_SEAT_COUNT {
            return Err(PodLifecycleError::InvalidSeat { seat });
        }
        self.advance_clock(now_tick)?;
        let grace = self.config.reconnect_grace_ticks;
        let Some(slot) = self.pods.get_mut(&pod_id) else {
            return Err(PodLifecycleError::UnknownPodId { pod_id });
        };
        let Some(disconnect_tick) = slot.disconnect_ticks[seat as usize] else {
            return Err(PodLifecycleError::SeatNotDisconnected { pod_id, seat });
        };
        if !is_within_reconnect_grace(disconnect_tick, grace, now_tick) {
            return Err(PodLifecycleError::ReconnectGraceExpired {
                pod_id,
                seat,
                expired_at_tick: disconnect_tick.saturating_add(grace),
                now_tick,
            });
        }
        let bit = 1u8 << seat;
        slot.disconnected_seats_mask &= !bit;
        slot.connected_seats_mask |= bit;
        slot.disconnect_ticks[seat as usize] = None;
        slot.last_activity_tick = now_tick;
        slot.state_seq = slot.state_seq.saturating_add(1);
        Ok(())
    }

    /// Records active progress on `pod_id`, updating `last_activity_tick` and `state_seq`.
    pub fn touch_pod_activity(
        &mut self,
        pod_id: u64,
        now_tick: u64,
        state_seq: u64,
    ) -> Result<(), PodLifecycleError> {
        self.advance_clock(now_tick)?;
        let Some(slot) = self.pods.get_mut(&pod_id) else {
            return Err(PodLifecycleError::UnknownPodId { pod_id });
        };
        slot.last_activity_tick = now_tick;
        if state_seq > slot.state_seq {
            slot.state_seq = state_seq;
        }
        Ok(())
    }

    /// Evicts idle pods with zero connected seats in deterministic order:
    /// oldest `last_activity_tick` first, tie-broken by lowest `pod_id`.
    pub fn evict_idle_pods(&mut self, now_tick: u64) -> Result<Vec<u64>, PodLifecycleError> {
        self.advance_clock(now_tick)?;
        let idle_ticks = self.config.idle_evict_ticks;
        let mut candidates: Vec<(u64, u64)> = self
            .pods
            .values()
            .filter(|slot| {
                is_pod_idle_evictable(
                    slot.last_activity_tick,
                    idle_ticks,
                    now_tick,
                    slot.connected_seats_mask,
                )
            })
            .map(|slot| (slot.last_activity_tick, slot.pod_id))
            .collect();
        candidates.sort_unstable();

        let evicted: Vec<u64> = candidates.into_iter().map(|(_, id)| id).collect();
        for id in &evicted {
            let _removed = self.pods.remove(id);
        }
        Ok(evicted)
    }

    /// Begins graceful `SIGTERM` drain (`Active -> Draining`), rejecting future admissions.
    pub fn begin_sigterm_drain(&mut self, now_tick: u64) -> Result<(), PodLifecycleError> {
        self.advance_clock(now_tick)?;
        if !is_valid_phase_transition(self.phase, PodLifecyclePhase::Draining) {
            return Err(PodLifecycleError::InvalidPhaseTransition {
                from: self.phase,
                to: PodLifecyclePhase::Draining,
            });
        }
        self.phase = PodLifecyclePhase::Draining;
        self.drain_started_tick = Some(now_tick);
        Ok(())
    }

    /// Advances graceful drain to [`PodLifecyclePhase::HandoffReady`] once either all
    /// pods have zero connected seats or the drain deadline has elapsed.
    pub fn advance_drain(&mut self, now_tick: u64) -> Result<PodLifecyclePhase, PodLifecycleError> {
        self.advance_clock(now_tick)?;
        if self.phase != PodLifecyclePhase::Draining {
            return Ok(self.phase);
        }
        let all_empty = self
            .pods
            .values()
            .all(|slot| slot.connected_seats_mask == 0);
        let deadline_reached = self.drain_started_tick.is_some_and(|start| {
            now_tick.saturating_sub(start) >= self.config.drain_deadline_ticks
        });
        if all_empty || deadline_reached {
            self.phase = PodLifecyclePhase::HandoffReady;
        }
        Ok(self.phase)
    }

    /// Transitions to [`PodLifecyclePhase::Terminated`] from `Draining` or `HandoffReady`.
    pub fn mark_terminated(&mut self, now_tick: u64) -> Result<(), PodLifecycleError> {
        self.advance_clock(now_tick)?;
        if !is_valid_phase_transition(self.phase, PodLifecyclePhase::Terminated) {
            return Err(PodLifecycleError::InvalidPhaseTransition {
                from: self.phase,
                to: PodLifecyclePhase::Terminated,
            });
        }
        self.phase = PodLifecyclePhase::Terminated;
        Ok(())
    }

    /// Builds a deterministic handoff manifest sorted by ascending `pod_id`.
    #[must_use]
    pub fn build_handoff_manifest(&self) -> PodHandoffManifest {
        let pods: Vec<PodHandoffEntry> = self
            .pods
            .values()
            .map(|slot| PodHandoffEntry {
                pod_id: slot.pod_id,
                state_seq: slot.state_seq,
                connected_seats_mask: slot.connected_seats_mask,
                disconnected_seats_mask: slot.disconnected_seats_mask,
                last_activity_tick: slot.last_activity_tick,
            })
            .collect();
        let handoff_digest_hex = compute_handoff_digest_hex(self.phase, self.now_tick, &pods);
        PodHandoffManifest {
            phase: self.phase,
            captured_at_tick: self.now_tick,
            pods,
            handoff_digest_hex,
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that non-Active lifecycle phases always reject new admissions and
    /// phase transitions strictly advance forward without looping back to Active.
    /// Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_drain_blocks_admission_and_transitions_forward() {
        let from_idx: u8 = kani::any();
        let to_idx: u8 = kani::any();
        let active_pods: usize = kani::any();
        let max_slots: usize = kani::any();

        let from = match from_idx % 4 {
            0 => PodLifecyclePhase::Active,
            1 => PodLifecyclePhase::Draining,
            2 => PodLifecyclePhase::HandoffReady,
            _ => PodLifecyclePhase::Terminated,
        };
        let to = match to_idx % 4 {
            0 => PodLifecyclePhase::Active,
            1 => PodLifecyclePhase::Draining,
            2 => PodLifecyclePhase::HandoffReady,
            _ => PodLifecyclePhase::Terminated,
        };

        let admitted = can_admit_pod(from, active_pods, max_slots);
        if !matches!(from, PodLifecyclePhase::Active) {
            assert!(!admitted);
        }
        if admitted {
            assert!(max_slots > 0 && max_slots <= MAX_POD_SLOTS);
            assert!(active_pods < max_slots);
        }

        if is_valid_phase_transition(from, to) {
            assert!(to != PodLifecyclePhase::Active);
            assert!(from != PodLifecyclePhase::Terminated);
            assert!(from != to);
        }
    }

    /// Proves reconnect grace window bounds and idle eviction safety (never evicts
    /// a pod that still has any connected seat). Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_reconnect_grace_and_idle_eviction_exact() {
        let disconnect_tick: u64 = kani::any();
        let grace_ticks: u64 = kani::any();
        let now_tick: u64 = kani::any();
        let last_activity_tick: u64 = kani::any();
        let idle_evict_ticks: u64 = kani::any();
        let connected_mask: u8 = kani::any();

        let in_grace = is_within_reconnect_grace(disconnect_tick, grace_ticks, now_tick);
        if in_grace {
            assert!(now_tick >= disconnect_tick);
            assert!(now_tick.saturating_sub(disconnect_tick) <= grace_ticks);
        }

        let evictable = is_pod_idle_evictable(
            last_activity_tick,
            idle_evict_ticks,
            now_tick,
            connected_mask,
        );
        if connected_mask != 0 {
            assert!(!evictable);
        }
        if evictable {
            assert!(connected_mask == 0);
            assert!(now_tick >= last_activity_tick);
            assert!(now_tick.saturating_sub(last_activity_tick) >= idle_evict_ticks);
        }
    }
}

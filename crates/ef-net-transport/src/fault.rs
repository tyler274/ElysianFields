//! Deterministic SplitMix64 fault injector and per-seat reliable reorder receiver.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::codec::{FramedPacket, TransportError, decode_frame};

/// Deterministic SplitMix64 PRNG (portable across native and `wasm32-unknown-unknown`).
///
/// Wraps [`ef_core::prng::SplitMix64`] while preserving crate-specific helper methods
/// and transparent `serde` JSON layout (`{"state": ...}`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SplitMix64(ef_core::prng::SplitMix64);

impl SplitMix64 {
    /// Initializes the generator from a 64-bit seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self(ef_core::prng::SplitMix64::new(seed))
    }

    /// Emits the next deterministic 64-bit pseudorandom word.
    pub fn next_u64(&mut self) -> u64 {
        self.0.next_u64()
    }

    /// Returns a deterministic value in `0..10_000` (basis points).
    pub fn next_bps(&mut self) -> u16 {
        u16::try_from(self.next_u64() % 10_000).unwrap_or(0)
    }

    /// Returns a deterministic value in `0..upper` (`0` if `upper == 0`).
    pub fn next_usize(&mut self, upper: usize) -> usize {
        if upper == 0 {
            return 0;
        }
        let u = u64::try_from(upper).unwrap_or(u64::MAX);
        usize::try_from(self.next_u64() % u).unwrap_or(0)
    }
}

/// Fault-injection profile expressed in basis points (`0..=10_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaultConfig {
    /// Probability (in bps) of dropping an injected frame.
    pub drop_bps: u16,
    /// Probability (in bps) of delaying a frame so later frames overtake it.
    pub reorder_bps: u16,
    /// Probability (in bps) of duplicating a surviving frame onto the wire.
    pub duplicate_bps: u16,
    /// Maximum number of delayed frames held before flushing in shuffled order.
    pub max_reorder_window: usize,
}

impl FaultConfig {
    /// Lossless, ordered, duplicate-free transport profile.
    #[must_use]
    pub const fn clean() -> Self {
        Self {
            drop_bps: 0,
            reorder_bps: 0,
            duplicate_bps: 0,
            max_reorder_window: 0,
        }
    }

    /// Moderate chaos profile (15% drop, 25% reorder, 20% duplicate).
    #[must_use]
    pub const fn moderate() -> Self {
        Self {
            drop_bps: 1_500,
            reorder_bps: 2_500,
            duplicate_bps: 2_000,
            max_reorder_window: 4,
        }
    }

    /// Harsh chaos profile (25% drop, 35% reorder, 25% duplicate).
    #[must_use]
    pub const fn harsh() -> Self {
        Self {
            drop_bps: 2_500,
            reorder_bps: 3_500,
            duplicate_bps: 2_500,
            max_reorder_window: 5,
        }
    }
}

impl Default for FaultConfig {
    fn default() -> Self {
        Self::moderate()
    }
}

/// Cumulative counters recorded by a [`FaultInjector`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaultStats {
    /// Total wire frames submitted to the injector.
    pub injected_total: u64,
    /// Frames delivered immediately without delay.
    pub delivered_immediate: u64,
    /// Frames dropped before reaching the receiver.
    pub dropped: u64,
    /// Extra duplicate copies emitted onto the wire.
    pub duplicated: u64,
    /// Frames delayed/reordered behind subsequent frames.
    pub reordered: u64,
    /// Delayed frames released during final queue flush.
    pub flushed_tail: u64,
}

/// Deterministic fault-injecting wire queue operating on encoded frame bytes.
#[derive(Debug, Clone)]
pub struct FaultInjector {
    rng: SplitMix64,
    config: FaultConfig,
    delayed: VecDeque<Vec<u8>>,
    stats: FaultStats,
}

impl FaultInjector {
    /// Creates a new fault injector seeded with `seed` and configured with `config`.
    #[must_use]
    pub const fn new(seed: u64, config: FaultConfig) -> Self {
        Self {
            rng: SplitMix64::new(seed),
            config,
            delayed: VecDeque::new(),
            stats: FaultStats {
                injected_total: 0,
                delivered_immediate: 0,
                dropped: 0,
                duplicated: 0,
                reordered: 0,
                flushed_tail: 0,
            },
        }
    }

    /// Returns cumulative fault-injection counters.
    #[must_use]
    pub const fn stats(&self) -> FaultStats {
        self.stats
    }

    /// Injects a single encoded wire frame and returns zero or more wire frames to deliver now.
    pub fn inject(&mut self, frame_bytes: Vec<u8>) -> Vec<Vec<u8>> {
        self.stats.injected_total = self.stats.injected_total.saturating_add(1);
        let mut outbound = Vec::new();

        if self.config.drop_bps > 0 && self.rng.next_bps() < self.config.drop_bps {
            self.stats.dropped = self.stats.dropped.saturating_add(1);
            return outbound;
        }

        let should_duplicate =
            self.config.duplicate_bps > 0 && self.rng.next_bps() < self.config.duplicate_bps;
        let should_reorder = self.config.reorder_bps > 0
            && self.config.max_reorder_window > 0
            && self.rng.next_bps() < self.config.reorder_bps;

        if should_reorder {
            self.stats.reordered = self.stats.reordered.saturating_add(1);
            self.delayed.push_back(frame_bytes.clone());
            if should_duplicate {
                self.stats.duplicated = self.stats.duplicated.saturating_add(1);
                outbound.push(frame_bytes);
            }
            if self.delayed.len() >= self.config.max_reorder_window
                && let Some(released) = self.delayed.pop_front()
            {
                outbound.push(released);
            }
            return outbound;
        }

        // Release this frame first, then pop any oldest delayed frame so overtaking occurs.
        self.stats.delivered_immediate = self.stats.delivered_immediate.saturating_add(1);
        outbound.push(frame_bytes.clone());
        if should_duplicate {
            self.stats.duplicated = self.stats.duplicated.saturating_add(1);
            outbound.push(frame_bytes);
        }
        if let Some(released) = self.delayed.pop_front() {
            outbound.push(released);
        }
        outbound
    }

    /// Releases all remaining delayed frames in reverse order to force out-of-order arrivals.
    pub fn flush(&mut self) -> Vec<Vec<u8>> {
        let mut outbound = Vec::with_capacity(self.delayed.len());
        while let Some(frame) = self.delayed.pop_back() {
            self.stats.flushed_tail = self.stats.flushed_tail.saturating_add(1);
            outbound.push(frame);
        }
        outbound
    }
}

/// Maximum future out-of-order frames buffered by [`ReorderReceiver`] before dropping
/// excess speculative frames to prevent unbounded memory growth.
pub const MAX_REORDER_BUFFER_LEN: usize = 1_024;

/// Per-seat reliable ordered receiver suppressing duplicates and buffering out-of-order frames.
#[derive(Debug, Clone, Default)]
pub struct ReorderReceiver {
    next_expected_seq: u64,
    buffered: BTreeMap<u64, FramedPacket>,
    /// Total duplicate frames suppressed (already applied or already buffered).
    pub duplicates_suppressed: u64,
    /// Total out-of-order future frames buffered awaiting an earlier gap.
    pub out_of_order_buffered: u64,
    /// Total corrupt/invalid wire frames rejected fail-closed.
    pub invalid_frames_rejected: u64,
    /// Total unique frames drained in strict contiguous sequence order.
    pub packets_applied: u64,
}

impl ReorderReceiver {
    /// Creates a new receiver expecting sequence `1` as the first frame.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next_expected_seq: 1,
            buffered: BTreeMap::new(),
            duplicates_suppressed: 0,
            out_of_order_buffered: 0,
            invalid_frames_rejected: 0,
            packets_applied: 0,
        }
    }

    /// Creates a receiver synchronized up through `last_acked_seq`.
    #[must_use]
    pub const fn from_ack(last_acked_seq: u64) -> Self {
        Self {
            next_expected_seq: last_acked_seq.saturating_add(1),
            buffered: BTreeMap::new(),
            duplicates_suppressed: 0,
            out_of_order_buffered: 0,
            invalid_frames_rejected: 0,
            packets_applied: 0,
        }
    }

    /// Returns the highest contiguous sequence number drained in order (`0` before seq `1`).
    #[must_use]
    pub const fn highest_contiguous_ack(&self) -> u64 {
        self.next_expected_seq.saturating_sub(1)
    }

    /// Returns the next contiguous sequence number expected.
    #[must_use]
    pub const fn next_expected_seq(&self) -> u64 {
        self.next_expected_seq
    }

    /// Returns the number of future frames currently held awaiting an earlier gap.
    #[must_use]
    pub fn buffered_count(&self) -> usize {
        self.buffered.len()
    }

    /// Returns the first missing sequence range `(from_inclusive, to_inclusive)` if a gap exists.
    #[must_use]
    pub fn missing_range(&self) -> Option<(u64, u64)> {
        let (&first_buffered, _) = self.buffered.first_key_value()?;
        if first_buffered > self.next_expected_seq {
            Some((self.next_expected_seq, first_buffered - 1))
        } else {
            None
        }
    }

    /// Decodes raw wire bytes fail-closed and submits the decoded packet for ordered delivery.
    pub fn ingest_wire_bytes(&mut self, frame_bytes: &[u8]) -> Result<bool, TransportError> {
        let packet = match decode_frame(frame_bytes) {
            Ok(pkt) => pkt,
            Err(err) => {
                self.invalid_frames_rejected = self.invalid_frames_rejected.saturating_add(1);
                return Err(err);
            }
        };
        Ok(self.ingest_packet(packet))
    }

    /// Submits a validated [`FramedPacket`] for deduplication and reordering.
    ///
    /// Returns `true` if newly accepted, or `false` if suppressed as a duplicate.
    pub fn ingest_packet(&mut self, packet: FramedPacket) -> bool {
        let seq = packet.header.seq;
        if seq == 0 || seq < self.next_expected_seq || self.buffered.contains_key(&seq) {
            self.duplicates_suppressed = self.duplicates_suppressed.saturating_add(1);
            return false;
        }
        if seq > self.next_expected_seq {
            if self.buffered.len() >= MAX_REORDER_BUFFER_LEN {
                self.invalid_frames_rejected = self.invalid_frames_rejected.saturating_add(1);
                return false;
            }
            self.out_of_order_buffered = self.out_of_order_buffered.saturating_add(1);
        }
        let _ = self.buffered.insert(seq, packet);
        true
    }

    /// Drains all newly contiguous packets in strict monotonic `seq` order.
    pub fn drain_ready(&mut self) -> Vec<FramedPacket> {
        let mut ready = Vec::new();
        while let Some(pkt) = self.buffered.remove(&self.next_expected_seq) {
            self.next_expected_seq = self.next_expected_seq.saturating_add(1);
            self.packets_applied = self.packets_applied.saturating_add(1);
            ready.push(pkt);
        }
        ready
    }

    /// Advances the receiver cursor directly to `ack_seq` (used after full-snapshot catch-up).
    pub fn reset_to_ack(&mut self, ack_seq: u64) {
        self.next_expected_seq = ack_seq.saturating_add(1);
        self.buffered
            .retain(|&seq, _| seq >= self.next_expected_seq);
    }
}

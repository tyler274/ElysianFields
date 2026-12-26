//! Bounded network and UI state-machine invariant models and formal harnesses.
//!
//! Models slow-client queue caps, hidden-zone redaction non-interference,
//! bounded UI history with lifecycle transitions and monotonic frame counters,
//! fail-closed Spoiler Firewall gating, and integer WCAG contrast thresholds.

use ef_arena_telemetry_hud::{WCAG_AA_MIN_CONTRAST_X100, WCAG_AAA_MIN_CONTRAST_X100};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum scaled relative luminance representing pure white (`1.0000`).
pub const MAX_SCALED_LUMINANCE: u32 = 10_000;

/// Fixed byte length of a viewer-redacted projection emitted by [`RedactionViewModel`].
pub const REDACTION_VIEW_BYTES: usize = 64;

/// Typed errors emitted by bounded network and UI state-machine models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NetUiProofError {
    /// UI lifecycle transition is not valid from the current mode.
    #[error("invalid UI transition from {from:?} via {action}")]
    InvalidTransition {
        /// Current UI mode when the action was attempted.
        from: UiMode,
        /// Rejected transition label.
        action: &'static str,
    },
    /// Frame step delta was zero (violating strict monotonicity).
    #[error("frame step delta must be greater than zero")]
    ZeroFrameDelta,
    /// Frame counter addition would overflow `u64::MAX`.
    #[error("frame counter overflow")]
    FrameCounterOverflow,
    /// Spoiler Firewall rejected an unknown or future book ordinal.
    #[error("spoiler firewall blocked book ordinal {book_ordinal:?} (max unlocked {max_unlocked})")]
    SpoilerBlocked {
        /// Requested book ordinal (`None` if unknown).
        book_ordinal: Option<u8>,
        /// Highest unlocked book ordinal.
        max_unlocked: u8,
    },
    /// Computed WCAG contrast ratio fell below the required threshold.
    #[error("contrast ratio {ratio_x100} is below required minimum {min_x100}")]
    ContrastTooLow {
        /// Measured contrast ratio scaled by 100.
        ratio_x100: u32,
        /// Required threshold scaled by 100.
        min_x100: u32,
    },
}

/// Bounded FIFO client outbound queue enforcing a strict memory cap and clean disconnect drop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundedClientQueue<const CAP: usize> {
    buf: [u64; CAP],
    head: usize,
    len: usize,
    connected: bool,
    dropped_count: u64,
}

impl<const CAP: usize> Default for BoundedClientQueue<CAP> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const CAP: usize> BoundedClientQueue<CAP> {
    /// Creates an empty, connected outbound client queue capped at `CAP` entries.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: [0; CAP],
            head: 0,
            len: 0,
            connected: true,
            dropped_count: 0,
        }
    }

    /// Enqueues `msg_id` if connected and below capacity; otherwise drops cleanly.
    ///
    /// Returns `true` when queued and `false` when dropped due to backpressure or disconnect.
    pub fn enqueue(&mut self, msg_id: u64) -> bool {
        if !self.connected || self.len >= CAP || CAP == 0 {
            self.dropped_count = self.dropped_count.saturating_add(1);
            return false;
        }
        let tail = (self.head + self.len) % CAP;
        self.buf[tail] = msg_id;
        self.len += 1;
        true
    }

    /// Dequeues the oldest queued message in strict FIFO order.
    pub fn dequeue(&mut self) -> Option<u64> {
        if self.len == 0 || CAP == 0 {
            return None;
        }
        let value = self.buf[self.head];
        self.buf[self.head] = 0;
        self.head = (self.head + 1) % CAP;
        self.len -= 1;
        Some(value)
    }

    /// Marks the client disconnected and drops every buffered message cleanly.
    pub fn disconnect_and_clear(&mut self) {
        self.connected = false;
        self.dropped_count = self.dropped_count.saturating_add(self.len as u64);
        self.head = 0;
        self.len = 0;
        self.buf = [0; CAP];
    }

    /// Re-enables enqueueing after a clean reconnect.
    pub const fn reconnect(&mut self) {
        self.connected = true;
    }

    /// Current number of buffered messages (`<= CAP`).
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` when the queue holds zero messages.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Fixed maximum queue capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        CAP
    }

    /// Whether the client is currently connected.
    #[must_use]
    pub const fn is_connected(&self) -> bool {
        self.connected
    }

    /// Cumulative number of messages dropped via backpressure or disconnect.
    #[must_use]
    pub const fn dropped_count(&self) -> u64 {
        self.dropped_count
    }
}

/// Authoritative fog-of-war state model used to prove non-interference of redaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RedactionViewModel<const SEATS: usize> {
    /// Public life totals per seat.
    pub public_life: [i16; SEATS],
    /// Public battlefield permanent counts per seat.
    pub battlefield_count: [u8; SEATS],
    /// Public hand card counts per seat (card identities stay hidden).
    pub hand_count: [u8; SEATS],
    /// Public library card counts per seat (card identities stay hidden).
    pub library_count: [u8; SEATS],
    /// Private hand card IDs (exposed strictly when viewing that exact seat).
    pub own_hand_ids: [[u64; 2]; SEATS],
    /// Secret library card IDs (never exposed to any viewer or spectator).
    pub library_ids: [[u64; 2]; SEATS],
}

impl<const SEATS: usize> RedactionViewModel<SEATS> {
    /// Projects a deterministic 64-byte redacted wire view for `viewer_seat`.
    ///
    /// - When `viewer_seat == Some(v)` with `v < SEATS`, only `own_hand_ids[v]` is included.
    /// - Opponent `own_hand_ids` and ALL `library_ids` are excluded from the output buffer.
    #[must_use]
    pub fn project_bytes_for_viewer(
        &self,
        viewer_seat: Option<usize>,
    ) -> [u8; REDACTION_VIEW_BYTES] {
        let mut out = [0u8; REDACTION_VIEW_BYTES];
        let mut cursor = 0usize;

        let seat_tag = match viewer_seat {
            Some(s) if s < SEATS => {
                #[allow(clippy::cast_possible_truncation)]
                let tag = (s + 1) as u8;
                tag
            }
            _ => 0u8,
        };
        out[cursor] = seat_tag;
        cursor += 1;

        let mut i = 0;
        while i < SEATS && cursor + 5 <= REDACTION_VIEW_BYTES {
            let life_bytes = self.public_life[i].to_le_bytes();
            out[cursor] = life_bytes[0];
            out[cursor + 1] = life_bytes[1];
            out[cursor + 2] = self.battlefield_count[i];
            out[cursor + 3] = self.hand_count[i];
            out[cursor + 4] = self.library_count[i];
            cursor += 5;
            i += 1;
        }

        if let Some(v) = viewer_seat
            && v < SEATS
        {
            let mut k = 0;
            while k < 2 && cursor + 8 <= REDACTION_VIEW_BYTES {
                let id_bytes = self.own_hand_ids[v][k].to_le_bytes();
                let mut b = 0;
                while b < 8 {
                    out[cursor + b] = id_bytes[b];
                    b += 1;
                }
                cursor += 8;
                k += 1;
            }
        }

        out
    }
}

/// High-level client UI lifecycle mode enforced by [`BoundedUiHistory`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiMode {
    /// Actively rendering and accepting navigation and frame steps.
    Active,
    /// Paused: navigation history and frame stepping are frozen.
    Paused,
    /// Disconnected: stepping and navigation are blocked until reconnect.
    Disconnected,
}

/// Fixed-capacity UI navigation history with lifecycle FSM guards and monotonic frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundedUiHistory<const N: usize> {
    ring: [u8; N],
    head: usize,
    len: usize,
    mode: UiMode,
    frame_counter: u64,
}

impl<const N: usize> Default for BoundedUiHistory<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> BoundedUiHistory<N> {
    /// Creates an active, empty UI history ring buffer capped at `N` entries.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            ring: [0; N],
            head: 0,
            len: 0,
            mode: UiMode::Active,
            frame_counter: 0,
        }
    }

    /// Records a visited screen ID, evicting the oldest entry if the buffer is full.
    pub fn push_screen(&mut self, screen_id: u8) -> Result<(), NetUiProofError> {
        if self.mode != UiMode::Active {
            return Err(NetUiProofError::InvalidTransition {
                from: self.mode,
                action: "push_screen",
            });
        }
        if N == 0 {
            return Ok(());
        }
        if self.len < N {
            let idx = (self.head + self.len) % N;
            self.ring[idx] = screen_id;
            self.len += 1;
        } else {
            self.ring[self.head] = screen_id;
            self.head = (self.head + 1) % N;
        }
        Ok(())
    }

    /// Transitions `Active -> Paused`.
    pub fn pause(&mut self) -> Result<(), NetUiProofError> {
        if self.mode != UiMode::Active {
            return Err(NetUiProofError::InvalidTransition {
                from: self.mode,
                action: "pause",
            });
        }
        self.mode = UiMode::Paused;
        Ok(())
    }

    /// Transitions `Paused -> Active`.
    pub fn resume(&mut self) -> Result<(), NetUiProofError> {
        if self.mode != UiMode::Paused {
            return Err(NetUiProofError::InvalidTransition {
                from: self.mode,
                action: "resume",
            });
        }
        self.mode = UiMode::Active;
        Ok(())
    }

    /// Transitions `Active | Paused -> Disconnected`.
    pub fn disconnect(&mut self) -> Result<(), NetUiProofError> {
        if self.mode == UiMode::Disconnected {
            return Err(NetUiProofError::InvalidTransition {
                from: self.mode,
                action: "disconnect",
            });
        }
        self.mode = UiMode::Disconnected;
        Ok(())
    }

    /// Transitions `Disconnected -> Active`.
    pub fn reconnect(&mut self) -> Result<(), NetUiProofError> {
        if self.mode != UiMode::Disconnected {
            return Err(NetUiProofError::InvalidTransition {
                from: self.mode,
                action: "reconnect",
            });
        }
        self.mode = UiMode::Active;
        Ok(())
    }

    /// Advances the monotonic frame counter by `delta > 0` strictly while `Active`.
    pub fn step_frame(&mut self, delta: u64) -> Result<u64, NetUiProofError> {
        if self.mode != UiMode::Active {
            return Err(NetUiProofError::InvalidTransition {
                from: self.mode,
                action: "step_frame",
            });
        }
        if delta == 0 {
            return Err(NetUiProofError::ZeroFrameDelta);
        }
        let next = self
            .frame_counter
            .checked_add(delta)
            .ok_or(NetUiProofError::FrameCounterOverflow)?;
        self.frame_counter = next;
        Ok(next)
    }

    /// Number of retained screen history entries (`<= N`).
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` when no screens have been recorded.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Fixed maximum history retention capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Current lifecycle mode.
    #[must_use]
    pub const fn mode(&self) -> UiMode {
        self.mode
    }

    /// Monotonic frame counter.
    #[must_use]
    pub const fn frame_counter(&self) -> u64 {
        self.frame_counter
    }

    /// Most recently pushed screen ID, if any.
    #[must_use]
    pub fn latest_screen(&self) -> Option<u8> {
        if self.len == 0 || N == 0 {
            return None;
        }
        let idx = (self.head + self.len - 1) % N;
        Some(self.ring[idx])
    }
}

/// Fail-closed Spoiler Firewall model gating content by `max_unlocked_book`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpoilerGateModel {
    max_unlocked_book: u8,
}

impl SpoilerGateModel {
    /// Creates a gate permitting strictly book ordinals `1..=max_unlocked_book`.
    #[must_use]
    pub const fn new(max_unlocked_book: u8) -> Self {
        Self { max_unlocked_book }
    }

    /// Highest unlocked book ordinal.
    #[must_use]
    pub const fn max_unlocked_book(&self) -> u8 {
        self.max_unlocked_book
    }

    /// Returns `true` iff `book_ordinal` is known, non-zero, and `<= max_unlocked_book`.
    #[must_use]
    pub const fn can_access(&self, book_ordinal: Option<u8>) -> bool {
        match book_ordinal {
            Some(ord) => ord >= 1 && ord <= self.max_unlocked_book,
            None => false,
        }
    }

    /// Fails closed with [`NetUiProofError::SpoilerBlocked`] for unknown or future books.
    pub const fn require_access(&self, book_ordinal: Option<u8>) -> Result<u8, NetUiProofError> {
        match book_ordinal {
            Some(ord) if ord >= 1 && ord <= self.max_unlocked_book => Ok(ord),
            other => Err(NetUiProofError::SpoilerBlocked {
                book_ordinal: other,
                max_unlocked: self.max_unlocked_book,
            }),
        }
    }
}

/// Pure integer WCAG 2.1 contrast ratio checker aligned with `ef-arena-telemetry-hud`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContrastCheckModel;

impl ContrastCheckModel {
    /// Minimum WCAG 2.1 AA contrast ratio scaled by 100 (`450` == `4.50:1`).
    pub const AA_MIN_X100: u32 = WCAG_AA_MIN_CONTRAST_X100;

    /// Minimum WCAG 2.1 AAA contrast ratio scaled by 100 (`700` == `7.00:1`).
    pub const AAA_MIN_X100: u32 = WCAG_AAA_MIN_CONTRAST_X100;

    /// Computes `(lighter + 500) * 100 / (darker + 500)` over scaled luminances `0..=10_000`.
    ///
    /// Returns `None` if either input exceeds [`MAX_SCALED_LUMINANCE`].
    #[must_use]
    pub const fn integer_contrast_ratio_x100(lum_a_scaled: u32, lum_b_scaled: u32) -> Option<u32> {
        if lum_a_scaled > MAX_SCALED_LUMINANCE || lum_b_scaled > MAX_SCALED_LUMINANCE {
            return None;
        }
        let (lighter, darker) = if lum_a_scaled >= lum_b_scaled {
            (lum_a_scaled, lum_b_scaled)
        } else {
            (lum_b_scaled, lum_a_scaled)
        };
        // Max numerator is (10_000 + 500) * 100 = 1_050_000, well below u32::MAX.
        Some(((lighter + 500) * 100) / (darker + 500))
    }

    /// Exact division-free WCAG AA check (`2 * (lighter + 500) >= 9 * (darker + 500)`).
    #[must_use]
    pub const fn meets_aa_luminance(lum_a_scaled: u32, lum_b_scaled: u32) -> bool {
        if lum_a_scaled > MAX_SCALED_LUMINANCE || lum_b_scaled > MAX_SCALED_LUMINANCE {
            return false;
        }
        let (lighter, darker) = if lum_a_scaled >= lum_b_scaled {
            (lum_a_scaled, lum_b_scaled)
        } else {
            (lum_b_scaled, lum_a_scaled)
        };
        2 * (lighter + 500) >= 9 * (darker + 500)
    }

    /// Exact division-free WCAG AAA check (`lighter + 500 >= 7 * (darker + 500)`).
    #[must_use]
    pub const fn meets_aaa_luminance(lum_a_scaled: u32, lum_b_scaled: u32) -> bool {
        if lum_a_scaled > MAX_SCALED_LUMINANCE || lum_b_scaled > MAX_SCALED_LUMINANCE {
            return false;
        }
        let (lighter, darker) = if lum_a_scaled >= lum_b_scaled {
            (lum_a_scaled, lum_b_scaled)
        } else {
            (lum_b_scaled, lum_a_scaled)
        };
        (lighter + 500) >= 7 * (darker + 500)
    }

    /// Returns `true` iff `ratio_x100` meets WCAG AA (`450..=2100`).
    #[must_use]
    pub const fn passes_aa(ratio_x100: u32) -> bool {
        ratio_x100 >= Self::AA_MIN_X100 && ratio_x100 <= 2_100
    }

    /// Returns `true` iff `ratio_x100` meets WCAG AAA (`700..=2100`).
    #[must_use]
    pub const fn passes_aaa(ratio_x100: u32) -> bool {
        ratio_x100 >= Self::AAA_MIN_X100 && ratio_x100 <= 2_100
    }

    /// Validates that a contrast ratio satisfies WCAG AA, returning a typed error otherwise.
    pub const fn require_aa(ratio_x100: u32) -> Result<u32, NetUiProofError> {
        if Self::passes_aa(ratio_x100) {
            Ok(ratio_x100)
        } else {
            Err(NetUiProofError::ContrastTooLow {
                ratio_x100,
                min_x100: Self::AA_MIN_X100,
            })
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(8)]
    fn verify_bounded_client_queue_bound_fifo_and_disconnect() {
        let mut q: BoundedClientQueue<4> = BoundedClientQueue::new();
        let m1: u64 = kani::any();
        let m2: u64 = kani::any();
        let m3: u64 = kani::any();
        let m4: u64 = kani::any();
        let m5: u64 = kani::any();

        assert!(q.enqueue(m1));
        assert!(q.enqueue(m2));
        assert!(q.enqueue(m3));
        assert!(q.enqueue(m4));
        assert_eq!(q.len(), 4);
        // Slow client overflow must drop without growing beyond CAP.
        assert!(!q.enqueue(m5));
        assert_eq!(q.len(), 4);
        assert_eq!(q.dropped_count(), 1);

        // Strict FIFO order preserved.
        assert_eq!(q.dequeue(), Some(m1));
        assert_eq!(q.dequeue(), Some(m2));
        assert_eq!(q.len(), 2);

        // Disconnect clears buffered messages cleanly and rejects new enqueues.
        q.disconnect_and_clear();
        assert_eq!(q.len(), 0);
        assert!(!q.is_connected());
        assert_eq!(q.dropped_count(), 3);
        assert!(!q.enqueue(m5));
        assert_eq!(q.len(), 0);
    }

    #[kani::proof]
    #[kani::unwind(66)]
    fn verify_redaction_non_interference() {
        let base = RedactionViewModel {
            public_life: [40, 38, 40, 35],
            battlefield_count: [3, 2, 1, 4],
            hand_count: [7, 6, 5, 7],
            library_count: [90, 91, 92, 89],
            own_hand_ids: [[11, 12], [21, 22], [31, 32], [41, 42]],
            library_ids: [[101, 102], [201, 202], [301, 302], [401, 402]],
        };
        let mutated = RedactionViewModel {
            public_life: base.public_life,
            battlefield_count: base.battlefield_count,
            hand_count: base.hand_count,
            library_count: base.library_count,
            own_hand_ids: [
                base.own_hand_ids[0],
                [kani::any(), kani::any()],
                [kani::any(), kani::any()],
                [kani::any(), kani::any()],
            ],
            library_ids: [
                [kani::any(), kani::any()],
                [kani::any(), kani::any()],
                [kani::any(), kani::any()],
                [kani::any(), kani::any()],
            ],
        };

        // Seat 0 view must be bit-for-bit invariant under opponent hand & all library changes.
        let seat0_base = base.project_bytes_for_viewer(Some(0));
        let seat0_mut = mutated.project_bytes_for_viewer(Some(0));
        let mut idx = 0;
        while idx < REDACTION_VIEW_BYTES {
            assert_eq!(seat0_base[idx], seat0_mut[idx]);
            idx += 1;
        }

        // Spectator view must also ignore seat 0's own hand mutations.
        let mut spectator_mutated = mutated;
        spectator_mutated.own_hand_ids[0] = [kani::any(), kani::any()];
        let spec_base = base.project_bytes_for_viewer(None);
        let spec_mut = spectator_mutated.project_bytes_for_viewer(None);
        let mut s_idx = 0;
        while s_idx < REDACTION_VIEW_BYTES {
            assert_eq!(spec_base[s_idx], spec_mut[s_idx]);
            s_idx += 1;
        }
    }

    #[kani::proof]
    #[kani::unwind(8)]
    fn verify_bounded_ui_history_and_fsm() {
        let mut ui: BoundedUiHistory<4> = BoundedUiHistory::new();
        let mut prev_frame = ui.frame_counter();

        let mut i = 0;
        while i < 6 {
            let op: u8 = kani::any();
            let arg: u8 = kani::any();
            match op % 6 {
                0 => {
                    let res = ui.push_screen(arg);
                    assert_eq!(res.is_ok(), ui.mode() == UiMode::Active);
                }
                1 => {
                    let before = ui.mode();
                    let res = ui.pause();
                    assert_eq!(res.is_ok(), before == UiMode::Active);
                }
                2 => {
                    let before = ui.mode();
                    let res = ui.resume();
                    assert_eq!(res.is_ok(), before == UiMode::Paused);
                }
                3 => {
                    let before = ui.mode();
                    let res = ui.disconnect();
                    assert_eq!(res.is_ok(), before != UiMode::Disconnected);
                }
                4 => {
                    let before = ui.mode();
                    let res = ui.reconnect();
                    assert_eq!(res.is_ok(), before == UiMode::Disconnected);
                }
                _ => {
                    let delta = u64::from(arg % 8);
                    let before = ui.mode();
                    let res = ui.step_frame(delta);
                    if before == UiMode::Active && delta > 0 {
                        assert!(res.is_ok());
                        assert!(ui.frame_counter() > prev_frame);
                    } else {
                        assert!(res.is_err());
                        assert_eq!(ui.frame_counter(), prev_frame);
                    }
                }
            }
            assert!(ui.len() <= 4);
            assert!(ui.frame_counter() >= prev_frame);
            prev_frame = ui.frame_counter();
            i += 1;
        }
    }

    #[kani::proof]
    #[kani::unwind(2)]
    fn verify_spoiler_gate_fail_closed() {
        let max_book: u8 = kani::any();
        let is_some: bool = kani::any();
        let candidate: u8 = kani::any();
        let gate = SpoilerGateModel::new(max_book);

        assert!(!gate.can_access(None));
        assert!(!gate.can_access(Some(0)));

        let query = if is_some { Some(candidate) } else { None };
        let allowed = gate.can_access(query);
        if allowed {
            assert!(is_some);
            assert!(candidate >= 1 && candidate <= max_book);
            assert_eq!(gate.require_access(query), Ok(candidate));
        } else {
            assert!(matches!(
                gate.require_access(query),
                Err(NetUiProofError::SpoilerBlocked { .. })
            ));
        }
    }

    #[kani::proof]
    #[kani::unwind(2)]
    fn verify_contrast_ratio_bounds_and_aa_threshold() {
        // Out-of-range inputs always fail closed.
        assert!(!ContrastCheckModel::meets_aa_luminance(
            MAX_SCALED_LUMINANCE + 1,
            0
        ));
        assert!(!ContrastCheckModel::meets_aaa_luminance(
            0,
            MAX_SCALED_LUMINANCE + 1
        ));
        assert_eq!(
            ContrastCheckModel::integer_contrast_ratio_x100(MAX_SCALED_LUMINANCE + 1, 0),
            None
        );

        // Concrete boundary anchors for the dividing ratio helper.
        assert_eq!(
            ContrastCheckModel::integer_contrast_ratio_x100(MAX_SCALED_LUMINANCE, 0),
            Some(2_100)
        );
        assert_eq!(
            ContrastCheckModel::integer_contrast_ratio_x100(0, 0),
            Some(100)
        );

        // Division-free symbolic proof across the entire 0..=10_000 luminance domain.
        let lum_a: u32 = kani::any();
        let lum_b: u32 = kani::any();
        if lum_a <= MAX_SCALED_LUMINANCE && lum_b <= MAX_SCALED_LUMINANCE {
            let (lighter, darker) = if lum_a >= lum_b {
                (lum_a, lum_b)
            } else {
                (lum_b, lum_a)
            };
            // Ratio strictly lies in [1.00, 21.00] expressed via cross-multiplication.
            assert!(lighter + 500 >= darker + 500);
            assert!(lighter + 500 <= 21 * (darker + 500));

            let aa_ab = ContrastCheckModel::meets_aa_luminance(lum_a, lum_b);
            let aa_ba = ContrastCheckModel::meets_aa_luminance(lum_b, lum_a);
            let aaa_ab = ContrastCheckModel::meets_aaa_luminance(lum_a, lum_b);
            let aaa_ba = ContrastCheckModel::meets_aaa_luminance(lum_b, lum_a);
            assert_eq!(aa_ab, aa_ba);
            assert_eq!(aaa_ab, aaa_ba);
            assert_eq!(aa_ab, 2 * (lighter + 500) >= 9 * (darker + 500));
            assert_eq!(aaa_ab, (lighter + 500) >= 7 * (darker + 500));
            // AAA strictly implies AA.
            if aaa_ab {
                assert!(aa_ab);
            }
        } else {
            assert!(!ContrastCheckModel::meets_aa_luminance(lum_a, lum_b));
            assert!(!ContrastCheckModel::meets_aaa_luminance(lum_a, lum_b));
        }

        let ratio: u32 = kani::any();
        assert_eq!(
            ContrastCheckModel::passes_aa(ratio),
            ratio >= WCAG_AA_MIN_CONTRAST_X100 && ratio <= 2_100
        );
        assert_eq!(
            ContrastCheckModel::passes_aaa(ratio),
            ratio >= WCAG_AAA_MIN_CONTRAST_X100 && ratio <= 2_100
        );
    }
}

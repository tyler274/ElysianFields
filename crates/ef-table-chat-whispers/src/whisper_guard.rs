#![forbid(unsafe_code)]
//! Whisper recipient-isolation guard, anti-spoof sender seat binding, Book 1-4B
//! spoiler firewall scrub parity (via `ef_core::spoiler_norm`), and pure-integer
//! fixed-window payload/rate-limit enforcement.
//!
//! Pure-Rust, deterministic, `serde`-serializable, and `wasm32`-clean.

use std::collections::BTreeMap;

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, contains_gated_spoiler, is_book_spoiler_gated, scrub_gated_spoiler,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::firewall::{
    DEFAULT_MAX_MESSAGE_BYTES, DEFAULT_MAX_MESSAGE_CHARS, strip_invisible_and_bidi_chars,
};
use crate::types::{COMMANDER_SEAT_COUNT, SeatId, fnv1a_hex};

/// Default fixed-window duration in integer ticks for whisper throttling.
pub const DEFAULT_WHISPER_WINDOW_TICKS: u64 = 10;
/// Default maximum private whispers allowed per seat inside one window.
pub const DEFAULT_MAX_WHISPERS_PER_WINDOW: u32 = 5;

/// Errors emitted by [`WhisperIsolationGuard`] validation and anti-spoof checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WhisperGuardError {
    /// No authenticated seat identity was attached to the whisper submission.
    #[error("unauthenticated caller cannot send a private whisper")]
    UnauthenticatedSender,
    /// Authenticated caller seat does not match the declared `sender_seat`.
    #[error("whisper sender spoof rejected: authenticated={authenticated}, declared={declared}")]
    SpoofedSender {
        /// Seat verified by transport/session auth.
        authenticated: SeatId,
        /// Seat claimed inside the submitted whisper envelope.
        declared: SeatId,
    },
    /// Sender attempted to address a private whisper to themselves.
    #[error("cannot whisper to self ({seat})")]
    SelfWhisper {
        /// Seat attempting the self-whisper.
        seat: SeatId,
    },
    /// Guard configuration contained invalid zero bounds.
    #[error("invalid whisper guard config: {reason}")]
    InvalidConfig {
        /// Pure-ASCII reason describing the invalid field.
        reason: &'static str,
    },
    /// Payload was empty or whitespace-only.
    #[error("whisper payload must not be empty")]
    EmptyPayload,
    /// Payload contained a disallowed control character (`Cc`).
    #[error("whisper payload contains disallowed control character U+{code_point:04X}")]
    ControlCharacter {
        /// Unicode scalar value of the offending control character.
        code_point: u32,
    },
    /// Payload exceeded configured byte or Unicode scalar length bounds.
    #[error("whisper payload too large (bytes={bytes}/{max_bytes}, chars={chars}/{max_chars})")]
    PayloadTooLarge {
        /// Observed UTF-8 byte length.
        bytes: usize,
        /// Configured maximum UTF-8 bytes.
        max_bytes: usize,
        /// Observed Unicode scalar count.
        chars: usize,
        /// Configured maximum Unicode scalar values.
        max_chars: usize,
    },
    /// Submission tick moved backward relative to the sender's last accepted tick.
    #[error("non-monotonic whisper tick for {sender}: current={current}, previous={previous}")]
    NonMonotonicTick {
        /// Authenticated sender seat.
        sender: SeatId,
        /// Incoming tick value.
        current: u64,
        /// Last observed tick for `sender`.
        previous: u64,
    },
    /// Sender exhausted their fixed-window whisper quota.
    #[error(
        "whisper rate limit exceeded for {sender} ({sent_in_window}/{max_per_window}); retry at tick {retry_at_tick}"
    )]
    WindowRateLimitExceeded {
        /// Authenticated sender seat.
        sender: SeatId,
        /// Whispers already accepted inside the current window.
        sent_in_window: u32,
        /// Maximum whispers permitted per window.
        max_per_window: u32,
        /// Earliest integer tick when the next window opens.
        retry_at_tick: u64,
    },
    /// Payload triggered the active Book 1-4B spoiler firewall under `Block` policy.
    ///
    /// Deliberately avoids echoing the gated term.
    #[error("whisper payload blocked by spoiler firewall (book_index={book_index})")]
    SpoilerBlocked {
        /// Active campaign book index (`0..=4`).
        book_index: u8,
    },
}

/// Handling mode when a whisper payload trips the Book 1-4B Spoiler Firewall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhisperSpoilerPolicy {
    /// Replace gated spoiler text with `ef_core::spoiler_norm::SPOILER_SCRUB_MARKER`.
    #[default]
    Scrub,
    /// Reject the whisper outright with [`WhisperGuardError::SpoilerBlocked`].
    Block,
}

/// Configuration for [`WhisperIsolationGuard`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhisperGuardConfig {
    /// Campaign book index (`0..=4` strictly gated; `>= 5` Book 5A post-reveal).
    pub active_book_index: u8,
    /// Action taken on Book 1-4B spoiler matches.
    pub spoiler_policy: WhisperSpoilerPolicy,
    /// Maximum trimmed payload length in UTF-8 bytes.
    pub max_payload_bytes: usize,
    /// Maximum trimmed payload length in Unicode scalar values.
    pub max_payload_chars: usize,
    /// Fixed-window duration in integer ticks (`>= 1`).
    pub window_ticks: u64,
    /// Maximum whispers allowed per seat in one window (`>= 1`).
    pub max_messages_per_window: u32,
}

impl Default for WhisperGuardConfig {
    fn default() -> Self {
        Self {
            active_book_index: 0,
            spoiler_policy: WhisperSpoilerPolicy::Scrub,
            max_payload_bytes: DEFAULT_MAX_MESSAGE_BYTES,
            max_payload_chars: DEFAULT_MAX_MESSAGE_CHARS,
            window_ticks: DEFAULT_WHISPER_WINDOW_TICKS,
            max_messages_per_window: DEFAULT_MAX_WHISPERS_PER_WINDOW,
        }
    }
}

impl WhisperGuardConfig {
    /// Validates that all length and window bounds are strictly positive.
    pub fn validate(&self) -> Result<(), WhisperGuardError> {
        if self.max_payload_bytes == 0 || self.max_payload_chars == 0 {
            return Err(WhisperGuardError::InvalidConfig {
                reason: "max_payload_bytes and max_payload_chars must be >= 1",
            });
        }
        if self.window_ticks == 0 {
            return Err(WhisperGuardError::InvalidConfig {
                reason: "window_ticks must be >= 1",
            });
        }
        if self.max_messages_per_window == 0 {
            return Err(WhisperGuardError::InvalidConfig {
                reason: "max_messages_per_window must be >= 1",
            });
        }
        Ok(())
    }

    /// Returns `true` when `active_book_index` gates v4.x spoilers (`0..=4`).
    #[must_use]
    pub const fn is_spoiler_gated(&self) -> bool {
        is_book_spoiler_gated(self.active_book_index)
    }

    /// Canonical Book 5A post-reveal index constant re-exposed for callers.
    pub const BOOK_5A_UNLOCK_INDEX: u8 = SPOILER_BOOK_5A_INDEX;
}

/// Unvalidated whisper submission supplied by a caller before auth/spoiler checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhisperEnvelopeDraft {
    /// Sender seat declared inside the message payload (must match authenticated seat).
    pub sender_seat: SeatId,
    /// Explicit private target seat.
    pub recipient_seat: SeatId,
    /// Deterministic integer tick timestamp.
    pub tick: u64,
    /// Raw message payload.
    pub payload: String,
}

/// Accepted, authenticated, length-bounded, and spoiler-checked private whisper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedWhisperEnvelope {
    /// Monotonic guard sequence identifier.
    pub whisper_id: u64,
    /// Authenticated sender seat.
    pub sender_seat: SeatId,
    /// Explicit target recipient seat.
    pub recipient_seat: SeatId,
    /// Accepted integer tick.
    pub tick: u64,
    /// Validated (and possibly scrubbed) payload body.
    pub payload: String,
    /// `true` if `Scrub` policy replaced a gated Book 1-4B spoiler.
    pub spoiler_scrubbed: bool,
    /// Deterministic 16-char lowercase hex FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Viewer-safe projection of a [`ValidatedWhisperEnvelope`].
///
/// For any viewer other than `sender_seat` or `recipient_seat` (including spectators),
/// `visible` is `false` and `sender_seat`, `recipient_seat`, and `payload` are `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhisperViewerProjection {
    /// Monotonic guard sequence identifier.
    pub whisper_id: u64,
    /// Tick when accepted.
    pub tick: u64,
    /// `true` iff viewer is the sender or explicit recipient.
    pub visible: bool,
    /// Visible sender seat (`None` for unauthorized viewers and spectators).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_seat: Option<SeatId>,
    /// Visible target recipient seat (`None` for unauthorized viewers and spectators).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_seat: Option<SeatId>,
    /// Visible whisper payload (`None` for unauthorized viewers and spectators).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<String>,
    /// `true` only when visible and the payload was scrubbed by the spoiler firewall.
    pub spoiler_scrubbed: bool,
}

impl WhisperViewerProjection {
    /// Returns `true` when this projection reveals any payload text or endpoint metadata.
    #[must_use]
    pub const fn exposes_payload(&self) -> bool {
        self.visible
            || self.payload.is_some()
            || self.sender_seat.is_some()
            || self.recipient_seat.is_some()
    }
}

/// Per-seat pure-integer fixed-window whisper counter state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SeatWindowCounter {
    /// Start tick of the active fixed window.
    pub window_start_tick: u64,
    /// Number of accepted whispers inside the active window.
    pub count_in_window: u32,
    /// Last accepted tick for monotonic validation.
    pub last_tick: u64,
    /// `true` once at least one whisper has been accepted for this seat.
    pub initialized: bool,
}

/// Pure sender-binding predicate shared between runtime checks and Kani proofs.
///
/// Returns `true` iff an authenticated seat exists, is within `0..COMMANDER_SEAT_COUNT`,
/// and matches `declared_idx` exactly.
#[must_use]
pub const fn is_sender_binding_valid(auth_present: bool, auth_idx: u8, declared_idx: u8) -> bool {
    auth_present && auth_idx < COMMANDER_SEAT_COUNT && auth_idx == declared_idx
}

/// Pure whisper recipient-isolation predicate shared between runtime checks and Kani proofs.
///
/// Returns `true` iff the viewer is a valid seated player AND is either the sender
/// or the explicit target recipient. Spectators (`viewer_present == false`) and
/// third-party seats strictly evaluate to `false`.
#[must_use]
pub const fn is_whisper_recipient_authorized(
    sender_idx: u8,
    recipient_idx: u8,
    viewer_present: bool,
    viewer_idx: u8,
) -> bool {
    viewer_present
        && sender_idx < COMMANDER_SEAT_COUNT
        && recipient_idx < COMMANDER_SEAT_COUNT
        && viewer_idx < COMMANDER_SEAT_COUNT
        && (viewer_idx == sender_idx || viewer_idx == recipient_idx)
}

/// Pure-integer fixed-window rate-limit transition shared between runtime and Kani proofs.
///
/// Returns `(next_window_start, next_count, allowed)`:
/// - Fails closed (`allowed == false`) if `window_ticks == 0` or `max_per_window == 0`.
/// - Resets the active window when `now_tick.saturating_sub(window_start) >= window_ticks`.
/// - Never allows `next_count` to exceed `max_per_window` (when `count <= max_per_window`).
#[must_use]
pub const fn eval_window_step(
    window_start: u64,
    count: u32,
    now_tick: u64,
    window_ticks: u64,
    max_per_window: u32,
) -> (u64, u32, bool) {
    if window_ticks == 0 || max_per_window == 0 {
        return (window_start, count, false);
    }
    let (active_start, active_count) = if now_tick.saturating_sub(window_start) >= window_ticks {
        (now_tick, 0)
    } else {
        (window_start, count)
    };
    if active_count < max_per_window {
        (active_start, active_count + 1, true)
    } else {
        (active_start, active_count, false)
    }
}

/// Projects a [`ValidatedWhisperEnvelope`] for `viewer` (`None` = spectator).
///
/// Enforces strict sender/recipient isolation: spectators and unrelated seats
/// receive zero payload text and zero endpoint seat metadata.
#[must_use]
pub fn project_whisper_for_viewer(
    envelope: &ValidatedWhisperEnvelope,
    viewer: Option<SeatId>,
) -> WhisperViewerProjection {
    let (viewer_present, viewer_idx) = match viewer {
        Some(seat) => (true, seat.index()),
        None => (false, u8::MAX),
    };
    let authorized = is_whisper_recipient_authorized(
        envelope.sender_seat.index(),
        envelope.recipient_seat.index(),
        viewer_present,
        viewer_idx,
    );
    if !authorized {
        return WhisperViewerProjection {
            whisper_id: envelope.whisper_id,
            tick: envelope.tick,
            visible: false,
            sender_seat: None,
            recipient_seat: None,
            payload: None,
            spoiler_scrubbed: false,
        };
    }
    WhisperViewerProjection {
        whisper_id: envelope.whisper_id,
        tick: envelope.tick,
        visible: true,
        sender_seat: Some(envelope.sender_seat),
        recipient_seat: Some(envelope.recipient_seat),
        payload: Some(envelope.payload.clone()),
        spoiler_scrubbed: envelope.spoiler_scrubbed,
    }
}

fn compute_whisper_digest_hex(
    whisper_id: u64,
    sender: SeatId,
    recipient: SeatId,
    tick: u64,
    spoiler_scrubbed: bool,
    payload: &str,
) -> String {
    let mut h = FNV1A_OFFSET_BASIS_64;
    h = fnv1a_64_update(h, &whisper_id.to_le_bytes());
    h = fnv1a_64_update(
        h,
        &[
            sender.index(),
            recipient.index(),
            u8::from(spoiler_scrubbed),
        ],
    );
    h = fnv1a_64_update(h, &tick.to_le_bytes());
    h = fnv1a_64_update(h, &(payload.len() as u64).to_le_bytes());
    h = fnv1a_64_update(h, payload.as_bytes());
    fnv1a_hex(h)
}

/// Stateful guard enforcing anti-spoof sender binding, payload bounds, fixed-window
/// rate limiting, and Book 1-4B spoiler firewall parity for private whispers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhisperIsolationGuard {
    config: WhisperGuardConfig,
    windows: BTreeMap<SeatId, SeatWindowCounter>,
    next_whisper_id: u64,
}

impl WhisperIsolationGuard {
    /// Creates a new guard after validating configuration bounds.
    pub fn new(config: WhisperGuardConfig) -> Result<Self, WhisperGuardError> {
        config.validate()?;
        Ok(Self {
            config,
            windows: BTreeMap::new(),
            next_whisper_id: 1,
        })
    }

    /// Returns the active guard configuration.
    #[must_use]
    pub const fn config(&self) -> &WhisperGuardConfig {
        &self.config
    }

    /// Validates sender authentication, self-whisper ban, payload bounds, fixed-window
    /// quota, and Book 1-4B spoiler firewall before accepting a whisper envelope.
    ///
    /// Anti-spoof and payload checks run before mutating window state so forged or
    /// malformed submissions never consume a victim seat's rate-limit quota.
    pub fn validate_and_accept(
        &mut self,
        authenticated_seat: Option<SeatId>,
        draft: &WhisperEnvelopeDraft,
    ) -> Result<ValidatedWhisperEnvelope, WhisperGuardError> {
        let Some(auth_seat) = authenticated_seat else {
            return Err(WhisperGuardError::UnauthenticatedSender);
        };
        if !is_sender_binding_valid(true, auth_seat.index(), draft.sender_seat.index()) {
            return Err(WhisperGuardError::SpoofedSender {
                authenticated: auth_seat,
                declared: draft.sender_seat,
            });
        }
        if auth_seat == draft.recipient_seat {
            return Err(WhisperGuardError::SelfWhisper { seat: auth_seat });
        }

        for ch in draft.payload.chars() {
            if ch.is_control() {
                return Err(WhisperGuardError::ControlCharacter {
                    code_point: u32::from(ch),
                });
            }
        }
        let trimmed = draft.payload.trim();
        if trimmed.is_empty() || strip_invisible_and_bidi_chars(trimmed).trim().is_empty() {
            return Err(WhisperGuardError::EmptyPayload);
        }
        let bytes = trimmed.len();
        let chars = trimmed.chars().count();
        if bytes > self.config.max_payload_bytes || chars > self.config.max_payload_chars {
            return Err(WhisperGuardError::PayloadTooLarge {
                bytes,
                max_bytes: self.config.max_payload_bytes,
                chars,
                max_chars: self.config.max_payload_chars,
            });
        }

        let current_state = self.windows.get(&auth_seat).copied().unwrap_or_default();
        if current_state.initialized && draft.tick < current_state.last_tick {
            return Err(WhisperGuardError::NonMonotonicTick {
                sender: auth_seat,
                current: draft.tick,
                previous: current_state.last_tick,
            });
        }

        let (start_seed, count_seed) = if current_state.initialized {
            (
                current_state.window_start_tick,
                current_state.count_in_window,
            )
        } else {
            (draft.tick, 0)
        };
        let (next_start, next_count, allowed) = eval_window_step(
            start_seed,
            count_seed,
            draft.tick,
            self.config.window_ticks,
            self.config.max_messages_per_window,
        );
        if !allowed {
            return Err(WhisperGuardError::WindowRateLimitExceeded {
                sender: auth_seat,
                sent_in_window: next_count,
                max_per_window: self.config.max_messages_per_window,
                retry_at_tick: next_start.saturating_add(self.config.window_ticks),
            });
        }

        let (checked_payload, spoiler_scrubbed) = match self.config.spoiler_policy {
            WhisperSpoilerPolicy::Block => {
                if contains_gated_spoiler(trimmed, self.config.active_book_index) {
                    return Err(WhisperGuardError::SpoilerBlocked {
                        book_index: self.config.active_book_index,
                    });
                }
                (trimmed.to_owned(), false)
            }
            WhisperSpoilerPolicy::Scrub => {
                scrub_gated_spoiler(trimmed, self.config.active_book_index)
            }
        };
        let final_payload = strip_invisible_and_bidi_chars(&checked_payload)
            .trim()
            .to_owned();

        let _prev = self.windows.insert(
            auth_seat,
            SeatWindowCounter {
                window_start_tick: next_start,
                count_in_window: next_count,
                last_tick: draft.tick,
                initialized: true,
            },
        );

        let whisper_id = self.next_whisper_id;
        self.next_whisper_id = self.next_whisper_id.saturating_add(1);
        let digest_hex = compute_whisper_digest_hex(
            whisper_id,
            auth_seat,
            draft.recipient_seat,
            draft.tick,
            spoiler_scrubbed,
            &final_payload,
        );

        Ok(ValidatedWhisperEnvelope {
            whisper_id,
            sender_seat: auth_seat,
            recipient_seat: draft.recipient_seat,
            tick: draft.tick,
            payload: final_payload,
            spoiler_scrubbed,
            digest_hex,
        })
    }

    /// Projects an accepted whisper for `viewer` (`None` = spectator).
    #[must_use]
    pub fn project_for_viewer(
        &self,
        envelope: &ValidatedWhisperEnvelope,
        viewer: Option<SeatId>,
    ) -> WhisperViewerProjection {
        project_whisper_for_viewer(envelope, viewer)
    }

    /// Returns how many whispers `seat` may still send at `now_tick` without mutating state.
    #[must_use]
    pub fn remaining_in_window(&self, seat: SeatId, now_tick: u64) -> u32 {
        let Some(state) = self.windows.get(&seat) else {
            return self.config.max_messages_per_window;
        };
        if !state.initialized {
            return self.config.max_messages_per_window;
        }
        if now_tick.saturating_sub(state.window_start_tick) >= self.config.window_ticks {
            return self.config.max_messages_per_window;
        }
        self.config
            .max_messages_per_window
            .saturating_sub(state.count_in_window)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves both whisper recipient isolation (only sender and explicit target see payload;
    /// spectators and third-party seats never do) and anti-spoof sender seat binding.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_whisper_isolation_and_sender_binding() {
        let auth_present: bool = kani::any();
        let auth_idx: u8 = kani::any();
        let declared_idx: u8 = kani::any();
        let recipient_idx: u8 = kani::any();
        let viewer_present: bool = kani::any();
        let viewer_idx: u8 = kani::any();

        let bind_ok = is_sender_binding_valid(auth_present, auth_idx, declared_idx);
        if bind_ok {
            assert!(auth_present);
            assert!(auth_idx < COMMANDER_SEAT_COUNT);
            assert!(auth_idx == declared_idx);
        } else {
            assert!(!auth_present || auth_idx >= COMMANDER_SEAT_COUNT || auth_idx != declared_idx);
        }

        let visible = is_whisper_recipient_authorized(
            declared_idx,
            recipient_idx,
            viewer_present,
            viewer_idx,
        );
        if !viewer_present {
            assert!(!visible);
        } else if viewer_idx != declared_idx && viewer_idx != recipient_idx {
            assert!(!visible);
        } else if declared_idx < COMMANDER_SEAT_COUNT
            && recipient_idx < COMMANDER_SEAT_COUNT
            && viewer_idx < COMMANDER_SEAT_COUNT
        {
            assert!(visible);
        } else {
            assert!(!visible);
        }
    }

    /// Proves that the pure-integer fixed-window rate limiter fails closed on zero bounds,
    /// never exceeds `max_per_window`, and always resets when elapsed >= `window_ticks`.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_fixed_window_rate_limit_bounds() {
        let window_start: u64 = kani::any();
        let count: u32 = kani::any();
        let now_tick: u64 = kani::any();
        let window_ticks: u64 = kani::any();
        let max_per_window: u32 = kani::any();

        let (next_start, next_count, allowed) =
            eval_window_step(window_start, count, now_tick, window_ticks, max_per_window);

        if window_ticks == 0 || max_per_window == 0 {
            assert!(!allowed);
            assert!(next_start == window_start);
            assert!(next_count == count);
        } else {
            let expired = now_tick.saturating_sub(window_start) >= window_ticks;
            if expired {
                assert!(allowed);
                assert!(next_start == now_tick);
                assert!(next_count == 1);
            } else if count < max_per_window {
                assert!(allowed);
                assert!(next_start == window_start);
                assert!(next_count == count + 1);
                assert!(next_count <= max_per_window);
            } else {
                assert!(!allowed);
                assert!(next_start == window_start);
                assert!(next_count == count);
            }
        }
    }
}

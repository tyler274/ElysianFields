#![forbid(unsafe_code)]
//! Deterministic 4-player Commander table chat and secret alliance whispers.
//!
//! Features:
//! - Four channels: `PublicTable`, `Whisper { from, to }`, `Alliance { members }`,
//!   and `QuickCallout` (8 political callouts).
//! - Strict seat-level and spectator redaction (`project_for_seat`, `project_for_spectator`):
//!   mathematically excludes whispers and alliance messages where the viewer is neither
//!   sender, recipient, nor alliance member, with zero leaked text or target existence.
//! - Per-seat mute/squelch preferences and host-level sender squelching.
//! - Exact pure-integer token-bucket rate limiter (zero floats, zero rounding loss).
//! - Bounded `VecDeque` ring buffer (zero unbounded growth).
//! - Spoiler firewall rejecting forbidden future-arc terms and control characters.
//! - Deterministic FNV-1a 64-bit digests and lossless JSON round-trips.
//! - `wasm32-unknown-unknown` clean, `#![forbid(unsafe_code)]`.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod error;
pub mod firewall;
pub mod log;
pub mod rate_limit;
pub mod showcase;
pub mod spoiler_and_deal_audit;
pub mod types;
pub mod whisper_guard;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    ChatActionErrorEvent, ChatSeatVisibilityFilter, ChatSendMessageEvent, ChatSetViewerEvent,
    ChatTogglePrivacyModeEvent, ReplicatedPrivateChatEntry, ReplicatedPublicChatEntry,
    ServerOnlyChatSecret, TableChatHeaderText, TableChatHudRoot, TableChatRedactionMetrics,
    TableChatRow, TableChatWhispersBevyPlugin, TableChatWhispersState,
};
pub use error::TableChatError;
pub use firewall::{
    DEFAULT_MAX_MESSAGE_BYTES, DEFAULT_MAX_MESSAGE_CHARS, SpoilerFirewall, SpoilerRule,
    validate_message_text,
};
pub use log::{TableChatLog, verify_no_leak};
pub use rate_limit::{RateLimitConfig, SeatRateLimiter, TokenBucket};
pub use showcase::{
    TableChatShowcaseReport, showcase_table_chat_whispers, showcase_table_chat_whispers_json,
};
pub use spoiler_and_deal_audit::{
    AnteDealKind, AnteDealTerms, BurstClampState, CampaignBookGate, ChapterSpoilerFirewall,
    CollusionAuditConfig, CollusionAuditReport, DealAuditError, DealVisibilityMask,
    DealWhisperMessage, ProjectedDealWhisper, SeatPairWhisperStats, clamp_burst_refill,
    deal_whisper_visibility_mask, export_collusion_audit, normalize_obfuscated_text,
    project_deal_whisper_for_viewer,
};
pub use types::{
    COMMANDER_SEAT_COUNT, ChatChannel, ChatMessage, FNV1A_OFFSET_BASIS, FNV1A_PRIME,
    MAX_CHAT_JSON_BYTES, ProjectedChannel, ProjectedEntry, ProjectedFeed, QuickCallout,
    RedactedKind, SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId, SeatModerationPrefs, TableChatConfig,
    WhisperPrivacyMode, fnv1a_64, fnv1a_hex,
};
pub use whisper_guard::{
    DEFAULT_MAX_WHISPERS_PER_WINDOW, DEFAULT_WHISPER_WINDOW_TICKS, SeatWindowCounter,
    ValidatedWhisperEnvelope, WhisperEnvelopeDraft, WhisperGuardConfig, WhisperGuardError,
    WhisperIsolationGuard, WhisperSpoilerPolicy, WhisperViewerProjection, eval_window_step,
    is_sender_binding_valid, is_whisper_recipient_authorized, project_whisper_for_viewer,
};

#![forbid(unsafe_code)]
//! Core data types, channel definitions, redaction projections, and FNV-1a 64-bit hashing.

use crate::error::TableChatError;
use crate::firewall::{DEFAULT_MAX_MESSAGE_BYTES, DEFAULT_MAX_MESSAGE_CHARS};
use crate::rate_limit::RateLimitConfig;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// Standard Commander pod seat count.
pub const COMMANDER_SEAT_COUNT: u8 = 4;

/// Default bounded ring buffer capacity.
pub const DEFAULT_RING_CAPACITY: usize = 128;

/// Maximum accepted JSON payload size for `TableChatLog::from_json` and `ProjectedFeed::from_json`.
pub const MAX_CHAT_JSON_BYTES: usize = 1024 * 1024;

/// Canonical 64-bit FNV-1a constants re-exported from `ef-core`.
pub use ef_core::digest::{
    FNV1A_OFFSET_BASIS_64 as FNV1A_OFFSET_BASIS, FNV1A_PRIME_64 as FNV1A_PRIME,
};

/// Canonical seat constants for a 4-player Commander pod.
pub const SEAT_0: SeatId = SeatId(0);
pub const SEAT_1: SeatId = SeatId(1);
pub const SEAT_2: SeatId = SeatId(2);
pub const SEAT_3: SeatId = SeatId(3);

/// Validated seat identifier inside a 4-player Commander pod (`0..4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SeatId(u8);

impl SeatId {
    /// All four Commander pod seats in canonical order.
    pub const ALL: [SeatId; COMMANDER_SEAT_COUNT as usize] = [SEAT_0, SEAT_1, SEAT_2, SEAT_3];

    /// Constructs a validated `SeatId` in `0..4`.
    pub fn new(index: u8) -> Result<Self, TableChatError> {
        if index >= COMMANDER_SEAT_COUNT {
            return Err(TableChatError::InvalidSeat {
                index,
                max: COMMANDER_SEAT_COUNT,
            });
        }
        Ok(Self(index))
    }

    /// Returns the zero-based seat index (`0..4`).
    #[must_use]
    pub const fn index(self) -> u8 {
        self.0
    }
}

impl fmt::Display for SeatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Seat {}", self.0)
    }
}

/// The 8 political quick callouts for Commander tabletop signaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickCallout {
    Truce,
    Threat,
    NicePlay,
    BoardWipeWarning,
    PayTheTax,
    GoodGame,
    HoldPriority,
    Ready,
}

impl QuickCallout {
    /// Canonical ordered list of all 8 quick callouts.
    pub const ALL: [QuickCallout; 8] = [
        Self::Truce,
        Self::Threat,
        Self::NicePlay,
        Self::BoardWipeWarning,
        Self::PayTheTax,
        Self::GoodGame,
        Self::HoldPriority,
        Self::Ready,
    ];

    /// Stable wire tag.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Truce => "truce",
            Self::Threat => "threat",
            Self::NicePlay => "nice_play",
            Self::BoardWipeWarning => "board_wipe_warning",
            Self::PayTheTax => "pay_the_tax",
            Self::GoodGame => "good_game",
            Self::HoldPriority => "hold_priority",
            Self::Ready => "ready",
        }
    }

    /// Canonical display text emitted for the callout.
    #[must_use]
    pub const fn default_text(self) -> &'static str {
        match self {
            Self::Truce => "Proposing a truce.",
            Self::Threat => "Watch out for the threat on board!",
            Self::NicePlay => "Nice play!",
            Self::BoardWipeWarning => "Board wipe warning!",
            Self::PayTheTax => "Do you pay the tax?",
            Self::GoodGame => "Good game!",
            Self::HoldPriority => "Hold priority - I have a response.",
            Self::Ready => "Ready.",
        }
    }

    /// Whether this callout represents an active tabletop political signal.
    #[must_use]
    pub const fn is_political(self) -> bool {
        matches!(
            self,
            Self::Truce | Self::Threat | Self::BoardWipeWarning | Self::PayTheTax
        )
    }
}

/// Chat routing channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatChannel {
    /// Public table chat visible to all seats and spectators.
    PublicTable,
    /// Private 1-to-1 whisper visible ONLY to `from` and `to`.
    Whisper { from: SeatId, to: SeatId },
    /// Private alliance channel visible ONLY to listed `members`.
    Alliance { members: Vec<SeatId> },
    /// Public political quick callout with optional target seat.
    QuickCallout {
        callout: QuickCallout,
        target: Option<SeatId>,
    },
}

impl ChatChannel {
    /// Constructs a canonicalized `Alliance` channel (sorted, deduplicated, length >= 2).
    pub fn alliance(sender: SeatId, members: &[SeatId]) -> Result<Self, TableChatError> {
        let mut unique = BTreeSet::new();
        for &seat in members {
            if seat.index() >= COMMANDER_SEAT_COUNT {
                return Err(TableChatError::InvalidSeat {
                    index: seat.index(),
                    max: COMMANDER_SEAT_COUNT,
                });
            }
            let _inserted = unique.insert(seat);
        }
        if unique.len() < 2 {
            return Err(TableChatError::InvalidAlliance {
                reason: "alliance must contain at least 2 distinct seats".to_owned(),
            });
        }
        if !unique.contains(&sender) {
            return Err(TableChatError::InvalidAlliance {
                reason: format!("sender {sender} must belong to the alliance"),
            });
        }
        Ok(Self::Alliance {
            members: unique.into_iter().collect(),
        })
    }

    /// Returns whether `viewer` is authorized to read messages on this channel.
    ///
    /// Spectators pass `None`.
    #[must_use]
    pub fn is_authorized(&self, viewer: Option<SeatId>) -> bool {
        match self {
            Self::PublicTable | Self::QuickCallout { .. } => true,
            Self::Whisper { from, to } => {
                matches!(viewer, Some(seat) if seat == *from || seat == *to)
            }
            Self::Alliance { members } => {
                matches!(viewer, Some(seat) if members.contains(&seat))
            }
        }
    }

    /// Returns a stable tag string used for hashing and diagnostics.
    #[must_use]
    pub const fn tag(&self) -> &'static str {
        match self {
            Self::PublicTable => "public_table",
            Self::Whisper { .. } => "whisper",
            Self::Alliance { .. } => "alliance",
            Self::QuickCallout { .. } => "quick_callout",
        }
    }
}

/// Controls how unauthorized private messages (`Whisper` and `Alliance`) behave
/// during seat and spectator projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhisperPrivacyMode {
    /// Completely omit unauthorized private messages from the projected feed.
    /// Zero leaked text, zero leaked target, zero leaked sender, zero leaked existence.
    #[default]
    StrictHidden,
    /// Emit an opaque redacted envelope with zero text, zero sender, zero target,
    /// and zero member list.
    RedactedStub,
}

/// Configuration for a `TableChatLog`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableChatConfig {
    /// Maximum number of retained messages in the bounded ring buffer.
    pub ring_capacity: usize,
    /// Maximum message length in UTF-8 bytes.
    pub max_message_bytes: usize,
    /// Maximum message length in Unicode scalar values (`char`s).
    pub max_message_chars: usize,
    /// Privacy policy for unauthorized whispers and alliance messages.
    pub privacy_mode: WhisperPrivacyMode,
    /// Integer token-bucket rate limiter settings.
    pub rate_limit: RateLimitConfig,
}

impl Default for TableChatConfig {
    fn default() -> Self {
        Self {
            ring_capacity: DEFAULT_RING_CAPACITY,
            max_message_bytes: DEFAULT_MAX_MESSAGE_BYTES,
            max_message_chars: DEFAULT_MAX_MESSAGE_CHARS,
            privacy_mode: WhisperPrivacyMode::StrictHidden,
            rate_limit: RateLimitConfig::default(),
        }
    }
}

impl TableChatConfig {
    /// Validates all configuration bounds.
    pub fn validate(&self) -> Result<(), TableChatError> {
        if self.ring_capacity == 0 {
            return Err(TableChatError::InvalidBufferCapacity);
        }
        if self.max_message_bytes == 0 || self.max_message_chars == 0 {
            return Err(TableChatError::InvalidMessageLimits {
                max_bytes: self.max_message_bytes,
                max_chars: self.max_message_chars,
            });
        }
        self.rate_limit.validate()
    }
}

/// Internal stored chat message inside the authoritative ring buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Monotonic internal sequence number (never exposed to unauthorized projections).
    pub message_id: u64,
    /// Deterministic integer tick timestamp.
    pub tick: u64,
    /// Authoring seat.
    pub sender: SeatId,
    /// Target channel.
    pub channel: ChatChannel,
    /// Validated, spoiler-free message body.
    pub text: String,
}

/// Per-seat moderation preferences (viewer-local mutes and squelches).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SeatModerationPrefs {
    /// Other seats muted by this viewer.
    pub muted_seats: BTreeSet<SeatId>,
    /// When enabled, hides `QuickCallout` entries from this viewer's feed.
    pub squelch_callouts: bool,
    /// When enabled, hides incoming `Whisper` entries from this viewer's feed.
    pub squelch_incoming_whispers: bool,
}

/// Redacted stub classification (deliberately blurs whisper vs alliance).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactedKind {
    PrivateMessage,
}

/// Projected channel descriptor safe for delivery to a specific viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProjectedChannel {
    PublicTable,
    Whisper {
        from: SeatId,
        to: SeatId,
    },
    Alliance {
        members: Vec<SeatId>,
    },
    QuickCallout {
        callout: QuickCallout,
        target: Option<SeatId>,
    },
}

impl From<&ChatChannel> for ProjectedChannel {
    fn from(channel: &ChatChannel) -> Self {
        match channel {
            ChatChannel::PublicTable => Self::PublicTable,
            ChatChannel::Whisper { from, to } => Self::Whisper {
                from: *from,
                to: *to,
            },
            ChatChannel::Alliance { members } => Self::Alliance {
                members: members.clone(),
            },
            ChatChannel::QuickCallout { callout, target } => Self::QuickCallout {
                callout: *callout,
                target: *target,
            },
        }
    }
}

/// Single entry inside a seat- or spectator-projected feed.
///
/// Notice there is NO global `message_id` field, ensuring `StrictHidden` projections
/// cannot leak sequence gaps created by unseen whispers or alliance messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "visibility", rename_all = "snake_case")]
pub enum ProjectedEntry {
    /// Entry the viewer is fully authorized to read.
    Visible {
        display_index: u64,
        tick: u64,
        sender: SeatId,
        channel: ProjectedChannel,
        text: String,
    },
    /// Opaque stub emitted only in `WhisperPrivacyMode::RedactedStub`.
    /// Carries zero text, zero sender, zero target, and zero member information.
    Redacted {
        display_index: u64,
        tick: u64,
        redacted_kind: RedactedKind,
    },
}

/// Projection produced by `project_for_seat(viewer)` or `project_for_spectator()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedFeed {
    /// `Some(seat)` for a seated viewer, `None` for a spectator.
    pub viewer: Option<SeatId>,
    /// Privacy policy applied when constructing this feed.
    pub privacy_mode: WhisperPrivacyMode,
    /// Ordered projected entries with contiguous `display_index` starting at `0`.
    pub entries: Vec<ProjectedEntry>,
    /// Count of otherwise-authorized entries hidden by this viewer's mute/squelch prefs.
    /// Always `0` for spectators. Never counts unauthorized whispers.
    pub suppressed_by_mute_count: u64,
    /// Deterministic FNV-1a 64-bit digest over all fields of this projection.
    pub digest: u64,
}

impl ProjectedFeed {
    /// Computes the canonical FNV-1a 64-bit digest for this projection.
    #[must_use]
    pub fn compute_digest(
        viewer: Option<SeatId>,
        privacy_mode: WhisperPrivacyMode,
        entries: &[ProjectedEntry],
        suppressed_by_mute_count: u64,
    ) -> u64 {
        let mut h = ef_core::digest::Fnv1a64Hasher::new();
        match viewer {
            Some(seat) => {
                h.write_u8(1);
                h.write_u8(seat.index());
            }
            None => h.write_u8(0),
        }
        h.write_str(match privacy_mode {
            WhisperPrivacyMode::StrictHidden => "strict_hidden",
            WhisperPrivacyMode::RedactedStub => "redacted_stub",
        });
        h.write_u64(suppressed_by_mute_count);
        h.write_u64(entries.len() as u64);
        for entry in entries {
            match entry {
                ProjectedEntry::Visible {
                    display_index,
                    tick,
                    sender,
                    channel,
                    text,
                } => {
                    h.write_u8(1);
                    h.write_u64(*display_index);
                    h.write_u64(*tick);
                    h.write_u8(sender.index());
                    match channel {
                        ProjectedChannel::PublicTable => h.write_str("public_table"),
                        ProjectedChannel::Whisper { from, to } => {
                            h.write_str("whisper");
                            h.write_u8(from.index());
                            h.write_u8(to.index());
                        }
                        ProjectedChannel::Alliance { members } => {
                            h.write_str("alliance");
                            h.write_u64(members.len() as u64);
                            for member in members {
                                h.write_u8(member.index());
                            }
                        }
                        ProjectedChannel::QuickCallout { callout, target } => {
                            h.write_str("quick_callout");
                            h.write_str(callout.as_str());
                            match target {
                                Some(seat) => {
                                    h.write_u8(1);
                                    h.write_u8(seat.index());
                                }
                                None => h.write_u8(0),
                            }
                        }
                    }
                    h.write_str(text);
                }
                ProjectedEntry::Redacted {
                    display_index,
                    tick,
                    redacted_kind,
                } => {
                    h.write_u8(2);
                    h.write_u64(*display_index);
                    h.write_u64(*tick);
                    match redacted_kind {
                        RedactedKind::PrivateMessage => h.write_str("private_message"),
                    }
                }
            }
        }
        h.finish()
    }

    /// Lowercase 16-char hex string representation of `digest`.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        fnv1a_hex(self.digest)
    }

    /// Serializes this projection to JSON.
    pub fn to_json(&self) -> Result<String, TableChatError> {
        serde_json::to_string(self).map_err(|e| TableChatError::Json(e.to_string()))
    }

    /// Deserializes a projection from JSON and verifies its embedded digest.
    pub fn from_json(json: &str) -> Result<Self, TableChatError> {
        if json.len() > MAX_CHAT_JSON_BYTES {
            return Err(TableChatError::Json(format!(
                "projected feed json length {} exceeds limit {MAX_CHAT_JSON_BYTES}",
                json.len()
            )));
        }
        let feed: Self =
            serde_json::from_str(json).map_err(|e| TableChatError::Json(e.to_string()))?;
        let expected = Self::compute_digest(
            feed.viewer,
            feed.privacy_mode,
            &feed.entries,
            feed.suppressed_by_mute_count,
        );
        if feed.digest != expected {
            return Err(TableChatError::Json(format!(
                "projected feed digest mismatch: got {:016x}, expected {:016x}",
                feed.digest, expected
            )));
        }
        Ok(feed)
    }
}

/// Canonical 64-bit FNV-1a digest helpers re-exported from `ef-core`.
pub use ef_core::digest::{fnv1a_64, fnv1a_hex_u64 as fnv1a_hex};

//! Exact `EFNT` v1 length-prefixed binary/JSON wire codec with FNV-1a checksums.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::types::LobbySnapshot;

/// Four-byte magic prefix identifying an `EFNT` wire frame.
pub const FRAME_MAGIC: [u8; 4] = *b"EFNT";

/// Current wire protocol version enforced fail-closed by the decoder.
pub const PROTOCOL_VERSION: u16 = 1;

/// Byte length of header bytes covered (alongside payload) by the FNV-1a checksum.
pub const HEADER_PREFIX_LEN: usize = 28;

/// Fixed byte length of the binary [`FrameHeader`].
///
/// Layout (little-endian):
/// - `[0..4]`: magic (`"EFNT"`)
/// - `[4..6]`: `protocol_version` (`u16`)
/// - `[6]`: `seat_id` (`0..=3` for client seats, `0xFF` for server/unassigned)
/// - `[7]`: `channel_id` (`u8`)
/// - `[8..16]`: `seq` (`u64`)
/// - `[16..24]`: `ack` (`u64`)
/// - `[24..28]`: `payload_len` (`u32`)
/// - `[28..36]`: `checksum` (`u64`, FNV-1a 64-bit over header `[0..28]` + payload bytes)
pub const HEADER_LEN: usize = 36;

/// Default maximum permitted JSON payload length per frame (64 KiB).
pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024;

/// Maximum permitted structural JSON nesting depth (`{` / `[`) for wire frames.
pub const MAX_JSON_NESTING_DEPTH: usize = 32;

/// Maximum seats in a Commander pod.
pub const POD_SEAT_COUNT: usize = 4;

/// Sentinel `seat_id` denoting an authoritative server or pre-join client origin.
pub const SERVER_SEAT_ID: u8 = 0xFF;

/// Channel ID for authoritative sync/game command and snapshot envelopes.
pub const CHANNEL_SYNC: u8 = 0;

/// Channel ID for transport control frames (join, ready, reconnect, ping, disconnect).
pub const CHANNEL_CONTROL: u8 = 3;

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Errors produced by `EFNT` framing, TCP transport, auth, and pod lifecycle operations.
#[derive(Debug, Error)]
pub enum TcpNetError {
    /// Underlying OS socket I/O error.
    #[error("tcp i/o error: {0}")]
    Io(#[from] std::io::Error),
    /// Frame buffer is shorter than the fixed header length.
    #[error("frame too short: got {actual} bytes, minimum {min}")]
    FrameTooShort {
        /// Bytes available.
        actual: usize,
        /// Minimum required bytes.
        min: usize,
    },
    /// Frame magic did not equal `"EFNT"`.
    #[error("bad frame magic: got {got:?}, expected \"EFNT\"")]
    BadMagic {
        /// Four magic bytes read from the stream.
        got: [u8; 4],
    },
    /// Wire protocol version mismatch.
    #[error("unsupported protocol version: expected {expected}, got {got}")]
    UnsupportedVersion {
        /// Supported version.
        expected: u16,
        /// Received version.
        got: u16,
    },
    /// Seat ID was neither `0..4` nor [`SERVER_SEAT_ID`].
    #[error("invalid seat id: {got}")]
    InvalidSeatId {
        /// Offending seat identifier.
        got: u8,
    },
    /// Channel ID was not one of the recognized `CHANNEL_*` constants.
    #[error("invalid channel id: {got}")]
    InvalidChannelId {
        /// Offending channel identifier.
        got: u8,
    },
    /// Frame payload exceeded the configured maximum byte length.
    #[error("payload too large: {actual} bytes exceeds max {max}")]
    PayloadTooLarge {
        /// Declared payload byte length.
        actual: usize,
        /// Configured ceiling.
        max: usize,
    },
    /// Payload bytes ended before `header.payload_len`.
    #[error("truncated payload: expected {expected} bytes, got {actual}")]
    TruncatedPayload {
        /// Declared payload byte length.
        expected: usize,
        /// Bytes actually present.
        actual: usize,
    },
    /// FNV-1a checksum validation failed.
    #[error("checksum mismatch: expected {expected:#018x}, computed {actual:#018x}")]
    ChecksumMismatch {
        /// Checksum encoded in the frame header.
        expected: u64,
        /// Checksum computed over header prefix + payload.
        actual: u64,
    },
    /// Channel ID carried by the frame header did not match the decoded message variant.
    #[error("channel mismatch: header declared {got}, message requires {expected}")]
    ChannelMismatch {
        /// Expected channel for the decoded message variant.
        expected: u8,
        /// Channel declared in the frame header.
        got: u8,
    },
    /// JSON payload exceeded the maximum allowed structural nesting depth.
    #[error("json nesting depth {actual} exceeds max {max}")]
    JsonNestingTooDeep {
        /// Observed nesting depth.
        actual: usize,
        /// Configured ceiling.
        max: usize,
    },
    /// JSON payload could not be serialized or deserialized.
    #[error("invalid json payload: {0}")]
    InvalidJson(#[from] serde_json::Error),
    /// Invalid configuration or protocol state transition.
    #[error("protocol error: {0}")]
    Protocol(String),
    /// Client attempted to send on a closed or disconnected session.
    #[error("not connected")]
    NotConnected,
}

/// Fixed-size 36-byte binary header prepended to every `EFNT` wire frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameHeader {
    /// Wire protocol version; must equal [`PROTOCOL_VERSION`].
    pub protocol_version: u16,
    /// Origin seat (`0..=3`) or [`SERVER_SEAT_ID`] (`0xFF`).
    pub seat_id: u8,
    /// Logical channel identifier (`CHANNEL_SYNC` or `CHANNEL_CONTROL`).
    pub channel_id: u8,
    /// Sender-assigned monotonic sequence number.
    pub seq: u64,
    /// Highest contiguous sequence acknowledged by the sender.
    pub ack: u64,
    /// Byte length of the serialized JSON payload following this header.
    pub payload_len: u32,
    /// FNV-1a 64-bit checksum over header bytes `[0..28]` + payload bytes.
    pub checksum: u64,
}

impl FrameHeader {
    /// Serializes header bytes `[0..28]` (everything prior to the checksum field).
    #[must_use]
    pub fn prefix_bytes(&self) -> [u8; HEADER_PREFIX_LEN] {
        let mut out = [0u8; HEADER_PREFIX_LEN];
        out[0..4].copy_from_slice(&FRAME_MAGIC);
        out[4..6].copy_from_slice(&self.protocol_version.to_le_bytes());
        out[6] = self.seat_id;
        out[7] = self.channel_id;
        out[8..16].copy_from_slice(&self.seq.to_le_bytes());
        out[16..24].copy_from_slice(&self.ack.to_le_bytes());
        out[24..28].copy_from_slice(&self.payload_len.to_le_bytes());
        out
    }

    /// Serializes the full 36-byte header including magic and checksum.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        out[0..HEADER_PREFIX_LEN].copy_from_slice(&self.prefix_bytes());
        out[HEADER_PREFIX_LEN..HEADER_LEN].copy_from_slice(&self.checksum.to_le_bytes());
        out
    }

    /// Parses and validates structural invariants from the first [`HEADER_LEN`] bytes.
    pub fn from_bytes(bytes: &[u8], max_payload_bytes: usize) -> Result<Self, TcpNetError> {
        if bytes.len() < HEADER_LEN {
            return Err(TcpNetError::FrameTooShort {
                actual: bytes.len(),
                min: HEADER_LEN,
            });
        }
        let mut magic = [0u8; 4];
        magic.copy_from_slice(&bytes[0..4]);
        if magic != FRAME_MAGIC {
            return Err(TcpNetError::BadMagic { got: magic });
        }

        let protocol_version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if protocol_version != PROTOCOL_VERSION {
            return Err(TcpNetError::UnsupportedVersion {
                expected: PROTOCOL_VERSION,
                got: protocol_version,
            });
        }

        let seat_id = bytes[6];
        validate_seat_id(seat_id)?;

        let channel_id = bytes[7];
        validate_channel_id(channel_id)?;
        let seq = u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]);
        let ack = u64::from_le_bytes([
            bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23],
        ]);
        let payload_len = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        if payload_len as usize > max_payload_bytes {
            return Err(TcpNetError::PayloadTooLarge {
                actual: payload_len as usize,
                max: max_payload_bytes,
            });
        }
        let checksum = u64::from_le_bytes([
            bytes[28], bytes[29], bytes[30], bytes[31], bytes[32], bytes[33], bytes[34], bytes[35],
        ]);

        Ok(Self {
            protocol_version,
            seat_id,
            channel_id,
            seq,
            ack,
            payload_len,
            checksum,
        })
    }
}

/// Validates that `seat_id` identifies a pod seat (`0..4`) or [`SERVER_SEAT_ID`] (`0xFF`).
pub fn validate_seat_id(seat_id: u8) -> Result<(), TcpNetError> {
    if seat_id == SERVER_SEAT_ID || usize::from(seat_id) < POD_SEAT_COUNT {
        Ok(())
    } else {
        Err(TcpNetError::InvalidSeatId { got: seat_id })
    }
}

/// Validates that `channel_id` is a recognized logical channel ([`CHANNEL_SYNC`] or [`CHANNEL_CONTROL`]).
pub fn validate_channel_id(channel_id: u8) -> Result<(), TcpNetError> {
    if channel_id == CHANNEL_SYNC || channel_id == CHANNEL_CONTROL {
        Ok(())
    } else {
        Err(TcpNetError::InvalidChannelId { got: channel_id })
    }
}

/// Scans a JSON payload byte slice in O(n) with zero allocations and rejects
/// objects/arrays nested deeper than `max_depth` before invoking `serde_json`.
pub fn validate_json_nesting_depth(payload: &[u8], max_depth: usize) -> Result<(), TcpNetError> {
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut escaped = false;
    for &byte in payload {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth = depth.saturating_add(1);
                if depth > max_depth {
                    return Err(TcpNetError::JsonNestingTooDeep {
                        actual: depth,
                        max: max_depth,
                    });
                }
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Returns `true` if `ch` is a forbidden control, zero-width, or Unicode BiDi spoofing character.
#[must_use]
pub fn is_forbidden_display_char(ch: char) -> bool {
    ef_core::spoiler_norm::is_control_or_invisible_char(ch)
}

/// Trims and validates a user-supplied display or identifier field against length,
/// ASCII control characters, and Unicode zero-width / BiDi spoofing characters.
pub fn validate_display_text<'a>(
    raw: &'a str,
    field_name: &str,
    max_bytes: usize,
) -> Result<&'a str, String> {
    if raw.chars().any(is_forbidden_display_char) {
        return Err(format!(
            "{field_name} contains forbidden control or bidirectional formatting characters"
        ));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > max_bytes {
        return Err(format!("{field_name} must be 1..={max_bytes} bytes"));
    }
    Ok(trimmed)
}

/// Computes the canonical FNV-1a 64-bit checksum over header `[0..28]` and payload bytes.
#[must_use]
pub fn compute_frame_checksum(header: &FrameHeader, payload: &[u8]) -> u64 {
    let hash = ef_core::digest::fnv1a_64_update(
        ef_core::digest::FNV1A_OFFSET_BASIS_64,
        &header.prefix_bytes(),
    );
    ef_core::digest::fnv1a_64_update(hash, payload)
}

/// Validated wire message exchanged over an `EFNT` TCP connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WireMessage {
    /// Client request to join an open seat in the pod.
    Join {
        /// Display name requested by the player.
        name: String,
        /// Selected Commander deck identifier.
        deck_id: String,
    },
    /// Client toggle for lobby readiness.
    SetReady {
        /// Ready state requested by the player.
        ready: bool,
    },
    /// Client request to start the match.
    StartMatch,
    /// Client request to restart a finished pod as a fresh rematch.
    RequestRematch,
    /// Client request to broadcast a Politics deal/goad/crown action to the pod.
    PoliticsAction {
        /// Validated JSON object payload describing the politics action.
        payload_json: String,
    },
    /// Lobby admin (seat 0 / host) request to update the active format and Rule-0 overrides.
    UpdateLobbyRuleset {
        /// Proposed ruleset/Rule-0 JSON payload.
        ruleset_json: String,
    },
    /// Client request to submit a custom decklist for server-side format validation.
    SubmitCustomDeck {
        /// Custom deck submission JSON payload.
        deck_json: String,
    },
    /// Client gameplay command JSON routed to `PodCommandHandler::on_command`.
    Command {
        /// Opaque command payload JSON.
        payload_json: String,
    },
    /// Client request to resume an existing seat using its issued reconnect token.
    Reconnect {
        /// Previously assigned seat index (`0..4`).
        seat: u8,
        /// Per-seat secret reconnect token issued in `Welcome`.
        token: String,
    },
    /// Keepalive ping carrying an arbitrary caller nonce.
    Ping {
        /// Caller-supplied nonce echoed in `Pong`.
        nonce: u64,
    },
    /// Graceful client departure notice.
    Leave,
    /// Server response acknowledging a successful `Join`.
    Welcome {
        /// Assigned seat index (`0..4`).
        seat: u8,
        /// Secret token required to reconnect to `seat`.
        reconnect_token: String,
        /// Current pod lobby state.
        lobby: LobbySnapshot,
    },
    /// Server response acknowledging a verified `Reconnect`.
    Reconnected {
        /// Reclaimed seat index (`0..4`).
        seat: u8,
        /// Active reconnect token for this seat.
        reconnect_token: String,
        /// Current pod lobby state.
        lobby: LobbySnapshot,
        /// Whether the match has already started.
        match_started: bool,
        /// Latest redacted snapshot JSON for `seat` when `match_started` is true.
        snapshot_json: Option<String>,
    },
    /// Server broadcast whenever lobby membership, readiness, or match state changes.
    LobbyUpdate {
        /// Current pod lobby state.
        lobby: LobbySnapshot,
    },
    /// Server per-seat notification when the match begins.
    MatchStarted {
        /// Strictly per-seat redacted initial snapshot JSON.
        snapshot_json: String,
    },
    /// Server per-seat state snapshot emitted after a command or bot step.
    Snapshot {
        /// Monotonic authoritative server snapshot sequence.
        seq: u64,
        /// Strictly per-seat redacted snapshot JSON.
        snapshot_json: String,
    },
    /// Server rejection of a client gameplay command or start request.
    CommandRejected {
        /// Human-readable reason explaining the rejection.
        reason: String,
    },
    /// Server broadcast of the active format and Rule-0 overrides.
    RulesetUpdated {
        /// Effective ruleset JSON payload.
        ruleset_json: String,
    },
    /// Server broadcast confirming a custom deck passed format validation.
    CustomDeckAccepted {
        /// Seat index whose deck was accepted.
        seat: u8,
        /// Assigned deck identifier slug.
        deck_id: String,
        /// Human-readable deck title.
        deck_name: String,
    },
    /// Server notice that another connected seat disconnected.
    PeerDisconnected {
        /// Seat index that disconnected.
        seat: u8,
    },
    /// Server notice that a previously disconnected seat reconnected.
    PeerReconnected {
        /// Seat index that reconnected.
        seat: u8,
    },
    /// Server broadcast carrying a seat-authenticated Politics action.
    PoliticsBroadcast {
        /// Authenticated originating seat index (`0..4`).
        from_seat: u8,
        /// Validated JSON object payload emitted by `from_seat`.
        payload_json: String,
    },
    /// Server echo responding to `Ping`.
    Pong {
        /// Echoed nonce from `Ping`.
        nonce: u64,
    },
    /// Server fatal or framing/auth error notice prior to closing a bad connection.
    Error {
        /// Human-readable error detail.
        message: String,
    },
    /// Server notice emitted during graceful shutdown.
    ServerShuttingDown,
}

impl WireMessage {
    /// Returns the default `EFNT` logical channel ID for this message variant.
    #[must_use]
    pub const fn channel_id(&self) -> u8 {
        match self {
            Self::Command { .. } | Self::MatchStarted { .. } | Self::Snapshot { .. } => {
                CHANNEL_SYNC
            }
            Self::Join { .. }
            | Self::SetReady { .. }
            | Self::StartMatch
            | Self::RequestRematch
            | Self::PoliticsAction { .. }
            | Self::UpdateLobbyRuleset { .. }
            | Self::SubmitCustomDeck { .. }
            | Self::Reconnect { .. }
            | Self::Ping { .. }
            | Self::Leave
            | Self::Welcome { .. }
            | Self::Reconnected { .. }
            | Self::LobbyUpdate { .. }
            | Self::CommandRejected { .. }
            | Self::RulesetUpdated { .. }
            | Self::CustomDeckAccepted { .. }
            | Self::PeerDisconnected { .. }
            | Self::PeerReconnected { .. }
            | Self::PoliticsBroadcast { .. }
            | Self::Pong { .. }
            | Self::Error { .. }
            | Self::ServerShuttingDown => CHANNEL_CONTROL,
        }
    }
}

/// Decoded `EFNT` wire frame containing its validated header and typed message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireFrame {
    /// Validated 36-byte header.
    pub header: FrameHeader,
    /// Deserialized message payload.
    pub message: WireMessage,
}

/// Encodes a raw byte payload into an `EFNT` frame with validated checksum and length.
pub fn encode_raw_frame(
    seat_id: u8,
    channel_id: u8,
    seq: u64,
    ack: u64,
    payload: &[u8],
    max_payload_bytes: usize,
) -> Result<Vec<u8>, TcpNetError> {
    validate_seat_id(seat_id)?;
    validate_channel_id(channel_id)?;
    if payload.len() > max_payload_bytes {
        return Err(TcpNetError::PayloadTooLarge {
            actual: payload.len(),
            max: max_payload_bytes,
        });
    }
    let payload_len =
        u32::try_from(payload.len()).map_err(|_overflow| TcpNetError::PayloadTooLarge {
            actual: payload.len(),
            max: max_payload_bytes,
        })?;
    let mut header = FrameHeader {
        protocol_version: PROTOCOL_VERSION,
        seat_id,
        channel_id,
        seq,
        ack,
        payload_len,
        checksum: 0,
    };
    header.checksum = compute_frame_checksum(&header, payload);
    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    out.extend_from_slice(&header.to_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

/// Encodes a typed [`WireMessage`] into an `EFNT` frame.
pub fn encode_wire_frame(
    seat_id: u8,
    seq: u64,
    ack: u64,
    message: &WireMessage,
    max_payload_bytes: usize,
) -> Result<Vec<u8>, TcpNetError> {
    let payload = serde_json::to_vec(message)?;
    encode_raw_frame(
        seat_id,
        message.channel_id(),
        seq,
        ack,
        &payload,
        max_payload_bytes,
    )
}

/// Decodes a single raw `EFNT` frame from a complete byte slice, verifying checksum fail-closed.
pub fn decode_raw_frame(
    bytes: &[u8],
    max_payload_bytes: usize,
) -> Result<(FrameHeader, Vec<u8>), TcpNetError> {
    let header = FrameHeader::from_bytes(bytes, max_payload_bytes)?;
    let total_len = HEADER_LEN.checked_add(header.payload_len as usize).ok_or(
        TcpNetError::PayloadTooLarge {
            actual: header.payload_len as usize,
            max: max_payload_bytes,
        },
    )?;
    if bytes.len() < total_len {
        return Err(TcpNetError::TruncatedPayload {
            expected: header.payload_len as usize,
            actual: bytes.len().saturating_sub(HEADER_LEN),
        });
    }
    let payload = &bytes[HEADER_LEN..total_len];
    let computed = compute_frame_checksum(&header, payload);
    if computed != header.checksum {
        return Err(TcpNetError::ChecksumMismatch {
            expected: header.checksum,
            actual: computed,
        });
    }
    Ok((header, payload.to_vec()))
}

/// Decodes a typed [`WireFrame`] from a complete byte slice.
pub fn decode_wire_frame(bytes: &[u8], max_payload_bytes: usize) -> Result<WireFrame, TcpNetError> {
    let (header, payload) = decode_raw_frame(bytes, max_payload_bytes)?;
    validate_json_nesting_depth(&payload, MAX_JSON_NESTING_DEPTH)?;
    let message: WireMessage = serde_json::from_slice(&payload)?;
    let expected_channel = message.channel_id();
    if header.channel_id != expected_channel {
        return Err(TcpNetError::ChannelMismatch {
            expected: expected_channel,
            got: header.channel_id,
        });
    }
    Ok(WireFrame { header, message })
}

/// Attempts to parse the next complete `EFNT` frame from a streaming TCP read buffer.
///
/// Fails closed early on bad magic, unsupported protocol version, invalid seat ID, or
/// oversized payload declarations even before the full payload has arrived.
/// Returns `Ok(None)` when more bytes are still needed from the socket.
pub fn try_pop_frame(
    buf: &mut Vec<u8>,
    max_payload_bytes: usize,
) -> Result<Option<WireFrame>, TcpNetError> {
    if buf.len() >= 4 {
        let mut magic = [0u8; 4];
        magic.copy_from_slice(&buf[0..4]);
        if magic != FRAME_MAGIC {
            return Err(TcpNetError::BadMagic { got: magic });
        }
    }
    if buf.len() >= 6 {
        let version = u16::from_le_bytes([buf[4], buf[5]]);
        if version != PROTOCOL_VERSION {
            return Err(TcpNetError::UnsupportedVersion {
                expected: PROTOCOL_VERSION,
                got: version,
            });
        }
    }
    if buf.len() >= 7 {
        validate_seat_id(buf[6])?;
    }
    if buf.len() >= 8 {
        validate_channel_id(buf[7])?;
    }
    if buf.len() >= HEADER_PREFIX_LEN {
        let declared_len = u32::from_le_bytes([buf[24], buf[25], buf[26], buf[27]]) as usize;
        if declared_len > max_payload_bytes {
            return Err(TcpNetError::PayloadTooLarge {
                actual: declared_len,
                max: max_payload_bytes,
            });
        }
    }
    if buf.len() < HEADER_LEN {
        return Ok(None);
    }

    let header = FrameHeader::from_bytes(&buf[..HEADER_LEN], max_payload_bytes)?;
    let total_len = HEADER_LEN.checked_add(header.payload_len as usize).ok_or(
        TcpNetError::PayloadTooLarge {
            actual: header.payload_len as usize,
            max: max_payload_bytes,
        },
    )?;
    if buf.len() < total_len {
        return Ok(None);
    }

    let payload = &buf[HEADER_LEN..total_len];
    let computed = compute_frame_checksum(&header, payload);
    if computed != header.checksum {
        return Err(TcpNetError::ChecksumMismatch {
            expected: header.checksum,
            actual: computed,
        });
    }
    validate_json_nesting_depth(payload, MAX_JSON_NESTING_DEPTH)?;
    let message: WireMessage = serde_json::from_slice(payload)?;
    let expected_channel = message.channel_id();
    if header.channel_id != expected_channel {
        return Err(TcpNetError::ChannelMismatch {
            expected: expected_channel,
            got: header.channel_id,
        });
    }
    buf.drain(..total_len);
    Ok(Some(WireFrame { header, message }))
}

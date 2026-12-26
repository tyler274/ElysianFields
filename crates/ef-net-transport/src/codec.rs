//! Length-prefixed binary/JSON framed packet codec with strict fail-closed validation.

use std::collections::BTreeMap;

use ef_match_controller::fnv1a_64;
use ef_mtg_rules::PlayerId;
use ef_net_commander::{CommanderNetCommand, PublicTableState, SeatPrivateSnapshot};
use ef_net_session_sync::{SyncError, SyncPacket};
use ef_pvpve_betrayal_engine::{BetrayalEvent, RaidPhase};
use ef_roguelike_pvpve::RedactedPvPvEView;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Four-byte magic prefix identifying an `ef-net-transport` wire frame.
pub const FRAME_MAGIC: [u8; 4] = *b"EFNT";

/// Current wire protocol version enforced fail-closed by the decoder.
pub const PROTOCOL_VERSION: u16 = 1;

/// Fixed byte length of the binary [`PacketHeader`].
///
/// Layout (little-endian):
/// - `[0..4]`: magic (`"EFNT"`)
/// - `[4..6]`: `protocol_version` (`u16`)
/// - `[6]`: `seat_id` (`0..=3` for client seats, `0xFF` for server/broadcast)
/// - `[7]`: `channel_id` (`u8`)
/// - `[8..16]`: `seq` (`u64`)
/// - `[16..24]`: `ack` (`u64`)
/// - `[24..28]`: `payload_len` (`u32`)
/// - `[28..36]`: `checksum` (`u64`, FNV-1a 64-bit over header `[0..28]` + payload bytes)
pub const HEADER_LEN: usize = 36;

/// Maximum permitted JSON payload length per frame (64 KiB).
pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024;

/// Number of seats in a standard Commander / PvPvE transport pod.
pub const POD_SEAT_COUNT: usize = 4;

/// Sentinel `seat_id` denoting an authoritative server or broadcast origin.
pub const SERVER_SEAT_ID: u8 = 0xFF;

/// Channel ID for authoritative sync/session envelopes.
pub const CHANNEL_SYNC: u8 = 0;

/// Channel ID for raw `bevy_replicon` replication messages.
pub const CHANNEL_REPLICON: u8 = 1;

/// Channel ID for PvPvE raid frames and betrayal announcements.
pub const CHANNEL_PVPVE: u8 = 2;

/// Channel ID for transport control frames (acks, nacks, reconnects, disconnects).
pub const CHANNEL_CONTROL: u8 = 3;

/// Fixed-size binary header prepended to every length-prefixed JSON wire frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketHeader {
    /// Wire protocol version; must equal [`PROTOCOL_VERSION`].
    pub protocol_version: u16,
    /// Origin/target pod seat (`0..=3`) or [`SERVER_SEAT_ID`] (`0xFF`).
    pub seat_id: u8,
    /// Logical channel identifier (`CHANNEL_*`).
    pub channel_id: u8,
    /// Sender-assigned packet sequence number.
    pub seq: u64,
    /// Highest contiguous sequence acknowledged by the sender.
    pub ack: u64,
    /// Exact byte length of the serialized JSON payload following this header.
    pub payload_len: u32,
    /// FNV-1a 64-bit checksum over header bytes `[0..28]` concatenated with payload bytes.
    pub checksum: u64,
}

impl PacketHeader {
    /// Serializes header bytes `[0..28]` (everything prior to the checksum field).
    #[must_use]
    pub fn prefix_bytes(&self) -> [u8; 28] {
        let mut out = [0u8; 28];
        out[0..4].copy_from_slice(&FRAME_MAGIC);
        out[4..6].copy_from_slice(&self.protocol_version.to_le_bytes());
        out[6] = self.seat_id;
        out[7] = self.channel_id;
        out[8..16].copy_from_slice(&self.seq.to_le_bytes());
        out[16..24].copy_from_slice(&self.ack.to_le_bytes());
        out[24..28].copy_from_slice(&self.payload_len.to_le_bytes());
        out
    }

    /// Serializes the full 36-byte header including magic and FNV-1a checksum.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        out[0..28].copy_from_slice(&self.prefix_bytes());
        out[28..36].copy_from_slice(&self.checksum.to_le_bytes());
        out
    }

    /// Parses and validates header structural invariants from the first [`HEADER_LEN`] bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TransportError> {
        if bytes.len() < HEADER_LEN {
            return Err(TransportError::FrameTooShort {
                actual: bytes.len(),
                min: HEADER_LEN,
            });
        }
        let mut magic = [0u8; 4];
        magic.copy_from_slice(&bytes[0..4]);
        if magic != FRAME_MAGIC {
            return Err(TransportError::BadMagic { got: magic });
        }

        let protocol_version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if protocol_version != PROTOCOL_VERSION {
            return Err(TransportError::UnsupportedVersion {
                expected: PROTOCOL_VERSION,
                got: protocol_version,
            });
        }

        let seat_id = bytes[6];
        validate_seat_id(seat_id)?;

        let channel_id = bytes[7];
        let seq = u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]);
        let ack = u64::from_le_bytes([
            bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23],
        ]);
        let payload_len = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        if payload_len as usize > MAX_PAYLOAD_BYTES {
            return Err(TransportError::PayloadTooLarge {
                actual: payload_len as usize,
                max: MAX_PAYLOAD_BYTES,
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

/// Validates that `seat_id` identifies a pod seat (`0..4`) or the server (`0xFF`).
pub fn validate_seat_id(seat_id: u8) -> Result<(), TransportError> {
    if seat_id == SERVER_SEAT_ID || usize::from(seat_id) < POD_SEAT_COUNT {
        Ok(())
    } else {
        Err(TransportError::InvalidSeatId { got: seat_id })
    }
}

/// Computes the canonical FNV-1a 64-bit checksum over header `[0..28]` and payload bytes.
#[must_use]
pub fn compute_frame_checksum(header: &PacketHeader, payload: &[u8]) -> u64 {
    let mut buf = Vec::with_capacity(28 + payload.len());
    buf.extend_from_slice(&header.prefix_bytes());
    buf.extend_from_slice(payload);
    fnv1a_64(&buf)
}

/// Seat-redacted PvPvE raid snapshot safe for wire transmission to a single seat.
///
/// Never includes secret betrayal plans, secret tokens, or another seat's covert allegiance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PvPvERaidFramePayload {
    /// Raid session identifier.
    pub session_id: String,
    /// Seat receiving this redacted projection.
    pub viewer: PlayerId,
    /// Current raid lifecycle phase.
    pub phase: RaidPhase,
    /// Current shared boss HP.
    pub boss_hp: i32,
    /// Scaled maximum boss HP.
    pub boss_max_hp: u32,
    /// Public shared team vault gold.
    pub team_vault_gold: u32,
    /// Public bounty escrow gold.
    pub bounty_escrow_gold: u32,
    /// Public per-seat HP values keyed by `PlayerId`.
    pub seat_hp: BTreeMap<PlayerId, i32>,
    /// Public per-seat alive flags keyed by `PlayerId`.
    pub seat_alive: BTreeMap<PlayerId, bool>,
    /// Public overt betrayer once revealed (`None` while covert!).
    pub active_betrayer: Option<PlayerId>,
    /// Public betrayal event emitted upon overt reveal (`None` while covert!).
    pub overt_betrayal_event: Option<BetrayalEvent>,
    /// Emitted stage/audio announcement cues.
    pub emitted_cues: Vec<String>,
    /// Redacted `ef-roguelike-pvpve` allegiance and suspicion view for `viewer`.
    pub pvpve_view: RedactedPvPvEView,
    /// Redacted `ef-net-commander` seat snapshot (own hand visible, opponent hands & libraries hidden).
    pub seat_snapshot: SeatPrivateSnapshot,
    /// Authoritative FNV-1a digest of the server raid + table state at this sequence.
    pub state_digest: u64,
}

/// Typed wire payload carried inside every [`FramedPacket`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportPayload {
    /// Raw bytes emitted by `bevy_replicon` `ClientMessages` or `ServerMessages`.
    RepliconBytes {
        /// `bevy_replicon` channel identifier.
        replicon_channel: usize,
        /// Opaque replication message payload.
        bytes: Vec<u8>,
    },
    /// Client-to-server Commander/PvPvE command.
    Command(CommanderNetCommand),
    /// Public table summary broadcast to all seats.
    PublicTable(PublicTableState),
    /// Per-seat redacted Commander/PvPvE snapshot.
    SeatSnapshot(SeatPrivateSnapshot),
    /// Per-seat redacted delta/checkpoint sync packet from `ef-net-session-sync`.
    SyncFrame(SyncPacket),
    /// Per-seat redacted PvPvE raid frame with hidden role & hand redaction.
    PvPvERaidFrame(Box<PvPvERaidFramePayload>),
    /// Client reconnect request carrying its last contiguous acked seq and resume token.
    ReconnectRequest {
        /// Reconnecting seat index (`0..4`).
        seat_index: usize,
        /// Last contiguous sequence applied by the client before disconnect.
        last_acked_seq: u64,
        /// Deterministic token issued by `ResumeTokenStore`.
        resume_token: String,
    },
    /// Client request for server retransmission starting at a missing sequence number.
    NackRequest {
        /// Requesting seat index (`0..4`).
        seat_index: usize,
        /// First missing sequence number needed to restore contiguous order.
        missing_from_seq: u64,
    },
    /// Client acknowledgment confirming applied sequence and state digest.
    Ack {
        /// Acknowledging seat index (`0..4`).
        seat_index: usize,
        /// Highest contiguous sequence applied.
        acked_seq: u64,
        /// Client-computed state digest after applying `acked_seq`.
        state_digest: u64,
    },
    /// Notice emitted when a seat disconnects from the pod.
    DisconnectNotice {
        /// Disconnected seat index (`0..4`).
        seat_index: usize,
        /// Last sequence observed prior to disconnect.
        last_seq: u64,
    },
}

impl TransportPayload {
    /// Returns the default channel ID assigned to this payload variant.
    #[must_use]
    pub const fn default_channel(&self) -> u8 {
        match self {
            Self::RepliconBytes { .. } => CHANNEL_REPLICON,
            Self::PvPvERaidFrame(_) => CHANNEL_PVPVE,
            Self::ReconnectRequest { .. }
            | Self::NackRequest { .. }
            | Self::Ack { .. }
            | Self::DisconnectNotice { .. } => CHANNEL_CONTROL,
            Self::Command(_)
            | Self::PublicTable(_)
            | Self::SeatSnapshot(_)
            | Self::SyncFrame(_) => CHANNEL_SYNC,
        }
    }
}

/// Complete framed packet pairing a [`PacketHeader`] with a typed [`TransportPayload`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FramedPacket {
    /// Binary wire header containing version, seat, seq, ack, length, and checksum.
    pub header: PacketHeader,
    /// JSON-serialized typed payload.
    pub payload: TransportPayload,
}

impl FramedPacket {
    /// Constructs a new [`FramedPacket`] with an automatically computed length and checksum.
    pub fn new(
        seat_id: u8,
        seq: u64,
        ack: u64,
        payload: TransportPayload,
    ) -> Result<Self, TransportError> {
        validate_seat_id(seat_id)?;
        let channel_id = payload.default_channel();
        let json_bytes = serde_json::to_vec(&payload)
            .map_err(|err| TransportError::CodecJson(err.to_string()))?;
        if json_bytes.len() > MAX_PAYLOAD_BYTES {
            return Err(TransportError::PayloadTooLarge {
                actual: json_bytes.len(),
                max: MAX_PAYLOAD_BYTES,
            });
        }
        let payload_len = u32::try_from(json_bytes.len())
            .map_err(|err| TransportError::CodecJson(err.to_string()))?;
        let mut header = PacketHeader {
            protocol_version: PROTOCOL_VERSION,
            seat_id,
            channel_id,
            seq,
            ack,
            payload_len,
            checksum: 0,
        };
        header.checksum = compute_frame_checksum(&header, &json_bytes);
        Ok(Self { header, payload })
    }
}

/// Encodes a [`FramedPacket`] into a self-contained length-prefixed binary/JSON wire frame.
///
/// The header's `payload_len` and `checksum` are always recomputed from the serialized payload
/// so callers cannot accidentally emit mismatched metadata.
pub fn encode_frame(packet: &FramedPacket) -> Result<Vec<u8>, TransportError> {
    validate_seat_id(packet.header.seat_id)?;
    if packet.header.protocol_version != PROTOCOL_VERSION {
        return Err(TransportError::UnsupportedVersion {
            expected: PROTOCOL_VERSION,
            got: packet.header.protocol_version,
        });
    }
    let json_bytes = serde_json::to_vec(&packet.payload)
        .map_err(|err| TransportError::CodecJson(err.to_string()))?;
    if json_bytes.len() > MAX_PAYLOAD_BYTES {
        return Err(TransportError::PayloadTooLarge {
            actual: json_bytes.len(),
            max: MAX_PAYLOAD_BYTES,
        });
    }
    let payload_len = u32::try_from(json_bytes.len())
        .map_err(|err| TransportError::CodecJson(err.to_string()))?;
    let mut header = packet.header;
    header.payload_len = payload_len;
    header.checksum = compute_frame_checksum(&header, &json_bytes);

    let mut frame = Vec::with_capacity(HEADER_LEN + json_bytes.len());
    frame.extend_from_slice(&header.to_bytes());
    frame.extend_from_slice(&json_bytes);
    Ok(frame)
}

/// Decodes and strictly validates a single length-prefixed wire frame.
///
/// Rejects truncated frames, trailing bytes, bad magic, unsupported protocol versions,
/// invalid seat IDs, oversized payloads, checksum mismatches, and malformed JSON payloads.
pub fn decode_frame(bytes: &[u8]) -> Result<FramedPacket, TransportError> {
    let header = PacketHeader::from_bytes(bytes)?;
    let expected_total = HEADER_LEN.checked_add(header.payload_len as usize).ok_or(
        TransportError::PayloadTooLarge {
            actual: usize::MAX,
            max: MAX_PAYLOAD_BYTES,
        },
    )?;
    if bytes.len() != expected_total {
        return Err(TransportError::LengthMismatch {
            expected: expected_total,
            actual: bytes.len(),
        });
    }
    let payload_bytes = &bytes[HEADER_LEN..expected_total];
    let computed = compute_frame_checksum(&header, payload_bytes);
    if computed != header.checksum {
        return Err(TransportError::ChecksumMismatch {
            expected: header.checksum,
            actual: computed,
        });
    }
    let payload: TransportPayload = serde_json::from_slice(payload_bytes)
        .map_err(|err| TransportError::CodecJson(err.to_string()))?;
    Ok(FramedPacket { header, payload })
}

/// Encodes a slice of packets back-to-back into a single length-prefixed byte stream.
pub fn encode_stream(packets: &[FramedPacket]) -> Result<Vec<u8>, TransportError> {
    let mut stream = Vec::new();
    for pkt in packets {
        let frame = encode_frame(pkt)?;
        stream.extend_from_slice(&frame);
    }
    Ok(stream)
}

/// Decodes back-to-back length-prefixed wire frames from `stream`, failing closed on any error.
pub fn decode_stream(stream: &[u8]) -> Result<Vec<FramedPacket>, TransportError> {
    let mut packets = Vec::new();
    let mut offset = 0usize;
    while offset < stream.len() {
        let remaining = &stream[offset..];
        let header = PacketHeader::from_bytes(remaining)?;
        let frame_len = HEADER_LEN.checked_add(header.payload_len as usize).ok_or(
            TransportError::PayloadTooLarge {
                actual: usize::MAX,
                max: MAX_PAYLOAD_BYTES,
            },
        )?;
        if remaining.len() < frame_len {
            return Err(TransportError::LengthMismatch {
                expected: frame_len,
                actual: remaining.len(),
            });
        }
        let pkt = decode_frame(&remaining[..frame_len])?;
        packets.push(pkt);
        offset += frame_len;
    }
    Ok(packets)
}

/// Typed errors raised by the framed packet codec, fault injector, and pod transport loop.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TransportError {
    /// Wire buffer shorter than the fixed 36-byte header.
    #[error("frame too short: got {actual} bytes, minimum {min}")]
    FrameTooShort {
        /// Observed byte count.
        actual: usize,
        /// Minimum header size.
        min: usize,
    },
    /// Magic prefix did not match [`FRAME_MAGIC`].
    #[error("bad frame magic: got {got:?}, expected {FRAME_MAGIC:?}")]
    BadMagic {
        /// Observed 4-byte prefix.
        got: [u8; 4],
    },
    /// Frame protocol version does not match [`PROTOCOL_VERSION`].
    #[error("unsupported protocol version: expected {expected}, got {got}")]
    UnsupportedVersion {
        /// Supported version.
        expected: u16,
        /// Observed version.
        got: u16,
    },
    /// Seat ID was neither a valid pod seat (`0..4`) nor [`SERVER_SEAT_ID`].
    #[error("invalid seat id: {got}")]
    InvalidSeatId {
        /// Observed seat identifier.
        got: u8,
    },
    /// Payload exceeded [`MAX_PAYLOAD_BYTES`].
    #[error("payload too large: {actual} bytes exceeds max {max}")]
    PayloadTooLarge {
        /// Attempted or declared payload size.
        actual: usize,
        /// Maximum permitted payload size.
        max: usize,
    },
    /// Total frame byte length disagreed with header `payload_len`.
    #[error("frame length mismatch: expected {expected} bytes, got {actual}")]
    LengthMismatch {
        /// Header-declared total length.
        expected: usize,
        /// Actual slice length.
        actual: usize,
    },
    /// FNV-1a checksum did not match header contents and payload bytes.
    #[error("checksum mismatch: header {expected:#018x}, computed {actual:#018x}")]
    ChecksumMismatch {
        /// Checksum recorded in the wire header.
        expected: u64,
        /// Recomputed FNV-1a checksum.
        actual: u64,
    },
    /// Payload JSON serialization or deserialization failed.
    #[error("json codec error: {0}")]
    CodecJson(String),
    /// Frame carried an unauthorized or leaked hidden-information payload.
    #[error("redaction leak detected for viewer seat {viewer_seat}: {detail}")]
    RedactionLeak {
        /// Viewer seat that would have observed the leak.
        viewer_seat: usize,
        /// Diagnostic description of the leaked datum.
        detail: String,
    },
    /// Reconnect request was rejected due to invalid token or seat state.
    #[error("reconnect rejected for seat {seat_index}: {reason}")]
    ReconnectRejected {
        /// Reconnecting seat index.
        seat_index: usize,
        /// Rejection reason.
        reason: String,
    },
    /// Underlying `ef-net-session-sync` error.
    #[error("session sync error: {0}")]
    Sync(#[from] SyncError),
    /// Underlying `ef-commander-lobby` error.
    #[error("lobby error: {0}")]
    Lobby(String),
    /// Underlying `ef-net-commander` error.
    #[error("net command error: {0}")]
    NetCommand(String),
    /// Underlying `ef-pvpve-betrayal-engine` error.
    #[error("pvpve raid error: {0}")]
    Raid(String),
    /// Final report or client state failed digest convergence verification.
    #[error("state desync for seat {seat_index}: expected {expected:#018x}, got {actual:#018x}")]
    StateDesync {
        /// Divergent seat index.
        seat_index: usize,
        /// Authoritative server digest.
        expected: u64,
        /// Observed client digest.
        actual: u64,
    },
    /// Unrecoverable missing frame gap remained after retransmission.
    #[error("missing sequence gap for seat {seat_index}: expected {expected}, got {actual}")]
    SequenceGap {
        /// Seat index with unresolved gap.
        seat_index: usize,
        /// Next expected contiguous sequence.
        expected: u64,
        /// Next sequence actually present.
        actual: u64,
    },
    /// Report JSON serialization failed.
    #[error("failed to serialize transport report: {0}")]
    SerializeReport(String),
}

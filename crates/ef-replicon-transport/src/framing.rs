//! `EFNT`-compatible length-prefixed framing for `bevy_replicon` channels and control messages.

use ef_commander_tcp_net::{
    CHANNEL_CONTROL, CHANNEL_SYNC, FRAME_MAGIC, FrameHeader, HEADER_LEN, HEADER_PREFIX_LEN,
    MAX_PAYLOAD_BYTES, POD_SEAT_COUNT, PROTOCOL_VERSION, SERVER_SEAT_ID, TcpNetError,
    compute_frame_checksum, decode_raw_frame, encode_raw_frame, validate_channel_id,
    validate_seat_id,
};
use serde::{Deserialize, Serialize};

use crate::error::TransportError;

/// Default maximum permitted payload bytes per `EFNT` envelope (64 KiB).
pub const DEFAULT_MAX_FRAME_BYTES: usize = MAX_PAYLOAD_BYTES;

/// Hard ceiling for configurable `max_frame_bytes` (1 MiB) matching WebSocket gateway limits.
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;

/// Default maximum accumulated unread bytes per connection before closing fail-closed.
pub const DEFAULT_MAX_INBOUND_BUFFER_BYTES: usize = 256 * 1024;

/// Fixed prefix length inside an `EFNT` `CHANNEL_SYNC` payload carrying the `u16` Replicon channel ID.
pub const DATA_CHANNEL_PREFIX_LEN: usize = 2;

/// Control messages transmitted on `EFNT` [`CHANNEL_CONTROL`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlMessage {
    /// Initial client handshake presenting an auth token and optional seat preference.
    AuthHello {
        /// Secret handshake auth token.
        token: String,
        /// Optional preferred seat index (`0..max_seats`).
        requested_seat: Option<u8>,
        /// Optional human-readable player or client label.
        client_label: String,
    },
    /// Authoritative server confirmation of an initial handshake.
    AuthAccepted {
        /// Persistent Replicon `NetworkId` value assigned to this binding.
        network_id: u64,
        /// Assigned pod seat index (`0..4`).
        seat: u8,
        /// Secret reconnect token required to reclaim this seat after disconnect.
        reconnect_token: String,
        /// Current authoritative server tick value for diagnostics.
        server_tick: u32,
    },
    /// Authoritative server rejection of an auth or reconnect attempt.
    AuthRejected {
        /// Human-readable rejection reason.
        reason: String,
    },
    /// Client request to reclaim a previously assigned disconnected seat.
    Reconnect {
        /// Secret reconnect token issued in `AuthAccepted` / `Reconnected`.
        reconnect_token: String,
    },
    /// Authoritative server confirmation of a verified reconnect.
    Reconnected {
        /// Reclaimed persistent Replicon `NetworkId` value.
        network_id: u64,
        /// Reclaimed pod seat index (`0..4`).
        seat: u8,
        /// Active reconnect token for subsequent reconnects.
        reconnect_token: String,
        /// Current authoritative server tick value for diagnostics.
        server_tick: u32,
    },
    /// Keepalive ping carrying a caller nonce.
    Ping {
        /// Nonce echoed back in [`Self::Pong`].
        nonce: u64,
    },
    /// Keepalive pong response echoing [`Self::Ping::nonce`].
    Pong {
        /// Echoed nonce.
        nonce: u64,
    },
    /// Graceful departure or server-initiated close notice.
    Bye {
        /// Human-readable reason.
        reason: String,
    },
}

/// Decoded payload carried inside an `EFNT` envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepliconEnvelope {
    /// Transport control message decoded from [`CHANNEL_CONTROL`].
    Control(ControlMessage),
    /// Raw `bevy_replicon` channel bytes decoded from [`CHANNEL_SYNC`].
    Data {
        /// Inner `bevy_replicon` channel index (`0..max_channels`).
        replicon_channel: usize,
        /// Opaque postcard-serialized `bevy_replicon` message payload.
        bytes: Vec<u8>,
    },
}

/// Decoded `EFNT` frame containing its validated 36-byte header and envelope payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedEnvelopeFrame {
    /// Validated outer 36-byte `EFNT` frame header.
    pub header: FrameHeader,
    /// Decoded control or `bevy_replicon` data envelope.
    pub envelope: RepliconEnvelope,
}

/// Validates a configured `max_frame_bytes` limit against protocol hard bounds.
pub fn validate_max_frame_bytes(max_frame_bytes: usize) -> Result<(), TransportError> {
    if !(DATA_CHANNEL_PREFIX_LEN..=MAX_FRAME_BYTES).contains(&max_frame_bytes) {
        return Err(TransportError::InvalidConfig(format!(
            "max_frame_bytes must be within {DATA_CHANNEL_PREFIX_LEN}..={MAX_FRAME_BYTES}, got {max_frame_bytes}"
        )));
    }
    Ok(())
}

/// Validates that a `bevy_replicon` channel index fits inside `0..max_channels`.
pub fn validate_replicon_channel(
    channel: usize,
    max_channels: usize,
) -> Result<(), TransportError> {
    if channel >= max_channels {
        return Err(TransportError::ChannelOutOfBounds {
            channel,
            max_channels,
        });
    }
    Ok(())
}

/// Encodes a [`ControlMessage`] into a checksum-verified `EFNT` byte frame.
pub fn encode_control_frame(
    seat_id: u8,
    seq: u64,
    ack: u64,
    message: &ControlMessage,
    max_frame_bytes: usize,
) -> Result<Vec<u8>, TransportError> {
    let ceiling = max_frame_bytes.min(MAX_FRAME_BYTES);
    let payload = serde_json::to_vec(message)?;
    if payload.len() > ceiling {
        return Err(TransportError::FrameTooLarge {
            actual: payload.len(),
            max: ceiling,
        });
    }
    let bytes = encode_raw_frame(seat_id, CHANNEL_CONTROL, seq, ack, &payload, ceiling)?;
    Ok(bytes)
}

/// Encodes raw `bevy_replicon` channel bytes into a checksum-verified `EFNT` byte frame.
pub fn encode_data_frame(
    seat_id: u8,
    seq: u64,
    ack: u64,
    replicon_channel: usize,
    data: &[u8],
    max_frame_bytes: usize,
) -> Result<Vec<u8>, TransportError> {
    let ceiling = max_frame_bytes.min(MAX_FRAME_BYTES);
    let channel_u16 = u16::try_from(replicon_channel).map_err(|_overflow| {
        TransportError::ChannelOutOfBounds {
            channel: replicon_channel,
            max_channels: usize::from(u16::MAX),
        }
    })?;
    let payload_len =
        DATA_CHANNEL_PREFIX_LEN
            .checked_add(data.len())
            .ok_or(TransportError::FrameTooLarge {
                actual: usize::MAX,
                max: ceiling,
            })?;
    if payload_len > ceiling {
        return Err(TransportError::FrameTooLarge {
            actual: payload_len,
            max: ceiling,
        });
    }
    let mut payload = Vec::with_capacity(payload_len);
    payload.extend_from_slice(&channel_u16.to_le_bytes());
    payload.extend_from_slice(data);
    let bytes = encode_raw_frame(seat_id, CHANNEL_SYNC, seq, ack, &payload, ceiling)?;
    Ok(bytes)
}

/// Decodes a complete `EFNT` envelope frame from `bytes`, verifying header, checksum, and channel bounds.
pub fn decode_envelope_frame(
    bytes: &[u8],
    max_frame_bytes: usize,
    max_replicon_channels: usize,
) -> Result<DecodedEnvelopeFrame, TransportError> {
    let ceiling = max_frame_bytes.min(MAX_FRAME_BYTES);
    let (header, payload) = decode_raw_frame(bytes, ceiling).map_err(map_efnt_error)?;
    let envelope = parse_envelope_payload(header.channel_id, &payload, max_replicon_channels)?;
    Ok(DecodedEnvelopeFrame { header, envelope })
}

/// Incrementally pops the next validated `EFNT` envelope frame from a streaming read buffer.
///
/// Fails closed before buffering an oversized or malformed frame header.
/// Returns `Ok(None)` when more bytes are required to complete the frame.
pub fn try_pop_envelope(
    buf: &mut Vec<u8>,
    max_frame_bytes: usize,
    max_replicon_channels: usize,
) -> Result<Option<DecodedEnvelopeFrame>, TransportError> {
    let ceiling = max_frame_bytes.min(MAX_FRAME_BYTES);

    if buf.len() >= 4 {
        let mut magic = [0u8; 4];
        magic.copy_from_slice(&buf[0..4]);
        if magic != FRAME_MAGIC {
            return Err(TransportError::Efnt(TcpNetError::BadMagic { got: magic }));
        }
    }
    if buf.len() >= 6 {
        let version = u16::from_le_bytes([buf[4], buf[5]]);
        if version != PROTOCOL_VERSION {
            return Err(TransportError::Efnt(TcpNetError::UnsupportedVersion {
                expected: PROTOCOL_VERSION,
                got: version,
            }));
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
        if declared_len > ceiling {
            return Err(TransportError::FrameTooLarge {
                actual: declared_len,
                max: ceiling,
            });
        }
    }
    if buf.len() < HEADER_LEN {
        return Ok(None);
    }

    let header = FrameHeader::from_bytes(&buf[..HEADER_LEN], ceiling).map_err(map_efnt_error)?;
    let total_len = HEADER_LEN.checked_add(header.payload_len as usize).ok_or(
        TransportError::FrameTooLarge {
            actual: usize::MAX,
            max: ceiling,
        },
    )?;
    if buf.len() < total_len {
        return Ok(None);
    }

    let payload = &buf[HEADER_LEN..total_len];
    let computed = compute_frame_checksum(&header, payload);
    if computed != header.checksum {
        return Err(TransportError::Efnt(TcpNetError::ChecksumMismatch {
            expected: header.checksum,
            actual: computed,
        }));
    }

    let envelope = parse_envelope_payload(header.channel_id, payload, max_replicon_channels)?;
    buf.drain(..total_len);
    Ok(Some(DecodedEnvelopeFrame { header, envelope }))
}

fn parse_envelope_payload(
    efnt_channel: u8,
    payload: &[u8],
    max_replicon_channels: usize,
) -> Result<RepliconEnvelope, TransportError> {
    match efnt_channel {
        CHANNEL_CONTROL => {
            let msg: ControlMessage = serde_json::from_slice(payload)?;
            Ok(RepliconEnvelope::Control(msg))
        }
        CHANNEL_SYNC => {
            if payload.len() < DATA_CHANNEL_PREFIX_LEN {
                return Err(TransportError::DataEnvelopeTooShort {
                    actual: payload.len(),
                    min: DATA_CHANNEL_PREFIX_LEN,
                });
            }
            let replicon_channel = usize::from(u16::from_le_bytes([payload[0], payload[1]]));
            validate_replicon_channel(replicon_channel, max_replicon_channels)?;
            Ok(RepliconEnvelope::Data {
                replicon_channel,
                bytes: payload[DATA_CHANNEL_PREFIX_LEN..].to_vec(),
            })
        }
        other => Err(TransportError::Efnt(TcpNetError::InvalidChannelId {
            got: other,
        })),
    }
}

fn map_efnt_error(err: TcpNetError) -> TransportError {
    match err {
        TcpNetError::PayloadTooLarge { actual, max } => {
            TransportError::FrameTooLarge { actual, max }
        }
        other => TransportError::Efnt(other),
    }
}

/// Validates that a seat count fits within the `EFNT` wire seat range (`1..=POD_SEAT_COUNT`).
pub fn validate_max_seats(max_seats: u8) -> Result<(), TransportError> {
    if max_seats == 0 || usize::from(max_seats) > POD_SEAT_COUNT {
        return Err(TransportError::InvalidConfig(format!(
            "max_seats must be within 1..={POD_SEAT_COUNT}, got {max_seats}"
        )));
    }
    Ok(())
}

/// Re-exported `EFNT` server sentinel seat ID (`0xFF`).
pub const ENVELOPE_SERVER_SEAT_ID: u8 = SERVER_SEAT_ID;

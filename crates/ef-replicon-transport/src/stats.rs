//! Pure FNV-1a 64-bit transport telemetry counters and digest resource.

use bevy::prelude::*;
use ef_commander_tcp_net::fnv1a_64;
use serde::{Deserialize, Serialize};

const FNV_OFFSET_BASIS_64: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME_64: u64 = 0x0000_0100_0000_01b3;

/// Mixes a byte slice into an existing FNV-1a 64-bit rolling state.
#[must_use]
pub fn fnv1a_64_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME_64);
    }
    hash
}

/// Cumulative transport counters and rolling FNV-1a 64-bit telemetry digest.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransportStats {
    /// Total valid `EFNT` frames emitted over TCP or WebSocket.
    pub frames_sent: u64,
    /// Total valid `EFNT` frames decoded from TCP or WebSocket.
    pub frames_received: u64,
    /// Total wire bytes emitted (including 36-byte `EFNT` headers).
    pub bytes_sent: u64,
    /// Total wire bytes decoded (including 36-byte `EFNT` headers).
    pub bytes_received: u64,
    /// `bevy_replicon` channel payloads sent.
    pub replicon_messages_sent: u64,
    /// `bevy_replicon` channel payloads received and inserted into Replicon.
    pub replicon_messages_received: u64,
    /// Successful initial client authentications.
    pub auth_accepts: u64,
    /// Rejected authentication or reconnect attempts.
    pub auth_rejects: u64,
    /// Successful token-verified reconnects.
    pub reconnects: u64,
    /// Clean or error-triggered disconnections processed.
    pub disconnects: u64,
    /// Frames rejected due to bad magic, version, checksum, truncation, or bad JSON.
    pub malformed_frames_rejected: u64,
    /// Frames rejected due to exceeding `MAX_FRAME_BYTES` or inbound buffer caps.
    pub oversized_frames_rejected: u64,
    /// Frames rejected due to spoofed seat IDs or unauthenticated data sends.
    pub spoofed_frames_rejected: u64,
    /// Frames rejected due to out-of-bounds `bevy_replicon` channel IDs.
    pub channel_oob_rejected: u64,
    /// Current count of active authenticated connections.
    pub active_clients: u64,
    /// Rolling FNV-1a 64-bit digest over accepted frame headers and metadata.
    pub rolling_digest: u64,
}

impl Default for TransportStats {
    fn default() -> Self {
        Self::new()
    }
}

impl TransportStats {
    /// Creates zeroed telemetry with the canonical FNV-1a 64-bit offset basis.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            frames_sent: 0,
            frames_received: 0,
            bytes_sent: 0,
            bytes_received: 0,
            replicon_messages_sent: 0,
            replicon_messages_received: 0,
            auth_accepts: 0,
            auth_rejects: 0,
            reconnects: 0,
            disconnects: 0,
            malformed_frames_rejected: 0,
            oversized_frames_rejected: 0,
            spoofed_frames_rejected: 0,
            channel_oob_rejected: 0,
            active_clients: 0,
            rolling_digest: FNV_OFFSET_BASIS_64,
        }
    }

    /// Mixes a frame event into the rolling FNV-1a 64-bit digest.
    pub fn record_frame_digest(
        &mut self,
        direction: u8,
        seat_id: u8,
        channel_id: u8,
        seq: u64,
        payload_len: usize,
    ) {
        let mut h = self.rolling_digest;
        h = fnv1a_64_update(h, &[direction, seat_id, channel_id]);
        h = fnv1a_64_update(h, &seq.to_le_bytes());
        h = fnv1a_64_update(h, &(payload_len as u64).to_le_bytes());
        self.rolling_digest = h;
    }

    /// Computes a deterministic pure FNV-1a 64-bit digest across all counter fields.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut buf = [0u8; 16 * 8];
        let fields = [
            self.frames_sent,
            self.frames_received,
            self.bytes_sent,
            self.bytes_received,
            self.replicon_messages_sent,
            self.replicon_messages_received,
            self.auth_accepts,
            self.auth_rejects,
            self.reconnects,
            self.disconnects,
            self.malformed_frames_rejected,
            self.oversized_frames_rejected,
            self.spoofed_frames_rejected,
            self.channel_oob_rejected,
            self.active_clients,
            self.rolling_digest,
        ];
        for (idx, value) in fields.into_iter().enumerate() {
            let start = idx * 8;
            buf[start..start + 8].copy_from_slice(&value.to_le_bytes());
        }
        fnv1a_64(&buf)
    }
}

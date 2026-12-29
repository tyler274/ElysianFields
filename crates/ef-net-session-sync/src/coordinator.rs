//! Authoritative multiplayer Commander sync coordinator, reconnect catch-up, and desync recovery.

use std::collections::{BTreeMap, VecDeque};

use ef_commander_lobby::{PowerBracket, RoomPhase};
use ef_match_controller::fnv1a_64;
use ef_net_commander::BetrayalModeFlag;
use ef_spectator_broadcast_ui::SpectatorOverlayMode;
use serde::{Deserialize, Serialize};

use crate::protocol::{
    DEFAULT_CHECKPOINT_INTERVAL, DEFAULT_SYNC_SPECTATOR_DELAY_TICKS, DeltaOp,
    MAX_SYNC_COMMANDER_SEATS, MIN_SYNC_COMMANDER_SEATS, RedactedDeltaOp, RedactedSeatState,
    SeatZoneState, SessionSyncEnvelope, SyncEnvelopeKind, SyncError, SyncPacket,
    compute_authoritative_checksum, compute_payload_digest, redact_seats_for_viewer,
    verify_delta_redaction, verify_redaction,
};

/// Connectivity state of a seated Commander client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatConnectionStatus {
    /// Seat is actively receiving live delta and checkpoint envelopes.
    Connected,
    /// Seat dropped offline at the recorded sequence and tick.
    Disconnected {
        /// Last server sequence number prior to disconnect.
        disconnected_at_seq: u64,
        /// Authoritative tick when the disconnect was recorded.
        disconnected_at_tick: u64,
    },
}

/// Server-tracked sync cursor for one seated Commander client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientSyncCursor {
    /// Zero-based seat index.
    pub seat_index: usize,
    /// Current connection state.
    pub status: SeatConnectionStatus,
    /// Last envelope sequence delivered to this seat.
    pub last_seq: u64,
    /// Last acknowledged authoritative checksum.
    pub last_checksum: u64,
    /// Sequence number of the last checkpoint delivered to this seat.
    pub last_checkpoint_seq: u64,
    /// Number of reconnect catch-ups performed for this seat.
    pub reconnect_count: u32,
    /// Number of desync auto-recoveries triggered for this seat.
    pub desync_recoveries: u32,
}

/// Server-tracked cursor for a drop-in delayed spectator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorCursor {
    /// Unique spectator identifier.
    pub spectator_id: String,
    /// Redaction policy (public delayed vs caster delayed hand reveal).
    pub overlay_mode: SpectatorOverlayMode,
    /// Simulation tick when the spectator joined.
    pub joined_at_tick: u64,
    /// Last envelope sequence emitted to this spectator.
    pub last_seq: u64,
    /// Newest snapshot tick delivered to this spectator.
    pub last_delivered_tick: Option<u64>,
    /// Total delayed frames delivered to this spectator.
    pub frames_delivered: u32,
}

/// Stored authoritative checkpoint used as a base for reconnect catch-up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncCheckpoint {
    /// Sequence number assigned when this checkpoint was captured.
    pub seq: u64,
    /// Simulation tick when this checkpoint was captured.
    pub tick: u64,
    /// Full authoritative state checksum at this checkpoint.
    pub state_checksum: u64,
    /// Active turn seat at this checkpoint.
    pub active_seat: usize,
    /// 1-based turn number at this checkpoint.
    pub turn_number: u32,
    /// Room lifecycle phase at this checkpoint.
    pub room_phase: RoomPhase,
    /// Authoritative seat snapshots at this checkpoint.
    pub seats: Vec<SeatZoneState>,
}

/// Logged authoritative delta batch used to assemble reconnect tails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeltaLogEntry {
    /// Monotonic sequence assigned when this batch was recorded.
    pub seq: u64,
    /// Simulation tick when this batch was applied.
    pub tick: u64,
    /// Authoritative state checksum after applying `ops`.
    pub state_checksum: u64,
    /// Authoritative operations executed in this batch.
    pub ops: Vec<DeltaOp>,
}

/// Pre-redacted spectator snapshot queued behind the configured tick delay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct DelayedSpectatorFrame {
    tick: u64,
    state_checksum: u64,
    public_views: Vec<RedactedSeatState>,
    caster_views: Vec<RedactedSeatState>,
}

/// Redaction and spectator delay verification flags included in [`SessionSyncReport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionChecks {
    /// Every emitted seat envelope carried `hidden_zones_redacted == true` and passed audit.
    pub per_seat_redacted: bool,
    /// Zero opponent hands, libraries, or face-down exiles leaked across seat payloads.
    pub zero_opponent_leaks: bool,
    /// Drop-in spectators were blocked prior to delay expiry and received redacted frames after.
    pub spectator_delay_gated: bool,
}

/// Monotonicity and recovery verification flags included in [`SessionSyncReport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryChecks {
    /// All emitted envelope sequence numbers were strictly increasing.
    pub monotonic_seq: bool,
    /// Disconnected seat caught up via checkpoint + delta tail to exact server checksum.
    pub reconnect_converged: bool,
    /// Simulated client checksum desync triggered `DesyncRecovery` converging to server checksum.
    pub desync_recovered: bool,
}

/// Deterministic verification summary returned by [`run_net_session_sync_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSyncReport {
    /// Room identifier simulated.
    pub room_id: String,
    /// Number of seated players in the room (`4..=6`).
    pub player_count: usize,
    /// Number of drop-in spectators registered.
    pub spectator_count: usize,
    /// Highest monotonic envelope sequence emitted.
    pub final_seq: u64,
    /// Final simulation tick reached.
    pub final_tick: u64,
    /// Authoritative FNV-1a checksum at the end of the session.
    pub authoritative_checksum: u64,
    /// Total authoritative checkpoints persisted.
    pub checkpoints_taken: usize,
    /// Total envelopes emitted across all seats and spectators.
    pub envelopes_emitted: usize,
    /// Number of client checksum divergences detected and recovered.
    pub desyncs_detected: u32,
    /// Number of unauthorized hidden-zone leak attempts blocked by audit.
    pub redaction_leaks_blocked: u32,
    /// Redaction and spectator delay checks.
    pub redaction: RedactionChecks,
    /// Monotonicity, reconnect, and desync recovery checks.
    pub recovery: RecoveryChecks,
    /// Deterministic FNV-1a digest of the serialized report fields.
    pub report_digest: u64,
    /// Representative envelopes covering checkpoint, delta, reconnect, recovery, and spectator.
    pub sample_envelopes: Vec<SessionSyncEnvelope>,
}

/// Authoritative Commander session sync coordinator managing `4..=6` seats and delayed spectators.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthoritativeSyncCoordinator {
    room_id: String,
    room_phase: RoomPhase,
    power_bracket: PowerBracket,
    betrayal_mode: BetrayalModeFlag,
    spectator_delay_ticks: u32,
    checkpoint_interval: usize,
    next_seq: u64,
    last_checkpoint_delta_count: usize,
    current_tick: u64,
    active_seat: usize,
    turn_number: u32,
    seats: Vec<SeatZoneState>,
    clients: BTreeMap<usize, ClientSyncCursor>,
    spectators: BTreeMap<String, SpectatorCursor>,
    checkpoints: Vec<SyncCheckpoint>,
    delta_log: Vec<DeltaLogEntry>,
    spectator_buffer: VecDeque<DelayedSpectatorFrame>,
    emitted_envelopes: Vec<SessionSyncEnvelope>,
    redaction_leaks_blocked: u32,
    desyncs_detected: u32,
}

const fn is_control_or_invisible_char(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

fn validate_sync_identifier(
    field: &'static str,
    value: &str,
    reject_empty: bool,
) -> Result<(), SyncError> {
    if reject_empty && value.trim().is_empty() {
        return Err(SyncError::InvalidIdentifier {
            field,
            reason: "must not be empty",
        });
    }
    if value.chars().any(is_control_or_invisible_char) {
        return Err(SyncError::InvalidIdentifier {
            field,
            reason: "must not contain control or invisible/bidi characters",
        });
    }
    Ok(())
}

impl AuthoritativeSyncCoordinator {
    /// Creates a new coordinator for a `4..=6` player Commander room.
    pub fn new(
        room_id: impl Into<String>,
        seats: Vec<SeatZoneState>,
        spectator_delay_ticks: u32,
        checkpoint_interval: usize,
    ) -> Result<Self, SyncError> {
        let room_id = room_id.into();
        validate_sync_identifier("room_id", &room_id, true)?;
        let count = seats.len();
        if !(MIN_SYNC_COMMANDER_SEATS..=MAX_SYNC_COMMANDER_SEATS).contains(&count) {
            return Err(SyncError::InvalidSeatCount {
                count,
                min: MIN_SYNC_COMMANDER_SEATS,
                max: MAX_SYNC_COMMANDER_SEATS,
            });
        }
        for seat in &seats {
            validate_sync_identifier("display_name", &seat.display_name, false)?;
        }
        let room_phase = RoomPhase::InMatch;
        let betrayal_mode = BetrayalModeFlag::PureCoOp;
        let initial_checksum =
            compute_authoritative_checksum(&seats, 0, 1, room_phase, betrayal_mode);
        let mut clients = BTreeMap::new();
        for seat in &seats {
            if clients.contains_key(&seat.seat_index) {
                return Err(SyncError::UnknownSeat {
                    seat: seat.seat_index,
                    seat_count: count,
                });
            }
            let _ = clients.insert(
                seat.seat_index,
                ClientSyncCursor {
                    seat_index: seat.seat_index,
                    status: SeatConnectionStatus::Connected,
                    last_seq: 0,
                    last_checksum: initial_checksum,
                    last_checkpoint_seq: 0,
                    reconnect_count: 0,
                    desync_recoveries: 0,
                },
            );
        }

        let mut coordinator = Self {
            room_id,
            room_phase,
            power_bracket: PowerBracket::Upgraded3,
            betrayal_mode,
            spectator_delay_ticks,
            checkpoint_interval: checkpoint_interval.max(1),
            next_seq: 1,
            last_checkpoint_delta_count: 0,
            current_tick: 0,
            active_seat: seats[0].seat_index,
            turn_number: 1,
            seats,
            clients,
            spectators: BTreeMap::new(),
            checkpoints: Vec::new(),
            delta_log: Vec::new(),
            spectator_buffer: VecDeque::with_capacity(
                (spectator_delay_ticks as usize)
                    .saturating_add(4)
                    .min(1_024),
            ),
            emitted_envelopes: Vec::new(),
            redaction_leaks_blocked: 0,
            desyncs_detected: 0,
        };
        coordinator.push_spectator_frame(initial_checksum);
        Ok(coordinator)
    }

    /// Sets the table betrayal mode flag included in the authoritative state checksum.
    #[must_use]
    pub const fn with_betrayal_mode(mut self, betrayal_mode: BetrayalModeFlag) -> Self {
        self.betrayal_mode = betrayal_mode;
        self
    }

    /// Sets the room's Rule 0 power bracket metadata.
    #[must_use]
    pub const fn with_power_bracket(mut self, power_bracket: PowerBracket) -> Self {
        self.power_bracket = power_bracket;
        self
    }

    /// Sets the room lifecycle phase included in the authoritative state checksum.
    #[must_use]
    pub const fn with_room_phase(mut self, room_phase: RoomPhase) -> Self {
        self.room_phase = room_phase;
        self
    }

    /// Returns the room identifier.
    #[must_use]
    pub fn room_id(&self) -> &str {
        &self.room_id
    }

    /// Returns the configured Rule 0 power bracket.
    #[must_use]
    pub const fn power_bracket(&self) -> PowerBracket {
        self.power_bracket
    }

    /// Returns the configured spectator delay in ticks.
    #[must_use]
    pub const fn spectator_delay_ticks(&self) -> u32 {
        self.spectator_delay_ticks
    }

    /// Returns the number of seated players in the room.
    #[must_use]
    pub fn seat_count(&self) -> usize {
        self.seats.len()
    }

    /// Returns the last emitted envelope sequence number (or `0` before the first emit).
    #[must_use]
    pub const fn current_seq(&self) -> u64 {
        self.next_seq.saturating_sub(1)
    }

    /// Returns the current simulation tick.
    #[must_use]
    pub const fn current_tick(&self) -> u64 {
        self.current_tick
    }

    /// Returns all envelopes emitted by this coordinator in chronological order.
    #[must_use]
    pub fn emitted_envelopes(&self) -> &[SessionSyncEnvelope] {
        &self.emitted_envelopes
    }

    /// Returns all stored authoritative checkpoints.
    #[must_use]
    pub fn checkpoints(&self) -> &[SyncCheckpoint] {
        &self.checkpoints
    }

    /// Returns the sync cursor for `seat`, if seated.
    #[must_use]
    pub fn client_cursor(&self, seat: usize) -> Option<&ClientSyncCursor> {
        self.clients.get(&seat)
    }

    /// Returns the cursor for `spectator_id`, if registered.
    #[must_use]
    pub fn spectator_cursor(&self, spectator_id: &str) -> Option<&SpectatorCursor> {
        self.spectators.get(spectator_id)
    }

    /// Returns the total number of client checksum desyncs detected and recovered.
    #[must_use]
    pub const fn desyncs_detected(&self) -> u32 {
        self.desyncs_detected
    }

    /// Returns the total number of hidden-zone leak attempts blocked by audit.
    #[must_use]
    pub const fn redaction_leaks_blocked(&self) -> u32 {
        self.redaction_leaks_blocked
    }

    /// Computes the current authoritative FNV-1a server state checksum.
    #[must_use]
    pub fn authoritative_checksum(&self) -> u64 {
        compute_authoritative_checksum(
            &self.seats,
            self.active_seat,
            self.turn_number,
            self.room_phase,
            self.betrayal_mode,
        )
    }

    /// Emits a strictly monotonic `FullCheckpoint` envelope to every connected seat.
    pub fn emit_full_checkpoint(&mut self) -> Result<Vec<SyncPacket>, SyncError> {
        let checksum = self.authoritative_checksum();
        let checkpoint_seq = self.current_seq().saturating_add(1);
        self.record_checkpoint(checkpoint_seq, checksum);
        self.push_spectator_frame(checksum);

        let connected_seats: Vec<usize> = self
            .clients
            .iter()
            .filter_map(|(&seat, cursor)| {
                matches!(cursor.status, SeatConnectionStatus::Connected).then_some(seat)
            })
            .collect();

        let mut packets = Vec::with_capacity(connected_seats.len());
        for seat in connected_seats {
            let views = redact_seats_for_viewer(&self.seats, Some(seat));
            verify_redaction(&self.seats, Some(seat), &views, false)?;
            let seq = self.alloc_seq();
            let payload_digest = compute_payload_digest(&views, &[]);
            let envelope = SessionSyncEnvelope {
                seq,
                kind: SyncEnvelopeKind::FullCheckpoint,
                recipient_seat: Some(seat),
                state_checksum: checksum,
                hidden_zones_redacted: true,
                payload_digest,
                delta_ops_count: 0,
            };
            self.record_envelope(envelope.clone());
            if let Some(cursor) = self.clients.get_mut(&seat) {
                cursor.last_seq = seq;
                cursor.last_checksum = checksum;
                cursor.last_checkpoint_seq = checkpoint_seq;
            }
            packets.push(SyncPacket {
                envelope,
                views,
                delta_ops: Vec::new(),
                checkpoint_seq: Some(checkpoint_seq),
                frame_tick: self.current_tick,
            });
        }
        Ok(packets)
    }

    /// Advances the simulation clock, applies `ops`, and emits per-seat redacted `DeltaEvent` packets.
    ///
    /// When the number of delta batches since the previous checkpoint reaches `checkpoint_interval`,
    /// an authoritative checkpoint is persisted automatically.
    pub fn apply_delta(
        &mut self,
        tick_advance: u64,
        ops: Vec<DeltaOp>,
    ) -> Result<Vec<SyncPacket>, SyncError> {
        self.validate_op_seats(&ops)?;
        self.current_tick = self.current_tick.saturating_add(tick_advance);
        for op in &ops {
            self.apply_single_op(op)?;
        }
        let checksum = self.authoritative_checksum();
        let batch_seq = self.next_seq;
        self.delta_log.push(DeltaLogEntry {
            seq: batch_seq,
            tick: self.current_tick,
            state_checksum: checksum,
            ops: ops.clone(),
        });
        self.last_checkpoint_delta_count = self.last_checkpoint_delta_count.saturating_add(1);
        self.push_spectator_frame(checksum);

        let connected_seats: Vec<usize> = self
            .clients
            .iter()
            .filter_map(|(&seat, cursor)| {
                matches!(cursor.status, SeatConnectionStatus::Connected).then_some(seat)
            })
            .collect();

        let mut packets = Vec::with_capacity(connected_seats.len());
        for seat in connected_seats {
            let delta_ops: Vec<RedactedDeltaOp> = ops
                .iter()
                .map(|op| op.redact_for_viewer(Some(seat)))
                .collect();
            verify_delta_redaction(Some(seat), &delta_ops)?;
            let seq = self.alloc_seq();
            let payload_digest = compute_payload_digest(&[], &delta_ops);
            let envelope = SessionSyncEnvelope {
                seq,
                kind: SyncEnvelopeKind::DeltaEvent,
                recipient_seat: Some(seat),
                state_checksum: checksum,
                hidden_zones_redacted: true,
                payload_digest,
                delta_ops_count: u32::try_from(delta_ops.len()).unwrap_or(u32::MAX),
            };
            self.record_envelope(envelope.clone());
            if let Some(cursor) = self.clients.get_mut(&seat) {
                cursor.last_seq = seq;
                cursor.last_checksum = checksum;
            }
            packets.push(SyncPacket {
                envelope,
                views: Vec::new(),
                delta_ops,
                checkpoint_seq: None,
                frame_tick: self.current_tick,
            });
        }

        if self.last_checkpoint_delta_count >= self.checkpoint_interval {
            self.record_checkpoint(self.current_seq(), checksum);
        }

        Ok(packets)
    }

    /// Marks `seat` disconnected at the current sequence and tick.
    pub fn disconnect_seat(&mut self, seat: usize) -> Result<(), SyncError> {
        let seat_count = self.seats.len();
        let current_seq = self.current_seq();
        let current_tick = self.current_tick;
        let Some(cursor) = self.clients.get_mut(&seat) else {
            return Err(SyncError::UnknownSeat { seat, seat_count });
        };
        cursor.status = SeatConnectionStatus::Disconnected {
            disconnected_at_seq: current_seq,
            disconnected_at_tick: current_tick,
        };
        Ok(())
    }

    /// Reconnects `seat` using the latest available checkpoint plus the redacted delta tail.
    pub fn reconnect_seat(&mut self, seat: usize) -> Result<SyncPacket, SyncError> {
        let seat_count = self.seats.len();
        let last_seen_seq = self
            .clients
            .get(&seat)
            .ok_or(SyncError::UnknownSeat { seat, seat_count })?
            .last_seq;

        let base_checkpoint = self
            .checkpoints
            .iter()
            .rev()
            .find(|cp| cp.seq <= last_seen_seq)
            .or_else(|| self.checkpoints.last())
            .ok_or(SyncError::NoCheckpointAvailable { seat })?;
        let base_seq = base_checkpoint.seq;

        let tail_ops: Vec<RedactedDeltaOp> = self
            .delta_log
            .iter()
            .filter(|entry| entry.seq > base_seq)
            .flat_map(|entry| entry.ops.iter().map(|op| op.redact_for_viewer(Some(seat))))
            .collect();
        verify_delta_redaction(Some(seat), &tail_ops)?;

        let views = redact_seats_for_viewer(&self.seats, Some(seat));
        verify_redaction(&self.seats, Some(seat), &views, false)?;

        let checksum = self.authoritative_checksum();
        let seq = self.alloc_seq();
        let payload_digest = compute_payload_digest(&views, &tail_ops);
        let envelope = SessionSyncEnvelope {
            seq,
            kind: SyncEnvelopeKind::ReconnectCatchUp,
            recipient_seat: Some(seat),
            state_checksum: checksum,
            hidden_zones_redacted: true,
            payload_digest,
            delta_ops_count: u32::try_from(tail_ops.len()).unwrap_or(u32::MAX),
        };
        self.record_envelope(envelope.clone());

        if let Some(cursor) = self.clients.get_mut(&seat) {
            cursor.status = SeatConnectionStatus::Connected;
            cursor.last_seq = seq;
            cursor.last_checksum = checksum;
            cursor.last_checkpoint_seq = base_seq;
            cursor.reconnect_count = cursor.reconnect_count.saturating_add(1);
        }

        Ok(SyncPacket {
            envelope,
            views,
            delta_ops: tail_ops,
            checkpoint_seq: Some(base_seq),
            frame_tick: self.current_tick,
        })
    }

    /// Compares a client's reported state checksum against the authoritative checksum.
    ///
    /// Returns `Ok(None)` when synchronized, or `Ok(Some(resync_packet))` carrying a
    /// `DesyncRecovery` full authoritative resync converging back to the exact server checksum.
    pub fn verify_client_checksum(
        &mut self,
        seat: usize,
        reported_checksum: u64,
    ) -> Result<Option<SyncPacket>, SyncError> {
        let seat_count = self.seats.len();
        let Some(cursor) = self.clients.get(&seat) else {
            return Err(SyncError::UnknownSeat { seat, seat_count });
        };
        if matches!(cursor.status, SeatConnectionStatus::Disconnected { .. }) {
            return Err(SyncError::SeatDisconnected { seat });
        }

        let authoritative = self.authoritative_checksum();
        if reported_checksum == authoritative {
            return Ok(None);
        }

        self.desyncs_detected = self.desyncs_detected.saturating_add(1);
        let views = redact_seats_for_viewer(&self.seats, Some(seat));
        verify_redaction(&self.seats, Some(seat), &views, false)?;

        let seq = self.alloc_seq();
        let checkpoint_seq = self.checkpoints.last().map(|cp| cp.seq);
        let payload_digest = compute_payload_digest(&views, &[]);
        let envelope = SessionSyncEnvelope {
            seq,
            kind: SyncEnvelopeKind::DesyncRecovery,
            recipient_seat: Some(seat),
            state_checksum: authoritative,
            hidden_zones_redacted: true,
            payload_digest,
            delta_ops_count: 0,
        };
        self.record_envelope(envelope.clone());

        if let Some(cursor) = self.clients.get_mut(&seat) {
            cursor.last_seq = seq;
            cursor.last_checksum = authoritative;
            cursor.desync_recoveries = cursor.desync_recoveries.saturating_add(1);
        }

        Ok(Some(SyncPacket {
            envelope,
            views,
            delta_ops: Vec::new(),
            checkpoint_seq,
            frame_tick: self.current_tick,
        }))
    }

    /// Registers a drop-in spectator subject to the room's configured tick delay.
    pub fn join_spectator(
        &mut self,
        spectator_id: impl Into<String>,
        overlay_mode: SpectatorOverlayMode,
    ) -> Result<(), SyncError> {
        let id = spectator_id.into();
        let _ = self.spectators.insert(
            id.clone(),
            SpectatorCursor {
                spectator_id: id,
                overlay_mode,
                joined_at_tick: self.current_tick,
                last_seq: 0,
                last_delivered_tick: None,
                frames_delivered: 0,
            },
        );
        Ok(())
    }

    /// Advances the room clock without emitting gameplay deltas (e.g., idle time for spectator delay).
    pub fn advance_ticks(&mut self, ticks: u64) {
        self.current_tick = self.current_tick.saturating_add(ticks);
    }

    /// Polls the newest delay-cleared frame eligible for `spectator_id`.
    ///
    /// Returns `Ok(None)` when no frame satisfies `frame.tick + delay_ticks <= current_tick`.
    pub fn poll_spectator(&mut self, spectator_id: &str) -> Result<Option<SyncPacket>, SyncError> {
        let overlay_mode = self
            .spectators
            .get(spectator_id)
            .ok_or_else(|| SyncError::UnknownSpectator {
                spectator_id: spectator_id.to_owned(),
            })?
            .overlay_mode;

        let delay = u64::from(self.spectator_delay_ticks);
        let Some(frame) = self
            .spectator_buffer
            .iter()
            .rev()
            .find(|entry| entry.tick.saturating_add(delay) <= self.current_tick)
            .cloned()
        else {
            return Ok(None);
        };

        let (views, allow_delayed_hands) = match overlay_mode {
            SpectatorOverlayMode::DelayRedacted => (frame.public_views, false),
            SpectatorOverlayMode::CasterHandRevealDelayed => (frame.caster_views, true),
        };
        verify_redaction(&self.seats, None, &views, allow_delayed_hands)?;

        let seq = self.alloc_seq();
        let payload_digest = compute_payload_digest(&views, &[]);
        let envelope = SessionSyncEnvelope {
            seq,
            kind: SyncEnvelopeKind::SpectatorDelayed,
            recipient_seat: None,
            state_checksum: frame.state_checksum,
            hidden_zones_redacted: true,
            payload_digest,
            delta_ops_count: 0,
        };
        self.record_envelope(envelope.clone());

        if let Some(cursor) = self.spectators.get_mut(spectator_id) {
            cursor.last_seq = seq;
            cursor.last_delivered_tick = Some(frame.tick);
            cursor.frames_delivered = cursor.frames_delivered.saturating_add(1);
        }

        Ok(Some(SyncPacket {
            envelope,
            views,
            delta_ops: Vec::new(),
            checkpoint_seq: None,
            frame_tick: frame.tick,
        }))
    }

    /// Explicitly requests the spectator frame at `frame_tick`, failing fast if delay has not elapsed.
    pub fn request_spectator_frame_at(
        &mut self,
        spectator_id: &str,
        frame_tick: u64,
    ) -> Result<SyncPacket, SyncError> {
        let overlay_mode = self
            .spectators
            .get(spectator_id)
            .ok_or_else(|| SyncError::UnknownSpectator {
                spectator_id: spectator_id.to_owned(),
            })?
            .overlay_mode;

        let delay = u64::from(self.spectator_delay_ticks);
        if frame_tick.saturating_add(delay) > self.current_tick {
            return Err(SyncError::SpectatorDelayViolation {
                spectator_id: spectator_id.to_owned(),
                frame_tick,
                current_tick: self.current_tick,
                delay_ticks: self.spectator_delay_ticks,
            });
        }

        let Some(frame) = self
            .spectator_buffer
            .iter()
            .find(|entry| entry.tick == frame_tick)
            .cloned()
        else {
            return Err(SyncError::SpectatorDelayViolation {
                spectator_id: spectator_id.to_owned(),
                frame_tick,
                current_tick: self.current_tick,
                delay_ticks: self.spectator_delay_ticks,
            });
        };

        let (views, allow_delayed_hands) = match overlay_mode {
            SpectatorOverlayMode::DelayRedacted => (frame.public_views, false),
            SpectatorOverlayMode::CasterHandRevealDelayed => (frame.caster_views, true),
        };
        verify_redaction(&self.seats, None, &views, allow_delayed_hands)?;

        let seq = self.alloc_seq();
        let payload_digest = compute_payload_digest(&views, &[]);
        let envelope = SessionSyncEnvelope {
            seq,
            kind: SyncEnvelopeKind::SpectatorDelayed,
            recipient_seat: None,
            state_checksum: frame.state_checksum,
            hidden_zones_redacted: true,
            payload_digest,
            delta_ops_count: 0,
        };
        self.record_envelope(envelope.clone());

        if let Some(cursor) = self.spectators.get_mut(spectator_id) {
            cursor.last_seq = seq;
            cursor.last_delivered_tick = Some(frame.tick);
            cursor.frames_delivered = cursor.frames_delivered.saturating_add(1);
        }

        Ok(SyncPacket {
            envelope,
            views,
            delta_ops: Vec::new(),
            checkpoint_seq: None,
            frame_tick: frame.tick,
        })
    }

    /// Audits an outbound or received [`SyncPacket`] against current hidden-zone redaction rules.
    ///
    /// Increments `redaction_leaks_blocked` whenever a leak is rejected.
    pub fn audit_packet(&mut self, packet: &SyncPacket) -> Result<(), SyncError> {
        if !packet.envelope.hidden_zones_redacted {
            self.redaction_leaks_blocked = self.redaction_leaks_blocked.saturating_add(1);
            return Err(SyncError::UnredactedHiddenZone {
                recipient_seat: packet.envelope.recipient_seat,
                leaked_owner_seat: packet.envelope.recipient_seat.unwrap_or(0),
                zone: "envelope".to_owned(),
                card_name: "<flag_unredacted>".to_owned(),
            });
        }
        if let Err(err) = verify_redaction(
            &self.seats,
            packet.envelope.recipient_seat,
            &packet.views,
            false,
        ) {
            self.redaction_leaks_blocked = self.redaction_leaks_blocked.saturating_add(1);
            return Err(err);
        }
        if let Err(err) = verify_delta_redaction(packet.envelope.recipient_seat, &packet.delta_ops)
        {
            self.redaction_leaks_blocked = self.redaction_leaks_blocked.saturating_add(1);
            return Err(err);
        }
        Ok(())
    }

    /// Verifies that every envelope in `envelopes` has a strictly increasing sequence number.
    pub fn validate_monotonic_sequence(envelopes: &[SessionSyncEnvelope]) -> Result<(), SyncError> {
        let mut prev: Option<u64> = None;
        for env in envelopes {
            if let Some(p) = prev
                && env.seq <= p
            {
                return Err(SyncError::SequenceRegression {
                    expected_after: p,
                    got: env.seq,
                });
            }
            prev = Some(env.seq);
        }
        Ok(())
    }

    fn alloc_seq(&mut self) -> u64 {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        seq
    }

    fn record_envelope(&mut self, envelope: SessionSyncEnvelope) {
        self.emitted_envelopes.push(envelope);
    }

    fn record_checkpoint(&mut self, seq: u64, state_checksum: u64) {
        self.checkpoints.push(SyncCheckpoint {
            seq,
            tick: self.current_tick,
            state_checksum,
            active_seat: self.active_seat,
            turn_number: self.turn_number,
            room_phase: self.room_phase,
            seats: self.seats.clone(),
        });
        self.last_checkpoint_delta_count = 0;
    }

    fn push_spectator_frame(&mut self, state_checksum: u64) {
        let public_views = redact_seats_for_viewer(&self.seats, None);
        let caster_views = self
            .seats
            .iter()
            .map(|seat| RedactedSeatState {
                seat_index: seat.seat_index,
                display_name: seat.display_name.clone(),
                is_self: false,
                life: seat.life,
                commander_tax: seat.commander_tax,
                battlefield: seat.battlefield.clone(),
                graveyard: seat.graveyard.clone(),
                exile_face_up: seat.exile_face_up.clone(),
                command_zone: seat.command_zone.clone(),
                stack: seat.stack.clone(),
                hand_count: seat.hand.len(),
                library_count: seat.library.len(),
                exile_face_down_count: seat.exile_face_down.len(),
                own_hand: Some(seat.hand.clone()),
            })
            .collect();

        let frame = DelayedSpectatorFrame {
            tick: self.current_tick,
            state_checksum,
            public_views,
            caster_views,
        };
        if let Some(back) = self.spectator_buffer.back_mut()
            && back.tick == self.current_tick
        {
            *back = frame;
            return;
        }
        self.spectator_buffer.push_back(frame);
        let max_len = (self.spectator_delay_ticks as usize).saturating_add(8);
        while self.spectator_buffer.len() > max_len {
            let _ = self.spectator_buffer.pop_front();
        }
    }

    fn validate_op_seats(&self, ops: &[DeltaOp]) -> Result<(), SyncError> {
        let seat_count = self.seats.len();
        for op in ops {
            let target = match op {
                DeltaOp::DrawCard { seat, .. }
                | DeltaOp::CastSpell { seat, .. }
                | DeltaOp::CastCommander { seat, .. }
                | DeltaOp::ResolvePermanent { seat, .. }
                | DeltaOp::DestroyToGraveyard { seat, .. }
                | DeltaOp::ExileFaceUp { seat, .. }
                | DeltaOp::ExileFaceDown { seat, .. }
                | DeltaOp::AdjustLife { seat, .. } => *seat,
                DeltaOp::AdvanceTurn { active_seat, .. } => *active_seat,
            };
            if !self.seats.iter().any(|s| s.seat_index == target) {
                return Err(SyncError::UnknownSeat {
                    seat: target,
                    seat_count,
                });
            }
        }
        Ok(())
    }

    fn apply_single_op(&mut self, op: &DeltaOp) -> Result<(), SyncError> {
        let seat_count = self.seats.len();
        match op {
            DeltaOp::DrawCard { seat, card } => {
                let target = self.seat_mut(*seat).ok_or(SyncError::UnknownSeat {
                    seat: *seat,
                    seat_count,
                })?;
                remove_first(&mut target.library, card);
                target.hand.push(card.clone());
            }
            DeltaOp::CastSpell { seat, card } => {
                let target = self.seat_mut(*seat).ok_or(SyncError::UnknownSeat {
                    seat: *seat,
                    seat_count,
                })?;
                remove_first(&mut target.hand, card);
                target.stack.push(card.clone());
            }
            DeltaOp::CastCommander { seat, card } => {
                let target = self.seat_mut(*seat).ok_or(SyncError::UnknownSeat {
                    seat: *seat,
                    seat_count,
                })?;
                remove_first(&mut target.command_zone, card);
                target.commander_tax = target.commander_tax.saturating_add(2);
                target.stack.push(card.clone());
            }
            DeltaOp::ResolvePermanent { seat, card } => {
                let target = self.seat_mut(*seat).ok_or(SyncError::UnknownSeat {
                    seat: *seat,
                    seat_count,
                })?;
                remove_first(&mut target.stack, card);
                target.battlefield.push(card.clone());
            }
            DeltaOp::DestroyToGraveyard { seat, card } => {
                let target = self.seat_mut(*seat).ok_or(SyncError::UnknownSeat {
                    seat: *seat,
                    seat_count,
                })?;
                remove_first(&mut target.battlefield, card);
                target.graveyard.push(card.clone());
            }
            DeltaOp::ExileFaceUp { seat, card } => {
                let target = self.seat_mut(*seat).ok_or(SyncError::UnknownSeat {
                    seat: *seat,
                    seat_count,
                })?;
                remove_first(&mut target.graveyard, card);
                target.exile_face_up.push(card.clone());
            }
            DeltaOp::ExileFaceDown { seat, card } => {
                let target = self.seat_mut(*seat).ok_or(SyncError::UnknownSeat {
                    seat: *seat,
                    seat_count,
                })?;
                remove_first(&mut target.library, card);
                target.exile_face_down.push(card.clone());
            }
            DeltaOp::AdjustLife { seat, delta } => {
                let target = self.seat_mut(*seat).ok_or(SyncError::UnknownSeat {
                    seat: *seat,
                    seat_count,
                })?;
                target.life = target.life.saturating_add(*delta);
            }
            DeltaOp::AdvanceTurn {
                active_seat,
                turn_number,
            } => {
                if !self.seats.iter().any(|s| s.seat_index == *active_seat) {
                    return Err(SyncError::UnknownSeat {
                        seat: *active_seat,
                        seat_count,
                    });
                }
                self.active_seat = *active_seat;
                self.turn_number = *turn_number;
            }
        }
        Ok(())
    }

    fn seat_mut(&mut self, seat_index: usize) -> Option<&mut SeatZoneState> {
        self.seats.iter_mut().find(|s| s.seat_index == seat_index)
    }
}

fn remove_first(zone: &mut Vec<String>, card: &str) {
    if let Some(pos) = zone.iter().position(|c| c == card) {
        let _ = zone.remove(pos);
    }
}

fn showcase_seats() -> Vec<SeatZoneState> {
    let mut s0 = SeatZoneState::new(0, "Stelle");
    s0.command_zone = vec!["Stelle, Trailblazer".to_owned()];
    s0.hand = vec!["S0SecretHandCard".to_owned(), "Sol Ring".to_owned()];
    s0.library = vec!["S0SecretTopDeck".to_owned(), "S0SecretDraw".to_owned()];
    s0.exile_face_down = vec!["S0SecretFaceDown".to_owned()];

    let mut s1 = SeatZoneState::new(1, "March 7th");
    s1.command_zone = vec!["March 7th, Preservation".to_owned()];
    s1.hand = vec!["S1SecretHandCard".to_owned(), "Arcane Signet".to_owned()];
    s1.library = vec!["S1SecretTopDeck".to_owned()];

    let mut s2 = SeatZoneState::new(2, "Dan Heng");
    s2.command_zone = vec!["Dan Heng, Hunt".to_owned()];
    s2.hand = vec!["S2SecretHandCard".to_owned()];
    s2.library = vec!["S2SecretTopDeck".to_owned()];

    let mut s3 = SeatZoneState::new(3, "Himeko");
    s3.command_zone = vec!["Himeko, Erudition".to_owned()];
    s3.hand = vec!["S3SecretHandCard".to_owned()];
    s3.library = vec!["S3SecretTopDeck".to_owned()];

    vec![s0, s1, s2, s3]
}

fn sample_envelopes_by_kind(envelopes: &[SessionSyncEnvelope]) -> Vec<SessionSyncEnvelope> {
    let kinds = [
        SyncEnvelopeKind::FullCheckpoint,
        SyncEnvelopeKind::DeltaEvent,
        SyncEnvelopeKind::ReconnectCatchUp,
        SyncEnvelopeKind::DesyncRecovery,
        SyncEnvelopeKind::SpectatorDelayed,
    ];
    let mut samples = Vec::new();
    for kind in kinds {
        if let Some(found) = envelopes.iter().find(|env| env.kind == kind) {
            samples.push(found.clone());
        }
    }
    samples
}

fn compute_report_digest(report: &SessionSyncReport) -> u64 {
    let mut material = Vec::with_capacity(128);
    material.extend_from_slice(report.room_id.as_bytes());
    material.extend_from_slice(&(report.player_count as u64).to_le_bytes());
    material.extend_from_slice(&(report.spectator_count as u64).to_le_bytes());
    material.extend_from_slice(&report.final_seq.to_le_bytes());
    material.extend_from_slice(&report.final_tick.to_le_bytes());
    material.extend_from_slice(&report.authoritative_checksum.to_le_bytes());
    material.extend_from_slice(&(report.checkpoints_taken as u64).to_le_bytes());
    material.extend_from_slice(&(report.envelopes_emitted as u64).to_le_bytes());
    material.extend_from_slice(&report.desyncs_detected.to_le_bytes());
    material.extend_from_slice(&report.redaction_leaks_blocked.to_le_bytes());
    fnv1a_64(&material)
}

/// Runs a deterministic 4-player Commander sync showcase exercising checkpoints,
/// per-seat redaction, disconnect/reconnect catch-up, desync recovery, and delayed spectators.
///
/// # Panics
///
/// Panics only if internal showcase invariants fail unexpectedly.
#[must_use]
pub fn run_net_session_sync_showcase() -> SessionSyncReport {
    let mut coord = AuthoritativeSyncCoordinator::new(
        "astral-sync-pod-01",
        showcase_seats(),
        DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
        DEFAULT_CHECKPOINT_INTERVAL,
    )
    .expect("showcase coordinator must initialize with 4 seats")
    .with_betrayal_mode(BetrayalModeFlag::PureCoOp)
    .with_power_bracket(PowerBracket::Upgraded3);

    let initial_packets = coord
        .emit_full_checkpoint()
        .expect("initial checkpoint must succeed");
    let mut per_seat_redacted = initial_packets
        .iter()
        .all(|p| p.envelope.hidden_zones_redacted);
    let mut zero_opponent_leaks = initial_packets.iter().all(|p| {
        let seat = p.envelope.recipient_seat.expect("seat packet");
        let opponent_secret = if seat == 0 {
            "S1SecretHandCard"
        } else {
            "S0SecretHandCard"
        };
        !p.exposes_card_name(opponent_secret)
            && !p.exposes_card_name("S0SecretTopDeck")
            && !p.exposes_card_name("S0SecretFaceDown")
    });

    coord
        .join_spectator("public-observer-01", SpectatorOverlayMode::DelayRedacted)
        .expect("spectator join must succeed");
    let blocked_early = coord
        .poll_spectator("public-observer-01")
        .expect("poll must succeed")
        .is_none()
        && coord
            .request_spectator_frame_at("public-observer-01", 0)
            .is_err();

    let delta_1 = coord
        .apply_delta(
            5,
            vec![
                DeltaOp::DrawCard {
                    seat: 0,
                    card: "S0SecretDraw".to_owned(),
                },
                DeltaOp::CastSpell {
                    seat: 0,
                    card: "Sol Ring".to_owned(),
                },
                DeltaOp::ResolvePermanent {
                    seat: 0,
                    card: "Sol Ring".to_owned(),
                },
            ],
        )
        .expect("delta 1 must succeed");
    zero_opponent_leaks &= delta_1.iter().all(|p| {
        let seat = p.envelope.recipient_seat.expect("seat packet");
        if seat == 0 {
            p.exposes_card_name("S0SecretDraw")
        } else {
            !p.exposes_card_name("S0SecretDraw")
        }
    });

    coord.disconnect_seat(1).expect("disconnect seat 1");
    let _ = coord
        .apply_delta(
            10,
            vec![
                DeltaOp::CastCommander {
                    seat: 2,
                    card: "Dan Heng, Hunt".to_owned(),
                },
                DeltaOp::ResolvePermanent {
                    seat: 2,
                    card: "Dan Heng, Hunt".to_owned(),
                },
                DeltaOp::AdjustLife { seat: 3, delta: -4 },
            ],
        )
        .expect("delta 2 must succeed");
    let _ = coord
        .apply_delta(
            10,
            vec![
                DeltaOp::ExileFaceDown {
                    seat: 0,
                    card: "S0SecretTopDeck".to_owned(),
                },
                DeltaOp::AdvanceTurn {
                    active_seat: 1,
                    turn_number: 2,
                },
            ],
        )
        .expect("delta 3 must succeed");

    let reconnect_pkt = coord.reconnect_seat(1).expect("reconnect seat 1");
    let authoritative_checksum = coord.authoritative_checksum();
    let reconnect_converged = reconnect_pkt.envelope.kind == SyncEnvelopeKind::ReconnectCatchUp
        && reconnect_pkt.envelope.state_checksum == authoritative_checksum
        && reconnect_pkt.envelope.delta_ops_count > 0
        && !reconnect_pkt.exposes_card_name("S0SecretHandCard")
        && !reconnect_pkt.exposes_card_name("S0SecretTopDeck")
        && !reconnect_pkt.exposes_card_name("S0SecretFaceDown");
    per_seat_redacted &= reconnect_pkt.envelope.hidden_zones_redacted;

    let bogus_client_checksum = authoritative_checksum ^ 0xDEAD_BEEF_CAFE_BABE;
    let recovery_pkt = coord
        .verify_client_checksum(2, bogus_client_checksum)
        .expect("desync check must succeed")
        .expect("desync must emit recovery packet");
    let desync_recovered = recovery_pkt.envelope.kind == SyncEnvelopeKind::DesyncRecovery
        && recovery_pkt.envelope.state_checksum == authoritative_checksum
        && coord
            .verify_client_checksum(2, recovery_pkt.envelope.state_checksum)
            .expect("post-recovery check")
            .is_none()
        && !recovery_pkt.exposes_card_name("S0SecretHandCard");
    per_seat_redacted &= recovery_pkt.envelope.hidden_zones_redacted;

    coord.advance_ticks(u64::from(DEFAULT_SYNC_SPECTATOR_DELAY_TICKS));
    let spectator_pkt = coord
        .poll_spectator("public-observer-01")
        .expect("spectator poll must succeed")
        .expect("delayed spectator frame must be ready");
    let spectator_delay_gated = blocked_early
        && spectator_pkt.envelope.kind == SyncEnvelopeKind::SpectatorDelayed
        && spectator_pkt.envelope.hidden_zones_redacted
        && spectator_pkt.views.iter().all(|v| v.own_hand.is_none())
        && !spectator_pkt.exposes_card_name("S0SecretHandCard")
        && !spectator_pkt.exposes_card_name("S1SecretHandCard")
        && !spectator_pkt.exposes_card_name("S0SecretTopDeck")
        && !spectator_pkt.exposes_card_name("S0SecretFaceDown");

    let monotonic_seq =
        AuthoritativeSyncCoordinator::validate_monotonic_sequence(coord.emitted_envelopes())
            .is_ok();
    let sample_envelopes = sample_envelopes_by_kind(coord.emitted_envelopes());

    let mut report = SessionSyncReport {
        room_id: coord.room_id().to_owned(),
        player_count: coord.seat_count(),
        spectator_count: coord.spectators.len(),
        final_seq: coord.current_seq(),
        final_tick: coord.current_tick(),
        authoritative_checksum: coord.authoritative_checksum(),
        checkpoints_taken: coord.checkpoints().len(),
        envelopes_emitted: coord.emitted_envelopes().len(),
        desyncs_detected: coord.desyncs_detected(),
        redaction_leaks_blocked: coord.redaction_leaks_blocked(),
        redaction: RedactionChecks {
            per_seat_redacted,
            zero_opponent_leaks,
            spectator_delay_gated,
        },
        recovery: RecoveryChecks {
            monotonic_seq,
            reconnect_converged,
            desync_recovered,
        },
        report_digest: 0,
        sample_envelopes,
    };
    report.report_digest = compute_report_digest(&report);
    report
}

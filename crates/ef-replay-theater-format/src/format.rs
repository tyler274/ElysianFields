//! Versioned `ReplayArchiveV1` binary/JSON container with periodic keyframes and FNV-1a integrity.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_corpus::{MultiplayerFormat, fnv1a_64};
use ef_net_transport::{POD_SEAT_COUNT, SERVER_SEAT_ID, validate_seat_id};
use ef_spectator_broadcast_ui::{WinProbInput, compute_win_probability_bps};
use ef_stage3d_theater_player::{CameraShotKind, FNV1A_OFFSET_BASIS, FNV1A_PRIME};
use serde::{Deserialize, Serialize};

use crate::commentary::CommentaryTrack;
use crate::error::ReplayTheaterError;

/// Four-byte magic prefix identifying a binary `ReplayArchiveV1` container.
pub const REPLAY_MAGIC: [u8; 4] = *b"EFRP";

/// Current replay archive schema version.
pub const REPLAY_SCHEMA_VERSION: u16 = 1;

/// Lowest schema version accepted by this decoder.
pub const MIN_SUPPORTED_SCHEMA_VERSION: u16 = 1;

/// Highest schema version accepted by this decoder.
pub const MAX_SUPPORTED_SCHEMA_VERSION: u16 = 1;

/// Fixed byte length of the little-endian binary [`ReplayHeader`].
///
/// Layout:
/// - `[0..4]`: magic (`"EFRP"`)
/// - `[4..6]`: `schema_version` (`u16`)
/// - `[6..8]`: `flags` (`u16`: bit 0 = has commentary, bit 1 = redacted export)
/// - `[8..16]`: `seed` (`u64`)
/// - `[16..20]`: `keyframe_interval` (`u32`)
/// - `[20]`: `seat_count` (`u8`)
/// - `[21]`: `format_tag` (`u8`)
/// - `[22..24]`: `reserved` (`u16`, must be `0`)
/// - `[24..28]`: `payload_len` (`u32`)
/// - `[28..32]`: `frame_count` (`u32`)
/// - `[32..40]`: `integrity_digest` (`u64`, FNV-1a 64-bit over header `[0..32]` + payload bytes)
pub const REPLAY_HEADER_LEN: usize = 40;

/// Maximum permitted serialized JSON payload size (16 MiB).
pub const MAX_ARCHIVE_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

/// Maximum number of player seats supported by a replay archive (supports up to 6p Emperor).
pub const MAX_REPLAY_SEATS: usize = 6;

/// Header flag indicating the archive carries at least one commentary marker.
pub const FLAG_HAS_COMMENTARY: u16 = 1 << 0;

/// Header flag indicating the archive was exported with hidden zones stripped.
pub const FLAG_REDACTED_EXPORT: u16 = 1 << 1;

/// Validates a replay archive schema version fail-closed against supported bounds.
pub const fn validate_schema_version(version: u16) -> Result<(), ReplayTheaterError> {
    if version < MIN_SUPPORTED_SCHEMA_VERSION {
        Err(ReplayTheaterError::SchemaTooOld {
            min_supported: MIN_SUPPORTED_SCHEMA_VERSION,
            got: version,
        })
    } else if version > MAX_SUPPORTED_SCHEMA_VERSION {
        Err(ReplayTheaterError::SchemaTooNew {
            max_supported: MAX_SUPPORTED_SCHEMA_VERSION,
            got: version,
        })
    } else {
        Ok(())
    }
}

/// Maps a [`MultiplayerFormat`] to its stable wire byte tag.
#[must_use]
pub const fn format_to_tag(format: MultiplayerFormat) -> u8 {
    match format {
        MultiplayerFormat::FreeForAllCommander => 1,
        MultiplayerFormat::TwoHeadedGiant => 2,
        MultiplayerFormat::Archenemy => 3,
        MultiplayerFormat::Planechase => 4,
        MultiplayerFormat::Emperor => 5,
        MultiplayerFormat::Oathbreaker => 6,
    }
}

/// Maps a wire byte tag back to its [`MultiplayerFormat`].
#[must_use]
pub const fn format_from_tag(tag: u8) -> Option<MultiplayerFormat> {
    match tag {
        1 => Some(MultiplayerFormat::FreeForAllCommander),
        2 => Some(MultiplayerFormat::TwoHeadedGiant),
        3 => Some(MultiplayerFormat::Archenemy),
        4 => Some(MultiplayerFormat::Planechase),
        5 => Some(MultiplayerFormat::Emperor),
        6 => Some(MultiplayerFormat::Oathbreaker),
        _ => None,
    }
}

/// Computes the deterministic FNV-1a 64-bit integrity digest over a 32-byte header prefix and
/// serialized payload bytes.
#[must_use]
pub fn compute_archive_digest(header_prefix: &[u8; 32], payload: &[u8]) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for &byte in header_prefix.iter().chain(payload.iter()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

/// Fixed-size binary header prepended to every encoded [`ReplayArchiveV1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayHeader {
    /// Archive schema version; validated against `[MIN_SUPPORTED_SCHEMA_VERSION, MAX_SUPPORTED_SCHEMA_VERSION]`.
    pub schema_version: u16,
    /// Bitmask of `FLAG_*` metadata bits.
    pub flags: u16,
    /// Deterministic match seed.
    pub seed: u64,
    /// Number of delta frames between automatically captured keyframes.
    pub keyframe_interval: u32,
    /// Number of seats registered in this archive (`1..=MAX_REPLAY_SEATS`).
    pub seat_count: u8,
    /// Wire tag identifying the [`MultiplayerFormat`].
    pub format_tag: u8,
    /// Reserved bytes (must be zero in v1).
    pub reserved: u16,
    /// Byte length of the serialized JSON body immediately following the header.
    pub payload_len: u32,
    /// Total number of delta frames stored in the archive.
    pub frame_count: u32,
    /// FNV-1a 64-bit integrity digest covering `[0..32]` + payload bytes.
    pub integrity_digest: u64,
}

impl ReplayHeader {
    /// Serializes the 32-byte header prefix prior to `integrity_digest`.
    #[must_use]
    pub fn prefix_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        out[0..4].copy_from_slice(&REPLAY_MAGIC);
        out[4..6].copy_from_slice(&self.schema_version.to_le_bytes());
        out[6..8].copy_from_slice(&self.flags.to_le_bytes());
        out[8..16].copy_from_slice(&self.seed.to_le_bytes());
        out[16..20].copy_from_slice(&self.keyframe_interval.to_le_bytes());
        out[20] = self.seat_count;
        out[21] = self.format_tag;
        out[22..24].copy_from_slice(&self.reserved.to_le_bytes());
        out[24..28].copy_from_slice(&self.payload_len.to_le_bytes());
        out[28..32].copy_from_slice(&self.frame_count.to_le_bytes());
        out
    }

    /// Serializes the full 40-byte header including magic and FNV-1a integrity digest.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; REPLAY_HEADER_LEN] {
        let mut out = [0u8; REPLAY_HEADER_LEN];
        out[0..32].copy_from_slice(&self.prefix_bytes());
        out[32..40].copy_from_slice(&self.integrity_digest.to_le_bytes());
        out
    }

    /// Parses and validates structural invariants from the first [`REPLAY_HEADER_LEN`] bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ReplayTheaterError> {
        if bytes.len() < REPLAY_HEADER_LEN {
            return Err(ReplayTheaterError::TruncatedArchive {
                expected_min: REPLAY_HEADER_LEN,
                actual: bytes.len(),
            });
        }
        let mut magic = [0u8; 4];
        magic.copy_from_slice(&bytes[0..4]);
        if magic != REPLAY_MAGIC {
            return Err(ReplayTheaterError::BadMagic { got: magic });
        }

        let schema_version = u16::from_le_bytes([bytes[4], bytes[5]]);
        validate_schema_version(schema_version)?;

        let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
        let seed = u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]);
        let keyframe_interval = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        if keyframe_interval == 0 {
            return Err(ReplayTheaterError::InvalidKeyframeInterval {
                interval: keyframe_interval,
            });
        }
        let seat_count = bytes[20];
        if seat_count == 0 {
            return Err(ReplayTheaterError::EmptySeats);
        }
        if usize::from(seat_count) > MAX_REPLAY_SEATS {
            return Err(ReplayTheaterError::TooManySeats {
                count: usize::from(seat_count),
                max: MAX_REPLAY_SEATS,
            });
        }
        let format_tag = bytes[21];
        if format_from_tag(format_tag).is_none() {
            return Err(ReplayTheaterError::HeaderBodyMismatch {
                field: "format_tag",
                header: format_tag.to_string(),
                body: "unknown".to_owned(),
            });
        }
        let reserved = u16::from_le_bytes([bytes[22], bytes[23]]);
        if reserved != 0 {
            return Err(ReplayTheaterError::NonZeroReserved { got: reserved });
        }
        let payload_len = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        if payload_len as usize > MAX_ARCHIVE_PAYLOAD_BYTES {
            return Err(ReplayTheaterError::PayloadTooLarge {
                actual: payload_len as usize,
                max: MAX_ARCHIVE_PAYLOAD_BYTES,
            });
        }
        let frame_count = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]);
        let integrity_digest = u64::from_le_bytes([
            bytes[32], bytes[33], bytes[34], bytes[35], bytes[36], bytes[37], bytes[38], bytes[39],
        ]);

        Ok(Self {
            schema_version,
            flags,
            seed,
            keyframe_interval,
            seat_count,
            format_tag,
            reserved,
            payload_len,
            frame_count,
            integrity_digest,
        })
    }
}

/// Player seat metadata stored inside a [`ReplayArchiveV1`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplaySeat {
    /// Zero-based seat identifier (`0..seat_count`).
    pub seat_id: u8,
    /// Display name shown in overlays and commentary.
    pub display_name: String,
    /// Optional commander or signature card name.
    pub commander_name: Option<String>,
    /// Optional team identifier for team formats (`TwoHeadedGiant`, `Emperor`).
    pub team_id: Option<u8>,
}

/// Full authoritative per-seat state snapshot captured inside [`ReplayState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatState {
    /// Zero-based seat identifier.
    pub seat_id: u8,
    /// Current life total.
    pub life: i32,
    /// Highest single-commander damage taken.
    pub commander_damage_taken: i32,
    /// Accumulated poison counters.
    pub poison: u32,
    /// Private hand contents (redacted for spectators and opponents).
    pub hand: Vec<String>,
    /// Private library order (redacted for spectators, opponents, and owner).
    pub library: Vec<String>,
    /// Public battlefield permanents.
    pub battlefield: Vec<String>,
    /// Public graveyard cards.
    pub graveyard: Vec<String>,
    /// Public face-up exile zone.
    pub exile_face_up: Vec<String>,
    /// Private face-down exile zone (redacted for spectators and opponents).
    pub exile_face_down: Vec<String>,
    /// Public command zone cards.
    pub command_zone: Vec<String>,
    /// Whether this seat has been eliminated.
    pub eliminated: bool,
}

/// Complete authoritative game snapshot at a deterministic tick and sequence number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayState {
    /// Simulation tick of this snapshot.
    pub tick: u64,
    /// Monotonic sequence counter (`0` for `initial_state`, `1..=N` after deltas).
    pub seq: u64,
    /// Seat ID holding the active turn.
    pub active_seat: u8,
    /// 1-based game turn counter.
    pub turn_number: u32,
    /// Current turn step or phase label.
    pub phase_label: String,
    /// Public stack entries from bottom to top.
    pub stack: Vec<String>,
    /// Authoritative per-seat states sorted strictly by `seat_id`.
    pub seats: Vec<SeatState>,
    /// Optional adaptive music state hint for theater playback.
    pub music_state_hint: Option<String>,
    /// Optional Stage3D camera framing preset synchronized with this state.
    pub camera_shot: Option<CameraShotKind>,
    /// Deterministic pure-integer win probability shares in basis points per seat.
    pub win_prob_bps: Vec<u16>,
}

impl ReplayState {
    /// Computes the deterministic FNV-1a 64-bit digest of this authoritative state.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let encoded = serde_json::to_vec(self).unwrap_or_default();
        fnv1a_64(&encoded)
    }

    /// Recomputes `win_prob_bps` via [`ef_spectator_broadcast_ui::compute_win_probability_bps`].
    pub fn refresh_win_probabilities(&mut self) -> Result<(), ReplayTheaterError> {
        let inputs_json: Vec<serde_json::Value> = self
            .seats
            .iter()
            .map(|seat| {
                let life = if seat.eliminated { 0 } else { seat.life };
                let board_threat = u32::try_from(seat.battlefield.len())
                    .unwrap_or(u32::MAX)
                    .saturating_mul(4);
                serde_json::json!({
                    "player_id": u32::from(seat.seat_id).saturating_add(1),
                    "life": life,
                    "hand_count": seat.hand.len(),
                    "board_threat": board_threat,
                    "commander_damage_taken": seat.commander_damage_taken,
                })
            })
            .collect();
        let inputs: Vec<WinProbInput> =
            serde_json::from_value(serde_json::Value::Array(inputs_json))
                .map_err(|err| ReplayTheaterError::Serialization(err.to_string()))?;
        let shares = compute_win_probability_bps(&inputs);
        self.win_prob_bps = shares.into_iter().map(|(_, bps)| bps).collect();
        Ok(())
    }

    /// Applies a single validated [`ReplayDelta`] in place, advancing tick and sequence.
    pub fn apply_delta(&mut self, delta: &ReplayDelta) -> Result<(), ReplayTheaterError> {
        let seat_count = self.seats.len();
        validate_replay_actor(delta.actor_seat, seat_count)?;
        if delta.tick < self.tick {
            return Err(ReplayTheaterError::NonMonotonicFrame {
                prev_tick: self.tick,
                got_tick: delta.tick,
            });
        }
        if delta.seq <= self.seq {
            return Err(ReplayTheaterError::NonMonotonicSequence {
                prev_seq: self.seq,
                got_seq: delta.seq,
            });
        }

        for op in &delta.ops {
            self.apply_op(op)?;
        }
        self.tick = delta.tick;
        self.seq = delta.seq;
        self.refresh_win_probabilities()?;
        Ok(())
    }

    fn seat_mut(&mut self, seat_id: u8) -> Result<&mut SeatState, ReplayTheaterError> {
        let seat_count = self.seats.len();
        self.seats.iter_mut().find(|s| s.seat_id == seat_id).ok_or(
            ReplayTheaterError::InvalidSeatId {
                seat_id,
                seat_count,
            },
        )
    }

    fn apply_op(&mut self, op: &ReplayDeltaKind) -> Result<(), ReplayTheaterError> {
        match op {
            ReplayDeltaKind::LifeChange { seat_id, delta } => {
                let seat = self.seat_mut(*seat_id)?;
                seat.life = seat.life.saturating_add(*delta);
                if seat.life <= 0 {
                    seat.eliminated = true;
                }
            }
            ReplayDeltaKind::CommanderDamage { seat_id, amount } => {
                let seat = self.seat_mut(*seat_id)?;
                seat.commander_damage_taken = seat.commander_damage_taken.saturating_add(*amount);
                seat.life = seat.life.saturating_sub(*amount);
                if seat.life <= 0 || seat.commander_damage_taken >= 21 {
                    seat.eliminated = true;
                }
            }
            ReplayDeltaKind::PoisonAdd { seat_id, amount } => {
                let seat = self.seat_mut(*seat_id)?;
                seat.poison = seat.poison.saturating_add(*amount);
                if seat.poison >= 10 {
                    seat.eliminated = true;
                }
            }
            ReplayDeltaKind::DrawCard { seat_id, card } => {
                let seat = self.seat_mut(*seat_id)?;
                if let Some(pos) = seat.library.iter().position(|c| c == card) {
                    seat.library.remove(pos);
                }
                seat.hand.push(card.clone());
            }
            ReplayDeltaKind::PlayPublicCard {
                seat_id,
                card,
                from_hand,
            } => {
                let seat = self.seat_mut(*seat_id)?;
                if *from_hand && let Some(pos) = seat.hand.iter().position(|c| c == card) {
                    seat.hand.remove(pos);
                }
                seat.battlefield.push(card.clone());
            }
            ReplayDeltaKind::CastToStack {
                seat_id,
                card,
                from_hand,
            } => {
                if *from_hand {
                    let seat = self.seat_mut(*seat_id)?;
                    if let Some(pos) = seat.hand.iter().position(|c| c == card) {
                        seat.hand.remove(pos);
                    }
                } else {
                    let _ = self.seat_mut(*seat_id)?;
                }
                self.stack.push(card.clone());
            }
            ReplayDeltaKind::ResolveTopStack {
                to_graveyard_seat,
                to_battlefield_seat,
            } => {
                if let Some(card) = self.stack.pop() {
                    if let Some(seat_id) = to_battlefield_seat {
                        self.seat_mut(*seat_id)?.battlefield.push(card);
                    } else if let Some(seat_id) = to_graveyard_seat {
                        self.seat_mut(*seat_id)?.graveyard.push(card);
                    }
                }
            }
            ReplayDeltaKind::MoveToGraveyard {
                seat_id,
                card,
                from_battlefield,
            } => {
                let seat = self.seat_mut(*seat_id)?;
                if *from_battlefield
                    && let Some(pos) = seat.battlefield.iter().position(|c| c == card)
                {
                    seat.battlefield.remove(pos);
                }
                seat.graveyard.push(card.clone());
            }
            ReplayDeltaKind::ExileFaceDown {
                seat_id,
                card,
                from_hand,
            } => {
                let seat = self.seat_mut(*seat_id)?;
                if *from_hand && let Some(pos) = seat.hand.iter().position(|c| c == card) {
                    seat.hand.remove(pos);
                }
                seat.exile_face_down.push(card.clone());
            }
            ReplayDeltaKind::AdvanceTurn {
                next_seat,
                turn_number,
                phase_label,
            } => {
                let _ = self.seat_mut(*next_seat)?;
                self.active_seat = *next_seat;
                self.turn_number = *turn_number;
                self.phase_label.clone_from(phase_label);
            }
            ReplayDeltaKind::EliminateSeat { seat_id } => {
                self.seat_mut(*seat_id)?.eliminated = true;
            }
            ReplayDeltaKind::TheaterCue {
                camera_shot,
                music_hint,
            } => {
                self.camera_shot = Some(*camera_shot);
                self.music_state_hint = Some(music_hint.clone());
            }
        }
        Ok(())
    }
}

/// Atomic state transition encoded inside a [`ReplayDelta`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayDeltaKind {
    /// Adjusts a seat's life total.
    LifeChange {
        /// Target seat.
        seat_id: u8,
        /// Signed life change.
        delta: i32,
    },
    /// Records commander damage against a seat (also subtracts life).
    CommanderDamage {
        /// Target seat.
        seat_id: u8,
        /// Damage dealt.
        amount: i32,
    },
    /// Adds poison counters to a seat.
    PoisonAdd {
        /// Target seat.
        seat_id: u8,
        /// Poison counters added.
        amount: u32,
    },
    /// Draws a card into a seat's private hand (removes matching top entry from library if present).
    DrawCard {
        /// Drawing seat.
        seat_id: u8,
        /// Card name drawn.
        card: String,
    },
    /// Moves a card to the public battlefield.
    PlayPublicCard {
        /// Acting seat.
        seat_id: u8,
        /// Card name.
        card: String,
        /// Whether to remove the card from hand first.
        from_hand: bool,
    },
    /// Pushes a spell onto the public stack.
    CastToStack {
        /// Casting seat.
        seat_id: u8,
        /// Card name.
        card: String,
        /// Whether to remove the card from hand first.
        from_hand: bool,
    },
    /// Pops the top spell off the stack and routes it to battlefield or graveyard.
    ResolveTopStack {
        /// Optional destination graveyard seat.
        to_graveyard_seat: Option<u8>,
        /// Optional destination battlefield seat.
        to_battlefield_seat: Option<u8>,
    },
    /// Moves a card to a seat's public graveyard.
    MoveToGraveyard {
        /// Target seat.
        seat_id: u8,
        /// Card name.
        card: String,
        /// Whether to remove from battlefield first.
        from_battlefield: bool,
    },
    /// Exiles a card face-down into a seat's private exile zone.
    ExileFaceDown {
        /// Target seat.
        seat_id: u8,
        /// Card name.
        card: String,
        /// Whether to remove from hand first.
        from_hand: bool,
    },
    /// Advances active turn seat, turn counter, and phase label.
    AdvanceTurn {
        /// Seat gaining the turn.
        next_seat: u8,
        /// New 1-based turn number.
        turn_number: u32,
        /// Phase label.
        phase_label: String,
    },
    /// Marks a seat eliminated.
    EliminateSeat {
        /// Eliminated seat.
        seat_id: u8,
    },
    /// Updates synchronized Stage3D camera and adaptive music cues.
    TheaterCue {
        /// Camera framing preset.
        camera_shot: CameraShotKind,
        /// Adaptive music state hint.
        music_hint: String,
    },
}

/// Timestamped delta frame containing one or more atomic state transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayDelta {
    /// Simulation tick of this frame.
    pub tick: u64,
    /// Strictly increasing frame sequence number.
    pub seq: u64,
    /// Acting seat ID (`0..seat_count`) or [`SERVER_SEAT_ID`].
    pub actor_seat: u8,
    /// Ordered state operations executed atomically at this tick.
    pub ops: Vec<ReplayDeltaKind>,
}

/// Periodic full-state keyframe enabling `O(log K)` seek/scrub parity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayKeyframe {
    /// Index into [`ReplayArchiveV1::deltas`] after which `state` was captured.
    pub frame_index: usize,
    /// Simulation tick matching `deltas[frame_index].tick`.
    pub tick: u64,
    /// FNV-1a 64-bit digest of `state`.
    pub state_digest: u64,
    /// Complete authoritative snapshot after applying `deltas[..=frame_index]`.
    pub state: ReplayState,
}

/// Versioned, self-verifying replay theater archive container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayArchiveV1 {
    /// Unique identifier for this replay archive.
    pub archive_id: String,
    /// Schema version matching [`REPLAY_SCHEMA_VERSION`].
    pub schema_version: u16,
    /// Multiplayer rules format recorded in this match.
    pub format: MultiplayerFormat,
    /// Deterministic PRNG seed for the recorded match.
    pub seed: u64,
    /// Interval in delta frames between periodic keyframes.
    pub keyframe_interval: u32,
    /// Registered player seat metadata sorted by `seat_id`.
    pub seats: Vec<ReplaySeat>,
    /// Authoritative game state before `deltas[0]` is applied.
    pub initial_state: ReplayState,
    /// Chronological delta frames.
    pub deltas: Vec<ReplayDelta>,
    /// Sorted periodic keyframes accelerating random-access seek/scrub.
    pub keyframes: Vec<ReplayKeyframe>,
    /// Timestamped cast, director, and highlight commentary markers.
    pub commentary: CommentaryTrack,
    /// Deterministic metadata key-value pairs.
    pub metadata: BTreeMap<String, String>,
}

/// Validates an actor seat ID, delegating standard `<= 4` seat pods to
/// [`ef_net_transport::validate_seat_id`].
pub fn validate_replay_actor(actor_seat: u8, seat_count: usize) -> Result<(), ReplayTheaterError> {
    if actor_seat == SERVER_SEAT_ID {
        return Ok(());
    }
    if seat_count <= POD_SEAT_COUNT {
        validate_seat_id(actor_seat)
            .map_err(|err| ReplayTheaterError::TransportValidation(err.to_string()))?;
    }
    if usize::from(actor_seat) >= seat_count {
        return Err(ReplayTheaterError::InvalidSeatId {
            seat_id: actor_seat,
            seat_count,
        });
    }
    Ok(())
}

impl ReplayArchiveV1 {
    /// Builds the binary [`ReplayHeader`] corresponding to this archive and payload bytes.
    pub fn header_for_payload(&self, payload: &[u8]) -> Result<ReplayHeader, ReplayTheaterError> {
        let mut flags = 0u16;
        if !self.commentary.is_empty() {
            flags |= FLAG_HAS_COMMENTARY;
        }
        let seat_count = u8::try_from(self.seats.len()).map_err(|_overflow| {
            ReplayTheaterError::TooManySeats {
                count: self.seats.len(),
                max: MAX_REPLAY_SEATS,
            }
        })?;
        let payload_len = u32::try_from(payload.len()).map_err(|_overflow| {
            ReplayTheaterError::PayloadTooLarge {
                actual: payload.len(),
                max: MAX_ARCHIVE_PAYLOAD_BYTES,
            }
        })?;
        let frame_count = u32::try_from(self.deltas.len()).map_err(|_overflow| {
            ReplayTheaterError::PayloadTooLarge {
                actual: self.deltas.len(),
                max: u32::MAX as usize,
            }
        })?;
        let mut header = ReplayHeader {
            schema_version: self.schema_version,
            flags,
            seed: self.seed,
            keyframe_interval: self.keyframe_interval,
            seat_count,
            format_tag: format_to_tag(self.format),
            reserved: 0,
            payload_len,
            frame_count,
            integrity_digest: 0,
        };
        header.integrity_digest = compute_archive_digest(&header.prefix_bytes(), payload);
        Ok(header)
    }

    /// Validates all structural, version, ordering, seat, commentary, and keyframe digest invariants.
    pub fn validate(&self) -> Result<(), ReplayTheaterError> {
        validate_schema_version(self.schema_version)?;
        if self.keyframe_interval == 0 {
            return Err(ReplayTheaterError::InvalidKeyframeInterval {
                interval: self.keyframe_interval,
            });
        }
        if self.seats.is_empty() {
            return Err(ReplayTheaterError::EmptySeats);
        }
        if self.seats.len() > MAX_REPLAY_SEATS {
            return Err(ReplayTheaterError::TooManySeats {
                count: self.seats.len(),
                max: MAX_REPLAY_SEATS,
            });
        }

        let mut seen_seats = BTreeSet::new();
        for seat in &self.seats {
            if !seen_seats.insert(seat.seat_id) {
                return Err(ReplayTheaterError::DuplicateSeat {
                    seat_id: seat.seat_id,
                });
            }
            if usize::from(seat.seat_id) >= self.seats.len() {
                return Err(ReplayTheaterError::InvalidSeatId {
                    seat_id: seat.seat_id,
                    seat_count: self.seats.len(),
                });
            }
        }
        if self.initial_state.seats.len() != self.seats.len() {
            return Err(ReplayTheaterError::HeaderBodyMismatch {
                field: "initial_state.seats",
                header: self.seats.len().to_string(),
                body: self.initial_state.seats.len().to_string(),
            });
        }
        for seat in &self.initial_state.seats {
            if !seen_seats.contains(&seat.seat_id) {
                return Err(ReplayTheaterError::InvalidSeatId {
                    seat_id: seat.seat_id,
                    seat_count: self.seats.len(),
                });
            }
        }

        self.commentary.validate(self.seats.len())?;

        // Build keyframe lookup index and validate strict monotonic ordering.
        let mut kf_by_frame = BTreeMap::new();
        let mut prev_kf_frame: Option<usize> = None;
        for kf in &self.keyframes {
            if kf.frame_index >= self.deltas.len() {
                return Err(ReplayTheaterError::CorruptedKeyframe {
                    tick: kf.tick,
                    reason: format!(
                        "frame_index {} out of bounds for {} frames",
                        kf.frame_index,
                        self.deltas.len()
                    ),
                });
            }
            if let Some(prev) = prev_kf_frame
                && kf.frame_index <= prev
            {
                return Err(ReplayTheaterError::CorruptedKeyframe {
                    tick: kf.tick,
                    reason: format!(
                        "non-monotonic keyframe frame_index {} after {}",
                        kf.frame_index, prev
                    ),
                });
            }
            if self.deltas[kf.frame_index].tick != kf.tick {
                return Err(ReplayTheaterError::CorruptedKeyframe {
                    tick: kf.tick,
                    reason: format!(
                        "keyframe tick {} != delta tick {}",
                        kf.tick, self.deltas[kf.frame_index].tick
                    ),
                });
            }
            let recomputed = kf.state.state_digest();
            if recomputed != kf.state_digest {
                return Err(ReplayTheaterError::KeyframeMismatch {
                    tick: kf.tick,
                    expected_digest: kf.state_digest,
                    actual_digest: recomputed,
                });
            }
            prev_kf_frame = Some(kf.frame_index);
            kf_by_frame.insert(kf.frame_index, kf);
        }

        // Deterministically replay all deltas and assert exact keyframe parity.
        let mut state = self.initial_state.clone();
        for (idx, delta) in self.deltas.iter().enumerate() {
            state.apply_delta(delta)?;
            if let Some(kf) = kf_by_frame.get(&idx) {
                let actual_digest = state.state_digest();
                if actual_digest != kf.state_digest || state != kf.state {
                    return Err(ReplayTheaterError::KeyframeMismatch {
                        tick: kf.tick,
                        expected_digest: kf.state_digest,
                        actual_digest,
                    });
                }
            }
        }
        Ok(())
    }

    /// Encodes this validated archive into its self-verifying binary container.
    pub fn encode_binary(&self) -> Result<Vec<u8>, ReplayTheaterError> {
        self.validate()?;
        let payload = serde_json::to_vec(self)
            .map_err(|err| ReplayTheaterError::Serialization(err.to_string()))?;
        if payload.len() > MAX_ARCHIVE_PAYLOAD_BYTES {
            return Err(ReplayTheaterError::PayloadTooLarge {
                actual: payload.len(),
                max: MAX_ARCHIVE_PAYLOAD_BYTES,
            });
        }
        let header = self.header_for_payload(&payload)?;
        let mut out = Vec::with_capacity(REPLAY_HEADER_LEN + payload.len());
        out.extend_from_slice(&header.to_bytes());
        out.extend_from_slice(&payload);
        Ok(out)
    }

    /// Decodes and strictly verifies a binary container, failing closed on any corruption,
    /// schema mismatch, length mismatch, or keyframe divergence.
    pub fn decode_binary(bytes: &[u8]) -> Result<Self, ReplayTheaterError> {
        let header = ReplayHeader::from_bytes(bytes)?;
        let payload = &bytes[REPLAY_HEADER_LEN..];
        let expected_len = header.payload_len as usize;
        if payload.len() != expected_len {
            return Err(ReplayTheaterError::PayloadLengthMismatch {
                header_len: expected_len,
                actual_len: payload.len(),
            });
        }
        let actual_digest = compute_archive_digest(&header.prefix_bytes(), payload);
        if actual_digest != header.integrity_digest {
            return Err(ReplayTheaterError::DigestMismatch {
                expected: header.integrity_digest,
                actual: actual_digest,
            });
        }
        let archive: Self = serde_json::from_slice(payload)
            .map_err(|err| ReplayTheaterError::Serialization(err.to_string()))?;
        archive.verify_matches_header(&header)?;
        archive.validate()?;
        Ok(archive)
    }

    /// Exports this validated archive as deterministic pretty-printed JSON.
    pub fn encode_json(&self) -> Result<String, ReplayTheaterError> {
        self.validate()?;
        serde_json::to_string_pretty(self)
            .map_err(|err| ReplayTheaterError::Serialization(err.to_string()))
    }

    /// Parses and validates a JSON-encoded archive.
    pub fn decode_json(json: &str) -> Result<Self, ReplayTheaterError> {
        let archive: Self = serde_json::from_str(json)
            .map_err(|err| ReplayTheaterError::Serialization(err.to_string()))?;
        archive.validate()?;
        Ok(archive)
    }

    /// Computes the deterministic FNV-1a 64-bit integrity digest of the encoded binary archive.
    pub fn archive_digest(&self) -> Result<u64, ReplayTheaterError> {
        let payload = serde_json::to_vec(self)
            .map_err(|err| ReplayTheaterError::Serialization(err.to_string()))?;
        let header = self.header_for_payload(&payload)?;
        Ok(header.integrity_digest)
    }

    fn verify_matches_header(&self, header: &ReplayHeader) -> Result<(), ReplayTheaterError> {
        if self.schema_version != header.schema_version {
            return Err(ReplayTheaterError::HeaderBodyMismatch {
                field: "schema_version",
                header: header.schema_version.to_string(),
                body: self.schema_version.to_string(),
            });
        }
        if self.seed != header.seed {
            return Err(ReplayTheaterError::HeaderBodyMismatch {
                field: "seed",
                header: header.seed.to_string(),
                body: self.seed.to_string(),
            });
        }
        if self.keyframe_interval != header.keyframe_interval {
            return Err(ReplayTheaterError::HeaderBodyMismatch {
                field: "keyframe_interval",
                header: header.keyframe_interval.to_string(),
                body: self.keyframe_interval.to_string(),
            });
        }
        if self.seats.len() != usize::from(header.seat_count) {
            return Err(ReplayTheaterError::HeaderBodyMismatch {
                field: "seat_count",
                header: header.seat_count.to_string(),
                body: self.seats.len().to_string(),
            });
        }
        if format_to_tag(self.format) != header.format_tag {
            return Err(ReplayTheaterError::HeaderBodyMismatch {
                field: "format",
                header: header.format_tag.to_string(),
                body: format_to_tag(self.format).to_string(),
            });
        }
        if self.deltas.len() != header.frame_count as usize {
            return Err(ReplayTheaterError::HeaderBodyMismatch {
                field: "frame_count",
                header: header.frame_count.to_string(),
                body: self.deltas.len().to_string(),
            });
        }
        Ok(())
    }
}

/// Ergonomic builder emitting periodic keyframes while validating delta monotonicity.
#[derive(Debug, Clone)]
pub struct ReplayArchiveBuilder {
    archive_id: String,
    format: MultiplayerFormat,
    seed: u64,
    keyframe_interval: u32,
    seats: Vec<ReplaySeat>,
    initial_state: ReplayState,
    current_state: ReplayState,
    deltas: Vec<ReplayDelta>,
    keyframes: Vec<ReplayKeyframe>,
    commentary: CommentaryTrack,
    metadata: BTreeMap<String, String>,
}

impl ReplayArchiveBuilder {
    /// Starts building a new archive with periodic keyframe capture every `keyframe_interval` frames.
    pub fn new(
        archive_id: impl Into<String>,
        format: MultiplayerFormat,
        seed: u64,
        keyframe_interval: u32,
        mut seats: Vec<ReplaySeat>,
        mut initial_state: ReplayState,
    ) -> Result<Self, ReplayTheaterError> {
        if keyframe_interval == 0 {
            return Err(ReplayTheaterError::InvalidKeyframeInterval {
                interval: keyframe_interval,
            });
        }
        if seats.is_empty() {
            return Err(ReplayTheaterError::EmptySeats);
        }
        if seats.len() > MAX_REPLAY_SEATS {
            return Err(ReplayTheaterError::TooManySeats {
                count: seats.len(),
                max: MAX_REPLAY_SEATS,
            });
        }
        seats.sort_by_key(|s| s.seat_id);
        initial_state.seats.sort_by_key(|s| s.seat_id);
        initial_state.refresh_win_probabilities()?;
        let id = archive_id.into();
        let commentary = CommentaryTrack::new(format!("{id}-commentary"));
        let current_state = initial_state.clone();
        Ok(Self {
            archive_id: id,
            format,
            seed,
            keyframe_interval,
            seats,
            initial_state,
            current_state,
            deltas: Vec::new(),
            keyframes: Vec::new(),
            commentary,
            metadata: BTreeMap::new(),
        })
    }

    /// Inserts deterministic metadata key-value entry.
    pub fn with_metadata(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }

    /// Appends a validated delta frame and captures a keyframe on schedule.
    pub fn push_delta(&mut self, delta: ReplayDelta) -> Result<(), ReplayTheaterError> {
        self.current_state.apply_delta(&delta)?;
        let frame_index = self.deltas.len();
        let tick = delta.tick;
        self.deltas.push(delta);

        let interval = self.keyframe_interval as usize;
        if frame_index == 0 || (frame_index + 1).is_multiple_of(interval) {
            let state_digest = self.current_state.state_digest();
            self.keyframes.push(ReplayKeyframe {
                frame_index,
                tick,
                state_digest,
                state: self.current_state.clone(),
            });
        }
        Ok(())
    }

    /// Replaces the commentary track attached to this archive.
    pub fn set_commentary(
        &mut self,
        commentary: CommentaryTrack,
    ) -> Result<(), ReplayTheaterError> {
        commentary.validate(self.seats.len())?;
        self.commentary = commentary;
        Ok(())
    }

    /// Finalizes and validates the [`ReplayArchiveV1`], ensuring the tail state also has a keyframe
    /// when `deltas` is non-empty.
    pub fn build(mut self) -> Result<ReplayArchiveV1, ReplayTheaterError> {
        if let Some(last_idx) = self.deltas.len().checked_sub(1)
            && self
                .keyframes
                .last()
                .is_none_or(|kf| kf.frame_index != last_idx)
        {
            let state_digest = self.current_state.state_digest();
            self.keyframes.push(ReplayKeyframe {
                frame_index: last_idx,
                tick: self.deltas[last_idx].tick,
                state_digest,
                state: self.current_state,
            });
        }
        let archive = ReplayArchiveV1 {
            archive_id: self.archive_id,
            schema_version: REPLAY_SCHEMA_VERSION,
            format: self.format,
            seed: self.seed,
            keyframe_interval: self.keyframe_interval,
            seats: self.seats,
            initial_state: self.initial_state,
            deltas: self.deltas,
            keyframes: self.keyframes,
            commentary: self.commentary,
            metadata: self.metadata,
        };
        archive.validate()?;
        Ok(archive)
    }
}

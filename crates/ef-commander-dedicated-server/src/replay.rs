//! Deterministic `.efreplay` JSONL recorder and fail-closed replay verifier.

use ef_commander_deck_compiler::{CardCatalogResolver, load_payload_into_session};
use ef_commander_live_session::{ClientCommand, CommanderLiveSession, SeatConfig, SessionConfig};
use ef_format_ruleset_engine::{
    FormatId, LobbyRulesetOverride, apply_ruleset_override, builtin_ruleset,
};
use ef_mtg_deckbuilder::DeckList;
use ef_mtg_rules::{Phase, PlayerId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::redaction::apply_starting_life;
use crate::room::{compile_submitted_deck, custom_deck_seat_seed};

/// Current `.efreplay` JSONL schema version.
pub const REPLAY_FORMAT_VERSION: u32 = 1;

/// Maximum JSONL lines accepted by [`verify_efreplay_jsonl`] to bound memory/CPU usage.
pub const MAX_REPLAY_LINES: usize = 100_000;

/// Maximum raw byte length accepted by [`verify_efreplay_jsonl`] before parsing lines.
pub const MAX_REPLAY_BYTES: usize = 16 * 1024 * 1024;

/// Errors produced while recording, parsing, or verifying `.efreplay` JSONL files.
#[derive(Debug, Error)]
pub enum ReplayError {
    /// JSONL line could not be parsed or serialized.
    #[error("replay json error at line {line}: {source}")]
    Json {
        /// 1-based line number (`0` during export).
        line: usize,
        /// Underlying JSON error.
        #[source]
        source: serde_json::Error,
    },
    /// Empty replay or missing required header/footer record.
    #[error("invalid replay structure: {0}")]
    Structure(String),
    /// Unsupported `.efreplay` schema version.
    #[error("unsupported replay format version: expected {expected}, got {got}")]
    UnsupportedVersion {
        /// Supported format version.
        expected: u32,
        /// Encountered format version.
        got: u32,
    },
    /// Ruleset override stored in the replay header was invalid or mismatched its hash.
    #[error("replay ruleset mismatch: {0}")]
    RulesetMismatch(String),
    /// Session initialization failed while rebuilding the replay match.
    #[error("failed to initialize replay session: {0}")]
    SessionInit(String),
    /// Replaying a recorded command was rejected by the authoritative rules engine.
    #[error("replay command seq {seq} rejected for seat {seat}: {reason}")]
    CommandRejected {
        /// Recorded command sequence number.
        seq: u64,
        /// Recorded acting seat index.
        seat: u8,
        /// Rejection detail.
        reason: String,
    },
}

/// First JSONL line emitted in every `.efreplay` transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayHeader {
    /// Format version (`REPLAY_FORMAT_VERSION`).
    pub version: u32,
    /// Room identifier where the match occurred.
    pub room_id: String,
    /// Human-readable room title.
    pub room_name: String,
    /// Base MTG/HSR format ruleset.
    pub format: FormatId,
    /// Deterministic RNG seed used for deck shuffling.
    pub seed: u64,
    /// Seat configuration in seating order.
    pub seats: Vec<SeatConfig>,
    /// Rule-0 overrides active at match start.
    pub rule0_override: LobbyRulesetOverride,
    /// Deterministic FNV-1a hash of the effective ruleset.
    pub effective_ruleset_hash: u64,
    /// Effective starting life total applied to all seats.
    pub starting_life: i32,
    /// Configured chess clock seconds per seat (`0` = disabled).
    pub chess_clock_secs: u64,
    /// Optional custom submitted decks per seat (`(seat_index, deck_list)`) loaded at match start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_decks: Vec<(u8, DeckList)>,
}

/// One sequenced gameplay command recorded into `.efreplay` JSONL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayCommandRecord {
    /// Strictly monotonic 1-based command sequence number.
    pub seq: u64,
    /// Seat index (`0..4`) that executed the command.
    pub seat: u8,
    /// Authoritative command submitted (includes human, bot, auto-yield, and clock concedes).
    pub command: ClientCommand,
    /// Authoritative FNV-1a session replay digest immediately after execution.
    pub state_digest_after: u64,
    /// Turn number immediately after execution.
    pub turn_number: u32,
    /// Turn phase/step immediately after execution.
    pub phase: Phase,
    /// Human-readable log summary emitted by the session.
    pub summary: String,
}

/// Final JSONL line emitted when exporting a `.efreplay` transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayFooter {
    /// Total number of `command` records expected between header and footer.
    pub total_commands: usize,
    /// Final authoritative FNV-1a session replay digest.
    pub final_digest: u64,
    /// Winning player ID if the match ended.
    pub winner: Option<PlayerId>,
}

/// Tagged envelope for a single line in a `.efreplay` JSONL file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "record", rename_all = "snake_case")]
pub enum ReplayLine {
    /// Match header line (always line 1).
    Header(ReplayHeader),
    /// Sequenced command line.
    Command(ReplayCommandRecord),
    /// Closing integrity footer line.
    Footer(ReplayFooter),
}

/// Per-room recorder capturing every authoritative command for `.efreplay` export.
#[derive(Debug, Clone)]
pub struct ReplayRecorder {
    header: ReplayHeader,
    commands: Vec<ReplayCommandRecord>,
    initial_digest: u64,
    current_digest: u64,
    winner: Option<PlayerId>,
    next_seq: u64,
}

/// Input bundle for appending one command to [`ReplayRecorder`].
#[derive(Debug, Clone)]
pub struct RecordedCommandInput {
    /// Acting seat index (`0..4`).
    pub seat: u8,
    /// Executed command payload.
    pub command: ClientCommand,
    /// Authoritative replay digest after command execution.
    pub state_digest_after: u64,
    /// Turn number after execution.
    pub turn_number: u32,
    /// Phase/step after execution.
    pub phase: Phase,
    /// Log summary string.
    pub summary: String,
    /// Winner if this command ended the match.
    pub winner: Option<PlayerId>,
}

impl ReplayRecorder {
    /// Starts a new recording from the initial match header and post-setup digest.
    #[must_use]
    pub fn start(header: ReplayHeader, initial_digest: u64) -> Self {
        Self {
            header,
            commands: Vec::new(),
            initial_digest,
            current_digest: initial_digest,
            winner: None,
            next_seq: 1,
        }
    }

    /// Appends one accepted gameplay command and its resulting authoritative state digest.
    pub fn record_command(&mut self, input: RecordedCommandInput) -> u64 {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.current_digest = input.state_digest_after;
        self.winner = input.winner;
        self.commands.push(ReplayCommandRecord {
            seq,
            seat: input.seat,
            command: input.command,
            state_digest_after: input.state_digest_after,
            turn_number: input.turn_number,
            phase: input.phase,
            summary: input.summary,
        });
        seq
    }

    /// Number of command records currently captured.
    #[must_use]
    pub fn command_count(&self) -> usize {
        self.commands.len()
    }

    /// Initial digest before any commands were executed.
    #[must_use]
    pub const fn initial_digest(&self) -> u64 {
        self.initial_digest
    }

    /// Most recent authoritative state digest.
    #[must_use]
    pub const fn final_digest(&self) -> u64 {
        self.current_digest
    }

    /// Exports the recorded match as a deterministic `.efreplay` JSONL string.
    pub fn export_jsonl(&self) -> Result<String, ReplayError> {
        #[derive(Serialize)]
        #[serde(tag = "record", rename_all = "snake_case")]
        enum ReplayLineRef<'a> {
            Header(&'a ReplayHeader),
            Command(&'a ReplayCommandRecord),
            Footer(&'a ReplayFooter),
        }

        let estimated_bytes = 512usize.saturating_add(self.commands.len().saturating_mul(256));
        let mut buf = Vec::with_capacity(estimated_bytes);
        serde_json::to_writer(&mut buf, &ReplayLineRef::Header(&self.header))
            .map_err(|source| ReplayError::Json { line: 0, source })?;
        buf.push(b'\n');

        for cmd in &self.commands {
            serde_json::to_writer(&mut buf, &ReplayLineRef::Command(cmd))
                .map_err(|source| ReplayError::Json { line: 0, source })?;
            buf.push(b'\n');
        }

        let footer = ReplayFooter {
            total_commands: self.commands.len(),
            final_digest: self.current_digest,
            winner: self.winner,
        };
        serde_json::to_writer(&mut buf, &ReplayLineRef::Footer(&footer))
            .map_err(|source| ReplayError::Json { line: 0, source })?;
        buf.push(b'\n');

        String::from_utf8(buf)
            .map_err(|err| ReplayError::Structure(format!("non-utf8 replay output: {err}")))
    }
}

/// Result returned by [`verify_efreplay_jsonl`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayVerificationReport {
    /// `true` iff every command, intermediate digest, footer count, digest, and winner matched.
    pub verified: bool,
    /// Schema version parsed from header.
    pub format_version: u32,
    /// Room ID recorded in header.
    pub room_id: String,
    /// Effective ruleset hash verified against header.
    pub effective_ruleset_hash: u64,
    /// Number of commands deterministically replayed.
    pub commands_replayed: usize,
    /// Final digest recorded in footer.
    pub expected_final_digest: u64,
    /// Final digest recomputed from scratch.
    pub actual_final_digest: u64,
    /// Sequence number of the first digest mismatch, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mismatch_seq: Option<u64>,
    /// Failure explanation when `verified` is `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Parses and deterministically re-executes a `.efreplay` JSONL transcript from scratch.
pub fn verify_efreplay_jsonl(jsonl: &str) -> Result<ReplayVerificationReport, ReplayError> {
    if jsonl.len() > MAX_REPLAY_BYTES {
        return Err(ReplayError::Structure(format!(
            "replay exceeds maximum byte limit ({MAX_REPLAY_BYTES})"
        )));
    }
    let mut header: Option<ReplayHeader> = None;
    let mut commands: Vec<ReplayCommandRecord> = Vec::new();
    let mut footer: Option<ReplayFooter> = None;

    for (idx, raw_line) in jsonl.lines().enumerate() {
        if idx >= MAX_REPLAY_LINES {
            return Err(ReplayError::Structure(format!(
                "replay exceeds maximum line limit ({MAX_REPLAY_LINES})"
            )));
        }
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let line_no = idx + 1;
        let parsed: ReplayLine =
            serde_json::from_str(trimmed).map_err(|source| ReplayError::Json {
                line: line_no,
                source,
            })?;
        match parsed {
            ReplayLine::Header(h) => {
                if header.is_some() {
                    return Err(ReplayError::Structure(format!(
                        "duplicate header record at line {line_no}"
                    )));
                }
                if !commands.is_empty() || footer.is_some() {
                    return Err(ReplayError::Structure(
                        "header record must appear first".to_string(),
                    ));
                }
                header = Some(h);
            }
            ReplayLine::Command(c) => {
                if header.is_none() {
                    return Err(ReplayError::Structure(
                        "command record appeared before header".to_string(),
                    ));
                }
                if footer.is_some() {
                    return Err(ReplayError::Structure(
                        "command record appeared after footer".to_string(),
                    ));
                }
                commands.push(c);
            }
            ReplayLine::Footer(f) => {
                if header.is_none() {
                    return Err(ReplayError::Structure(
                        "footer record appeared before header".to_string(),
                    ));
                }
                if footer.is_some() {
                    return Err(ReplayError::Structure(format!(
                        "duplicate footer record at line {line_no}"
                    )));
                }
                footer = Some(f);
            }
        }
    }

    let header = header.ok_or_else(|| ReplayError::Structure("missing header record".into()))?;
    let footer = footer.ok_or_else(|| ReplayError::Structure("missing footer record".into()))?;

    if header.version != REPLAY_FORMAT_VERSION {
        return Err(ReplayError::UnsupportedVersion {
            expected: REPLAY_FORMAT_VERSION,
            got: header.version,
        });
    }

    let mut seen_seats = std::collections::BTreeSet::new();
    for seat_cfg in &header.seats {
        if !seen_seats.insert(seat_cfg.seat.0) {
            return Err(ReplayError::Structure(format!(
                "duplicate seat id {} in replay header",
                seat_cfg.seat.0
            )));
        }
    }
    let mut seen_custom_deck_seats = std::collections::BTreeSet::new();
    for (seat_idx, _) in &header.custom_decks {
        if !seen_seats.contains(&u32::from(*seat_idx)) {
            return Err(ReplayError::Structure(format!(
                "custom deck references unknown seat {seat_idx}"
            )));
        }
        if !seen_custom_deck_seats.insert(*seat_idx) {
            return Err(ReplayError::Structure(format!(
                "duplicate custom deck entry for seat {seat_idx}"
            )));
        }
    }

    let base_ruleset = builtin_ruleset(header.format);
    let effective = apply_ruleset_override(&base_ruleset, &header.rule0_override, 0, 0)
        .map_err(|err| ReplayError::RulesetMismatch(err.to_string()))?;
    if effective.effective_ruleset_hash != header.effective_ruleset_hash {
        return Err(ReplayError::RulesetMismatch(format!(
            "hash mismatch: expected {:#018x}, computed {:#018x}",
            header.effective_ruleset_hash, effective.effective_ruleset_hash
        )));
    }
    if effective.ruleset.starting_life != header.starting_life {
        return Err(ReplayError::RulesetMismatch(format!(
            "starting life mismatch: header {}, ruleset {}",
            header.starting_life, effective.ruleset.starting_life
        )));
    }

    let mut session = CommanderLiveSession::new(SessionConfig::new(header.seed, header.seats))
        .map_err(|err| ReplayError::SessionInit(err.to_string()))?;
    apply_starting_life(&mut session, header.starting_life);

    if !header.custom_decks.is_empty() {
        let resolver = CardCatalogResolver::default_offline();
        for (seat_idx, custom_deck) in &header.custom_decks {
            let compiled = compile_submitted_deck(
                custom_deck,
                header.format,
                &header.rule0_override,
                0,
                &resolver,
            )
            .map_err(|err| {
                ReplayError::SessionInit(format!(
                    "seat {seat_idx} custom deck compile failed: {err}"
                ))
            })?;
            let payload = compiled.to_deck_payload();
            let seat_seed = custom_deck_seat_seed(header.seed, *seat_idx);
            let _commanders = load_payload_into_session(
                &payload,
                &mut session,
                PlayerId(u32::from(*seat_idx)),
                seat_seed,
            )
            .map_err(|err| {
                ReplayError::SessionInit(format!(
                    "seat {seat_idx} custom deck instantiation failed: {err}"
                ))
            })?;
        }
    }

    let mut expected_seq = 1u64;
    for rec in &commands {
        if rec.seq != expected_seq {
            return Ok(ReplayVerificationReport {
                verified: false,
                format_version: header.version,
                room_id: header.room_id,
                effective_ruleset_hash: effective.effective_ruleset_hash,
                commands_replayed: usize::try_from(expected_seq.saturating_sub(1)).unwrap_or(0),
                expected_final_digest: footer.final_digest,
                actual_final_digest: session.replay_digest(),
                mismatch_seq: Some(rec.seq),
                error: Some(format!(
                    "non-contiguous command seq: expected {expected_seq}, got {}",
                    rec.seq
                )),
            });
        }
        expected_seq = expected_seq.saturating_add(1);

        let seat_pid = PlayerId(u32::from(rec.seat));
        session
            .submit_command(seat_pid, rec.command.clone())
            .map_err(|err| ReplayError::CommandRejected {
                seq: rec.seq,
                seat: rec.seat,
                reason: err.to_string(),
            })?;

        let actual_digest = session.replay_digest();
        if actual_digest != rec.state_digest_after {
            return Ok(ReplayVerificationReport {
                verified: false,
                format_version: header.version,
                room_id: header.room_id,
                effective_ruleset_hash: effective.effective_ruleset_hash,
                commands_replayed: usize::try_from(rec.seq).unwrap_or(0),
                expected_final_digest: footer.final_digest,
                actual_final_digest: actual_digest,
                mismatch_seq: Some(rec.seq),
                error: Some(format!(
                    "state digest mismatch at seq {}: expected {:#018x}, computed {:#018x}",
                    rec.seq, rec.state_digest_after, actual_digest
                )),
            });
        }
    }

    let actual_final_digest = session.replay_digest();
    if footer.total_commands != commands.len() {
        return Ok(ReplayVerificationReport {
            verified: false,
            format_version: header.version,
            room_id: header.room_id,
            effective_ruleset_hash: effective.effective_ruleset_hash,
            commands_replayed: commands.len(),
            expected_final_digest: footer.final_digest,
            actual_final_digest,
            mismatch_seq: None,
            error: Some(format!(
                "footer total_commands mismatch: expected {}, actual {}",
                footer.total_commands,
                commands.len()
            )),
        });
    }
    if actual_final_digest != footer.final_digest {
        return Ok(ReplayVerificationReport {
            verified: false,
            format_version: header.version,
            room_id: header.room_id,
            effective_ruleset_hash: effective.effective_ruleset_hash,
            commands_replayed: commands.len(),
            expected_final_digest: footer.final_digest,
            actual_final_digest,
            mismatch_seq: None,
            error: Some(format!(
                "final digest mismatch: expected {:#018x}, computed {:#018x}",
                footer.final_digest, actual_final_digest
            )),
        });
    }
    if session.winner() != footer.winner {
        return Ok(ReplayVerificationReport {
            verified: false,
            format_version: header.version,
            room_id: header.room_id,
            effective_ruleset_hash: effective.effective_ruleset_hash,
            commands_replayed: commands.len(),
            expected_final_digest: footer.final_digest,
            actual_final_digest,
            mismatch_seq: None,
            error: Some(format!(
                "winner mismatch: expected {:?}, computed {:?}",
                footer.winner,
                session.winner()
            )),
        });
    }

    Ok(ReplayVerificationReport {
        verified: true,
        format_version: header.version,
        room_id: header.room_id,
        effective_ruleset_hash: effective.effective_ruleset_hash,
        commands_replayed: commands.len(),
        expected_final_digest: footer.final_digest,
        actual_final_digest,
        mismatch_seq: None,
        error: None,
    })
}

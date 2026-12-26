//! Wire-compatible `.efreplay` JSONL schema, parser, serializer, and error types.
//!
//! Mirrors the `.efreplay` v1 format without pulling in native-only networking crates so
//! replay loading, verification, and scrubbing run identically on desktop and `wasm32`.

use ef_commander_live_session::{ClientCommand, CommanderLiveSession, SeatConfig};
use ef_format_ruleset_engine::{
    FormatId, LobbyRulesetOverride, apply_ruleset_override, builtin_ruleset,
};
use ef_mtg_rules::{Phase, PlayerId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current `.efreplay` JSONL schema version.
pub const REPLAY_FORMAT_VERSION: u32 = 1;

/// Errors produced while parsing, verifying, scrubbing, or rendering a replay transcript.
#[derive(Debug, Error)]
pub enum ReplayTheaterError {
    /// JSONL line could not be parsed or serialized.
    #[error("replay json error at line {line}: {source}")]
    Json {
        /// 1-based line number (`0` during export).
        line: usize,
        /// Underlying JSON error.
        #[source]
        source: serde_json::Error,
    },
    /// Empty replay or missing/out-of-order header, command, or footer record.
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
    /// Command sequence numbers were non-contiguous or started at the wrong value.
    #[error("non-contiguous command seq: expected {expected}, got {got}")]
    BadSequence {
        /// Expected strictly monotonic sequence number.
        expected: u64,
        /// Sequence number encountered in the replay transcript.
        got: u64,
    },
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
    /// Recomputed authoritative state digest did not match the recorded digest.
    #[error("state digest mismatch at seq {seq}: expected {expected:#018x}, actual {actual:#018x}")]
    DigestMismatch {
        /// Sequence number where divergence occurred.
        seq: u64,
        /// Recorded digest.
        expected: u64,
        /// Recomputed digest.
        actual: u64,
    },
    /// Footer integrity check failed (`total_commands`, `final_digest`, or `winner`).
    #[error("replay footer integrity mismatch: {0}")]
    FooterMismatch(String),
    /// Requested frame index is outside `0..=command_count`.
    #[error("frame index {frame_idx} out of bounds (max {max_frame})")]
    FrameOutOfBounds {
        /// Requested frame index.
        frame_idx: usize,
        /// Maximum valid frame index.
        max_frame: usize,
    },
    /// Requested turn number does not exist in this replay timeline.
    #[error("turn {turn} not found in replay")]
    TurnNotFound {
        /// Requested turn number.
        turn: u32,
    },
    /// Requested highlight bookmark index is out of bounds.
    #[error("highlight index {idx} out of bounds (count {count})")]
    HighlightOutOfBounds {
        /// Requested highlight index.
        idx: usize,
        /// Total bookmarks detected.
        count: usize,
    },
    /// Requested playback speed in basis points is not one of the supported presets.
    #[error("unsupported playback speed bps: {bps} (expected 5000, 10000, 20000, or 40000)")]
    InvalidSpeedBps {
        /// Invalid speed basis points.
        bps: u32,
    },
    /// Requested seat perspective is not present in the replay match.
    #[error("seat {seat} not present in replay")]
    UnknownSeat {
        /// Requested seat index.
        seat: u8,
    },
    /// Playback could not construct a redacted view for the requested state.
    #[error("failed to build replay view: {0}")]
    ViewUnavailable(String),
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

/// Parsed `.efreplay` JSONL transcript validated structurally and against its ruleset hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedReplay {
    /// Validated match header.
    pub header: ReplayHeader,
    /// Ordered command records (`seq = 1..=N`).
    pub commands: Vec<ReplayCommandRecord>,
    /// Closing integrity footer.
    pub footer: ReplayFooter,
}

/// Parses and structurally validates a `.efreplay` JSONL transcript (without executing it).
pub fn parse_efreplay_jsonl(jsonl: &str) -> Result<ParsedReplay, ReplayTheaterError> {
    let mut header: Option<ReplayHeader> = None;
    let mut commands: Vec<ReplayCommandRecord> = Vec::new();
    let mut footer: Option<ReplayFooter> = None;

    for (idx, raw_line) in jsonl.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let line_no = idx + 1;
        let parsed: ReplayLine =
            serde_json::from_str(trimmed).map_err(|source| ReplayTheaterError::Json {
                line: line_no,
                source,
            })?;
        match parsed {
            ReplayLine::Header(h) => {
                if header.is_some() {
                    return Err(ReplayTheaterError::Structure(format!(
                        "duplicate header record at line {line_no}"
                    )));
                }
                if !commands.is_empty() || footer.is_some() {
                    return Err(ReplayTheaterError::Structure(
                        "header record must appear first".to_owned(),
                    ));
                }
                header = Some(h);
            }
            ReplayLine::Command(c) => {
                if header.is_none() {
                    return Err(ReplayTheaterError::Structure(
                        "command record appeared before header".to_owned(),
                    ));
                }
                if footer.is_some() {
                    return Err(ReplayTheaterError::Structure(
                        "command record appeared after footer".to_owned(),
                    ));
                }
                commands.push(c);
            }
            ReplayLine::Footer(f) => {
                if header.is_none() {
                    return Err(ReplayTheaterError::Structure(
                        "footer record appeared before header".to_owned(),
                    ));
                }
                if footer.is_some() {
                    return Err(ReplayTheaterError::Structure(format!(
                        "duplicate footer record at line {line_no}"
                    )));
                }
                footer = Some(f);
            }
        }
    }

    let header =
        header.ok_or_else(|| ReplayTheaterError::Structure("missing header record".to_owned()))?;
    let footer =
        footer.ok_or_else(|| ReplayTheaterError::Structure("missing footer record".to_owned()))?;

    if header.version != REPLAY_FORMAT_VERSION {
        return Err(ReplayTheaterError::UnsupportedVersion {
            expected: REPLAY_FORMAT_VERSION,
            got: header.version,
        });
    }

    let base_ruleset = builtin_ruleset(header.format);
    let effective = apply_ruleset_override(&base_ruleset, &header.rule0_override, 0, 0)
        .map_err(|err| ReplayTheaterError::RulesetMismatch(err.to_string()))?;
    if effective.effective_ruleset_hash != header.effective_ruleset_hash {
        return Err(ReplayTheaterError::RulesetMismatch(format!(
            "hash mismatch: expected {:#018x}, computed {:#018x}",
            header.effective_ruleset_hash, effective.effective_ruleset_hash
        )));
    }
    if effective.ruleset.starting_life != header.starting_life {
        return Err(ReplayTheaterError::RulesetMismatch(format!(
            "starting life mismatch: header {}, ruleset {}",
            header.starting_life, effective.ruleset.starting_life
        )));
    }

    let mut expected_seq = 1u64;
    for rec in &commands {
        if rec.seq != expected_seq {
            return Err(ReplayTheaterError::BadSequence {
                expected: expected_seq,
                got: rec.seq,
            });
        }
        expected_seq = expected_seq.saturating_add(1);
    }

    if footer.total_commands != commands.len() {
        return Err(ReplayTheaterError::FooterMismatch(format!(
            "total_commands expected {}, actual {}",
            footer.total_commands,
            commands.len()
        )));
    }

    Ok(ParsedReplay {
        header,
        commands,
        footer,
    })
}

/// Serializes a [`ParsedReplay`] back to deterministic `.efreplay` JSONL text.
pub fn export_efreplay_jsonl(replay: &ParsedReplay) -> Result<String, ReplayTheaterError> {
    let mut out = String::new();
    let header_line = serde_json::to_string(&ReplayLine::Header(replay.header.clone()))
        .map_err(|source| ReplayTheaterError::Json { line: 0, source })?;
    out.push_str(&header_line);
    out.push('\n');

    for cmd in &replay.commands {
        let line = serde_json::to_string(&ReplayLine::Command(cmd.clone()))
            .map_err(|source| ReplayTheaterError::Json { line: 0, source })?;
        out.push_str(&line);
        out.push('\n');
    }

    let footer_line = serde_json::to_string(&ReplayLine::Footer(replay.footer.clone()))
        .map_err(|source| ReplayTheaterError::Json { line: 0, source })?;
    out.push_str(&footer_line);
    out.push('\n');
    Ok(out)
}

/// Applies the Rule-0 effective starting life to every player in a newly created session.
pub fn apply_starting_life(session: &mut CommanderLiveSession, starting_life: i32) {
    let seat_ids: Vec<PlayerId> = session.seat_ids();
    for pid in seat_ids {
        if let Some(pstate) = session.engine_mut().state.game.players.get_mut(&pid) {
            pstate.life = starting_life;
        }
    }
}

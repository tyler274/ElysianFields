//! 4-player rules-enforced Commander gauntlet replay driver, deterministic
//! re-simulation verifier, per-seat/spectator Fog-of-War audit, and extended
//! highlight bookmarker.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, default features only
//! (zero Bevy dependency).

use std::collections::BTreeSet;

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
    fnv1a_64,
};
use ef_format_ruleset_engine::{
    FormatId, LobbyRulesetOverride, apply_ruleset_override, builtin_ruleset,
};
use ef_mtg_rules::{
    AttackerDeclaration, CardKind, CombatStep, Phase, PlayerId, PlayerStatus, SummoningSickness,
    TapState,
};
use serde::{Deserialize, Serialize};

use crate::analytics::{PostGameAnalytics, compute_analytics_digest};
use crate::highlights::{HighlightKind, HighlightMarker};
use crate::perspective::{PerspectiveMode, TheaterFrameView};
use crate::player::ReplayTheaterPlayer;
use crate::schema::{
    ParsedReplay, REPLAY_FORMAT_VERSION, ReplayCommandRecord, ReplayFooter, ReplayHeader,
    ReplayTheaterError, apply_starting_life, export_efreplay_jsonl, parse_efreplay_jsonl,
};

/// Standard 4-player Commander gauntlet pod size.
pub const GAUNTLET_POD_SIZE: usize = 4;

/// Builds the canonical 4-player Commander gauntlet seating using the four
/// built-in validated 100-card starter decks.
#[must_use]
pub fn default_four_player_seats() -> Vec<SeatConfig> {
    vec![
        SeatConfig {
            seat: PlayerId(0),
            display_name: "Seat 0".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Seat 1".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Seat 2".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Seat 3".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ]
}

/// Extended highlight categories combining core replay bookmarks with stack,
/// Ante escrow, and dynamic weather/thunder cues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GauntletHighlightKind {
    /// Core highlight inherited from [`HighlightMarker`].
    Core(HighlightKind),
    /// Multi-item stack chain (`stack_top_to_bottom.len() >= 2`).
    HighStackChain,
    /// Opt-in Ante escrow wager locked during the session.
    AnteWagerLock,
    /// Dynamic weather or delayed thunder audio cue triggered during a frame.
    WeatherThunderCue,
}

impl GauntletHighlightKind {
    /// Short pure-ASCII display label for timeline pins.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Core(kind) => kind.label(),
            Self::HighStackChain => "High Stack Chain",
            Self::AnteWagerLock => "Ante Wager Lock",
            Self::WeatherThunderCue => "Weather/Thunder Cue",
        }
    }
}

/// External session meta event bookmarked onto the gauntlet replay timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum GauntletMetaEvent {
    /// Records an opt-in Ante wager escrow lock event.
    AnteWagerLock {
        /// Turn number when the wager locked.
        turn_number: u32,
        /// Replay frame index associated with the lock.
        frame_idx: usize,
        /// Escrow session identifier.
        session_id: u64,
        /// Enforcement label (e.g. `player_negotiated`, `npc_enforced`).
        enforcement_label: String,
        /// Number of participating seats.
        seat_count: usize,
    },
    /// Records a weather preset transition or delayed thunder cue.
    WeatherThunderCue {
        /// Turn number when the weather cue fired.
        turn_number: u32,
        /// Replay frame index associated with the cue.
        frame_idx: usize,
        /// Weather preset or hazard label.
        preset_label: String,
        /// Acoustic arrival delay in milliseconds.
        thunder_delay_ms: u32,
    },
}

/// Unified highlight bookmark entry emitted by [`build_gauntlet_highlights`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GauntletHighlightBookmark {
    /// Zero-based sequential bookmark index.
    pub index: usize,
    /// Highlight category.
    pub kind: GauntletHighlightKind,
    /// Concise clip title.
    pub title: String,
    /// Descriptive caption.
    pub summary: String,
    /// Turn number when the event occurred.
    pub turn_number: u32,
    /// Starting timeline frame index (inclusive).
    pub start_frame: usize,
    /// Ending timeline frame index (inclusive).
    pub end_frame: usize,
    /// Optional primary seat associated with the highlight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_seat: Option<u8>,
}

/// Single detected Fog-of-War leakage violation during a frame audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogOfWarViolation {
    /// Frame index where leakage occurred.
    pub frame_idx: usize,
    /// Viewing perspective audited.
    pub perspective: PerspectiveMode,
    /// Seat owning the leaked hidden card.
    pub owner_seat: u8,
    /// Zone category leaked (`"hand"` or `"library"`).
    pub zone_kind: String,
    /// Object ID that crossed the redaction boundary.
    pub leaked_object_id: u64,
}

/// Aggregate Fog-of-War redaction audit summary across audited replay frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogOfWarAuditReport {
    /// Total frames inspected across the timeline.
    pub frames_audited: usize,
    /// Total `(frame, perspective)` view checks executed.
    pub views_checked: usize,
    /// Every detected redaction leak (must be empty for a passing audit).
    pub violations: Vec<FogOfWarViolation>,
}

impl FogOfWarAuditReport {
    /// Returns `true` when zero hidden-information leaks were detected.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
    }

    /// Fails closed if any Fog-of-War leak was recorded.
    pub fn assert_zero_leaks(&self) -> Result<(), ReplayTheaterError> {
        if let Some(first) = self.violations.first() {
            return Err(ReplayTheaterError::Structure(format!(
                "fog-of-war leak at frame {} ({:?}) owner={} zone={} obj={}",
                first.frame_idx,
                first.perspective,
                first.owner_seat,
                first.zone_kind,
                first.leaked_object_id
            )));
        }
        Ok(())
    }
}

/// Cryptographic-style deterministic integrity proof linking a recorded replay
/// transcript to an independent fresh re-simulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayIntegrityProof {
    /// Deterministic RNG seed from the replay header.
    pub seed: u64,
    /// Room identifier from the replay header.
    pub room_id: String,
    /// Total recorded gameplay commands.
    pub total_commands: usize,
    /// Final authoritative digest recorded in the replay footer.
    pub recorded_final_digest: u64,
    /// Final authoritative digest recomputed during fresh re-simulation.
    pub resimulated_final_digest: u64,
    /// Deterministic digest of post-game analytics (`compute_analytics_digest`).
    pub analytics_digest: u64,
    /// FNV-1a 64-bit hash of the exact exported `.efreplay` JSONL bytes.
    pub jsonl_fnv1a_digest: u64,
    /// Winning player ID if the match ended.
    pub winner: Option<PlayerId>,
    /// `true` iff recorded and resimulated digests match bit-identically.
    pub matches_bit_identically: bool,
}

/// Complete verified 4-player Commander gauntlet replay archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderGauntletReplay {
    /// Validated replay header.
    pub header: ReplayHeader,
    /// Validated replay footer.
    pub footer: ReplayFooter,
    /// Canonical `.efreplay` JSONL transcript.
    pub jsonl: String,
    /// Deterministic re-simulation integrity proof.
    pub integrity: ReplayIntegrityProof,
    /// Per-seat and spectator Fog-of-War redaction audit report.
    pub fog_of_war_audit: FogOfWarAuditReport,
    /// Automatic and meta-event highlight bookmarks.
    pub highlights: Vec<GauntletHighlightBookmark>,
    /// Computed post-game Commander analytics.
    pub analytics: PostGameAnalytics,
    /// Total turns reached in the match.
    pub total_turns: u32,
}

/// Runs a deterministic 4-player rules-enforced [`CommanderLiveSession`] match,
/// exports it to `.efreplay` JSONL, independently re-simulates and verifies its
/// bit-identical digest, audits Fog-of-War redaction across seats and spectators,
/// and collects extended highlight bookmarks.
pub fn run_and_verify_commander_gauntlet(
    seed: u64,
    room_id: impl Into<String>,
    max_steps: usize,
    meta_events: &[GauntletMetaEvent],
    fog_audit_stride: usize,
) -> Result<CommanderGauntletReplay, ReplayTheaterError> {
    let room_id = room_id.into();
    let seats = default_four_player_seats();
    let rule0_override = LobbyRulesetOverride::default();
    let base = builtin_ruleset(FormatId::Commander);
    let effective = apply_ruleset_override(&base, &rule0_override, 0, 0)
        .map_err(|err| ReplayTheaterError::RulesetMismatch(err.to_string()))?;

    let header = ReplayHeader {
        version: REPLAY_FORMAT_VERSION,
        room_id: room_id.clone(),
        room_name: format!("Gauntlet {room_id}"),
        format: FormatId::Commander,
        seed,
        seats: seats.clone(),
        rule0_override,
        effective_ruleset_hash: effective.effective_ruleset_hash,
        starting_life: effective.ruleset.starting_life,
        chess_clock_secs: 0,
        custom_decks: Vec::new(),
    };

    let mut session = CommanderLiveSession::new(SessionConfig::new(seed, seats))
        .map_err(|err| ReplayTheaterError::SessionInit(err.to_string()))?;
    apply_starting_life(&mut session, header.starting_life);

    let mut commands = Vec::new();
    let mut seq = 0u64;
    let step_budget = max_steps.max(1);

    for _step in 0..step_budget {
        if matches!(session.session_phase(), SessionPhase::GameOver { .. }) {
            break;
        }
        let Some((actor, cmd)) = choose_next_gauntlet_command(&session) else {
            break;
        };
        let outcome = session.submit_command(actor, cmd.clone()).map_err(|err| {
            ReplayTheaterError::CommandRejected {
                seq: seq.saturating_add(1),
                seat: u8::try_from(actor.0).unwrap_or(u8::MAX),
                reason: err.to_string(),
            }
        })?;
        seq = seq.saturating_add(1);
        let summary = outcome.summary;
        commands.push(ReplayCommandRecord {
            seq,
            seat: u8::try_from(actor.0).unwrap_or(u8::MAX),
            command: cmd,
            state_digest_after: session.replay_digest(),
            turn_number: session.turn_number(),
            phase: session.phase(),
            summary,
        });
    }

    let final_digest = session.replay_digest();
    let winner = session.winner();
    let footer = ReplayFooter {
        total_commands: commands.len(),
        final_digest,
        winner,
    };

    let parsed = ParsedReplay {
        header: header.clone(),
        commands,
        footer: footer.clone(),
    };
    let jsonl = export_efreplay_jsonl(&parsed)?;
    let total_turns = session.turn_number();

    // Independent fresh re-simulation from exported JSONL.
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl)?;
    let _ = player.scrub_to_frame(player.max_frame())?;
    let resimulated_final_digest = player.current_state_digest();
    let analytics = player.analytics().clone();
    let analytics_digest = compute_analytics_digest(&analytics);
    let jsonl_fnv1a_digest = fnv1a_64(jsonl.as_bytes());

    let integrity = ReplayIntegrityProof {
        seed: header.seed,
        room_id,
        total_commands: footer.total_commands,
        recorded_final_digest: footer.final_digest,
        resimulated_final_digest,
        analytics_digest,
        jsonl_fnv1a_digest,
        winner: footer.winner,
        matches_bit_identically: resimulated_final_digest == footer.final_digest,
    };
    if !integrity.matches_bit_identically {
        return Err(ReplayTheaterError::DigestMismatch {
            seq: footer.total_commands as u64,
            expected: footer.final_digest,
            actual: resimulated_final_digest,
        });
    }

    let fog_of_war_audit = audit_fog_of_war(&mut player, fog_audit_stride)?;
    fog_of_war_audit.assert_zero_leaks()?;
    let highlights = build_gauntlet_highlights(&mut player, meta_events, fog_audit_stride)?;

    Ok(CommanderGauntletReplay {
        header,
        footer,
        jsonl,
        integrity,
        fog_of_war_audit,
        highlights,
        analytics,
        total_turns,
    })
}

/// Independently parses, re-simulates, and verifies an archived `.efreplay` JSONL
/// transcript against `expected_final_digest`, auditing Fog-of-War across all
/// seats and spectators.
pub fn verify_commander_gauntlet_archive(
    jsonl: &str,
    expected_final_digest: u64,
    fog_audit_stride: usize,
) -> Result<(ReplayIntegrityProof, FogOfWarAuditReport), ReplayTheaterError> {
    let parsed = parse_efreplay_jsonl(jsonl)?;
    if parsed.footer.final_digest != expected_final_digest {
        return Err(ReplayTheaterError::DigestMismatch {
            seq: parsed.footer.total_commands as u64,
            expected: expected_final_digest,
            actual: parsed.footer.final_digest,
        });
    }

    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(jsonl)?;
    let _ = player.scrub_to_frame(player.max_frame())?;
    let resimulated_final_digest = player.current_state_digest();
    if resimulated_final_digest != expected_final_digest {
        return Err(ReplayTheaterError::DigestMismatch {
            seq: parsed.footer.total_commands as u64,
            expected: expected_final_digest,
            actual: resimulated_final_digest,
        });
    }

    let fog_audit = audit_fog_of_war(&mut player, fog_audit_stride)?;
    fog_audit.assert_zero_leaks()?;

    let proof = ReplayIntegrityProof {
        seed: parsed.header.seed,
        room_id: parsed.header.room_id,
        total_commands: parsed.footer.total_commands,
        recorded_final_digest: parsed.footer.final_digest,
        resimulated_final_digest,
        analytics_digest: compute_analytics_digest(player.analytics()),
        jsonl_fnv1a_digest: fnv1a_64(jsonl.as_bytes()),
        winner: parsed.footer.winner,
        matches_bit_identically: resimulated_final_digest == parsed.footer.final_digest,
    };
    Ok((proof, fog_audit))
}

/// Audits every sampled frame (`0..=max_frame` stepped by `stride.max(1)`, always
/// including `max_frame`) across every seated player perspective and
/// [`PerspectiveMode::SpectatorPublic`], verifying zero hidden hand or library
/// object ID leakage.
pub fn audit_fog_of_war(
    player: &mut ReplayTheaterPlayer,
    stride: usize,
) -> Result<FogOfWarAuditReport, ReplayTheaterError> {
    let step = stride.max(1);
    let max_frame = player.max_frame();
    let frame_indices = sampled_frame_indices(max_frame, step);
    let mut violations = Vec::new();
    let mut views_checked = 0usize;

    for &frame_idx in &frame_indices {
        let omni = player.view_frame(frame_idx, PerspectiveMode::Omniscient)?;
        let seat_count = omni.seats.len();

        let mut hidden_hands: Vec<(u8, BTreeSet<u64>)> = Vec::with_capacity(seat_count);
        let mut hidden_libraries: Vec<(u8, BTreeSet<u64>)> = Vec::with_capacity(seat_count);
        for seat_view in &omni.seats {
            let hand_ids = seat_view
                .hand_cards
                .as_ref()
                .map(|cards| cards.iter().map(|c| c.object_id.0).collect())
                .unwrap_or_default();
            let lib_ids = seat_view
                .library_cards
                .as_ref()
                .map(|cards| cards.iter().map(|c| c.object_id.0).collect())
                .unwrap_or_default();
            hidden_hands.push((seat_view.seat, hand_ids));
            hidden_libraries.push((seat_view.seat, lib_ids));
        }

        // Check every player seat perspective.
        for viewer_idx in 0..seat_count {
            let viewer_seat = omni.seats[viewer_idx].seat;
            let perspective = PerspectiveMode::Seat(viewer_seat);
            let view = player.view_frame(frame_idx, perspective)?;
            views_checked = views_checked.saturating_add(1);
            check_frame_redaction(
                &view,
                Some(viewer_seat),
                &hidden_hands,
                &hidden_libraries,
                &mut violations,
            );
        }

        // Check spectator public perspective (no hands, no libraries).
        let spec_view = player.view_frame(frame_idx, PerspectiveMode::SpectatorPublic)?;
        views_checked = views_checked.saturating_add(1);
        check_frame_redaction(
            &spec_view,
            None,
            &hidden_hands,
            &hidden_libraries,
            &mut violations,
        );
    }

    Ok(FogOfWarAuditReport {
        frames_audited: frame_indices.len(),
        views_checked,
        violations,
    })
}

/// Builds a unified highlight list combining core [`HighlightMarker`]s,
/// auto-detected high-stack chains (`stack_len >= 2`), and external
/// [`GauntletMetaEvent`]s (Ante wager locks, weather/thunder cues).
pub fn build_gauntlet_highlights(
    player: &mut ReplayTheaterPlayer,
    meta_events: &[GauntletMetaEvent],
    scan_stride: usize,
) -> Result<Vec<GauntletHighlightBookmark>, ReplayTheaterError> {
    let mut bookmarks: Vec<GauntletHighlightBookmark> = player
        .highlights()
        .iter()
        .map(core_marker_to_bookmark)
        .collect();

    // Auto-detect high-stack chains on sampled frames.
    let step = scan_stride.max(1);
    let max_frame = player.max_frame();
    for frame_idx in sampled_frame_indices(max_frame, step) {
        let view = player.view_frame(frame_idx, PerspectiveMode::SpectatorPublic)?;
        let depth = view.stack_top_to_bottom.len();
        if depth >= 2 {
            bookmarks.push(GauntletHighlightBookmark {
                index: 0,
                kind: GauntletHighlightKind::HighStackChain,
                title: format!("Stack Chain x{depth}"),
                summary: format!("Turn {} reached stack depth {depth}", view.turn_number),
                turn_number: view.turn_number,
                start_frame: frame_idx,
                end_frame: frame_idx,
                primary_seat: view
                    .stack_top_to_bottom
                    .first()
                    .map(|item| u8::try_from(item.controller.0).unwrap_or(u8::MAX)),
            });
        }
    }

    for event in meta_events {
        match event {
            GauntletMetaEvent::AnteWagerLock {
                turn_number,
                frame_idx,
                session_id,
                enforcement_label,
                seat_count,
            } => {
                let clamped = (*frame_idx).min(max_frame);
                bookmarks.push(GauntletHighlightBookmark {
                    index: 0,
                    kind: GauntletHighlightKind::AnteWagerLock,
                    title: format!("Ante Lock #{session_id}"),
                    summary: format!(
                        "{enforcement_label} escrow locked across {seat_count} seat(s)"
                    ),
                    turn_number: *turn_number,
                    start_frame: clamped,
                    end_frame: clamped,
                    primary_seat: None,
                });
            }
            GauntletMetaEvent::WeatherThunderCue {
                turn_number,
                frame_idx,
                preset_label,
                thunder_delay_ms,
            } => {
                let clamped = (*frame_idx).min(max_frame);
                bookmarks.push(GauntletHighlightBookmark {
                    index: 0,
                    kind: GauntletHighlightKind::WeatherThunderCue,
                    title: format!("Weather: {preset_label}"),
                    summary: format!(
                        "{preset_label} thunder cue (arrival delay {thunder_delay_ms} ms)"
                    ),
                    turn_number: *turn_number,
                    start_frame: clamped,
                    end_frame: clamped,
                    primary_seat: None,
                });
            }
        }
    }

    bookmarks.sort_by_key(|b| (b.start_frame, b.turn_number, b.kind));
    for (idx, bm) in bookmarks.iter_mut().enumerate() {
        bm.index = idx;
    }
    Ok(bookmarks)
}

fn core_marker_to_bookmark(marker: &HighlightMarker) -> GauntletHighlightBookmark {
    GauntletHighlightBookmark {
        index: marker.index,
        kind: GauntletHighlightKind::Core(marker.kind),
        title: marker.title.clone(),
        summary: marker.summary.clone(),
        turn_number: marker.turn_number,
        start_frame: marker.start_frame,
        end_frame: marker.end_frame,
        primary_seat: marker.primary_seat,
    }
}

fn check_frame_redaction(
    view: &TheaterFrameView,
    allowed_hand_seat: Option<u8>,
    hidden_hands: &[(u8, BTreeSet<u64>)],
    hidden_libraries: &[(u8, BTreeSet<u64>)],
    violations: &mut Vec<FogOfWarViolation>,
) {
    // 1. Structural check on per-seat fields (flag any unauthorized `Some`, even empty).
    for seat_view in &view.seats {
        if let Some(cards) = &seat_view.library_cards {
            violations.push(FogOfWarViolation {
                frame_idx: view.frame_idx,
                perspective: view.perspective,
                owner_seat: seat_view.seat,
                zone_kind: "library".to_owned(),
                leaked_object_id: cards.first().map_or(0, |c| c.object_id.0),
            });
        }
        let hand_allowed = allowed_hand_seat == Some(seat_view.seat);
        if !hand_allowed && let Some(cards) = &seat_view.hand_cards {
            violations.push(FogOfWarViolation {
                frame_idx: view.frame_idx,
                perspective: view.perspective,
                owner_seat: seat_view.seat,
                zone_kind: "hand".to_owned(),
                leaked_object_id: cards.first().map_or(0, |c| c.object_id.0),
            });
        }
    }

    // 2. Object ID intersection check across `visible_object_ids`.
    for (owner_seat, hand_ids) in hidden_hands {
        if allowed_hand_seat == Some(*owner_seat) {
            continue;
        }
        for &obj_id in hand_ids {
            if view.visible_object_ids.contains(&obj_id) {
                violations.push(FogOfWarViolation {
                    frame_idx: view.frame_idx,
                    perspective: view.perspective,
                    owner_seat: *owner_seat,
                    zone_kind: "hand".to_owned(),
                    leaked_object_id: obj_id,
                });
            }
        }
    }
    for (owner_seat, lib_ids) in hidden_libraries {
        for &obj_id in lib_ids {
            if view.visible_object_ids.contains(&obj_id) {
                violations.push(FogOfWarViolation {
                    frame_idx: view.frame_idx,
                    perspective: view.perspective,
                    owner_seat: *owner_seat,
                    zone_kind: "library".to_owned(),
                    leaked_object_id: obj_id,
                });
            }
        }
    }
}

fn sampled_frame_indices(max_frame: usize, stride: usize) -> Vec<usize> {
    let step = stride.max(1);
    let mut indices = Vec::new();
    let mut idx = 0usize;
    while idx < max_frame {
        indices.push(idx);
        idx = idx.saturating_add(step);
    }
    indices.push(max_frame);
    indices
}

fn choose_next_gauntlet_command(
    session: &CommanderLiveSession,
) -> Option<(PlayerId, ClientCommand)> {
    match session.session_phase() {
        SessionPhase::GameOver { .. } => None,
        SessionPhase::Mulligan => {
            let seat = session.seat_ids().into_iter().find(|&pid| {
                let alive = session
                    .engine()
                    .state
                    .game
                    .players
                    .get(&pid)
                    .is_some_and(|p| p.status == PlayerStatus::Active);
                let not_kept = session.mulligan_state(pid).is_some_and(|m| !m.has_kept);
                alive && not_kept
            })?;
            Some((
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            ))
        }
        SessionPhase::ActiveGame => {
            if session.phase() == Phase::Combat(CombatStep::DeclareBlockers)
                && let Some(defender) = session.awaiting_blockers_from().into_iter().next()
            {
                return Some((
                    defender,
                    ClientCommand::DeclareBlockers {
                        declarations: Vec::new(),
                    },
                ));
            }

            let actor = session.priority_player()?;
            let snapshot = session.snapshot_for(actor).ok()?;

            if let Some(land) = snapshot
                .legal_actions
                .iter()
                .find(|a| a.action_kind == "play_land")
            {
                return Some((actor, land.command.clone()));
            }
            if let Some(cmdr) = snapshot
                .legal_actions
                .iter()
                .find(|a| a.action_kind == "cast_commander")
            {
                return Some((actor, cmdr.command.clone()));
            }
            if let Some(spell) = snapshot
                .legal_actions
                .iter()
                .find(|a| a.action_kind == "cast_spell")
            {
                return Some((actor, spell.command.clone()));
            }
            if snapshot
                .legal_actions
                .iter()
                .any(|a| a.action_kind == "declare_attackers")
            {
                let declarations = build_gauntlet_attackers(session, actor);
                return Some((actor, ClientCommand::DeclareAttackers { declarations }));
            }
            Some((actor, ClientCommand::PassPriority))
        }
    }
}

fn build_gauntlet_attackers(
    session: &CommanderLiveSession,
    actor: PlayerId,
) -> Vec<AttackerDeclaration> {
    let state = &session.engine().state;
    let defender = session
        .seat_ids()
        .into_iter()
        .filter(|&pid| {
            pid != actor
                && state
                    .game
                    .players
                    .get(&pid)
                    .is_some_and(|p| p.status == PlayerStatus::Active)
        })
        .max_by_key(|&pid| state.game.players.get(&pid).map_or(0, |p| p.life));

    let Some(defender_id) = defender else {
        return Vec::new();
    };

    let mut attackers = Vec::new();
    for (&obj_id, perm) in &state.game.permanents {
        if perm.controller != actor {
            continue;
        }
        if perm.tapped_state != TapState::Untapped {
            continue;
        }
        let is_ready_creature = state.objects.get(&obj_id).is_some_and(|meta| {
            meta.kind == CardKind::Creature && meta.summoning_sickness != SummoningSickness::Sick
        });
        if is_ready_creature {
            attackers.push(AttackerDeclaration {
                attacker: obj_id,
                defender: defender_id,
            });
        }
    }
    attackers
}

// ---------------------------------------------------------------------------
// Bounded zero-escape formal verification models and Kani proofs
// ---------------------------------------------------------------------------

/// Pure model of per-frame zone visibility for Fog-of-War redaction.
///
/// - `perspective_tag % 6`: `0..=3 => Seat(i)`, `4 => SpectatorPublic`, `5 => Omniscient`
/// - `owner_seat % 4`: owning seat index `0..=3`
/// - `zone_tag % 3`: `0 => Hand`, `1 => Library`, `2 => Public`
#[must_use]
pub const fn model_frame_exposes_zone(perspective_tag: u8, owner_seat: u8, zone_tag: u8) -> bool {
    let p = perspective_tag % 6;
    let owner = owner_seat % 4;
    let zone = zone_tag % 3;
    match (p, zone) {
        (_, 2) => true,             // Public zones visible to everyone.
        (5, _) => true,             // Omniscient sees all zones.
        (4, _) => false,            // SpectatorPublic hides all hands and libraries.
        (seat, 0) => seat == owner, // Seat sees only its own hand.
        (_, 1) => false,            // Libraries are strictly hidden from seats.
        _ => false,
    }
}

/// Pure fail-closed model of replay digest and command-count integrity verification.
#[must_use]
pub const fn model_verify_replay_integrity(
    recorded_digest: u64,
    resimulated_digest: u64,
    recorded_commands: u32,
    resimulated_commands: u32,
) -> bool {
    recorded_digest == resimulated_digest && recorded_commands == resimulated_commands
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_fog_of_war_mask_never_leaks_hidden_zones() {
        let perspective_tag: u8 = kani::any();
        let owner_seat: u8 = kani::any();
        let zone_tag: u8 = kani::any();

        let p = perspective_tag % 6;
        let owner = owner_seat % 4;
        let zone = zone_tag % 3;
        let exposed = model_frame_exposes_zone(perspective_tag, owner_seat, zone_tag);

        if p == 4 && (zone == 0 || zone == 1) {
            assert!(!exposed);
        }
        if p < 4 && zone == 0 && p != owner {
            assert!(!exposed);
        }
        if p < 4 && zone == 1 {
            assert!(!exposed);
        }
    }

    #[kani::proof]
    fn verify_replay_integrity_proof_fails_closed_on_mismatch() {
        let d1: u64 = kani::any();
        let d2: u64 = kani::any();
        let c1: u32 = kani::any();
        let c2: u32 = kani::any();

        let ok = model_verify_replay_integrity(d1, d2, c1, c2);
        if d1 != d2 || c1 != c2 {
            assert!(!ok);
        } else {
            assert!(ok);
        }
    }
}

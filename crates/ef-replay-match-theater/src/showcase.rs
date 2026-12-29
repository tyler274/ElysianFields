//! Deterministic showcase summary helper for MCP/CLI introspection.

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig,
};
use ef_format_ruleset_engine::{
    FormatId, LobbyRulesetOverride, apply_ruleset_override, builtin_ruleset,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::perspective::PerspectiveMode;
use crate::player::{PlaybackControl, ReplayTheaterPlayer};
use crate::schema::{
    ParsedReplay, REPLAY_FORMAT_VERSION, ReplayCommandRecord, ReplayFooter, ReplayHeader,
    apply_starting_life, export_efreplay_jsonl,
};

/// Compact showcase summary returned by [`showcase_replay_match_theater`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayMatchTheaterShowcase {
    /// Room ID of the showcase replay.
    pub room_id: String,
    /// Total frames indexed (including initial frame `0`).
    pub total_frames: usize,
    /// Total turns reached.
    pub total_turns: u32,
    /// Number of auto-bookmarked highlights.
    pub highlight_count: usize,
    /// Distinct highlight kinds detected.
    pub highlight_kinds: Vec<String>,
    /// Winning seat index, if any.
    pub winner_seat: Option<u8>,
    /// Deterministic analytics FNV-1a digest.
    pub analytics_digest: u64,
    /// Whether `Seat(0)` and `SpectatorPublic` redaction invariants passed.
    pub redaction_verified: bool,
    /// Whether `Omniscient` revealed all hands and libraries.
    pub omniscient_verified: bool,
    /// Maximum replay commands executed while scrubbing back and forth.
    pub max_scrub_steps: usize,
}

/// Runs a self-contained deterministic showcase match through [`ReplayTheaterPlayer`].
#[must_use]
pub fn showcase_replay_match_theater() -> ReplayMatchTheaterShowcase {
    let seats = vec![
        SeatConfig {
            seat: PlayerId(0),
            display_name: "Stelle".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(1),
            display_name: "March 7th".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Dan Heng".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Kafka".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ];
    let rule0_override = LobbyRulesetOverride {
        starting_life_override: Some(30),
        custom_label: Some("Fast Pod 30".to_owned()),
        ..LobbyRulesetOverride::default()
    };
    let base = builtin_ruleset(FormatId::Commander);
    let effective = apply_ruleset_override(&base, &rule0_override, 0, 0).expect("valid rule0");
    let seed = 0xEF66_0002_CAFE_BABE;

    let mut session = CommanderLiveSession::new(SessionConfig::new(seed, seats.clone()))
        .expect("showcase session init");
    apply_starting_life(&mut session, effective.ruleset.starting_life);

    let mut commands = Vec::new();
    let scripted: Vec<(u8, ClientCommand)> = vec![
        (
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        ),
        (
            1,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        ),
        (
            2,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        ),
        (
            3,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        ),
        (
            1,
            ClientCommand::ChatEmote {
                emote_id: "raccoon_betrayal".to_owned(),
                message: "Raccoon betrayal triggered for the vault!".to_owned(),
            },
        ),
        (1, ClientCommand::Concede),
        (2, ClientCommand::Concede),
        (3, ClientCommand::Concede),
    ];

    for (seq, (seat, cmd)) in (1u64..).zip(scripted) {
        let outcome = session
            .submit_command(PlayerId(u32::from(seat)), cmd.clone())
            .expect("showcase command");
        commands.push(ReplayCommandRecord {
            seq,
            seat,
            command: cmd,
            state_digest_after: session.replay_digest(),
            turn_number: session.turn_number(),
            phase: session.phase(),
            summary: outcome.summary,
        });
    }

    let parsed = ParsedReplay {
        header: ReplayHeader {
            version: REPLAY_FORMAT_VERSION,
            room_id: "showcase-g66".to_owned(),
            room_name: "G66 Replay Theater Showcase".to_owned(),
            format: FormatId::Commander,
            seed,
            seats,
            rule0_override,
            effective_ruleset_hash: effective.effective_ruleset_hash,
            starting_life: effective.ruleset.starting_life,
            chess_clock_secs: 0,
            custom_decks: Vec::new(),
        },
        footer: ReplayFooter {
            total_commands: commands.len(),
            final_digest: session.replay_digest(),
            winner: session.winner(),
        },
        commands,
    };

    let jsonl = export_efreplay_jsonl(&parsed).expect("export showcase jsonl");
    let mut player = ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load showcase");

    let spec_view = player
        .view_frame(0, PerspectiveMode::SpectatorPublic)
        .expect("spectator view");
    let seat0_view = player
        .view_frame(0, PerspectiveMode::Seat(0))
        .expect("seat 0 view");
    let omni_view = player
        .view_frame(0, PerspectiveMode::Omniscient)
        .expect("omniscient view");

    let redaction_verified = spec_view
        .seats
        .iter()
        .all(|s| s.hand_cards.is_none() && s.library_cards.is_none())
        && seat0_view
            .seats
            .iter()
            .all(|s| s.library_cards.is_none() && (s.seat == 0) == s.hand_cards.is_some());
    let omniscient_verified = omni_view
        .seats
        .iter()
        .all(|s| s.hand_cards.is_some() && s.library_cards.is_some());

    let mut max_scrub_steps = 0usize;
    let _ = player
        .apply_control(PlaybackControl::ScrubToFrame {
            frame_idx: player.max_frame(),
        })
        .expect("scrub end");
    max_scrub_steps = max_scrub_steps.max(player.last_replay_steps());
    let _ = player
        .apply_control(PlaybackControl::StepBackward)
        .expect("step back");
    max_scrub_steps = max_scrub_steps.max(player.last_replay_steps());

    let mut highlight_kinds: Vec<String> = player
        .highlights()
        .iter()
        .map(|h| h.kind.as_str().to_owned())
        .collect();
    highlight_kinds.sort();
    highlight_kinds.dedup();

    let analytics = player.analytics();
    ReplayMatchTheaterShowcase {
        room_id: analytics.room_id.clone(),
        total_frames: player.frame_count(),
        total_turns: analytics.total_turns,
        highlight_count: player.highlights().len(),
        highlight_kinds,
        winner_seat: analytics.winner_seat,
        analytics_digest: analytics.analytics_digest,
        redaction_verified,
        omniscient_verified,
        max_scrub_steps,
    }
}

/// Returns [`showcase_replay_match_theater`] formatted as deterministic pretty JSON.
#[must_use]
pub fn showcase_replay_match_theater_json() -> String {
    serde_json::to_string_pretty(&showcase_replay_match_theater())
        .unwrap_or_else(|err| format!("{{\"error\":\"{err}\"}}"))
}

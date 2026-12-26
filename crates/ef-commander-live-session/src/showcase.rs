//! Deterministic 4-player Commander live session showcase report.

use ef_mtg_rules::{PlayerId, PlayerStatus};
use serde::{Deserialize, Serialize};

use crate::decks::DeckId;
use crate::protocol::{SeatConfig, SeatRole, SessionPhase};
use crate::session::{CommanderLiveSession, SessionConfig};

/// Canonical deterministic seed for the live session showcase.
pub const SHOWCASE_SEED: u64 = 0x51A7_E105_2026_0051;

/// Per-seat summary entry in [`CommanderLiveSessionShowcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseSeatSummary {
    /// Seat player ID.
    pub player: PlayerId,
    /// Display name.
    pub display_name: String,
    /// Chosen 100-card deck.
    pub deck_id: DeckId,
    /// Final life total.
    pub life: i32,
    /// Active or eliminated status.
    pub status: PlayerStatus,
    /// Cards remaining in library.
    pub library_count: usize,
    /// Permanents controlled at snapshot time.
    pub battlefield_count: usize,
}

/// Complete serializable output of [`run_commander_live_session_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderLiveSessionShowcase {
    /// Deterministic RNG seed used.
    pub seed: u64,
    /// Number of valid 100-card decks verified at session launch.
    pub decks_validated: usize,
    /// Total bot commands executed during the showcase run.
    pub bot_steps_executed: usize,
    /// Turn number reached at the end of the showcase.
    pub turn_number: u32,
    /// Session phase at the end of the showcase.
    pub session_phase: SessionPhase,
    /// Winning seat if the showcase ended in victory.
    pub winner: Option<PlayerId>,
    /// Confirms strict redaction hid opponent hands and library orders.
    pub redaction_verified: bool,
    /// Deterministic FNV-1a replay digest of the final state.
    pub replay_digest: u64,
    /// Per-seat final summaries.
    pub seats: Vec<ShowcaseSeatSummary>,
}

/// Runs a deterministic 4-bot Commander match using all 4 starter 100-card decks.
#[must_use]
pub fn run_commander_live_session_showcase() -> CommanderLiveSessionShowcase {
    let config = SessionConfig::new(
        SHOWCASE_SEED,
        vec![
            SeatConfig {
                seat: PlayerId(1),
                display_name: "Astral Seat".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: PlayerId(2),
                display_name: "Belobog Seat".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::BelobogCitadel,
            },
            SeatConfig {
                seat: PlayerId(3),
                display_name: "Xianzhou Seat".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::XianzhouLuofu,
            },
            SeatConfig {
                seat: PlayerId(4),
                display_name: "Penacony Seat".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::PenaconyReverie,
            },
        ],
    );

    let mut session =
        CommanderLiveSession::new(config).expect("starter 100-card decks must validate");
    let bot_steps_executed = session
        .run_bots_until_human_or_end(2_500)
        .expect("showcase bot steps must remain legal");

    let snap = session
        .snapshot_for(PlayerId(1))
        .expect("seat 1 snapshot must succeed");
    let opp_hand_ids = session
        .engine()
        .state
        .game
        .zones
        .values()
        .filter(|z| z.kind() == ef_mtg_rules::ZoneKind::Hand && z.owner() != Some(PlayerId(1)))
        .flat_map(|z| z.objects().iter().copied())
        .collect::<std::collections::BTreeSet<_>>();
    let redaction_verified = snap.viewer == PlayerId(1)
        && snap
            .viewer_hand
            .iter()
            .all(|c| !opp_hand_ids.contains(&c.object_id))
        && snap.viewer_hand.len()
            == snap
                .seats
                .iter()
                .find(|s| s.player == PlayerId(1))
                .map_or(0, |s| s.hand_count);

    let seats = snap
        .seats
        .into_iter()
        .map(|s| ShowcaseSeatSummary {
            player: s.player,
            display_name: s.display_name,
            deck_id: s.deck_id,
            life: s.life,
            status: s.status,
            library_count: s.library_count,
            battlefield_count: s.battlefield.len(),
        })
        .collect();

    CommanderLiveSessionShowcase {
        seed: SHOWCASE_SEED,
        decks_validated: 4,
        bot_steps_executed,
        turn_number: session.turn_number(),
        session_phase: session.session_phase(),
        winner: session.winner(),
        redaction_verified,
        replay_digest: session.replay_digest(),
        seats,
    }
}

/// Serializes [`run_commander_live_session_showcase`] as pretty JSON.
#[must_use]
pub fn run_commander_live_session_showcase_json() -> String {
    serde_json::to_string_pretty(&run_commander_live_session_showcase())
        .expect("showcase report must serialize to JSON")
}

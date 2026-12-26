//! Combined snapshot and deterministic showcase helper for Commander matchmaking.

use crate::leaderboard::{
    EloConfig, LeaderboardRow, SeasonDecayConfig, SeasonLeaderboard, SeasonTransitionSummary,
};
use crate::queue::{MatchmakerConfig, MatchmakerQueue};
use crate::tournament::{
    CommanderPodResult, CommanderStanding, GameResult, SwissStanding, TournamentBracketEngine,
    TournamentFormat,
};
use crate::types::{MatchFormat, MatchedPod, MatchmakerError, QueueEntry, fnv1a_64, fnv1a_64_hex};
use serde::{Deserialize, Serialize};

/// Unified serializable snapshot spanning queue, tournament bracket, and season leaderboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchmakerSnapshot {
    /// Active matchmaking queue state.
    pub queue: MatchmakerQueue,
    /// Active tournament bracket state.
    pub tournament: TournamentBracketEngine,
    /// Active season Elo leaderboard state.
    pub leaderboard: SeasonLeaderboard,
}

impl MatchmakerSnapshot {
    /// Lossless JSON encoding of the combined snapshot.
    pub fn to_json(&self) -> Result<String, MatchmakerError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| MatchmakerError::JsonError(err.to_string()))
    }

    /// Restores a combined snapshot from JSON.
    pub fn from_json(json: &str) -> Result<Self, MatchmakerError> {
        let snap: Self = serde_json::from_str(json)
            .map_err(|err| MatchmakerError::JsonError(err.to_string()))?;
        snap.queue.config().validate()?;
        snap.leaderboard.config().validate()?;
        Ok(snap)
    }

    /// Deterministic 64-bit FNV-1a digest of the combined snapshot.
    #[must_use]
    pub fn digest_fnv1a64(&self) -> u64 {
        let json = serde_json::to_string(self).unwrap_or_default();
        fnv1a_64(json.as_bytes())
    }

    /// Hex-encoded 64-bit FNV-1a digest of the combined snapshot.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_default();
        fnv1a_64_hex(json.as_bytes())
    }
}

/// Curated end-to-end demonstration payload showing pods, brackets, and season Elo rankings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchmakerShowcase {
    /// Matched Commander pods produced during the demo queue tick.
    pub matched_pods: Vec<MatchedPod>,
    /// Final standings from a sample 5-player Swiss Bo3 bracket (with bye).
    pub swiss_standings: Vec<SwissStanding>,
    /// Final standings from a sample 4-player Commander pod tournament.
    pub commander_standings: Vec<CommanderStanding>,
    /// Top leaderboard rows before season rollover.
    pub top_players: Vec<LeaderboardRow>,
    /// Summary emitted when advancing to Season 2.
    pub season_transition: SeasonTransitionSummary,
    /// Deterministic FNV-1a 64-bit hex digest of the showcase payload.
    pub digest_hex: String,
}

/// Builds a deterministic end-to-end showcase demonstrating all matchmaker subsystems.
#[must_use]
pub fn showcase_commander_matchmaker() -> MatchmakerShowcase {
    let mut queue = MatchmakerQueue::new(MatchmakerConfig::default()).expect("valid config");
    let demo_entries = [
        QueueEntry::new(
            "alisa",
            3,
            1520,
            MatchFormat::Commander,
            ["no-mass-ld", "proxies-ok"],
            true,
        ),
        QueueEntry::new(
            "bram",
            3,
            1495,
            MatchFormat::Commander,
            ["no-mass-ld", "proxies-ok"],
            true,
        ),
        QueueEntry::new(
            "corin",
            3,
            1540,
            MatchFormat::Commander,
            ["no-mass-ld", "proxies-ok"],
            true,
        ),
        QueueEntry::new(
            "daria",
            3,
            1510,
            MatchFormat::Commander,
            ["no-mass-ld", "proxies-ok"],
            true,
        ),
        QueueEntry::new(
            "elias",
            2,
            1360,
            MatchFormat::Commander,
            ["precon-only", "casual-politics"],
            false,
        ),
        QueueEntry::new(
            "fiona",
            2,
            1380,
            MatchFormat::Commander,
            ["precon-only", "casual-politics"],
            false,
        ),
        QueueEntry::new(
            "gavin",
            2,
            1350,
            MatchFormat::Commander,
            ["precon-only", "casual-politics"],
            false,
        ),
        QueueEntry::new(
            "helena",
            2,
            1370,
            MatchFormat::Commander,
            ["precon-only", "casual-politics"],
            false,
        ),
    ];
    for entry in demo_entries {
        let _ = queue.enqueue(entry.expect("valid entry"));
    }
    let matched_pods = queue.match_pods();

    let mut swiss = TournamentBracketEngine::new("demo-swiss-bo3", TournamentFormat::SwissBo3);
    for (id, elo) in [
        ("alisa", 1620),
        ("bram", 1580),
        ("corin", 1540),
        ("daria", 1500),
        ("elias", 1460),
    ] {
        let _ = swiss.register_player(id, elo);
    }
    let round1 = swiss.pair_next_swiss_round().expect("swiss round 1");
    for pairing in &round1 {
        if !pairing.is_bye {
            let _ = swiss.report_swiss_result(
                &pairing.match_id,
                GameResult {
                    a_wins: 2,
                    b_wins: 1,
                    draws: 0,
                },
            );
        }
    }
    let swiss_standings = swiss.swiss_standings();

    let mut cmd_tourney =
        TournamentBracketEngine::new("demo-commander-pods", TournamentFormat::CommanderPod);
    for (id, elo) in [
        ("alisa", 1600),
        ("bram", 1550),
        ("corin", 1500),
        ("daria", 1450),
    ] {
        let _ = cmd_tourney.register_player(id, elo);
    }
    let cmd_r1 = cmd_tourney
        .pair_next_commander_round()
        .expect("commander round 1");
    if let Some(table) = cmd_r1.first() {
        let _ = cmd_tourney.report_commander_result(
            &table.pod_id,
            CommanderPodResult::SingleWinner {
                winner_id: "corin".to_string(),
            },
        );
    }
    let commander_standings = cmd_tourney.commander_standings();

    let mut board = SeasonLeaderboard::new("Season 1", EloConfig::default()).expect("valid Elo");
    for (id, elo) in [
        ("alisa", 1995),
        ("bram", 1620),
        ("corin", 1500),
        ("daria", 1380),
        ("elias", 1190),
    ] {
        let _ = board.register_player(id, Some(elo));
    }
    let _ = board.record_pod_winner(&["alisa", "bram", "corin", "daria"], "alisa");
    let top_players = board.top_n(5);
    let season_transition = board.advance_season("Season 2", &SeasonDecayConfig::default());

    let mut showcase = MatchmakerShowcase {
        matched_pods,
        swiss_standings,
        commander_standings,
        top_players,
        season_transition,
        digest_hex: String::new(),
    };
    let canonical = serde_json::to_string(&showcase).unwrap_or_default();
    showcase.digest_hex = fnv1a_64_hex(canonical.as_bytes());
    showcase
}

/// Serializes [`showcase_commander_matchmaker`] to pretty-printed JSON.
#[must_use]
pub fn showcase_commander_matchmaker_json() -> String {
    serde_json::to_string_pretty(&showcase_commander_matchmaker()).unwrap_or_default()
}

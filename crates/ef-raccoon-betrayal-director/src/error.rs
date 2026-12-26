//! Typed error hierarchy for the Trashy Raccoon 1v3 betrayal director.

use ef_mtg_rules::PlayerId;
use ef_pvpve_betrayal_engine::{MAX_LOOT_HEIST_PCT, MIN_LOOT_HEIST_PCT, RaidError};
use ef_roguelike_pvpve::PvPvEError;
use thiserror::Error;

use crate::audio::MusicPhase;
use crate::director::DirectorPhase;

/// Typed errors emitted by [`crate::RaccoonBetrayalDirector`] operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DirectorError {
    /// Operation attempted in an invalid director lifecycle phase.
    #[error("invalid director phase {actual:?}; expected {expected}")]
    InvalidPhase {
        /// Human-readable description of legal phase(s).
        expected: &'static str,
        /// Current director phase.
        actual: DirectorPhase,
    },
    /// Invalid music phase transition attempted.
    #[error("invalid music transition from {from:?} to {to:?}")]
    InvalidMusicTransition {
        /// Current music phase.
        from: MusicPhase,
        /// Requested target music phase.
        to: MusicPhase,
    },
    /// Vault heist percentage fell outside the allowed `35..=60` range.
    #[error("invalid loot heist pct {pct}; expected {MIN_LOOT_HEIST_PCT}..={MAX_LOOT_HEIST_PCT}")]
    InvalidLootHeistPct {
        /// Rejected heist percentage.
        pct: u8,
    },
    /// Unknown player seat referenced by an action or vote.
    #[error("unknown seat {0}")]
    UnknownSeat(PlayerId),
    /// Covert action attempted by a non-traitor seat or after reveal.
    #[error("seat {0} cannot perform covert sabotage in the current state")]
    UnauthorizedCovertAction(PlayerId),
    /// Emergency vote rejected because the caller tried to vote against itself.
    #[error("seat {0} cannot call an emergency vote against itself")]
    SelfVoteTarget(PlayerId),
    /// Emergency vote contained a duplicate ballot for the same voter.
    #[error("duplicate ballot submitted by seat {0}")]
    DuplicateBallot(PlayerId),
    /// Emergency vote contained zero valid ballots.
    #[error("emergency vote requires at least one eligible ballot")]
    EmptyBallots,
    /// Heel-Turn attempted before the mid-boss HP threshold was reached.
    #[error(
        "mid-boss Heel-Turn threshold not reached: boss HP {boss_hp}/{boss_max_hp} (> {threshold_hp})"
    )]
    HeelTurnThresholdNotReached {
        /// Current boss HP.
        boss_hp: i32,
        /// Maximum boss HP.
        boss_max_hp: u32,
        /// Required HP threshold (`<= threshold_hp` to trigger).
        threshold_hp: i32,
    },
    /// Integer conservation audit failed for gold or shards.
    #[error("economy conservation violation for {resource}: expected {expected}, actual {actual}")]
    ConservationViolation {
        /// Resource name (`"gold"` or `"shards"`).
        resource: &'static str,
        /// Initial conserved pool total.
        expected: u64,
        /// Actual distributed + retained total.
        actual: u64,
    },
    /// Error propagated from `ef-pvpve-betrayal-engine`.
    #[error("raid engine error: {0}")]
    Raid(#[from] RaidError),
    /// Error propagated from `ef-roguelike-pvpve`.
    #[error("pvpve rules error: {0}")]
    PvPvE(#[from] PvPvEError),
}

//! Bit-for-bit deterministic match transcripts and FNV-1a replay digest verification.

use std::collections::BTreeMap;

use ef_mtg_bot_ai::DeckArchetype;
use ef_mtg_deckbuilder::{CardCatalogSnapshot, DeckList};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::session::{MatchCommand, MatchController, MatchError, MatchFormatConfig, MatchPhase};

/// FNV-1a 64-bit offset basis.
const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64-bit prime multiplier.
const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Computes a deterministic 64-bit FNV-1a digest over raw bytes.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

/// Self-contained deterministic match transcript capturing inputs, coin flip, and command log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchTranscript {
    /// Deterministic PRNG seed governing coin flip, shuffles, and bot choices.
    pub seed: u64,
    /// Static match format configuration.
    pub config: MatchFormatConfig,
    /// Initial un-sideboarded decklists keyed by seat.
    pub initial_decks: BTreeMap<PlayerId, DeckList>,
    /// Card catalog snapshot used for validation and rules projection.
    pub catalog: CardCatalogSnapshot,
    /// Coin-flip winner computed during `ValidateDecks`.
    pub coin_flip_winner: Option<PlayerId>,
    /// Configured bot AI archetype per seat.
    pub seat_archetypes: BTreeMap<PlayerId, DeckArchetype>,
    /// Display names per seat.
    pub display_names: BTreeMap<PlayerId, String>,
    /// Ordered log of every executed [`MatchCommand`].
    pub commands: Vec<MatchCommand>,
}

/// Deterministic verification output emitted by [`replay_transcript`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayVerification {
    /// FNV-1a 64-bit digest of the complete final [`MatchController`] state.
    pub state_digest: u64,
    /// FNV-1a 64-bit digest of the final [`crate::session::ArenaFrameSnapshot`] for seat 0.
    pub frame_digest: u64,
    /// Total commands replayed from the transcript.
    pub commands_replayed: usize,
    /// Final lifecycle phase after replaying all commands.
    pub final_phase: MatchPhase,
    /// Final 1-based game number.
    pub final_game_number: u8,
    /// Deterministically derived coin-flip winner.
    pub coin_flip_winner: Option<PlayerId>,
    /// Final match winner, if concluded.
    pub match_winner: Option<PlayerId>,
    /// Final game win counts per seat.
    pub wins: BTreeMap<PlayerId, u8>,
}

/// Replays a [`MatchTranscript`] from scratch and emits deterministic state and frame digests.
pub fn replay_transcript(transcript: &MatchTranscript) -> Result<ReplayVerification, MatchError> {
    let mut controller = MatchController::new(
        transcript.seed,
        transcript.config.clone(),
        transcript.initial_decks.clone(),
        transcript.catalog.clone(),
    )?
    .with_seat_archetypes(transcript.seat_archetypes.clone())
    .with_display_names(transcript.display_names.clone());
    controller.disable_recording();

    for command in &transcript.commands {
        let _ = controller.submit_player_command(command.clone())?;
    }

    if transcript.coin_flip_winner.is_some()
        && controller.coin_flip_winner() != transcript.coin_flip_winner
    {
        return Err(MatchError::CoinFlipMismatch {
            expected: controller.coin_flip_winner(),
            recorded: transcript.coin_flip_winner,
        });
    }

    let viewer = transcript
        .config
        .seat_order
        .first()
        .copied()
        .ok_or_else(|| MatchError::InvalidConfig {
            reason: "match requires at least two seats".to_owned(),
        })?;
    let state_digest = controller.state_digest()?;
    let frame_digest = controller.frame_digest(viewer)?;

    Ok(ReplayVerification {
        state_digest,
        frame_digest,
        commands_replayed: transcript.commands.len(),
        final_phase: controller.phase(),
        final_game_number: controller.game_number(),
        coin_flip_winner: controller.coin_flip_winner(),
        match_winner: controller.match_winner(),
        wins: controller.wins().clone(),
    })
}

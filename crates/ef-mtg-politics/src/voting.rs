//! CR 701.38 multiplayer voting for Will of the Council and Council's Dilemma.

use std::collections::BTreeSet;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Multiplayer voting mechanic variant (CR 701.38).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoteStyle {
    /// Effects care about which option received the most votes (ties often trigger both).
    WillOfTheCouncil,
    /// Effects scale with the exact vote count cast for each option.
    CouncilsDilemma,
}

/// Proposal presented to the table for an APNAP vote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoteProposal {
    /// Stable identifier for linking deals or triggered effects to this vote.
    pub id: String,
    /// Short display title for the vote.
    pub title: String,
    /// Voting rule style governing how the outcome is consumed.
    pub style: VoteStyle,
    /// Ordered list of votable option labels.
    pub options: Vec<String>,
}

/// Single player's ballot cast during a [`VoteSession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ballot {
    /// Player casting this ballot.
    pub player: PlayerId,
    /// Chosen index into [`VoteProposal::options`].
    pub option_index: usize,
    /// Additional votes added to the same option (e.g. Ballot Broker / Tivit effects).
    pub extra_votes: u32,
}

impl Ballot {
    /// Total vote weight contributed by this ballot (`1 + extra_votes`).
    #[must_use]
    pub const fn weight(self) -> u32 {
        1u32.saturating_add(self.extra_votes)
    }
}

/// Tallied result of a [`VoteSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoteOutcome {
    /// Total votes recorded for each option index (`counts.len() == options.len()`).
    pub counts: Vec<u32>,
    /// Option index (or indices on a tie) with the highest vote total.
    pub winners: Vec<usize>,
    /// `true` when two or more options tied for the highest non-zero vote total.
    pub is_tie: bool,
}

impl VoteOutcome {
    /// Returns the vote total for `option_index`, or `0` if out of bounds.
    #[must_use]
    pub fn count_for(&self, option_index: usize) -> u32 {
        self.counts.get(option_index).copied().unwrap_or(0)
    }
}

/// Errors produced when configuring or recording ballots in a [`VoteSession`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VoteError {
    /// A vote proposal must provide at least one option.
    #[error("vote proposal must contain at least one option")]
    EmptyOptions,
    /// A vote session must include at least one player in APNAP order.
    #[error("vote session requires at least one voter")]
    EmptyTurnOrder,
    /// Selected option index falls outside the proposal's options.
    #[error("invalid vote option index {index} (proposal has {option_count} options)")]
    InvalidOptionIndex {
        /// Requested option index.
        index: usize,
        /// Number of valid options.
        option_count: usize,
    },
    /// Attempted to record a ballot for a player not seated in this vote's APNAP order.
    #[error("player {player} is not part of this vote's turn order")]
    PlayerNotInTurnOrder {
        /// Unexpected player identifier.
        player: PlayerId,
    },
    /// Player already submitted a ballot in this vote session.
    #[error("player {player} has already voted")]
    DuplicateBallot {
        /// Duplicate voter identifier.
        player: PlayerId,
    },
    /// Ballots must be submitted in APNAP order (CR 701.38a).
    #[error("expected ballot from {expected} in APNAP order, got {got}")]
    OutOfTurnOrder {
        /// Next expected voter in APNAP order.
        expected: PlayerId,
        /// Player whose ballot was attempted.
        got: PlayerId,
    },
}

/// Collects APNAP ballots for a single multiplayer vote and computes its tally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoteSession {
    /// Proposal being voted on.
    pub proposal: VoteProposal,
    /// Seating order starting with the active/controlling player (CR 701.38a).
    pub apnap_order: Vec<PlayerId>,
    /// Ballots submitted so far in APNAP order.
    pub ballots: Vec<Ballot>,
}

impl VoteSession {
    /// Creates a new vote session awaiting ballots in `apnap_order`.
    pub fn new(proposal: VoteProposal, apnap_order: Vec<PlayerId>) -> Result<Self, VoteError> {
        if proposal.options.is_empty() {
            return Err(VoteError::EmptyOptions);
        }
        if apnap_order.is_empty() {
            return Err(VoteError::EmptyTurnOrder);
        }
        let mut seen = BTreeSet::new();
        for &player in &apnap_order {
            if !seen.insert(player) {
                return Err(VoteError::DuplicateBallot { player });
            }
        }
        Ok(Self {
            proposal,
            apnap_order,
            ballots: Vec::new(),
        })
    }

    /// Returns the next player required to vote in APNAP order, if voting is still open.
    #[must_use]
    pub fn next_voter(&self) -> Option<PlayerId> {
        self.apnap_order.get(self.ballots.len()).copied()
    }

    /// Returns `true` when every player in `apnap_order` has cast a ballot.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.ballots.len() == self.apnap_order.len()
    }

    /// Records `player`'s ballot for `option_index` with `extra_votes` additional weight.
    pub fn cast_ballot(
        &mut self,
        player: PlayerId,
        option_index: usize,
        extra_votes: u32,
    ) -> Result<(), VoteError> {
        if option_index >= self.proposal.options.len() {
            return Err(VoteError::InvalidOptionIndex {
                index: option_index,
                option_count: self.proposal.options.len(),
            });
        }
        if !self.apnap_order.contains(&player) {
            return Err(VoteError::PlayerNotInTurnOrder { player });
        }
        if self.ballots.iter().any(|ballot| ballot.player == player) {
            return Err(VoteError::DuplicateBallot { player });
        }
        if let Some(expected) = self.next_voter()
            && player != expected
        {
            return Err(VoteError::OutOfTurnOrder {
                expected,
                got: player,
            });
        }

        self.ballots.push(Ballot {
            player,
            option_index,
            extra_votes,
        });
        Ok(())
    }

    /// Tallies all recorded ballots and returns per-option counts, winners, and tie status.
    #[must_use]
    pub fn tally(&self) -> VoteOutcome {
        let mut counts = vec![0u32; self.proposal.options.len()];
        for ballot in &self.ballots {
            if let Some(slot) = counts.get_mut(ballot.option_index) {
                *slot = slot.saturating_add(ballot.weight());
            }
        }

        let max_votes = counts.iter().copied().max().unwrap_or(0);
        let winners: Vec<usize> = if max_votes == 0 {
            Vec::new()
        } else {
            counts
                .iter()
                .enumerate()
                .filter_map(|(idx, &count)| (count == max_votes).then_some(idx))
                .collect()
        };
        let is_tie = winners.len() > 1;

        VoteOutcome {
            counts,
            winners,
            is_tie,
        }
    }
}

/// Deterministic receipt produced by [`resolve_vote_with_modifiers`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoteTallyReceipt {
    /// Raw tallied counts, winners, and tie flag.
    pub outcome: VoteOutcome,
    /// Voting rule style (`WillOfTheCouncil` or `CouncilsDilemma`).
    pub style: VoteStyle,
    /// Exact total votes cast including extra-vote modifiers.
    pub total_votes: u32,
    /// Single deterministic tie-break winner when resolved by override or clear plurality.
    pub resolved_winner: Option<usize>,
    /// Deterministic FNV-1a 64-bit digest over proposal, order, ballots, and tally.
    pub vote_digest_fnv1a: u64,
}

/// Runs a complete APNAP vote applying extra-vote modifiers (*Brago's Representative* /
/// *Tivit* pattern), optional controller override (*Illusion of Choice* pattern),
/// tie-breaking rules, and deterministic FNV-1a digest computation.
pub fn resolve_vote_with_modifiers(
    proposal: VoteProposal,
    apnap_order: Vec<PlayerId>,
    choices: &[(PlayerId, usize)],
    extra_vote_bonuses: &[(PlayerId, u32)],
    controller_override_option: Option<usize>,
) -> Result<VoteTallyReceipt, VoteError> {
    let style = proposal.style;
    let option_count = proposal.options.len();
    if let Some(override_idx) = controller_override_option
        && override_idx >= option_count
    {
        return Err(VoteError::InvalidOptionIndex {
            index: override_idx,
            option_count,
        });
    }

    let mut session = VoteSession::new(proposal, apnap_order)?;
    for &(player, chosen_idx) in choices {
        let opt_idx = controller_override_option.unwrap_or(chosen_idx);
        let extra = extra_vote_bonuses
            .iter()
            .filter(|&&(p, _)| p == player)
            .fold(0u32, |acc, &(_, bonus)| acc.saturating_add(bonus));
        session.cast_ballot(player, opt_idx, extra)?;
    }

    let outcome = session.tally();
    let total_votes = outcome
        .counts
        .iter()
        .copied()
        .fold(0u32, u32::saturating_add);
    let resolved_winner = if outcome.winners.len() == 1 {
        outcome.winners.first().copied()
    } else if matches!(style, VoteStyle::WillOfTheCouncil) {
        // Under Will of the Council ties, effects typically apply all tied winners.
        None
    } else {
        // Council's Dilemma deterministic tie-break selects lowest option index.
        outcome.winners.first().copied()
    };

    let mut digest_bytes = Vec::new();
    digest_bytes.extend_from_slice(session.proposal.id.as_bytes());
    digest_bytes.push(match style {
        VoteStyle::WillOfTheCouncil => 1,
        VoteStyle::CouncilsDilemma => 2,
    });
    for ballot in &session.ballots {
        digest_bytes.extend_from_slice(&ballot.player.0.to_le_bytes());
        digest_bytes.extend_from_slice(&(ballot.option_index as u64).to_le_bytes());
        digest_bytes.extend_from_slice(&ballot.extra_votes.to_le_bytes());
    }
    for &c in &outcome.counts {
        digest_bytes.extend_from_slice(&c.to_le_bytes());
    }
    let vote_digest_fnv1a = ef_core::digest::fnv1a_64(&digest_bytes);

    Ok(VoteTallyReceipt {
        outcome,
        style,
        total_votes,
        resolved_winner,
        vote_digest_fnv1a,
    })
}

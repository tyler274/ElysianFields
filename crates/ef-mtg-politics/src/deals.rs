//! Structured turn-bounded table politics deals and breach tracking.

use std::collections::BTreeMap;
use std::fmt;

use ef_mtg_rules::{ObjectId, PlayerId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Stable identifier for a negotiated deal on the [`PoliticsBoard`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DealId(pub u64);

impl fmt::Display for DealId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "deal#{}", self.0)
    }
}

/// Structured, machine-checkable terms for a multiplayer truce or bargain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DealTerms {
    /// Agreement not to attack the counterparty through the specified turn number.
    NoAttackUntilTurn {
        /// Last turn number covered by the non-aggression pact.
        until_turn: u32,
    },
    /// Agreement not to remove or target a specific permanent.
    SparePermanent {
        /// Protected permanent identifier.
        permanent: ObjectId,
    },
    /// Agreement to vote for the same option in a specific multiplayer vote.
    MutualVote {
        /// Proposal identifier matching [`crate::VoteProposal::id`].
        proposal_id: String,
        /// Agreed option index in the proposal.
        option_index: usize,
    },
}

/// Lifecycle state of a [`DealProposal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DealStatus {
    /// Offered by the proposer and awaiting the counterparty's acceptance.
    Proposed,
    /// Accepted by both players and currently binding.
    Active,
    /// Completed without violation.
    Fulfilled,
    /// Violated by one of the participating players.
    Broken,
}

/// Negotiated political deal between two players.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DealProposal {
    /// Unique identifier on the board.
    pub id: DealId,
    /// Player who initiated the deal offer.
    pub proposer: PlayerId,
    /// Player who must accept the deal for it to become active.
    pub counterparty: PlayerId,
    /// Structured bargain terms.
    pub terms: DealTerms,
    /// Current lifecycle status.
    pub status: DealStatus,
    /// Turn number when the deal was proposed.
    pub proposed_on_turn: u32,
    /// Offender recorded if the deal was broken.
    pub breached_by: Option<PlayerId>,
    /// Optional short context note (for example, a breach description).
    pub note: Option<String>,
}

/// Errors produced by [`PoliticsBoard`] state transitions.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DealError {
    /// A player cannot negotiate a deal with themselves.
    #[error("player {player} cannot propose a deal to themselves")]
    SelfDeal {
        /// Player attempting a self-deal.
        player: PlayerId,
    },
    /// Referenced deal ID does not exist on the board.
    #[error("unknown deal id {id}")]
    NotFound {
        /// Missing deal identifier.
        id: DealId,
    },
    /// Only the designated counterparty may accept a proposed deal.
    #[error("only counterparty {expected} may accept {id}, got {got}")]
    NotCounterparty {
        /// Deal identifier.
        id: DealId,
        /// Designated counterparty.
        expected: PlayerId,
        /// Acting player.
        got: PlayerId,
    },
    /// Only a participant in the deal may be recorded as breaching it.
    #[error("player {player} is not a party to {id}")]
    NotParty {
        /// Deal identifier.
        id: DealId,
        /// Non-participant player.
        player: PlayerId,
    },
    /// Lifecycle transition is illegal from the deal's current status.
    #[error("cannot {action} {id} while status is {status:?}")]
    InvalidTransition {
        /// Deal identifier.
        id: DealId,
        /// Current status.
        status: DealStatus,
        /// Attempted action label.
        action: &'static str,
    },
}

/// Tracks table-politics proposals, active truces, and player breach reputations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoliticsBoard {
    next_id: u64,
    deals: BTreeMap<DealId, DealProposal>,
    breach_history: BTreeMap<PlayerId, u32>,
}

impl Default for PoliticsBoard {
    fn default() -> Self {
        Self::new()
    }
}

impl PoliticsBoard {
    /// Creates an empty politics board.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next_id: 1,
            deals: BTreeMap::new(),
            breach_history: BTreeMap::new(),
        }
    }

    /// Creates a new [`DealStatus::Proposed`] deal between `proposer` and `counterparty`.
    pub fn propose_deal(
        &mut self,
        proposer: PlayerId,
        counterparty: PlayerId,
        terms: DealTerms,
        proposed_on_turn: u32,
    ) -> Result<DealId, DealError> {
        if proposer == counterparty {
            return Err(DealError::SelfDeal { player: proposer });
        }

        let id = DealId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        let proposal = DealProposal {
            id,
            proposer,
            counterparty,
            terms,
            status: DealStatus::Proposed,
            proposed_on_turn,
            breached_by: None,
            note: None,
        };
        let _ = self.deals.insert(id, proposal);
        Ok(id)
    }

    /// Accepts a proposed deal, transitioning it from [`DealStatus::Proposed`] to [`DealStatus::Active`].
    pub fn accept_deal(&mut self, id: DealId, accepting_player: PlayerId) -> Result<(), DealError> {
        let deal = self.deals.get_mut(&id).ok_or(DealError::NotFound { id })?;
        if deal.status != DealStatus::Proposed {
            return Err(DealError::InvalidTransition {
                id,
                status: deal.status,
                action: "accept",
            });
        }
        if deal.counterparty != accepting_player {
            return Err(DealError::NotCounterparty {
                id,
                expected: deal.counterparty,
                got: accepting_player,
            });
        }
        deal.status = DealStatus::Active;
        Ok(())
    }

    /// Marks an active deal as [`DealStatus::Fulfilled`].
    pub fn fulfill_deal(&mut self, id: DealId) -> Result<(), DealError> {
        let deal = self.deals.get_mut(&id).ok_or(DealError::NotFound { id })?;
        if deal.status != DealStatus::Active {
            return Err(DealError::InvalidTransition {
                id,
                status: deal.status,
                action: "fulfill",
            });
        }
        deal.status = DealStatus::Fulfilled;
        Ok(())
    }

    /// Reports a breach on an active deal, transitioning it to [`DealStatus::Broken`] and
    /// incrementing the offender's breach tally.
    pub fn report_breach(
        &mut self,
        id: DealId,
        offender: PlayerId,
        reason: Option<String>,
    ) -> Result<(), DealError> {
        let deal = self.deals.get_mut(&id).ok_or(DealError::NotFound { id })?;
        if deal.status != DealStatus::Active {
            return Err(DealError::InvalidTransition {
                id,
                status: deal.status,
                action: "break",
            });
        }
        if offender != deal.proposer && offender != deal.counterparty {
            return Err(DealError::NotParty {
                id,
                player: offender,
            });
        }
        deal.status = DealStatus::Broken;
        deal.breached_by = Some(offender);
        deal.note = reason;

        let count = self.breach_history.entry(offender).or_insert(0);
        *count = count.saturating_add(1);
        Ok(())
    }

    /// Returns a deal by identifier, if present.
    #[must_use]
    pub fn get(&self, id: DealId) -> Option<&DealProposal> {
        self.deals.get(&id)
    }

    /// Returns all currently active deals in deterministic ID order.
    #[must_use]
    pub fn active_deals(&self) -> Vec<&DealProposal> {
        self.deals
            .values()
            .filter(|deal| deal.status == DealStatus::Active)
            .collect()
    }

    /// Returns the total number of broken-deal reports attributed to `player`.
    #[must_use]
    pub fn breach_count(&self, player: PlayerId) -> u32 {
        self.breach_history.get(&player).copied().unwrap_or(0)
    }

    /// Returns the deterministic map of all deals recorded on the board.
    #[must_use]
    pub const fn deals(&self) -> &BTreeMap<DealId, DealProposal> {
        &self.deals
    }
}

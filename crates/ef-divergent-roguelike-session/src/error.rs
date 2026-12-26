//! Error types for the Divergent Universe roguelike run session.

use ef_mtg_rules::PlayerId;
use thiserror::Error;

use crate::star_map::NodeId;

/// Domain errors emitted by [`crate::DivergentRunSession`] and generators.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RunError {
    /// Player count must be between 1 and 4 inclusive.
    #[error("divergent run requires 1..=4 players, got {count}")]
    InvalidPlayerCount {
        /// Supplied player count.
        count: usize,
    },
    /// Duplicate player ID in run configuration.
    #[error("duplicate player seat id: {player}")]
    DuplicatePlayer {
        /// Duplicate player identifier.
        player: PlayerId,
    },
    /// Regular floors per act must be within `6..=8`.
    #[error("regular floors per act must be in 6..=8, got {floors}")]
    InvalidFloorCount {
        /// Supplied floor count.
        floors: usize,
    },
    /// Starting HP must be positive.
    #[error("starting HP must be positive, got {hp}")]
    InvalidStartingHp {
        /// Supplied HP.
        hp: i32,
    },
    /// Referenced player seat does not exist in this run.
    #[error("unknown player seat: {player}")]
    UnknownPlayer {
        /// Missing player identifier.
        player: PlayerId,
    },
    /// Action requested in an incompatible run phase.
    #[error("invalid run phase for action: expected {expected}, found {actual}")]
    InvalidPhase {
        /// Description of expected phase(s).
        expected: &'static str,
        /// Description of actual phase.
        actual: String,
    },
    /// Node ID does not exist in the current act map.
    #[error("node not found in act map: {node}")]
    NodeNotFound {
        /// Requested node ID.
        node: NodeId,
    },
    /// Requested node is not reachable from the party's current position.
    #[error("node {target} is not reachable from current position")]
    NodeNotReachable {
        /// Target node ID.
        target: NodeId,
    },
    /// Insufficient Cosmic Fragments for a purchase, reroll, upgrade, or removal.
    #[error("insufficient cosmic fragments: need {needed}, have {available}")]
    InsufficientFragments {
        /// Required cost.
        needed: u64,
        /// Available balance.
        available: u64,
    },
    /// Cosmic Fragment arithmetic overflowed `u64`.
    #[error("cosmic fragment ledger overflow while crediting {amount}")]
    FragmentOverflow {
        /// Amount that caused overflow.
        amount: u64,
    },
    /// Fragment conservation invariant failed.
    #[error(
        "fragment conservation violated: wallets ({wallets}) + spent ({spent}) + taxed ({taxed}) != minted ({minted})"
    )]
    ConservationViolated {
        /// Sum of all active wallet balances.
        wallets: u64,
        /// Total spent across shops, upgrades, removals, and rerolls.
        spent: u64,
        /// Total taxed by chaotic curios or fees.
        taxed: u64,
        /// Total minted from starting pool, combat, occurrences, and interest.
        minted: u64,
    },
    /// Map generation violated reachability or dead-end invariants.
    #[error("star-map invariant violated: {detail}")]
    MapInvariantViolated {
        /// Explanation of violation.
        detail: String,
    },
    /// Option index out of bounds for draft, occurrence, shop, or decklist.
    #[error("index {index} out of bounds for {kind} (len {len})")]
    IndexOutOfBounds {
        /// Target collection description.
        kind: &'static str,
        /// Requested index.
        index: usize,
        /// Collection length.
        len: usize,
    },
    /// Cannot remove the last remaining card from a player's deck.
    #[error("cannot remove card from seat {player}: deck must retain at least {min_size} cards")]
    DeckTooSmall {
        /// Seat whose deck would become too small.
        player: PlayerId,
        /// Minimum allowed deck size.
        min_size: usize,
    },
    /// Card is already upgraded.
    #[error("card '{card_name}' is already upgraded")]
    CardAlreadyUpgraded {
        /// Name of the already-upgraded card.
        card_name: String,
    },
    /// Cannot trade a blessing or fragments to the same player seat.
    #[error("self-transfer is not allowed for seat {player}")]
    SelfTransfer {
        /// Seat ID supplied as both source and target.
        player: PlayerId,
    },
    /// Fragment transfer requires individual wallet mode.
    #[error("fragment transfers between players require individual wallet mode")]
    SharedWalletTransferDisallowed,
    /// Underlying live Commander duel initialization or execution failed.
    #[error("node duel execution error: {detail}")]
    DuelError {
        /// Error details.
        detail: String,
    },
}

//! Typed error definitions for the Currency Wars market engine.

use thiserror::Error;

use crate::ledger::SeatId;

/// Errors returned by ledger, economy, shop, synthesis, Star-Merge, and auction operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MarketError {
    /// Player wallet does not have enough gold for the requested debit or escrow lock.
    #[error("seat {seat} has insufficient gold: required {required}, available {available}")]
    InsufficientGold {
        seat: SeatId,
        required: u64,
        available: u64,
    },

    /// Market bank does not hold enough gold to fund a payout.
    #[error("bank has insufficient gold: required {required}, available {available}")]
    BankInsufficient { required: u64, available: u64 },

    /// Seat escrow balance cannot satisfy the requested refund or settlement.
    #[error("seat {seat} has insufficient escrow: required {required}, available {available}")]
    EscrowInsufficient {
        seat: SeatId,
        required: u64,
        available: u64,
    },

    /// Strict integer ledger conservation invariant failed.
    #[error("ledger invariant violated: accounted {accounted} != total_minted {total_minted}")]
    LedgerInvariantViolation { accounted: u128, total_minted: u128 },

    /// Escrow map sum disagrees with the tracked aggregate escrow amount.
    #[error("escrow accounting mismatch: seat_sum {seat_sum} != tracked {tracked}")]
    EscrowMismatch { seat_sum: u128, tracked: u128 },

    /// Checked integer arithmetic overflowed.
    #[error("integer overflow during {0}")]
    Overflow(&'static str),

    /// Pod seat count is outside the supported range.
    #[error("invalid seat count {count}; expected 1..=8")]
    InvalidSeatCount { count: usize },

    /// Duplicate seat identifier provided when creating a market pod.
    #[error("duplicate seat {seat}")]
    DuplicateSeat { seat: SeatId },

    /// Requested seat is not registered in this market pod.
    #[error("seat {seat} not found in market pod")]
    SeatNotFound { seat: SeatId },

    /// Self-transfer between the same seat is disallowed.
    #[error("seat {seat} cannot transfer gold to itself")]
    SelfTransfer { seat: SeatId },

    /// Zero-gold transfers are rejected as no-ops.
    #[error("transaction amount must be greater than zero")]
    ZeroAmount,

    /// Shop slot index is out of bounds.
    #[error("invalid shop slot {slot}")]
    InvalidShopSlot { slot: usize },

    /// Shop offer in the requested slot has already been sold.
    #[error("shop slot {slot} is already sold")]
    OfferAlreadySold { slot: usize },

    /// Unit pool contains no templates to roll offers from.
    #[error("unit pool is empty")]
    EmptyUnitPool,

    /// Shared unit pool has zero remaining copies for the requested unit.
    #[error("shared unit pool depleted for '{unit_id}'")]
    UnitPoolDepleted { unit_id: String },

    /// Requested unit instance identifier does not exist on the player's board.
    #[error("unit instance {instance_id} not found")]
    UnitNotFound { instance_id: u64 },

    /// Player bench cannot accept an additional unit without triggering a merge.
    #[error("bench is full at capacity {capacity}")]
    BenchFull { capacity: usize },

    /// Player deployment cap reached for the current economy level.
    #[error("deployment cap reached at {capacity} units")]
    DeploymentCapReached { capacity: usize },

    /// Economy wallet is already at maximum level.
    #[error("already at maximum level {level}")]
    MaxLevelReached { level: u8 },

    /// Auction operation attempted while no auction is open.
    #[error("no blind auction is currently open")]
    AuctionNotOpen,

    /// Attempted to open an auction while another auction is already active.
    #[error("a blind auction is already open")]
    AuctionAlreadyOpen,

    /// Auction lot identifier was not found in the active auction.
    #[error("auction lot '{lot_id}' not found")]
    AuctionLotMissing { lot_id: String },

    /// Bid amount is below the lot's reserve price.
    #[error("seat {seat} bid {amount} is below reserve price {reserve_price} for lot '{lot_id}'")]
    BidBelowReserve {
        seat: SeatId,
        lot_id: String,
        amount: u64,
        reserve_price: u64,
    },

    /// Seat already placed a blind bid on this lot.
    #[error("seat {seat} already submitted a bid for lot '{lot_id}'")]
    DuplicateBid { seat: SeatId, lot_id: String },

    /// Synthesis attempted without holding the required component.
    #[error("seat {seat} does not hold component {component}")]
    ComponentNotOwned { seat: SeatId, component: String },

    /// Invalid configuration parameter supplied to the market or auction.
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),

    /// JSON serialization error.
    #[error("serialization error: {0}")]
    Serialization(String),
}

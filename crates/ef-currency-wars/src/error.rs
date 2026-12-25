//! Typed error definitions for the Currency Wars headless engine.

use ef_mtg_rules::PlayerId;
use thiserror::Error;

use crate::equipment::EquipmentComponent;

/// Failures produced by wallet, shop, roster, equipment, and co-op ledger operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CurrencyError {
    /// Wallet does not hold enough gold for the requested purchase or transfer.
    #[error("insufficient gold: need {required}, have {available}")]
    InsufficientGold { required: u32, available: u32 },

    /// Wallet is already at the maximum deployable level cap.
    #[error("wallet is already at maximum level {level}")]
    MaxLevelReached { level: u8 },

    /// Target unit cannot accept additional synthesized equipment.
    #[error("unit instance {instance_id} already holds the maximum {max_slots} equipment items")]
    EquipmentSlotsFull { instance_id: u64, max_slots: usize },

    /// Co-op raid ledger requires between 1 and 4 seated players.
    #[error("invalid co-op seat count {count}; expected 1..=4")]
    InvalidSeatCount { count: usize },

    /// Duplicate player identifier supplied when constructing a co-op ledger.
    #[error("duplicate co-op seat for player {player}")]
    DuplicateSeat { player: PlayerId },

    /// Requested player is not seated in the co-op raid ledger.
    #[error("player {player} is not seated in this co-op raid")]
    PlayerNotFound { player: PlayerId },

    /// Shop slot index is out of range for the current offer list.
    #[error("invalid shop offer slot {slot}")]
    InvalidOfferSlot { slot: usize },

    /// Shop offer has already been purchased.
    #[error("shop offer slot {slot} has already been sold")]
    OfferAlreadySold { slot: usize },

    /// Roster unit instance identifier was not found on the board.
    #[error("unit instance {instance_id} was not found on the board")]
    UnitNotFound { instance_id: u64 },

    /// Bench cannot accommodate another unit without triggering an immediate merge.
    #[error("bench is full at capacity {capacity}")]
    BenchFull { capacity: usize },

    /// Board field deployment limit has been reached for the current wallet level.
    #[error("deployment cap reached at {capacity} units")]
    DeploymentCapReached { capacity: usize },

    /// Unit pool contains no templates to roll shop offers from.
    #[error("unit pool is empty")]
    EmptyUnitPool,

    /// Requested gold transfer exceeds the sender's per-plane transfer cap.
    #[error(
        "player {player} cannot transfer {attempted} gold: {remaining} remaining of plane cap {cap}"
    )]
    TransferCapExceeded {
        player: PlayerId,
        attempted: u32,
        remaining: u32,
        cap: u32,
    },

    /// Zero-gold transfers are rejected as no-ops.
    #[error("transfer amount must be greater than zero")]
    TransferAmountZero,

    /// A seat cannot transfer gold or gift components to itself.
    #[error("player {player} cannot transfer resources to themselves")]
    SelfTransfer { player: PlayerId },

    /// Sender does not possess the requested component in their stash.
    #[error("player {player} does not have component {component:?} in stash")]
    ComponentNotInStash {
        player: PlayerId,
        component: EquipmentComponent,
    },
}

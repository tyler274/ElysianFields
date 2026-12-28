//! Headless multiplayer Commander politics and hidden-information redaction.
//!
//! Provides rule-backed pure-Rust state machines for:
//! - Goad targeting constraints (CR 701.15)
//! - The Monarch designation (CR 724) and The Initiative / Undercity (CR 725)
//! - Multiplayer APNAP voting for Will of the Council and Council's Dilemma (CR 701.38)
//! - Structured turn-bounded table deals and breach tracking
//! - Authoritative seat-based hidden-information redaction
//! - Commander Ante extraction escrow, starter-deck protection, and learned design vault

#![forbid(unsafe_code)]

pub mod ante_extraction;
pub mod deals;
pub mod goad;
pub mod monarch;
pub mod multiplayer_wager_enforcement;
pub mod npc_escrow_and_consent_ledger;
pub mod redaction;
pub mod voting;
pub mod wagers;

pub use ante_extraction::{
    AnteEscrowSession, AnteExtractionError, AssetTransferKind, BetrayalPenaltyEntry, CardAsset,
    EscrowSessionStatus, ExtractionOutcome, FacetingDesignId, FacetingDesignRecord,
    HiddenDealTerms, LearnedDesignVault, MAX_POD_SEATS, PodPoliticsContext, PodSettlementOutcome,
    RawGemLot, RedactedEscrowPodView, RedactedHiddenDealView, SeatInventory, SettlementSummary,
    StarterDeckProtection, compute_broker_fee_units,
};
pub use deals::{DealError, DealId, DealProposal, DealStatus, DealTerms, PoliticsBoard};
pub use goad::{GoadEntry, GoadTracker};
pub use monarch::{InitiativeError, InitiativeState, MonarchState, UndercityRoom};
pub use multiplayer_wager_enforcement::{
    FOUR_SEAT_MASK, MAX_ENFORCEMENT_FEE_BPS, MAX_WAGER_ESCROW_SLOTS, MultiplayerWagerError,
    MultiplayerWagerLedger, WAGER_BPS_DENOM, WagerEscrowSlot, WagerEscrowState, WagerStakeItem,
    can_lock_escrow_quorum_pure, compute_enforcement_settlement_pure, is_item_wagerable_pure,
};
pub use npc_escrow_and_consent_ledger::{
    ConsentLedgerError, DEFAULT_BREACH_PENALTY_BPS, DealEscrowMode, EscrowDealRecord,
    EscrowDealState, MAX_REPUTATION_BPS, MIN_REPUTATION_BPS, NpcEscrowConsentLedger,
    SeatReputationRecord, StakeAssetClass, can_enter_escrow, can_lock_ante_wager,
    compute_ledger_digest_64, has_unanimous_consent,
};
pub use redaction::{RedactedGameView, RedactedPlayerView, RedactedZoneView, redact_for_seat};
pub use voting::{Ballot, VoteError, VoteOutcome, VoteProposal, VoteSession, VoteStyle};
pub use wagers::{
    BPS_SCALE, BindingTreatyWager, EscrowStakeRef, TreatyWagerError, TreatyWagerStatus,
    ViolationPenaltyRecord, WagerEnforcementKind, WagerEnforcementMode, clamp_bps,
};

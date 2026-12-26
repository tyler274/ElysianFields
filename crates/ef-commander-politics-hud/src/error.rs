//! Typed errors for the multiplayer Commander politics HUD engine.

use thiserror::Error;

/// Errors returned by [`crate::PoliticsHudController`] and its sub-trackers.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum PoliticsHudError {
    #[error("invalid seat count {seat_count}: expected between 2 and 8")]
    InvalidSeatCount { seat_count: u8 },
    #[error("invalid seat index {seat} for {seat_count}-seat pod")]
    InvalidSeat { seat: u8, seat_count: u8 },
    #[error("seat {seat} cannot target or deal with itself")]
    SameSeat { seat: u8 },
    #[error("invalid commander slot {slot}: expected 0 or 1")]
    InvalidCommanderSlot { slot: u8 },
    #[error("invalid truce duration {turns}: expected at least 1 turn")]
    InvalidTurnDuration { turns: u32 },
    #[error("custom Rule 0 deal summary must not be empty")]
    EmptySummary,
    #[error("deal {deal_id} was not found")]
    DealNotFound { deal_id: u64 },
    #[error("deal {deal_id} is {status}, expected {expected}")]
    InvalidDealState {
        deal_id: u64,
        status: String,
        expected: &'static str,
    },
    #[error("seat {actor} cannot respond to deal {deal_id}: counterparty is seat {expected}")]
    NotDealCounterparty {
        deal_id: u64,
        actor: u8,
        expected: u8,
    },
    #[error("invalid ring level {level}: expected 0..=4")]
    InvalidRingLevel { level: u8 },
    #[error("invalid Undercity transition from {from} to {next}")]
    InvalidDungeonChoice {
        from: &'static str,
        next: &'static str,
    },
    #[error("JSON serialization error: {0}")]
    Serialization(String),
}

#![forbid(unsafe_code)]
//! Deterministic showcase report for 4-player Commander table chat and secret whispers.

use crate::error::TableChatError;
use crate::log::{TableChatLog, verify_no_leak};
use crate::types::{
    QuickCallout, SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId, TableChatConfig, WhisperPrivacyMode,
    fnv1a_hex,
};
use serde::{Deserialize, Serialize};

/// Serializable summary produced by `showcase_table_chat_whispers()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableChatShowcaseReport {
    /// Total retained entries in the authoritative ring buffer.
    pub authoritative_message_count: usize,
    /// Visible entry count projected for each of the 4 seats.
    pub visible_count_by_seat: [usize; 4],
    /// Visible entry count projected for spectators.
    pub spectator_visible_count: usize,
    /// Whether every seat and spectator projection passed `verify_no_leak`.
    pub redaction_audit_passed: bool,
    /// Number of distinct quick callouts demonstrated.
    pub callouts_demonstrated: usize,
    /// FNV-1a 64-bit digest of the authoritative chat log.
    pub log_digest: u64,
    /// Hex digest string for display and cross-run checks.
    pub log_digest_hex: String,
    /// Combined showcase report digest.
    pub digest: u64,
}

/// Runs a deterministic 4-player Commander table chat showcase with public banter,
/// all 8 political quick callouts, a secret 1-to-1 whisper, and a secret 2-seat alliance.
pub fn showcase_table_chat_whispers() -> Result<TableChatShowcaseReport, TableChatError> {
    let mut config = TableChatConfig::default();
    config.rate_limit.capacity_tokens = 10;
    config.rate_limit.refill_tokens = 5;
    config.rate_limit.window_ticks = 10;
    config.privacy_mode = WhisperPrivacyMode::StrictHidden;

    let mut log = TableChatLog::new(config)?;
    let _id0 = log.send_callout(SEAT_0, QuickCallout::Ready, None, 1)?;
    let _id1 = log.send_public(SEAT_0, 2, "Good luck everyone, keeping a slow hand.")?;
    let _id2 = log.send_callout(SEAT_1, QuickCallout::PayTheTax, Some(SEAT_0), 4)?;
    let _id3 = log.send_callout(SEAT_2, QuickCallout::Threat, Some(SEAT_1), 6)?;
    let _id4 = log.send_whisper(
        SEAT_0,
        SEAT_2,
        8,
        "Hold removal for Seat 1's commander; I will leave you open.",
    )?;
    let _id5 = log.send_callout(SEAT_3, QuickCallout::BoardWipeWarning, None, 10)?;
    let _id6 = log.send_alliance(
        SEAT_1,
        &[SEAT_1, SEAT_3],
        12,
        "Truce until Seat 0's engine is answered.",
    )?;
    let _id7 = log.send_callout(SEAT_2, QuickCallout::Truce, Some(SEAT_0), 14)?;
    let _id8 = log.send_callout(SEAT_3, QuickCallout::HoldPriority, None, 16)?;
    let _id9 = log.send_callout(SEAT_1, QuickCallout::NicePlay, Some(SEAT_3), 18)?;
    let _id10 = log.send_callout(SEAT_0, QuickCallout::GoodGame, None, 20)?;

    let mut visible_count_by_seat = [0usize; 4];
    for (slot, seat) in SeatId::ALL.into_iter().enumerate() {
        let feed = log.project_for_seat(seat);
        verify_no_leak(&feed)?;
        visible_count_by_seat[slot] = feed.entries.len();
    }

    let spectator = log.project_for_spectator();
    verify_no_leak(&spectator)?;
    let spectator_visible_count = spectator.entries.len();

    let log_digest = log.digest();
    let log_digest_hex = fnv1a_hex(log_digest);
    let redaction_audit_passed = true;
    let callouts_demonstrated = QuickCallout::ALL.len();

    let mut h = ef_core::digest::Fnv1a64Hasher::new();
    h.write_u64(log.len() as u64);
    for count in visible_count_by_seat {
        h.write_u64(count as u64);
    }
    h.write_u64(spectator_visible_count as u64);
    h.write_bool(redaction_audit_passed);
    h.write_u64(callouts_demonstrated as u64);
    h.write_u64(log_digest);

    Ok(TableChatShowcaseReport {
        authoritative_message_count: log.len(),
        visible_count_by_seat,
        spectator_visible_count,
        redaction_audit_passed,
        callouts_demonstrated,
        log_digest,
        log_digest_hex,
        digest: h.finish(),
    })
}

/// Serializes `showcase_table_chat_whispers()` to pretty JSON.
pub fn showcase_table_chat_whispers_json() -> Result<String, TableChatError> {
    let report = showcase_table_chat_whispers()?;
    serde_json::to_string_pretty(&report).map_err(|e| TableChatError::Json(e.to_string()))
}

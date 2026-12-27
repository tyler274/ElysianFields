//! 4-seat Commander lobby pre-game Ante consensus handshake, exact custom
//! Rule-0 banlist hash gate, locked `ef_mtg_deckbuilder::DecklistVisibility`
//! policy, and starter-deck protection confirmation.
//!
//! Pure-integer, offline-only, `#![forbid(unsafe_code)]`, `wasm32`-clean, and
//! strictly pure ASCII. Reuses `ef_match_controller::fnv1a_64` and
//! `ef_mtg_deckbuilder::DecklistVisibility` with zero duplication.

use ef_match_controller::fnv1a_64;
use ef_mtg_deckbuilder::DecklistVisibility;
use serde::{Deserialize, Serialize};

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const ANTE_HANDSHAKE_KANI_HARNESS_COUNT: usize = 2;

/// Number of seats in a standard 4-player Commander lobby handshake.
pub const HANDSHAKE_SEAT_COUNT: usize = 4;

/// Locked lobby-level rules policy every seat must acknowledge before launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyHandshakePolicy {
    /// Whether optional Ante shard wagers are enabled for this pod.
    pub ante_enabled: bool,
    /// Authoritative Rule-0 custom banlist hash required on all four seats.
    pub expected_banlist_hash: u64,
    /// Locked `DecklistVisibility` (`Closed` = host validator + owner only).
    pub decklist_visibility: DecklistVisibility,
}

/// Scalar per-seat handshake attestation used by zero-escape Kani proofs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatHandshakeAttestation {
    /// Seat ordinal (`0..4`).
    pub seat_index: u8,
    /// Whether this seat explicitly opted in to Ante stakes.
    pub ante_opt_in: bool,
    /// Custom Rule-0 banlist hash attested by this seat.
    pub banlist_hash: u64,
    /// `DecklistVisibility` mode acknowledged by this seat.
    pub decklist_visibility: DecklistVisibility,
    /// Confirmation that starter decks & permanent learned designs remain protected.
    pub starter_protection_confirmed: bool,
}

/// Specific reason the 4-seat lobby pre-game handshake blocked match launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandshakeBlockReason {
    /// At least one seat did not opt in while Ante stakes are enabled.
    MissingAnteConsent { seat_index: u8 },
    /// At least one seat presented a mismatched custom banlist hash.
    BanlistHashMismatch { seat_index: u8 },
    /// At least one seat did not acknowledge the locked `DecklistVisibility`.
    VisibilityPolicyMismatch { seat_index: u8 },
    /// At least one seat did not confirm starter-deck protection.
    StarterProtectionUnconfirmed { seat_index: u8 },
}

/// Pure scalar launch gate checked across all four seats.
///
/// Enforces:
/// 1. Exact `banlist_hash == policy.expected_banlist_hash` on every seat.
/// 2. Exact `decklist_visibility == policy.decklist_visibility` on every seat.
/// 3. Unanimous `ante_opt_in == true` whenever `policy.ante_enabled == true`.
/// 4. Unanimous `starter_protection_confirmed == true` on every seat.
pub const fn check_handshake_launch_gate(
    policy: LobbyHandshakePolicy,
    seats: [SeatHandshakeAttestation; HANDSHAKE_SEAT_COUNT],
) -> Result<(), HandshakeBlockReason> {
    let mut i = 0;
    while i < HANDSHAKE_SEAT_COUNT {
        let s = seats[i];
        if s.banlist_hash != policy.expected_banlist_hash {
            return Err(HandshakeBlockReason::BanlistHashMismatch {
                seat_index: s.seat_index,
            });
        }
        if !visibility_eq(s.decklist_visibility, policy.decklist_visibility) {
            return Err(HandshakeBlockReason::VisibilityPolicyMismatch {
                seat_index: s.seat_index,
            });
        }
        if policy.ante_enabled && !s.ante_opt_in {
            return Err(HandshakeBlockReason::MissingAnteConsent {
                seat_index: s.seat_index,
            });
        }
        if !s.starter_protection_confirmed {
            return Err(HandshakeBlockReason::StarterProtectionUnconfirmed {
                seat_index: s.seat_index,
            });
        }
        i += 1;
    }
    Ok(())
}

const fn visibility_eq(a: DecklistVisibility, b: DecklistVisibility) -> bool {
    matches!(
        (a, b),
        (DecklistVisibility::Closed, DecklistVisibility::Closed)
            | (DecklistVisibility::Open, DecklistVisibility::Open)
    )
}

/// Returns `true` when `viewer` may inspect a seat's decklist under `visibility`.
///
/// Under `DecklistVisibility::Closed`, ONLY the host server (validation) and the
/// owning seat may inspect the list; opponents and spectators are strictly denied.
#[must_use]
pub const fn can_inspect_lobby_decklist(
    visibility: DecklistVisibility,
    is_host_validator: bool,
    is_owner: bool,
) -> bool {
    match visibility {
        DecklistVisibility::Open => true,
        DecklistVisibility::Closed => is_host_validator || is_owner,
    }
}

/// Auditable handshake readiness report emitted before launching a 4p pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandshakeReadinessReport {
    /// Whether match launch is cleared (`true` iff `block_reason.is_none()`).
    pub ready_to_launch: bool,
    /// Optional blocking failure reason when `ready_to_launch == false`.
    pub block_reason: Option<HandshakeBlockReason>,
    /// Policy locked by this handshake evaluation.
    pub policy: LobbyHandshakePolicy,
    /// Seat count that explicitly opted in to Ante (`0..=4`).
    pub ante_opt_in_count: u8,
    /// Seat count matching `expected_banlist_hash` (`0..=4`).
    pub matching_banlist_count: u8,
    /// Deterministic 16-hex FNV-1a digest reusing `ef_match_controller::fnv1a_64`.
    pub handshake_digest_hex: String,
}

/// Evaluates the 4-seat lobby readiness handshake and returns a sealed report.
#[must_use]
pub fn evaluate_handshake_readiness(
    policy: LobbyHandshakePolicy,
    seats: [SeatHandshakeAttestation; HANDSHAKE_SEAT_COUNT],
) -> HandshakeReadinessReport {
    let gate = check_handshake_launch_gate(policy, seats);
    let block_reason = gate.err();
    let ready_to_launch = block_reason.is_none();

    let mut ante_opt_in_count = 0_u8;
    let mut matching_banlist_count = 0_u8;
    let vis_code = match policy.decklist_visibility {
        DecklistVisibility::Closed => 0_u8,
        DecklistVisibility::Open => 1_u8,
    };
    let mut digest_buf = format!(
        "HS4P:{}:{:016x}:{vis_code}:{}:",
        u8::from(policy.ante_enabled),
        policy.expected_banlist_hash,
        u8::from(ready_to_launch)
    );
    for s in &seats {
        if s.ante_opt_in {
            ante_opt_in_count = ante_opt_in_count.saturating_add(1);
        }
        if s.banlist_hash == policy.expected_banlist_hash {
            matching_banlist_count = matching_banlist_count.saturating_add(1);
        }
        let s_vis = match s.decklist_visibility {
            DecklistVisibility::Closed => 0_u8,
            DecklistVisibility::Open => 1_u8,
        };
        digest_buf.push_str(&format!(
            "{}:{}:{:016x}:{s_vis}:{};",
            s.seat_index,
            u8::from(s.ante_opt_in),
            s.banlist_hash,
            u8::from(s.starter_protection_confirmed)
        ));
    }
    let handshake_digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));

    HandshakeReadinessReport {
        ready_to_launch,
        block_reason,
        policy,
        ante_opt_in_count,
        matching_banlist_count,
        handshake_digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: match cannot start with Ante enabled unless every seat opted in.
    #[kani::proof]
    fn proof_ante_match_requires_unanimous_opt_in() {
        let hash: u64 = kani::any();
        let a0: bool = kani::any();
        let a1: bool = kani::any();
        let a2: bool = kani::any();
        let a3: bool = kani::any();
        let policy = LobbyHandshakePolicy {
            ante_enabled: true,
            expected_banlist_hash: hash,
            decklist_visibility: DecklistVisibility::Closed,
        };
        let seats = [
            SeatHandshakeAttestation {
                seat_index: 0,
                ante_opt_in: a0,
                banlist_hash: hash,
                decklist_visibility: DecklistVisibility::Closed,
                starter_protection_confirmed: true,
            },
            SeatHandshakeAttestation {
                seat_index: 1,
                ante_opt_in: a1,
                banlist_hash: hash,
                decklist_visibility: DecklistVisibility::Closed,
                starter_protection_confirmed: true,
            },
            SeatHandshakeAttestation {
                seat_index: 2,
                ante_opt_in: a2,
                banlist_hash: hash,
                decklist_visibility: DecklistVisibility::Closed,
                starter_protection_confirmed: true,
            },
            SeatHandshakeAttestation {
                seat_index: 3,
                ante_opt_in: a3,
                banlist_hash: hash,
                decklist_visibility: DecklistVisibility::Closed,
                starter_protection_confirmed: true,
            },
        ];
        if check_handshake_launch_gate(policy, seats).is_ok() {
            assert!(a0 && a1 && a2 && a3);
        }
    }

    /// Zero-escape proof: banlist hash mismatch always blocks match start.
    #[kani::proof]
    fn proof_banlist_hash_mismatch_blocks_match_start() {
        let expected: u64 = kani::any();
        let h0: u64 = kani::any();
        let h1: u64 = kani::any();
        let h2: u64 = kani::any();
        let h3: u64 = kani::any();
        let policy = LobbyHandshakePolicy {
            ante_enabled: false,
            expected_banlist_hash: expected,
            decklist_visibility: DecklistVisibility::Closed,
        };
        let seats = [
            SeatHandshakeAttestation {
                seat_index: 0,
                ante_opt_in: false,
                banlist_hash: h0,
                decklist_visibility: DecklistVisibility::Closed,
                starter_protection_confirmed: true,
            },
            SeatHandshakeAttestation {
                seat_index: 1,
                ante_opt_in: false,
                banlist_hash: h1,
                decklist_visibility: DecklistVisibility::Closed,
                starter_protection_confirmed: true,
            },
            SeatHandshakeAttestation {
                seat_index: 2,
                ante_opt_in: false,
                banlist_hash: h2,
                decklist_visibility: DecklistVisibility::Closed,
                starter_protection_confirmed: true,
            },
            SeatHandshakeAttestation {
                seat_index: 3,
                ante_opt_in: false,
                banlist_hash: h3,
                decklist_visibility: DecklistVisibility::Closed,
                starter_protection_confirmed: true,
            },
        ];
        if check_handshake_launch_gate(policy, seats).is_ok() {
            assert!(h0 == expected && h1 == expected && h2 == expected && h3 == expected);
        }
    }
}

//! Ante negotiation & NPC-escrow enforcement invariants, starter-deck and
//! learned-design unloseability guards, and exact integer raid ledger
//! conservation checks.
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero `HashMap`,
//! zero wall-clock/RNG access, and `wasm32-unknown-unknown`-clean.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum permitted NPC escrow broker fee in basis points (`10.00%`).
pub const MAX_NPC_BROKER_FEE_BPS: u16 = 1_000;

/// Basis-point denominator (`100.00%`).
pub const ESCROW_BPS_DENOM: u16 = 10_000;

/// Protection tier controlling whether an asset may be wagered, transferred,
/// seized as an NPC fee, or forfeited in extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetProtectionClass {
    /// Unloseable soulbound starter-deck card.
    SoulboundStarterCard,
    /// Permanent learned GemCAD or Intaglio schematic/design.
    PermanentLearnedDesign,
    /// Unsecured rough mineral or loot carried in the raid satchel.
    RaidPendingLoot,
    /// Safely extracted loot secured in the player stash.
    BankedStashLoot,
    /// Earned tradable card eligible for consensual wagering or trading.
    EarnedTradableCard,
}

/// Settlement operation attempted against an asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettlementOperation {
    /// Opt-in Ante wager stake.
    AnteWager,
    /// Extraction failure / wipe forfeit.
    ExtractionForfeit,
    /// Direct player-to-player transfer or trade.
    PlayerTransfer,
    /// NPC broker fee deduction.
    NpcFeeSeizure,
    /// Raid wipe drop loss.
    RaidWipeLoss,
}

impl SettlementOperation {
    /// Maps an integer tag (`0..=4`) to a [`SettlementOperation`].
    #[must_use]
    pub const fn from_tag(tag: u8) -> Self {
        match tag % 5 {
            0 => Self::AnteWager,
            1 => Self::ExtractionForfeit,
            2 => Self::PlayerTransfer,
            3 => Self::NpcFeeSeizure,
            _ => Self::RaidWipeLoss,
        }
    }
}

/// Returns `true` iff `op` is legally permitted on `class`.
///
/// `SoulboundStarterCard` and `PermanentLearnedDesign` are unconditionally
/// immutable and return `false` for every operation.
#[must_use]
pub const fn is_asset_operation_permitted(
    class: AssetProtectionClass,
    op: SettlementOperation,
) -> bool {
    match class {
        AssetProtectionClass::SoulboundStarterCard
        | AssetProtectionClass::PermanentLearnedDesign => false,
        AssetProtectionClass::RaidPendingLoot => true,
        AssetProtectionClass::BankedStashLoot | AssetProtectionClass::EarnedTradableCard => {
            matches!(
                op,
                SettlementOperation::AnteWager | SettlementOperation::PlayerTransfer
            )
        }
    }
}

/// Per-seat signed consent record for Ante negotiation consensus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WagerConsentRecord {
    /// Unique pod seat index.
    pub seat_id: u8,
    /// Explicit opt-in consent flag (`false` fails closed).
    pub opted_in: bool,
    /// Canonical hash of agreed wager terms (must be non-zero and match expected).
    pub agreed_terms_hash: u64,
    /// Seat signature tag (must be non-zero and match expected).
    pub signature_tag: u64,
}

/// Verified NPC broker fee split guaranteeing `payout + fee == gross_pool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NpcEscrowSplit {
    /// Total wagered pool before fee deduction.
    pub gross_pool: u64,
    /// Broker fee retained by the NPC escrow agent.
    pub broker_fee: u64,
    /// Net payout transferred to the winner(s).
    pub winner_payout: u64,
}

/// Failure modes raised by escrow, protection, or ledger conservation guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum EscrowGuardError {
    #[error("ante wagering is disabled for this session")]
    AnteDisabled,
    #[error("invalid wagering seat count: {actual} (expected {expected}, minimum 2)")]
    InvalidSeatCount { actual: usize, expected: usize },
    #[error("duplicate seat id {seat_id} in wager consent list")]
    DuplicateSeat { seat_id: u8 },
    #[error("seat {seat_id} did not opt in to ante wager")]
    NonUnanimousConsent { seat_id: u8 },
    #[error("seat {seat_id} terms hash mismatch or zero")]
    TermsHashMismatch { seat_id: u8 },
    #[error("seat {seat_id} missing or mismatched wager signature")]
    InvalidOrMissingSignature { seat_id: u8 },
    #[error("NPC broker fee {fee_bps} bps exceeds maximum {MAX_NPC_BROKER_FEE_BPS} bps")]
    BrokerFeeTooHigh { fee_bps: u16 },
    #[error("protected asset {class:?} cannot undergo {op:?}")]
    ProtectedAssetViolation {
        class: AssetProtectionClass,
        op: SettlementOperation,
    },
    #[error("starter deck floor violated: before={before}, after={after}")]
    StarterFloorViolated { before: u16, after: u16 },
    #[error("permanent learned design lost: before={before:#x}, after={after:#x}")]
    LearnedDesignLost { before: u64, after: u64 },
    #[error("raid ledger arithmetic overflow")]
    ArithmeticOverflow,
    #[error("insufficient pending loot: requested={requested}, available={available}")]
    InsufficientPending { requested: u64, available: u64 },
    #[error(
        "raid ledger conservation violation: banked+pending+forfeited={lhs} != initial+gathered={rhs}"
    )]
    LedgerConservationViolation { lhs: u128, rhs: u128 },
}

/// Session-level Ante policy toggle for typed escrow lock checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AntePolicyToggle {
    /// Ante wagering disabled (default safe state).
    Disabled,
    /// Ante wagering enabled subject to unanimous consent and signature checks.
    Enabled,
}

/// Pure scalar gate checking whether a single seat satisfies all lock requirements.
#[must_use]
pub const fn can_lock_escrow_seat_pure(
    ante_mode: AntePolicyToggle,
    opted_in: bool,
    terms_match: bool,
    sig_valid: bool,
) -> bool {
    matches!(ante_mode, AntePolicyToggle::Enabled) && opted_in && terms_match && sig_valid
}

/// Validates unanimous consent, terms-hash parity, unique seat IDs, and
/// non-zero matching signatures across all wagering seats.
///
/// # Errors
///
/// Returns [`EscrowGuardError`] if ante is disabled, seat count is invalid,
/// any seat is duplicated, any seat declines, terms mismatch, or a signature is
/// missing/invalid.
pub fn validate_ante_negotiation_consensus(
    ante_enabled: bool,
    expected_terms_hash: u64,
    seats: &[WagerConsentRecord],
    expected_signatures: &[u64],
) -> Result<(), EscrowGuardError> {
    if !ante_enabled {
        return Err(EscrowGuardError::AnteDisabled);
    }
    if seats.len() < 2 || seats.len() != expected_signatures.len() {
        return Err(EscrowGuardError::InvalidSeatCount {
            actual: seats.len(),
            expected: expected_signatures.len(),
        });
    }
    let mut seen = BTreeSet::new();
    for (record, &expected_sig) in seats.iter().zip(expected_signatures.iter()) {
        if !seen.insert(record.seat_id) {
            return Err(EscrowGuardError::DuplicateSeat {
                seat_id: record.seat_id,
            });
        }
        if !record.opted_in {
            return Err(EscrowGuardError::NonUnanimousConsent {
                seat_id: record.seat_id,
            });
        }
        if expected_terms_hash == 0 || record.agreed_terms_hash != expected_terms_hash {
            return Err(EscrowGuardError::TermsHashMismatch {
                seat_id: record.seat_id,
            });
        }
        if expected_sig == 0 || record.signature_tag != expected_sig {
            return Err(EscrowGuardError::InvalidOrMissingSignature {
                seat_id: record.seat_id,
            });
        }
    }
    Ok(())
}

/// Computes an exact integer NPC escrow fee split preserving
/// `winner_payout + broker_fee == gross_pool`.
///
/// # Errors
///
/// Returns [`EscrowGuardError::BrokerFeeTooHigh`] if `fee_bps > MAX_NPC_BROKER_FEE_BPS`.
pub fn compute_npc_escrow_split(
    gross_pool: u64,
    fee_bps: u16,
) -> Result<NpcEscrowSplit, EscrowGuardError> {
    if fee_bps > MAX_NPC_BROKER_FEE_BPS {
        return Err(EscrowGuardError::BrokerFeeTooHigh { fee_bps });
    }
    let fee_u128 = (u128::from(gross_pool) * u128::from(fee_bps)) / u128::from(ESCROW_BPS_DENOM);
    let broker_fee = u64::try_from(fee_u128).unwrap_or(gross_pool);
    let winner_payout = gross_pool.saturating_sub(broker_fee);
    Ok(NpcEscrowSplit {
        gross_pool,
        broker_fee,
        winner_payout,
    })
}

/// Rejects any proposed operation targeting protected starter cards or
/// permanent learned designs (and extraction losses against banked stash/earned cards).
///
/// # Errors
///
/// Returns [`EscrowGuardError::ProtectedAssetViolation`] on the first forbidden asset.
pub fn assert_operation_allowed_on_assets(
    assets: &[AssetProtectionClass],
    op: SettlementOperation,
) -> Result<(), EscrowGuardError> {
    for &class in assets {
        if !is_asset_operation_permitted(class, op) {
            return Err(EscrowGuardError::ProtectedAssetViolation { class, op });
        }
    }
    Ok(())
}

/// Verifies that starter-deck count stays `>= 1` and non-decreasing, and that
/// zero permanent learned-design bits were cleared.
///
/// # Errors
///
/// Returns [`EscrowGuardError::StarterFloorViolated`] or
/// [`EscrowGuardError::LearnedDesignLost`] when permanence is breached.
pub const fn assert_starter_and_design_permanence(
    before_starter_count: u16,
    after_starter_count: u16,
    before_designs_mask: u64,
    after_designs_mask: u64,
) -> Result<(), EscrowGuardError> {
    if after_starter_count == 0 || after_starter_count < before_starter_count {
        return Err(EscrowGuardError::StarterFloorViolated {
            before: before_starter_count,
            after: after_starter_count,
        });
    }
    if (after_designs_mask & before_designs_mask) != before_designs_mask {
        return Err(EscrowGuardError::LearnedDesignLost {
            before: before_designs_mask,
            after: after_designs_mask,
        });
    }
    Ok(())
}

/// Exact integer material extraction raid ledger enforcing
/// `banked + pending + forfeited == initial + gathered`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RaidMaterialLedger {
    /// Material already banked at raid start.
    pub initial: u64,
    /// Total material gathered during the raid.
    pub gathered: u64,
    /// Material safely banked in stash.
    pub banked: u64,
    /// Material currently carried unsecured in the raid satchel.
    pub pending: u64,
    /// Material lost/forfeited during extraction failure or betrayal.
    pub forfeited: u64,
}

impl RaidMaterialLedger {
    /// Initializes a balanced ledger where all `initial` material starts banked.
    #[must_use]
    pub const fn new(initial: u64) -> Self {
        Self {
            initial,
            gathered: 0,
            banked: initial,
            pending: 0,
            forfeited: 0,
        }
    }

    /// Returns `(banked + pending + forfeited, initial + gathered)` in `u128`.
    #[must_use]
    pub const fn conservation_totals(&self) -> (u128, u128) {
        let lhs = (self.banked as u128) + (self.pending as u128) + (self.forfeited as u128);
        let rhs = (self.initial as u128) + (self.gathered as u128);
        (lhs, rhs)
    }

    /// Returns `true` iff total output buckets strictly equal total inflows.
    #[must_use]
    pub const fn is_conserved(&self) -> bool {
        let (lhs, rhs) = self.conservation_totals();
        lhs == rhs
    }

    /// Checks conservation and returns an explicit error on any mismatch.
    ///
    /// # Errors
    ///
    /// Returns [`EscrowGuardError::LedgerConservationViolation`] if unbalanced.
    pub const fn validate_conservation(&self) -> Result<(), EscrowGuardError> {
        let (lhs, rhs) = self.conservation_totals();
        if lhs == rhs {
            Ok(())
        } else {
            Err(EscrowGuardError::LedgerConservationViolation { lhs, rhs })
        }
    }

    /// Records newly gathered raid material into `gathered` and `pending`.
    ///
    /// # Errors
    ///
    /// Returns [`EscrowGuardError::ArithmeticOverflow`] if either counter overflows `u64`.
    pub const fn record_gather(&mut self, amount: u64) -> Result<(), EscrowGuardError> {
        let Some(new_gathered) = self.gathered.checked_add(amount) else {
            return Err(EscrowGuardError::ArithmeticOverflow);
        };
        let Some(new_pending) = self.pending.checked_add(amount) else {
            return Err(EscrowGuardError::ArithmeticOverflow);
        };
        self.gathered = new_gathered;
        self.pending = new_pending;
        Ok(())
    }

    /// Moves `amount` from `pending` into `banked` upon successful extraction.
    ///
    /// # Errors
    ///
    /// Returns [`EscrowGuardError::InsufficientPending`] or
    /// [`EscrowGuardError::ArithmeticOverflow`].
    pub const fn bank_pending(&mut self, amount: u64) -> Result<(), EscrowGuardError> {
        if amount > self.pending {
            return Err(EscrowGuardError::InsufficientPending {
                requested: amount,
                available: self.pending,
            });
        }
        let Some(new_banked) = self.banked.checked_add(amount) else {
            return Err(EscrowGuardError::ArithmeticOverflow);
        };
        self.pending -= amount;
        self.banked = new_banked;
        Ok(())
    }

    /// Moves `amount` from `pending` into `forfeited` upon wipe or betrayal.
    ///
    /// # Errors
    ///
    /// Returns [`EscrowGuardError::InsufficientPending`] or
    /// [`EscrowGuardError::ArithmeticOverflow`].
    pub const fn forfeit_pending(&mut self, amount: u64) -> Result<(), EscrowGuardError> {
        if amount > self.pending {
            return Err(EscrowGuardError::InsufficientPending {
                requested: amount,
                available: self.pending,
            });
        }
        let Some(new_forfeited) = self.forfeited.checked_add(amount) else {
            return Err(EscrowGuardError::ArithmeticOverflow);
        };
        self.pending -= amount;
        self.forfeited = new_forfeited;
        Ok(())
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_protected_assets_never_transferable_or_wagerable() {
        let op_tag: u8 = kani::any();
        let op = SettlementOperation::from_tag(op_tag);
        assert!(!is_asset_operation_permitted(
            AssetProtectionClass::SoulboundStarterCard,
            op
        ));
        assert!(!is_asset_operation_permitted(
            AssetProtectionClass::PermanentLearnedDesign,
            op
        ));

        let ante_enabled: bool = kani::any();
        let ante_mode = if ante_enabled {
            AntePolicyToggle::Enabled
        } else {
            AntePolicyToggle::Disabled
        };
        let opted_in: bool = kani::any();
        let terms_match: bool = kani::any();
        let sig_valid: bool = kani::any();
        let ok = can_lock_escrow_seat_pure(ante_mode, opted_in, terms_match, sig_valid);
        assert_eq!(ok, ante_enabled && opted_in && terms_match && sig_valid);
    }

    #[kani::proof]
    fn kani_raid_ledger_transitions_preserve_conservation() {
        let initial: u64 = kani::any();
        let gather: u64 = kani::any();
        let bank: u64 = kani::any();
        let forfeit: u64 = kani::any();

        let mut ledger = RaidMaterialLedger::new(initial);
        assert!(ledger.is_conserved());

        let _ = ledger.record_gather(gather);
        assert!(ledger.is_conserved());

        let _ = ledger.bank_pending(bank);
        assert!(ledger.is_conserved());

        let _ = ledger.forfeit_pending(forfeit);
        assert!(ledger.is_conserved());
    }
}

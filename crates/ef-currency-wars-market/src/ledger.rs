//! Strictly conserved integer gold ledger, deterministic RNG, and FNV-1a digest helpers.
//!
//! Zero floating-point arithmetic is used anywhere in this module. Every mutating
//! transaction atomically validates balances, appends an audit entry, and asserts:
//!
//! `sum(wallets) + bank + burned + escrow == total_minted`

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::MarketError;

/// FNV-1a 64-bit offset basis constant for deterministic state digests.
pub const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64-bit prime multiplier constant.
pub const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;

/// Strongly typed seat identifier within a Currency Wars market pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SeatId(pub u8);

impl fmt::Display for SeatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "S{}", self.0)
    }
}

/// Deterministic SplitMix64 pseudorandom number generator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketRng {
    state: u64,
}

impl MarketRng {
    /// Creates a new generator initialized with `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Advances the generator and returns the next 64-bit output.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Returns a deterministic index in `0..upper` (or `0` when `upper <= 1`).
    pub fn gen_range(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        (self.next_u64() % (upper as u64)) as usize
    }
}

/// Lightweight deterministic FNV-1a 64-bit hasher.
#[derive(Debug, Clone, Copy)]
pub struct Fnv1aHasher {
    state: u64,
}

impl Default for Fnv1aHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv1aHasher {
    /// Initializes the hasher with [`FNV1A_64_OFFSET_BASIS`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: FNV1A_64_OFFSET_BASIS,
        }
    }

    /// Feeds raw bytes into the digest.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state ^= u64::from(b);
            self.state = self.state.wrapping_mul(FNV1A_64_PRIME);
        }
    }

    /// Feeds a length-prefixed UTF-8 string into the digest.
    pub fn write_str(&mut self, value: &str) {
        self.write_u64(value.len() as u64);
        self.write_bytes(value.as_bytes());
    }

    /// Feeds a `u8` value into the digest.
    pub fn write_u8(&mut self, value: u8) {
        self.write_bytes(&[value]);
    }

    /// Feeds a `u32` value in little-endian order.
    pub fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Feeds a `u64` value in little-endian order.
    pub fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Returns the finalized 64-bit FNV-1a digest.
    #[must_use]
    pub const fn finish(&self) -> u64 {
        self.state
    }
}

/// Classification of every immutable transaction recorded by [`GoldLedger`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedgerTxKind {
    /// Initial minting into the bank and starting player wallets.
    GenesisMint,
    /// Payout from the market bank into a seat wallet (income, interest, sell refund).
    BankToWallet,
    /// Payment from a seat wallet into the market bank (shop buy, roll, XP).
    WalletToBank,
    /// Permanent gold sink removed from a seat wallet into the burned counter.
    WalletToBurn,
    /// Gold locked from a seat wallet into auction escrow.
    WalletToEscrow,
    /// Escrowed bid gold refunded back into the bidder's wallet.
    EscrowToWallet,
    /// Winning escrowed bid settled into the market bank.
    EscrowToBank,
    /// Winning escrowed bid portion permanently burned.
    EscrowToBurn,
    /// Direct wallet-to-wallet transfer between distinct seats.
    WalletToWallet,
}

/// Audit record emitted for every conserved ledger transaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    /// Monotonic transaction sequence number starting at `1`.
    pub seq: u64,
    /// Market round number when the transaction executed.
    pub round: u32,
    /// Movement classification.
    pub kind: LedgerTxKind,
    /// Source seat, if debited from a wallet or seat escrow.
    pub from_seat: Option<SeatId>,
    /// Destination seat, if credited to a wallet or seat escrow.
    pub to_seat: Option<SeatId>,
    /// Integer coin quantity moved.
    pub amount: u64,
    /// Human-readable audit reason.
    pub memo: String,
    /// Verified `wallets + bank + burned + escrow` immediately after this entry.
    pub accounted_total: u64,
}

/// Point-in-time conservation summary of the integer gold ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationSnapshot {
    /// Sum of gold held across all seat wallets.
    pub wallets_sum: u64,
    /// Gold held in the market bank treasury.
    pub bank: u64,
    /// Gold permanently burned.
    pub burned: u64,
    /// Sum of gold locked inside active auction escrow.
    pub escrow: u64,
    /// Total gold minted since genesis.
    pub total_minted: u64,
    /// `true` iff `wallets_sum + bank + burned + escrow == total_minted`.
    pub conserved: bool,
}

/// Strictly conserved double-entry-style integer gold ledger for a Currency Wars pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldLedger {
    wallets: BTreeMap<SeatId, u64>,
    escrow_by_seat: BTreeMap<SeatId, u64>,
    bank: u64,
    burned: u64,
    escrow: u64,
    total_minted: u64,
    next_seq: u64,
    entries: Vec<LedgerEntry>,
}

impl GoldLedger {
    /// Constructs a new ledger seeded with `initial_bank` and `initial_wallet_gold` per seat.
    pub fn new(
        seats: &[SeatId],
        initial_bank: u64,
        initial_wallet_gold: u64,
    ) -> Result<Self, MarketError> {
        if seats.is_empty() || seats.len() > 8 {
            return Err(MarketError::InvalidSeatCount { count: seats.len() });
        }

        let mut wallets = BTreeMap::new();
        let mut escrow_by_seat = BTreeMap::new();
        let mut total_minted = initial_bank;

        for &seat in seats {
            if wallets.insert(seat, initial_wallet_gold).is_some() {
                return Err(MarketError::DuplicateSeat { seat });
            }
            let _ = escrow_by_seat.insert(seat, 0);
            total_minted = total_minted
                .checked_add(initial_wallet_gold)
                .ok_or(MarketError::Overflow("genesis total_minted"))?;
        }

        let mut ledger = Self {
            wallets,
            escrow_by_seat,
            bank: initial_bank,
            burned: 0,
            escrow: 0,
            total_minted,
            next_seq: 1,
            entries: Vec::new(),
        };

        ledger.push_entry(
            0,
            LedgerTxKind::GenesisMint,
            None,
            None,
            total_minted,
            "genesis_mint",
        )?;
        Ok(ledger)
    }

    /// Returns the gold balance in `seat`'s wallet.
    pub fn wallet_balance(&self, seat: SeatId) -> Result<u64, MarketError> {
        self.wallets
            .get(&seat)
            .copied()
            .ok_or(MarketError::SeatNotFound { seat })
    }

    /// Returns the escrowed gold currently locked for `seat`.
    pub fn escrow_balance(&self, seat: SeatId) -> Result<u64, MarketError> {
        self.escrow_by_seat
            .get(&seat)
            .copied()
            .ok_or(MarketError::SeatNotFound { seat })
    }

    /// Current bank treasury balance.
    #[must_use]
    pub const fn bank_balance(&self) -> u64 {
        self.bank
    }

    /// Cumulative burned gold.
    #[must_use]
    pub const fn burned_total(&self) -> u64 {
        self.burned
    }

    /// Aggregate gold currently held in escrow across all seats.
    #[must_use]
    pub const fn escrow_total(&self) -> u64 {
        self.escrow
    }

    /// Total gold minted since ledger creation.
    #[must_use]
    pub const fn total_minted(&self) -> u64 {
        self.total_minted
    }

    /// Sum of gold across all seat wallets using checked `u128` accumulation.
    #[must_use]
    pub fn wallets_sum_u128(&self) -> u128 {
        self.wallets.values().map(|&v| u128::from(v)).sum()
    }

    /// Sum of gold across all seat escrow buckets using checked `u128` accumulation.
    #[must_use]
    pub fn escrow_sum_u128(&self) -> u128 {
        self.escrow_by_seat.values().map(|&v| u128::from(v)).sum()
    }

    /// Immutable slice over all recorded audit entries.
    #[must_use]
    pub fn entries(&self) -> &[LedgerEntry] {
        &self.entries
    }

    /// Immutable view of all seat wallet balances.
    #[must_use]
    pub const fn wallets(&self) -> &BTreeMap<SeatId, u64> {
        &self.wallets
    }

    /// Returns a point-in-time conservation snapshot.
    #[must_use]
    pub fn snapshot(&self) -> ConservationSnapshot {
        let wallets_u128 = self.wallets_sum_u128();
        let escrow_u128 = self.escrow_sum_u128();
        let accounted = wallets_u128
            + u128::from(self.bank)
            + u128::from(self.burned)
            + u128::from(self.escrow);
        let conserved =
            accounted == u128::from(self.total_minted) && escrow_u128 == u128::from(self.escrow);

        ConservationSnapshot {
            wallets_sum: u64::try_from(wallets_u128).unwrap_or(u64::MAX),
            bank: self.bank,
            burned: self.burned,
            escrow: self.escrow,
            total_minted: self.total_minted,
            conserved,
        }
    }

    /// Asserts strict integer conservation (`wallets + bank + burned + escrow == total_minted`).
    pub fn assert_conserved(&self) -> Result<(), MarketError> {
        let seat_escrow_sum = self.escrow_sum_u128();
        if seat_escrow_sum != u128::from(self.escrow) {
            return Err(MarketError::EscrowMismatch {
                seat_sum: seat_escrow_sum,
                tracked: u128::from(self.escrow),
            });
        }

        let accounted = self.wallets_sum_u128()
            + u128::from(self.bank)
            + u128::from(self.burned)
            + u128::from(self.escrow);
        let total = u128::from(self.total_minted);

        if accounted != total {
            return Err(MarketError::LedgerInvariantViolation {
                accounted,
                total_minted: total,
            });
        }
        Ok(())
    }

    /// Credits gold from the market bank to a seat wallet.
    pub fn pay_bank_to_wallet(
        &mut self,
        round: u32,
        seat: SeatId,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        if amount == 0 {
            return Err(MarketError::ZeroAmount);
        }
        let available = self.wallet_balance(seat)?;
        if self.bank < amount {
            return Err(MarketError::BankInsufficient {
                required: amount,
                available: self.bank,
            });
        }
        let new_wallet = available
            .checked_add(amount)
            .ok_or(MarketError::Overflow("wallet credit"))?;
        self.bank -= amount;
        let _ = self.wallets.insert(seat, new_wallet);
        self.push_entry(
            round,
            LedgerTxKind::BankToWallet,
            None,
            Some(seat),
            amount,
            memo,
        )
    }

    /// Debits gold from a seat wallet into the market bank.
    pub fn pay_wallet_to_bank(
        &mut self,
        round: u32,
        seat: SeatId,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        if amount == 0 {
            return Err(MarketError::ZeroAmount);
        }
        let available = self.wallet_balance(seat)?;
        if available < amount {
            return Err(MarketError::InsufficientGold {
                seat,
                required: amount,
                available,
            });
        }
        let new_bank = self
            .bank
            .checked_add(amount)
            .ok_or(MarketError::Overflow("bank credit"))?;
        let _ = self.wallets.insert(seat, available - amount);
        self.bank = new_bank;
        self.push_entry(
            round,
            LedgerTxKind::WalletToBank,
            Some(seat),
            None,
            amount,
            memo,
        )
    }

    /// Debits gold from a seat wallet into the permanent burned counter.
    pub fn pay_wallet_to_burn(
        &mut self,
        round: u32,
        seat: SeatId,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        if amount == 0 {
            return Err(MarketError::ZeroAmount);
        }
        let available = self.wallet_balance(seat)?;
        if available < amount {
            return Err(MarketError::InsufficientGold {
                seat,
                required: amount,
                available,
            });
        }
        let new_burned = self
            .burned
            .checked_add(amount)
            .ok_or(MarketError::Overflow("burn credit"))?;
        let _ = self.wallets.insert(seat, available - amount);
        self.burned = new_burned;
        self.push_entry(
            round,
            LedgerTxKind::WalletToBurn,
            Some(seat),
            None,
            amount,
            memo,
        )
    }

    /// Transfers gold directly between two distinct seat wallets.
    pub fn transfer_wallet(
        &mut self,
        round: u32,
        from: SeatId,
        to: SeatId,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        if amount == 0 {
            return Err(MarketError::ZeroAmount);
        }
        if from == to {
            return Err(MarketError::SelfTransfer { seat: from });
        }
        let sender_bal = self.wallet_balance(from)?;
        let recv_bal = self.wallet_balance(to)?;
        if sender_bal < amount {
            return Err(MarketError::InsufficientGold {
                seat: from,
                required: amount,
                available: sender_bal,
            });
        }
        let new_recv = recv_bal
            .checked_add(amount)
            .ok_or(MarketError::Overflow("wallet transfer credit"))?;
        let _ = self.wallets.insert(from, sender_bal - amount);
        let _ = self.wallets.insert(to, new_recv);
        self.push_entry(
            round,
            LedgerTxKind::WalletToWallet,
            Some(from),
            Some(to),
            amount,
            memo,
        )
    }

    /// Locks gold from a seat wallet into per-seat auction escrow.
    pub fn lock_escrow(
        &mut self,
        round: u32,
        seat: SeatId,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        if amount == 0 {
            return Err(MarketError::ZeroAmount);
        }
        let available = self.wallet_balance(seat)?;
        if available < amount {
            return Err(MarketError::InsufficientGold {
                seat,
                required: amount,
                available,
            });
        }
        let seat_escrow = self.escrow_balance(seat)?;
        let new_seat_escrow = seat_escrow
            .checked_add(amount)
            .ok_or(MarketError::Overflow("seat escrow lock"))?;
        let new_total_escrow = self
            .escrow
            .checked_add(amount)
            .ok_or(MarketError::Overflow("total escrow lock"))?;

        let _ = self.wallets.insert(seat, available - amount);
        let _ = self.escrow_by_seat.insert(seat, new_seat_escrow);
        self.escrow = new_total_escrow;
        self.push_entry(
            round,
            LedgerTxKind::WalletToEscrow,
            Some(seat),
            Some(seat),
            amount,
            memo,
        )
    }

    /// Refunds escrowed gold back into the owning seat's wallet.
    pub fn refund_escrow(
        &mut self,
        round: u32,
        seat: SeatId,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        if amount == 0 {
            return Err(MarketError::ZeroAmount);
        }
        let seat_escrow = self.escrow_balance(seat)?;
        if seat_escrow < amount || self.escrow < amount {
            return Err(MarketError::EscrowInsufficient {
                seat,
                required: amount,
                available: seat_escrow.min(self.escrow),
            });
        }
        let wallet_bal = self.wallet_balance(seat)?;
        let new_wallet = wallet_bal
            .checked_add(amount)
            .ok_or(MarketError::Overflow("escrow refund credit"))?;

        let _ = self.escrow_by_seat.insert(seat, seat_escrow - amount);
        self.escrow -= amount;
        let _ = self.wallets.insert(seat, new_wallet);
        self.push_entry(
            round,
            LedgerTxKind::EscrowToWallet,
            Some(seat),
            Some(seat),
            amount,
            memo,
        )
    }

    /// Settles escrowed gold from `seat` into the market bank.
    pub fn settle_escrow_to_bank(
        &mut self,
        round: u32,
        seat: SeatId,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        if amount == 0 {
            return Err(MarketError::ZeroAmount);
        }
        let seat_escrow = self.escrow_balance(seat)?;
        if seat_escrow < amount || self.escrow < amount {
            return Err(MarketError::EscrowInsufficient {
                seat,
                required: amount,
                available: seat_escrow.min(self.escrow),
            });
        }
        let new_bank = self
            .bank
            .checked_add(amount)
            .ok_or(MarketError::Overflow("escrow settle bank credit"))?;

        let _ = self.escrow_by_seat.insert(seat, seat_escrow - amount);
        self.escrow -= amount;
        self.bank = new_bank;
        self.push_entry(
            round,
            LedgerTxKind::EscrowToBank,
            Some(seat),
            None,
            amount,
            memo,
        )
    }

    /// Settles escrowed gold from `seat` into the permanent burned counter.
    pub fn settle_escrow_to_burn(
        &mut self,
        round: u32,
        seat: SeatId,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        if amount == 0 {
            return Err(MarketError::ZeroAmount);
        }
        let seat_escrow = self.escrow_balance(seat)?;
        if seat_escrow < amount || self.escrow < amount {
            return Err(MarketError::EscrowInsufficient {
                seat,
                required: amount,
                available: seat_escrow.min(self.escrow),
            });
        }
        let new_burned = self
            .burned
            .checked_add(amount)
            .ok_or(MarketError::Overflow("escrow settle burn credit"))?;

        let _ = self.escrow_by_seat.insert(seat, seat_escrow - amount);
        self.escrow -= amount;
        self.burned = new_burned;
        self.push_entry(
            round,
            LedgerTxKind::EscrowToBurn,
            Some(seat),
            None,
            amount,
            memo,
        )
    }

    /// Writes this ledger's exact accounting state into an FNV-1a hasher.
    pub fn hash_into(&self, hasher: &mut Fnv1aHasher) {
        hasher.write_u64(self.bank);
        hasher.write_u64(self.burned);
        hasher.write_u64(self.escrow);
        hasher.write_u64(self.total_minted);
        hasher.write_u64(self.entries.len() as u64);
        for (seat, &bal) in &self.wallets {
            hasher.write_u8(seat.0);
            hasher.write_u64(bal);
        }
        for (seat, &esc) in &self.escrow_by_seat {
            hasher.write_u8(seat.0);
            hasher.write_u64(esc);
        }
    }

    /// Verifies that every historical ledger entry recorded a matching total and
    /// checks the live invariant.
    pub fn verify_all_entries(&self) -> Result<(), MarketError> {
        for entry in &self.entries {
            if entry.accounted_total != self.total_minted {
                return Err(MarketError::LedgerInvariantViolation {
                    accounted: u128::from(entry.accounted_total),
                    total_minted: u128::from(self.total_minted),
                });
            }
        }
        self.assert_conserved()
    }

    fn push_entry(
        &mut self,
        round: u32,
        kind: LedgerTxKind,
        from_seat: Option<SeatId>,
        to_seat: Option<SeatId>,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        self.assert_conserved()?;
        let accounted_total = self.total_minted;
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.entries.push(LedgerEntry {
            seq,
            round,
            kind,
            from_seat,
            to_seat,
            amount,
            memo: memo.to_owned(),
            accounted_total,
        });
        Ok(())
    }
}

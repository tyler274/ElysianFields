//! Async Loom 0.7 concurrency primitives for G50 Formal Proof Ratchet VI:
//! 1. [`SubgameGenBarrier`] - CR 727 subgame suspend/unwind atomic generation barrier.
//! 2. [`CurrencyWarsEscrowAuction`] - 4-player escrow auction preventing double-spends.
//! 3. [`HeelTurnViewPublisher`] - Trashy Raccoon Heel-Turn redaction view publication
//!    guaranteeing no torn traitor flag or pre-reveal identity leak.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sync::{Arc, Mutex, TaskWaker, lock_unpoisoned};

/// Number of seated players in the Currency Wars escrow auction model.
pub const ESCROW_AUCTION_SEATS: usize = 4;

/* ============================================================================
 * 1. Subgame Suspend/Unwind Atomic Generation Barrier
 * ============================================================================ */

/// Errors emitted by [`SubgameGenBarrier`].
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubgameBarrierError {
    #[error("subgame nesting depth limit {max_depth} reached")]
    DepthLimitReached { max_depth: usize },
}

/// Snapshot of the active subgame stack generation barrier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameBarrierSnapshot {
    pub depth: usize,
    pub generation: u64,
    pub active_frames: usize,
}

#[derive(Debug)]
struct SubgameBarrierState {
    max_depth: usize,
    depth: usize,
    generation: u64,
    next_frame_id: u64,
    unwound_generation: u64,
}

#[derive(Debug)]
struct SubgameBarrierInner {
    state: Mutex<SubgameBarrierState>,
    waker: TaskWaker,
}

/// Thread-safe generation barrier coordinating CR 727 subgame enter and unwind phases.
#[derive(Debug, Clone)]
pub struct SubgameGenBarrier {
    inner: Arc<SubgameBarrierInner>,
}

impl SubgameGenBarrier {
    /// Creates a barrier permitting up to `max_depth` nested subgames.
    pub fn new(max_depth: usize) -> Self {
        Self {
            inner: Arc::new(SubgameBarrierInner {
                state: Mutex::new(SubgameBarrierState {
                    max_depth,
                    depth: 0,
                    generation: 0,
                    next_frame_id: 1,
                    unwound_generation: 0,
                }),
                waker: TaskWaker::new(),
            }),
        }
    }

    /// Suspends the current layer and enters a nested subgame, returning a RAII guard
    /// that guarantees unwind on drop or explicit [`SubgameFrameGuard::unwind`].
    pub fn begin_subgame(&self) -> Result<SubgameFrameGuard, SubgameBarrierError> {
        let mut state = lock_unpoisoned(&self.inner.state);
        if state.depth >= state.max_depth {
            return Err(SubgameBarrierError::DepthLimitReached {
                max_depth: state.max_depth,
            });
        }
        state.depth = state.depth.saturating_add(1);
        state.generation = state.generation.saturating_add(1);
        let frame_gen = state.generation;
        let frame_id = state.next_frame_id;
        state.next_frame_id = state.next_frame_id.saturating_add(1);
        Ok(SubgameFrameGuard {
            barrier: self.clone(),
            frame_id,
            generation: frame_gen,
            unwound: false,
        })
    }

    /// Returns a point-in-time barrier snapshot.
    pub fn snapshot(&self) -> SubgameBarrierSnapshot {
        let state = lock_unpoisoned(&self.inner.state);
        SubgameBarrierSnapshot {
            depth: state.depth,
            generation: state.generation,
            active_frames: state.depth,
        }
    }

    /// Waits asynchronously until at least `target_unwinds` subgame frames have unwound
    /// and the stack depth has returned to `0`.
    pub fn wait_unwound_to_root(&self, min_generation: u64) -> WaitSubgameUnwindFuture {
        WaitSubgameUnwindFuture {
            barrier: self.clone(),
            min_generation,
        }
    }

    fn complete_unwind(&self) {
        {
            let mut state = lock_unpoisoned(&self.inner.state);
            state.depth = state.depth.saturating_sub(1);
            state.generation = state.generation.saturating_add(1);
            state.unwound_generation = state.generation;
        }
        self.inner.waker.wake();
    }
}

/// RAII token representing one active nested subgame layer.
#[derive(Debug)]
pub struct SubgameFrameGuard {
    barrier: SubgameGenBarrier,
    frame_id: u64,
    generation: u64,
    unwound: bool,
}

impl SubgameFrameGuard {
    /// Returns the monotonic identifier of this frame.
    #[must_use]
    pub const fn frame_id(&self) -> u64 {
        self.frame_id
    }

    /// Returns the generation observed when entering this frame.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Explicitly unwinds this frame, waking any root barrier waiter.
    pub fn unwind(mut self) -> SubgameBarrierSnapshot {
        self.unwound = true;
        self.barrier.complete_unwind();
        self.barrier.snapshot()
    }
}

impl Drop for SubgameFrameGuard {
    fn drop(&mut self) {
        if !self.unwound {
            self.unwound = true;
            self.barrier.complete_unwind();
        }
    }
}

/// Future resolved when the subgame barrier has unwound to root past `min_generation`.
#[derive(Debug)]
pub struct WaitSubgameUnwindFuture {
    barrier: SubgameGenBarrier,
    min_generation: u64,
}

impl Future for WaitSubgameUnwindFuture {
    type Output = SubgameBarrierSnapshot;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let snap = self.barrier.snapshot();
        if snap.depth == 0 && snap.generation >= self.min_generation {
            return Poll::Ready(snap);
        }
        self.barrier.inner.waker.register(cx.waker());
        let recheck = self.barrier.snapshot();
        if recheck.depth == 0 && recheck.generation >= self.min_generation {
            Poll::Ready(recheck)
        } else {
            Poll::Pending
        }
    }
}

/* ============================================================================
 * 2. 4-Player Currency Wars Escrow Auction (Double-Spend Prevention)
 * ============================================================================ */

/// Errors emitted by [`CurrencyWarsEscrowAuction`].
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EscrowAuctionError {
    #[error("seat index {seat} out of bounds")]
    InvalidSeat { seat: usize },
    #[error("auction is already settled")]
    AlreadySettled,
    #[error("bid {amount} does not exceed current high bid {current_high}")]
    BidTooLow { amount: u32, current_high: u32 },
    #[error("seat {seat} has insufficient funds ({available} < {required})")]
    InsufficientFunds {
        seat: usize,
        available: u32,
        required: u32,
    },
}

/// Immutable settlement summary emitted by [`CurrencyWarsEscrowAuction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscrowAuctionSnapshot {
    pub wallets: [u32; ESCROW_AUCTION_SEATS],
    pub escrowed: [u32; ESCROW_AUCTION_SEATS],
    pub bank: u32,
    pub highest_bid: u32,
    pub highest_bidder: Option<usize>,
    pub settled: bool,
}

impl EscrowAuctionSnapshot {
    /// Returns total gold across all wallets, active escrows, and the settled bank.
    #[must_use]
    pub fn total_gold(&self) -> u64 {
        let mut total = u64::from(self.bank);
        let mut i = 0;
        while i < ESCROW_AUCTION_SEATS {
            total = total
                .saturating_add(u64::from(self.wallets[i]))
                .saturating_add(u64::from(self.escrowed[i]));
            i += 1;
        }
        total
    }
}

#[derive(Debug)]
struct EscrowAuctionInner {
    state: Mutex<EscrowAuctionSnapshot>,
    waker: TaskWaker,
}

/// Thread-safe 4-player escrow auction preventing double-spend and conserving total gold.
#[derive(Debug, Clone)]
pub struct CurrencyWarsEscrowAuction {
    inner: Arc<EscrowAuctionInner>,
}

impl CurrencyWarsEscrowAuction {
    /// Creates an open escrow auction with initial per-seat wallet balances.
    pub fn new(initial_wallets: [u32; ESCROW_AUCTION_SEATS]) -> Self {
        Self {
            inner: Arc::new(EscrowAuctionInner {
                state: Mutex::new(EscrowAuctionSnapshot {
                    wallets: initial_wallets,
                    escrowed: [0; ESCROW_AUCTION_SEATS],
                    bank: 0,
                    highest_bid: 0,
                    highest_bidder: None,
                    settled: false,
                }),
                waker: TaskWaker::new(),
            }),
        }
    }

    /// Places a strictly higher bid for `seat`, atomically refunding any prior leader.
    pub fn place_bid(
        &self,
        seat: usize,
        amount: u32,
    ) -> Result<EscrowAuctionSnapshot, EscrowAuctionError> {
        if seat >= ESCROW_AUCTION_SEATS {
            return Err(EscrowAuctionError::InvalidSeat { seat });
        }
        let mut state = lock_unpoisoned(&self.inner.state);
        if state.settled {
            return Err(EscrowAuctionError::AlreadySettled);
        }
        if amount <= state.highest_bid {
            return Err(EscrowAuctionError::BidTooLow {
                amount,
                current_high: state.highest_bid,
            });
        }
        let available_u64 =
            u64::from(state.wallets[seat]).saturating_add(u64::from(state.escrowed[seat]));
        let amount_u64 = u64::from(amount);
        if available_u64 < amount_u64 {
            return Err(EscrowAuctionError::InsufficientFunds {
                seat,
                available: u32::try_from(available_u64).unwrap_or(u32::MAX),
                required: amount,
            });
        }
        let Ok(next_self_wallet) = u32::try_from(available_u64 - amount_u64) else {
            return Err(EscrowAuctionError::InsufficientFunds {
                seat,
                available: u32::try_from(available_u64).unwrap_or(u32::MAX),
                required: amount,
            });
        };

        // Refund prior leader before reserving the new winner's funds.
        if let Some(prev_seat) = state.highest_bidder {
            let refund = state.escrowed[prev_seat];
            state.escrowed[prev_seat] = 0;
            if prev_seat != seat {
                state.wallets[prev_seat] = state.wallets[prev_seat].saturating_add(refund);
            }
        }
        state.wallets[seat] = next_self_wallet;
        state.escrowed[seat] = amount;
        state.highest_bid = amount;
        state.highest_bidder = Some(seat);
        Ok(*state)
    }

    /// Closes the auction and moves the winning escrow into `bank`.
    pub fn settle(&self) -> EscrowAuctionSnapshot {
        let snap = {
            let mut state = lock_unpoisoned(&self.inner.state);
            if !state.settled {
                if let Some(winner) = state.highest_bidder {
                    let amount = state.escrowed[winner];
                    state.escrowed[winner] = 0;
                    state.bank = state.bank.saturating_add(amount);
                }
                state.settled = true;
            }
            *state
        };
        self.inner.waker.wake();
        snap
    }

    /// Returns a point-in-time auction snapshot.
    pub fn snapshot(&self) -> EscrowAuctionSnapshot {
        *lock_unpoisoned(&self.inner.state)
    }

    /// Waits asynchronously until the auction reaches its settled state.
    pub fn wait_settled(&self) -> WaitAuctionSettledFuture {
        WaitAuctionSettledFuture {
            auction: self.clone(),
        }
    }
}

/// Future resolved once the escrow auction settles.
#[derive(Debug)]
pub struct WaitAuctionSettledFuture {
    auction: CurrencyWarsEscrowAuction,
}

impl Future for WaitAuctionSettledFuture {
    type Output = EscrowAuctionSnapshot;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let snap = self.auction.snapshot();
        if snap.settled {
            return Poll::Ready(snap);
        }
        self.auction.inner.waker.register(cx.waker());
        let recheck = self.auction.snapshot();
        if recheck.settled {
            Poll::Ready(recheck)
        } else {
            Poll::Pending
        }
    }
}

/* ============================================================================
 * 3. Trashy Raccoon Heel-Turn Redaction View Publication
 * ============================================================================ */

/// Computes a deterministic integrity checksum for a [`HeelTurnViewSnapshot`].
#[must_use]
pub const fn compute_heel_turn_checksum(
    generation: u64,
    triggered: bool,
    revealed_betrayer: Option<u8>,
    vault: u32,
) -> u64 {
    let tag = match revealed_betrayer {
        Some(seat) => 0x100_u64 | (seat as u64),
        None => 0xFF_u64,
    };
    let mut h = 0x517C_C1B7_2722_0A95_u64;
    h ^= generation.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h = h.rotate_left(19)
        ^ (if triggered { 1_u64 } else { 0_u64 }).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = h.rotate_left(17) ^ tag.wrapping_mul(0x94D0_49BB_1331_11EB);
    h.rotate_left(23) ^ (vault as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
}

/// Publicly observable, checksummed Trashy Raccoon Heel-Turn view snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeelTurnViewSnapshot {
    pub generation: u64,
    pub triggered: bool,
    pub revealed_betrayer: Option<u8>,
    pub vault: u32,
    pub checksum: u64,
}

impl HeelTurnViewSnapshot {
    /// Verifies both the checksum and that `triggered` agrees with `revealed_betrayer.is_some()`.
    #[must_use]
    pub const fn is_intact(&self) -> bool {
        let flag_consistent = self.triggered == self.revealed_betrayer.is_some();
        let sum_ok = self.checksum
            == compute_heel_turn_checksum(
                self.generation,
                self.triggered,
                self.revealed_betrayer,
                self.vault,
            );
        flag_consistent && sum_ok
    }
}

#[derive(Debug)]
struct HeelTurnState {
    secret_betrayer: u8,
    public_view: HeelTurnViewSnapshot,
}

#[derive(Debug)]
struct HeelTurnInner {
    state: Mutex<HeelTurnState>,
    waker: TaskWaker,
}

/// Atomic publisher for Trashy Raccoon Heel-Turn redaction views.
#[derive(Debug, Clone)]
pub struct HeelTurnViewPublisher {
    inner: Arc<HeelTurnInner>,
}

impl HeelTurnViewPublisher {
    /// Creates an unrevealed Heel-Turn publisher hiding `secret_betrayer` until reveal.
    pub fn new(initial_vault: u32, secret_betrayer: u8) -> Self {
        let checksum = compute_heel_turn_checksum(1, false, None, initial_vault);
        Self {
            inner: Arc::new(HeelTurnInner {
                state: Mutex::new(HeelTurnState {
                    secret_betrayer,
                    public_view: HeelTurnViewSnapshot {
                        generation: 1,
                        triggered: false,
                        revealed_betrayer: None,
                        vault: initial_vault,
                        checksum,
                    },
                }),
                waker: TaskWaker::new(),
            }),
        }
    }

    /// Reads the current atomic public view without ever exposing `secret_betrayer` early.
    pub fn current_view(&self) -> HeelTurnViewSnapshot {
        lock_unpoisoned(&self.inner.state).public_view
    }

    /// Atomically publishes the Heel-Turn reveal, updating `triggered`, `revealed_betrayer`,
    /// `vault`, `generation`, and `checksum` together.
    pub fn publish_reveal(&self, remaining_vault: u32) -> HeelTurnViewSnapshot {
        let snap = {
            let mut state = lock_unpoisoned(&self.inner.state);
            if !state.public_view.triggered {
                let next_gen = state.public_view.generation.saturating_add(1);
                let revealed = Some(state.secret_betrayer);
                let checksum =
                    compute_heel_turn_checksum(next_gen, true, revealed, remaining_vault);
                state.public_view = HeelTurnViewSnapshot {
                    generation: next_gen,
                    triggered: true,
                    revealed_betrayer: revealed,
                    vault: remaining_vault,
                    checksum,
                };
            }
            state.public_view
        };
        self.inner.waker.wake();
        snap
    }

    /// Waits asynchronously until the Heel-Turn reveal snapshot is atomically published.
    pub fn wait_reveal(&self) -> WaitHeelTurnRevealFuture {
        WaitHeelTurnRevealFuture {
            publisher: self.clone(),
        }
    }
}

/// Future resolved once the Heel-Turn reveal has been published.
#[derive(Debug)]
pub struct WaitHeelTurnRevealFuture {
    publisher: HeelTurnViewPublisher,
}

impl Future for WaitHeelTurnRevealFuture {
    type Output = HeelTurnViewSnapshot;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let snap = self.publisher.current_view();
        if snap.triggered {
            return Poll::Ready(snap);
        }
        self.publisher.inner.waker.register(cx.waker());
        let recheck = self.publisher.current_view();
        if recheck.triggered {
            Poll::Ready(recheck)
        } else {
            Poll::Pending
        }
    }
}

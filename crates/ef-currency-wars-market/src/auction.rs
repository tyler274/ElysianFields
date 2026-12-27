//! 4-player pod blind auction and draft bidding with exact escrow locking, tie-breaking,
//! burn splits, and full refunds for non-winning bids.
//!
//! Pure integer arithmetic - zero floating-point values anywhere.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::MarketError;
use crate::ledger::{Fnv1aHasher, GoldLedger, SeatId};
use crate::roster::{EquipmentComponent, UnitTemplate};

/// Basis-points denominator (`10_000 == 100%`).
pub const BPS_DENOMINATOR: u64 = 10_000;

/// Default canonical pod size for Currency Wars blind draft auctions.
pub const POD_SEAT_COUNT: usize = 4;

/// A single unit (plus optional crafting component) up for blind bidding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuctionLot {
    /// Unique lot identifier within the active auction round.
    pub lot_id: String,
    /// Unit template awarded to the winning bidder.
    pub unit: UnitTemplate,
    /// Minimum accepted blind bid in integer gold.
    pub reserve_price: u64,
    /// Optional bonus synthesis component awarded with the unit.
    pub bonus_component: Option<EquipmentComponent>,
}

/// Tie-breaking rule applied when multiple bidders submit the highest bid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TieBreakRule {
    /// Lower remaining HP wins ties for catch-up fairness.
    LowestHpCatchUp,
    /// Exact HP ties fall back to lowest deterministic FNV-1a hash of `(seed, round, lot_id, seat)`.
    DeterministicHash,
}

/// Recorded tie-break resolution for a contested auction lot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuctionTieBreak {
    /// Rule that broke the tie.
    pub rule: TieBreakRule,
    /// Sorted list of all seats tied at the highest bid.
    pub tied_seats: Vec<SeatId>,
    /// Seat selected as the winner.
    pub winner: SeatId,
}

/// Settlement result for a single [`AuctionLot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuctionLotOutcome {
    /// Lot identifier settled.
    pub lot_id: String,
    /// Winning seat, or `None` if no valid bids were placed.
    pub winner: Option<SeatId>,
    /// Winning bid paid from escrow (`0` if unsold).
    pub winning_bid: u64,
    /// Portion of the winning bid settled into the market bank.
    pub settled_to_bank: u64,
    /// Portion of the winning bid permanently burned.
    pub burned_amount: u64,
    /// Losing bids refunded 100% from escrow back into wallets.
    pub refunded_bids: Vec<(SeatId, u64)>,
    /// Tie-break details if more than one seat matched the winning bid.
    pub tie_break: Option<AuctionTieBreak>,
    /// Unit awarded when `winner` is `Some`.
    pub awarded_unit: Option<UnitTemplate>,
    /// Bonus component awarded when `winner` is `Some`.
    pub awarded_component: Option<EquipmentComponent>,
}

/// Aggregate receipt returned when settling an entire auction round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuctionSettlement {
    /// Market round number settled.
    pub round: u32,
    /// Per-lot settlement outcomes sorted deterministically by `lot_id`.
    pub outcomes: Vec<AuctionLotOutcome>,
    /// Total gold moved from escrow to bank across all lots.
    pub total_settled_to_bank: u64,
    /// Total gold moved from escrow to burned across all lots.
    pub total_burned: u64,
    /// Total gold refunded from escrow back to losing bidders.
    pub total_refunded: u64,
}

/// Active blind-draft auction holding escrowed bids inside [`GoldLedger`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlindAuction {
    round: u32,
    burn_bps: u32,
    lots: BTreeMap<String, AuctionLot>,
    bids: BTreeMap<String, BTreeMap<SeatId, u64>>,
}

impl BlindAuction {
    /// Opens a new blind auction round with `lots` and `burn_bps` (`0..=10_000`).
    pub fn open(round: u32, lots: Vec<AuctionLot>, burn_bps: u32) -> Result<Self, MarketError> {
        if u64::from(burn_bps) > BPS_DENOMINATOR {
            return Err(MarketError::InvalidConfig(format!(
                "burn_bps {burn_bps} exceeds {BPS_DENOMINATOR}"
            )));
        }
        if lots.is_empty() {
            return Err(MarketError::InvalidConfig(
                "auction must contain at least one lot".to_owned(),
            ));
        }

        let mut lot_map = BTreeMap::new();
        for lot in lots {
            if lot.lot_id.trim().is_empty() {
                return Err(MarketError::InvalidConfig(
                    "auction lot_id cannot be empty".to_owned(),
                ));
            }
            if lot.reserve_price == 0 {
                return Err(MarketError::InvalidConfig(format!(
                    "auction lot '{}' reserve_price must be > 0",
                    lot.lot_id
                )));
            }
            if lot_map.contains_key(&lot.lot_id) {
                return Err(MarketError::InvalidConfig(format!(
                    "duplicate auction lot_id '{}'",
                    lot.lot_id
                )));
            }
            let _ = lot_map.insert(lot.lot_id.clone(), lot);
        }

        Ok(Self {
            round,
            burn_bps,
            lots: lot_map,
            bids: BTreeMap::new(),
        })
    }

    /// Round number associated with this auction.
    #[must_use]
    pub const fn round(&self) -> u32 {
        self.round
    }

    /// Burn split applied to winning bids (`0..=10_000`).
    #[must_use]
    pub const fn burn_bps(&self) -> u32 {
        self.burn_bps
    }

    /// Immutable map of lots ordered by `lot_id`.
    #[must_use]
    pub const fn lots(&self) -> &BTreeMap<String, AuctionLot> {
        &self.lots
    }

    /// Returns the escrowed bid placed by `seat` on `lot_id`, if any.
    #[must_use]
    pub fn bid_for(&self, lot_id: &str, seat: SeatId) -> Option<u64> {
        self.bids.get(lot_id).and_then(|m| m.get(&seat).copied())
    }

    /// Submits a blind bid and locks `amount` immediately into `ledger` escrow.
    pub fn submit_bid(
        &mut self,
        ledger: &mut GoldLedger,
        seat: SeatId,
        lot_id: &str,
        amount: u64,
    ) -> Result<(), MarketError> {
        let Some(lot) = self.lots.get(lot_id) else {
            return Err(MarketError::AuctionLotMissing {
                lot_id: lot_id.to_owned(),
            });
        };
        if amount < lot.reserve_price {
            return Err(MarketError::BidBelowReserve {
                seat,
                lot_id: lot_id.to_owned(),
                amount,
                reserve_price: lot.reserve_price,
            });
        }
        if self
            .bids
            .get(lot_id)
            .is_some_and(|lot_bids| lot_bids.contains_key(&seat))
        {
            return Err(MarketError::DuplicateBid {
                seat,
                lot_id: lot_id.to_owned(),
            });
        }

        // Lock funds in the conserved ledger first so insufficient funds never record a bid.
        ledger.lock_escrow(
            self.round,
            seat,
            amount,
            &format!("auction_escrow:{lot_id}"),
        )?;

        let _ = self
            .bids
            .entry(lot_id.to_owned())
            .or_default()
            .insert(seat, amount);
        Ok(())
    }

    /// Settles all lots deterministically: winners pay bank/burn split from escrow and all
    /// losing bidders receive full 100% escrow refunds.
    pub fn settle(
        self,
        ledger: &mut GoldLedger,
        seed: u64,
        seat_hp: &BTreeMap<SeatId, u32>,
    ) -> Result<AuctionSettlement, MarketError> {
        if u64::from(self.burn_bps) > BPS_DENOMINATOR {
            return Err(MarketError::InvalidConfig(format!(
                "burn_bps {} exceeds {BPS_DENOMINATOR}",
                self.burn_bps
            )));
        }
        let mut outcomes = Vec::with_capacity(self.lots.len());
        let mut total_settled_to_bank = 0u64;
        let mut total_burned = 0u64;
        let mut total_refunded = 0u64;

        for (lot_id, lot) in self.lots {
            let lot_bids = self.bids.get(&lot_id).cloned().unwrap_or_default();
            if lot_bids.is_empty() {
                outcomes.push(AuctionLotOutcome {
                    lot_id,
                    winner: None,
                    winning_bid: 0,
                    settled_to_bank: 0,
                    burned_amount: 0,
                    refunded_bids: Vec::new(),
                    tie_break: None,
                    awarded_unit: None,
                    awarded_component: None,
                });
                continue;
            }

            let highest_bid = lot_bids.values().copied().max().unwrap_or(0);
            let tied_seats: Vec<SeatId> = lot_bids
                .iter()
                .filter_map(|(&seat, &bid)| (bid == highest_bid).then_some(seat))
                .collect();

            let (winner, tie_break) = if tied_seats.len() == 1 {
                (tied_seats[0], None)
            } else {
                let (selected, rule) = resolve_tie(seed, self.round, &lot_id, &tied_seats, seat_hp);
                (
                    selected,
                    Some(AuctionTieBreak {
                        rule,
                        tied_seats: tied_seats.clone(),
                        winner: selected,
                    }),
                )
            };

            // Integer split: burn_amount = floor(highest_bid * burn_bps / 10_000), remainder to bank.
            let burned_amount = split_burn_amount(highest_bid, self.burn_bps);
            let settled_to_bank = highest_bid.saturating_sub(burned_amount);

            if burned_amount > 0 {
                ledger.settle_escrow_to_burn(
                    self.round,
                    winner,
                    burned_amount,
                    &format!("auction_burn:{lot_id}"),
                )?;
                total_burned = total_burned.saturating_add(burned_amount);
            }
            if settled_to_bank > 0 {
                ledger.settle_escrow_to_bank(
                    self.round,
                    winner,
                    settled_to_bank,
                    &format!("auction_settle:{lot_id}"),
                )?;
                total_settled_to_bank = total_settled_to_bank.saturating_add(settled_to_bank);
            }

            let mut refunded_bids = Vec::new();
            for (seat, bid) in lot_bids {
                if seat == winner {
                    continue;
                }
                ledger.refund_escrow(self.round, seat, bid, &format!("auction_refund:{lot_id}"))?;
                total_refunded = total_refunded.saturating_add(bid);
                refunded_bids.push((seat, bid));
            }

            outcomes.push(AuctionLotOutcome {
                lot_id,
                winner: Some(winner),
                winning_bid: highest_bid,
                settled_to_bank,
                burned_amount,
                refunded_bids,
                tie_break,
                awarded_unit: Some(lot.unit),
                awarded_component: lot.bonus_component,
            });
        }

        ledger.assert_conserved()?;
        Ok(AuctionSettlement {
            round: self.round,
            outcomes,
            total_settled_to_bank,
            total_burned,
            total_refunded,
        })
    }

    /// Cancels the open auction and refunds 100% of every escrowed bid back to its owner.
    pub fn cancel(self, ledger: &mut GoldLedger) -> Result<u64, MarketError> {
        let mut total_refunded = 0u64;
        for (lot_id, lot_bids) in self.bids {
            for (seat, bid) in lot_bids {
                ledger.refund_escrow(
                    self.round,
                    seat,
                    bid,
                    &format!("auction_cancel_refund:{lot_id}"),
                )?;
                total_refunded = total_refunded.saturating_add(bid);
            }
        }
        ledger.assert_conserved()?;
        Ok(total_refunded)
    }

    /// Feeds open auction state deterministically into an FNV-1a hasher.
    pub fn hash_into(&self, hasher: &mut Fnv1aHasher) {
        hasher.write_u32(self.round);
        hasher.write_u32(self.burn_bps);
        hasher.write_u64(self.lots.len() as u64);
        for (lot_id, lot) in &self.lots {
            hasher.write_str(lot_id);
            hasher.write_str(&lot.unit.unit_id);
            hasher.write_u64(lot.reserve_price);
        }
        for (lot_id, lot_bids) in &self.bids {
            hasher.write_str(lot_id);
            hasher.write_u64(lot_bids.len() as u64);
            for (seat, &bid) in lot_bids {
                hasher.write_u8(seat.0);
                hasher.write_u64(bid);
            }
        }
    }
}

/// Computes the exact integer burn portion of a winning bid using `u128` widening math.
///
/// Out-of-range `burn_bps` values clamp to [`BPS_DENOMINATOR`] so the result never exceeds `winning_bid`.
#[must_use]
pub const fn split_burn_amount(winning_bid: u64, burn_bps: u32) -> u64 {
    let bps = burn_bps as u64;
    let clamped_bps = if bps <= BPS_DENOMINATOR {
        bps
    } else {
        BPS_DENOMINATOR
    };
    let numerator = (winning_bid as u128) * (clamped_bps as u128);
    (numerator / (BPS_DENOMINATOR as u128)) as u64
}

fn resolve_tie(
    seed: u64,
    round: u32,
    lot_id: &str,
    tied_seats: &[SeatId],
    seat_hp: &BTreeMap<SeatId, u32>,
) -> (SeatId, TieBreakRule) {
    let mut ranked: Vec<(u32, u64, SeatId)> = tied_seats
        .iter()
        .map(|&seat| {
            let hp = seat_hp.get(&seat).copied().unwrap_or(u32::MAX);
            let mut h = Fnv1aHasher::new();
            h.write_u64(seed);
            h.write_u32(round);
            h.write_str(lot_id);
            h.write_u8(seat.0);
            (hp, h.finish(), seat)
        })
        .collect();
    ranked.sort_by_key(|&(hp, hash, seat)| (hp, hash, seat));

    let min_hp = ranked[0].0;
    let lowest_hp_count = ranked.iter().filter(|&&(hp, _, _)| hp == min_hp).count();
    let rule = if lowest_hp_count == 1 {
        TieBreakRule::LowestHpCatchUp
    } else {
        TieBreakRule::DeterministicHash
    };
    (ranked[0].2, rule)
}

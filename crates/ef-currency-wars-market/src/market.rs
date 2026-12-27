//! Unified 4-player Currency Wars pod market engine coordinating ledger, economy,
//! shared unit pool, Star-Merge, faction Bonds, synthesis, and blind draft auctions.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::auction::{
    AuctionLot, AuctionSettlement, BPS_DENOMINATOR, BlindAuction, POD_SEAT_COUNT,
};
use crate::economy::{IncomeBreakdown, PlayerEconomy, ROLL_COST_GOLD, RoundOutcome, XP_COST_GOLD};
use crate::error::MarketError;
use crate::ledger::{ConservationSnapshot, Fnv1aHasher, GoldLedger, MarketRng, SeatId};
use crate::roster::{
    BASE_BENCH_SLOTS, BondStatus, BondTrait, EquipmentComponent, PlayerBoard, PurchaseResult,
    SharedUnitPool, StarRank, SynthesizedItem, UnitPosition, synthesize_components,
};

/// Configuration for initializing a [`CurrencyWarsMarket`] pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketConfig {
    /// Deterministic root seed for RNG and auction tie-breaking.
    pub seed: u64,
    /// Number of seats in the pod (`1..=8`, canonically `4`).
    pub seat_count: usize,
    /// Starting treasury balance held by the market bank.
    pub initial_bank: u64,
    /// Starting gold minted into each seat wallet.
    pub initial_wallet_gold: u64,
    /// Starting commander HP for catch-up auction tie-breaking.
    pub initial_hp: u32,
    /// Basis points of winning auction bids burned (`0..=10_000`).
    pub auction_burn_bps: u32,
}

impl Default for MarketConfig {
    fn default() -> Self {
        Self {
            seed: 0x4357_4d41_524b_4554,
            seat_count: POD_SEAT_COUNT,
            initial_bank: 10_000,
            initial_wallet_gold: 20,
            initial_hp: 100,
            auction_burn_bps: 2_500,
        }
    }
}

/// Complete state of a single seated player inside [`CurrencyWarsMarket`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatState {
    /// Seat identifier.
    pub seat: SeatId,
    /// Remaining tactician HP (used for catch-up tie-breaking in blind auctions).
    pub hp: u32,
    /// Economy progression (level, XP, interest cap, streaks, shop lock).
    pub economy: PlayerEconomy,
    /// Shop offers, roster units, components, and synthesized items.
    pub board: PlayerBoard,
}

/// Outcome of requesting a shop refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefreshOutcome {
    /// Shop refreshed by paying [`ROLL_COST_GOLD`] into the bank.
    RefreshedPaid,
    /// Shop refreshed by consuming one free roll.
    RefreshedFree,
    /// Shop was locked; existing offers and gold were preserved.
    SkippedLocked,
}

/// Complete headless Currency Wars market state with strictly conserved integer accounting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyWarsMarket {
    seed: u64,
    round: u32,
    auction_burn_bps: u32,
    ledger: GoldLedger,
    pool: SharedUnitPool,
    rng: MarketRng,
    seats: BTreeMap<SeatId, SeatState>,
    active_auction: Option<BlindAuction>,
}

impl CurrencyWarsMarket {
    /// Creates a new market pod from `config` and rolls each seat's opening shop.
    pub fn new(config: MarketConfig) -> Result<Self, MarketError> {
        if config.seat_count == 0 || config.seat_count > 8 {
            return Err(MarketError::InvalidSeatCount {
                count: config.seat_count,
            });
        }
        if config.auction_burn_bps > 10_000 {
            return Err(MarketError::InvalidConfig(format!(
                "auction_burn_bps {} exceeds 10000",
                config.auction_burn_bps
            )));
        }

        let seat_ids: Vec<SeatId> = (0..config.seat_count).map(|i| SeatId(i as u8)).collect();
        let ledger = GoldLedger::new(&seat_ids, config.initial_bank, config.initial_wallet_gold)?;
        let pool = SharedUnitPool::default_pod_pool();
        let mut rng = MarketRng::new(config.seed);

        let mut seats = BTreeMap::new();
        for seat in seat_ids {
            let economy = PlayerEconomy::new();
            let mut board = PlayerBoard::new();
            board.roll_offers(economy.level, &pool, &mut rng)?;
            let _ = seats.insert(
                seat,
                SeatState {
                    seat,
                    hp: config.initial_hp,
                    economy,
                    board,
                },
            );
        }

        Ok(Self {
            seed: config.seed,
            round: 1,
            auction_burn_bps: config.auction_burn_bps,
            ledger,
            pool,
            rng,
            seats,
            active_auction: None,
        })
    }

    /// Convenience constructor for a standard 4-player Currency Wars pod.
    pub fn new_pod_4p(
        seed: u64,
        initial_bank: u64,
        initial_wallet_gold: u64,
    ) -> Result<Self, MarketError> {
        Self::new(MarketConfig {
            seed,
            seat_count: POD_SEAT_COUNT,
            initial_bank,
            initial_wallet_gold,
            ..MarketConfig::default()
        })
    }

    /// Root deterministic seed.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Current round index (starts at `1`).
    #[must_use]
    pub const fn round(&self) -> u32 {
        self.round
    }

    /// Advances the market round counter by one.
    pub fn advance_round(&mut self) {
        self.round = self.round.saturating_add(1);
    }

    /// Immutable reference to the strictly conserved ledger.
    #[must_use]
    pub const fn ledger(&self) -> &GoldLedger {
        &self.ledger
    }

    /// Immutable reference to the shared unit pool.
    #[must_use]
    pub const fn pool(&self) -> &SharedUnitPool {
        &self.pool
    }

    /// Snapshot of ledger conservation totals.
    #[must_use]
    pub fn conservation_snapshot(&self) -> ConservationSnapshot {
        self.ledger.snapshot()
    }

    /// Asserts strict integer conservation (`wallets + bank + burned + escrow == total_minted`).
    pub fn assert_conserved(&self) -> Result<(), MarketError> {
        self.ledger.assert_conserved()
    }

    /// Ordered list of seated identifiers.
    #[must_use]
    pub fn seat_ids(&self) -> Vec<SeatId> {
        self.seats.keys().copied().collect()
    }

    /// Looks up immutable state for `seat`.
    pub fn seat(&self, seat: SeatId) -> Result<&SeatState, MarketError> {
        self.seats
            .get(&seat)
            .ok_or(MarketError::SeatNotFound { seat })
    }

    /// Looks up mutable state for `seat`.
    pub fn seat_mut(&mut self, seat: SeatId) -> Result<&mut SeatState, MarketError> {
        self.seats
            .get_mut(&seat)
            .ok_or(MarketError::SeatNotFound { seat })
    }

    /// Updates a seat's remaining tactician HP.
    pub fn set_seat_hp(&mut self, seat: SeatId, hp: u32) -> Result<(), MarketError> {
        self.seat_mut(seat)?.hp = hp;
        Ok(())
    }

    /// Refreshes a seat's shop using shop-lock, free rolls, or paid [`ROLL_COST_GOLD`].
    pub fn roll_shop(&mut self, seat: SeatId) -> Result<RefreshOutcome, MarketError> {
        let (locked, free_rolls, level) = {
            let s = self.seat(seat)?;
            (s.economy.shop_locked, s.economy.free_rolls, s.economy.level)
        };
        if locked {
            return Ok(RefreshOutcome::SkippedLocked);
        }
        if self.pool.is_empty() {
            return Err(MarketError::EmptyUnitPool);
        }

        let outcome = if free_rolls > 0 {
            self.seat_mut(seat)?.economy.free_rolls -= 1;
            RefreshOutcome::RefreshedFree
        } else {
            self.ledger
                .pay_wallet_to_bank(self.round, seat, ROLL_COST_GOLD, "shop_roll")?;
            RefreshOutcome::RefreshedPaid
        };

        let pool = &self.pool;
        let rng = &mut self.rng;
        let state = self
            .seats
            .get_mut(&seat)
            .ok_or(MarketError::SeatNotFound { seat })?;
        state.board.roll_offers(level, pool, rng)?;
        Ok(outcome)
    }

    /// Buys 4 XP for [`XP_COST_GOLD`], transferring gold wallet -> bank atomically.
    pub fn buy_xp(&mut self, seat: SeatId) -> Result<u8, MarketError> {
        self.seat(seat)?.economy.ensure_can_buy_xp()?;
        self.ledger
            .pay_wallet_to_bank(self.round, seat, XP_COST_GOLD, "buy_xp")?;
        self.seat_mut(seat)?.economy.apply_xp_purchase()
    }

    /// Purchases a shop offer slot, takes a copy from the shared pool, transfers gold
    /// wallet -> bank, and executes full cascade `1*->2*->3*` Star-Merge.
    pub fn buy_shop_offer(
        &mut self,
        seat: SeatId,
        slot: usize,
    ) -> Result<PurchaseResult, MarketError> {
        let (template, bench_cap) = {
            let state = self.seat(seat)?;
            let offer = state
                .board
                .offers
                .get(slot)
                .ok_or(MarketError::InvalidShopSlot { slot })?;
            if offer.sold {
                return Err(MarketError::OfferAlreadySold { slot });
            }
            let bench_cap = BASE_BENCH_SLOTS.saturating_add(state.economy.bench_extra_slots);
            if !state.board.can_accept_unit(&offer.unit.unit_id, bench_cap) {
                return Err(MarketError::BenchFull {
                    capacity: bench_cap,
                });
            }
            (offer.unit.clone(), bench_cap)
        };

        let cost = u64::from(template.cost);
        if self.pool.remaining_copies(&template.unit_id) == 0 {
            return Err(MarketError::UnitPoolDepleted {
                unit_id: template.unit_id,
            });
        }
        let available = self.ledger.wallet_balance(seat)?;
        if available < cost {
            return Err(MarketError::InsufficientGold {
                seat,
                required: cost,
                available,
            });
        }

        // All preconditions verified: commit atomically.
        let taken = self.pool.take_copy(&template.unit_id)?;
        self.ledger.pay_wallet_to_bank(
            self.round,
            seat,
            cost,
            &format!("buy_unit:{}", taken.unit_id),
        )?;

        let state = self
            .seats
            .get_mut(&seat)
            .ok_or(MarketError::SeatNotFound { seat })?;
        state.board.offers[slot].sold = true;
        state.board.grant_unit_and_merge(taken, bench_cap, cost)
    }

    /// Liquidates an owned unit, returning its `1*`-equivalent copies to the shared pool
    /// and paying sell value from the bank into `seat`'s wallet.
    pub fn sell_unit(&mut self, seat: SeatId, instance_id: u64) -> Result<u64, MarketError> {
        let (unit_id, copies, value) = {
            let state = self.seat(seat)?;
            let unit = state
                .board
                .units
                .iter()
                .find(|u| u.instance_id == instance_id)
                .ok_or(MarketError::UnitNotFound { instance_id })?;
            let value = StarRank::sell_value(unit.cost, unit.star);
            (unit.unit_id.clone(), unit.star.copies_equivalent(), value)
        };

        self.ledger
            .pay_bank_to_wallet(self.round, seat, value, &format!("sell_unit:{unit_id}"))?;
        let _ = self.seat_mut(seat)?.board.remove_unit(instance_id)?;
        self.pool.return_copies(&unit_id, copies);
        Ok(value)
    }

    /// Moves a unit between field and bench, respecting the seat's deployment and bench caps.
    pub fn deploy_unit(
        &mut self,
        seat: SeatId,
        instance_id: u64,
        position: UnitPosition,
    ) -> Result<(), MarketError> {
        let state = self.seat_mut(seat)?;
        let max_deployed = state.economy.max_deployed();
        let bench_cap = BASE_BENCH_SLOTS.saturating_add(state.economy.bench_extra_slots);
        state
            .board
            .move_unit(instance_id, position, max_deployed, bench_cap)
    }

    /// Settles round income (base + interest tier + streak bonus) from the bank into `seat`.
    pub fn settle_round_income(
        &mut self,
        seat: SeatId,
        outcome: RoundOutcome,
    ) -> Result<IncomeBreakdown, MarketError> {
        let pre_gold = self.ledger.wallet_balance(seat)?;
        let breakdown = {
            let state = self.seat(seat)?;
            let mut preview = state.economy.clone();
            preview.compute_and_advance_income(pre_gold, outcome)
        };

        if breakdown.total > 0 {
            self.ledger
                .pay_bank_to_wallet(self.round, seat, breakdown.total, "round_income")?;
        }
        let _ = self
            .seat_mut(seat)?
            .economy
            .compute_and_advance_income(pre_gold, outcome);
        Ok(breakdown)
    }

    /// Evaluates active faction bonds for `seat`.
    pub fn active_bonds(
        &self,
        seat: SeatId,
    ) -> Result<BTreeMap<BondTrait, BondStatus>, MarketError> {
        Ok(self.seat(seat)?.board.active_bonds())
    }

    /// Combines two owned components in `seat`'s stash into a [`SynthesizedItem`].
    pub fn synthesize_for_seat(
        &mut self,
        seat: SeatId,
        a: EquipmentComponent,
        b: EquipmentComponent,
    ) -> Result<SynthesizedItem, MarketError> {
        let state = self.seat_mut(seat)?;
        let Some(pos_a) = state.board.component_stash.iter().position(|&c| c == a) else {
            return Err(MarketError::ComponentNotOwned {
                seat,
                component: a.label().to_owned(),
            });
        };
        let removed_a = state.board.component_stash.remove(pos_a);
        let Some(pos_b) = state.board.component_stash.iter().position(|&c| c == b) else {
            state.board.component_stash.insert(pos_a, removed_a);
            return Err(MarketError::ComponentNotOwned {
                seat,
                component: b.label().to_owned(),
            });
        };
        let _ = state.board.component_stash.remove(pos_b);
        let item = synthesize_components(a, b);
        state.board.equipment_stash.push(item.clone());
        Ok(item)
    }

    /// Opens a blind draft auction for the current round.
    pub fn open_auction(&mut self, lots: Vec<AuctionLot>) -> Result<(), MarketError> {
        if self.active_auction.is_some() {
            return Err(MarketError::AuctionAlreadyOpen);
        }
        let auction = BlindAuction::open(self.round, lots, self.auction_burn_bps)?;
        self.active_auction = Some(auction);
        Ok(())
    }

    /// Locks a blind bid from `seat` into escrow on the active auction.
    pub fn submit_bid(
        &mut self,
        seat: SeatId,
        lot_id: &str,
        amount: u64,
    ) -> Result<(), MarketError> {
        if !self.seats.contains_key(&seat) {
            return Err(MarketError::SeatNotFound { seat });
        }
        let Some(auction) = self.active_auction.as_mut() else {
            return Err(MarketError::AuctionNotOpen);
        };
        auction.submit_bid(&mut self.ledger, seat, lot_id, amount)
    }

    /// Settles the active blind auction, refunds non-winners, awards units/components,
    /// and triggers Star-Merges where applicable.
    pub fn settle_auction(&mut self) -> Result<AuctionSettlement, MarketError> {
        let Some(active) = self.active_auction.as_ref() else {
            return Err(MarketError::AuctionNotOpen);
        };
        if u64::from(active.burn_bps()) > BPS_DENOMINATOR {
            return Err(MarketError::InvalidConfig(format!(
                "burn_bps {} exceeds {BPS_DENOMINATOR}",
                active.burn_bps()
            )));
        }
        let Some(auction) = self.active_auction.take() else {
            return Err(MarketError::AuctionNotOpen);
        };
        let standings: BTreeMap<SeatId, u32> =
            self.seats.iter().map(|(&id, s)| (id, s.hp)).collect();
        let settlement = auction.settle(&mut self.ledger, self.seed, &standings)?;

        for outcome in &settlement.outcomes {
            if let Some(winner) = outcome.winner {
                if let Some(unit) = outcome.awarded_unit.clone() {
                    if self.pool.remaining_copies(&unit.unit_id) > 0 {
                        let _ = self.pool.take_copy(&unit.unit_id);
                    }
                    let state = self
                        .seats
                        .get_mut(&winner)
                        .ok_or(MarketError::SeatNotFound { seat: winner })?;
                    // Auction prizes always deliver (allowing temporary overflow if bench is full).
                    let _ = state.board.grant_unit_and_merge(unit, usize::MAX, 0)?;
                }
                if let Some(comp) = outcome.awarded_component {
                    let state = self
                        .seats
                        .get_mut(&winner)
                        .ok_or(MarketError::SeatNotFound { seat: winner })?;
                    state.board.component_stash.push(comp);
                }
            }
        }

        self.ledger.assert_conserved()?;
        Ok(settlement)
    }

    /// Cancels the active auction and refunds all escrowed bids back into wallets.
    pub fn cancel_auction(&mut self) -> Result<u64, MarketError> {
        let Some(auction) = self.active_auction.take() else {
            return Err(MarketError::AuctionNotOpen);
        };
        auction.cancel(&mut self.ledger)
    }

    /// Returns `true` when a blind auction is currently open.
    #[must_use]
    pub const fn is_auction_open(&self) -> bool {
        self.active_auction.is_some()
    }

    /// Direct wallet-to-wallet gold transfer between distinct seats inside the conserved ledger.
    pub fn transfer_gold(
        &mut self,
        from: SeatId,
        to: SeatId,
        amount: u64,
        memo: &str,
    ) -> Result<(), MarketError> {
        self.ledger
            .transfer_wallet(self.round, from, to, amount, memo)
    }

    /// Computes a deterministic FNV-1a 64-bit digest covering ledger, pool, seats, and auction.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let mut h = Fnv1aHasher::new();
        h.write_u64(self.seed);
        h.write_u32(self.round);
        h.write_u32(self.auction_burn_bps);
        self.ledger.hash_into(&mut h);
        for (seat_id, state) in &self.seats {
            h.write_u8(seat_id.0);
            h.write_u32(state.hp);
            h.write_u8(state.economy.level);
            h.write_u32(state.economy.xp);
            h.write_u64(state.economy.interest_cap);
            h.write_u8(u8::from(state.economy.shop_locked));
            state.board.hash_into(&mut h);
        }
        if let Some(auction) = &self.active_auction {
            h.write_u8(1);
            auction.hash_into(&mut h);
        } else {
            h.write_u8(0);
        }
        h.finish()
    }
}

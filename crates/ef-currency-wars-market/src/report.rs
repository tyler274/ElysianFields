//! Deterministic showcase report exported for downstream CLI/MCP/vertical-slice wiring.

use serde::{Deserialize, Serialize};

use crate::auction::{AuctionLot, POD_SEAT_COUNT};
use crate::economy::{
    DEFAULT_INTEREST_CAP, MAX_LEVEL, MIN_LEVEL, RoundOutcome, interest_for_gold,
    interest_tier_table, level_odds,
};
use crate::error::MarketError;
use crate::ledger::{ConservationSnapshot, Fnv1aHasher, SeatId};
use crate::market::{CurrencyWarsMarket, MarketConfig};
use crate::roster::{
    BASE_BENCH_SLOTS, BondTier, BondTrait, EquipmentComponent, PlayerBoard, StarRank, UnitPosition,
    default_unit_pool, evaluate_bonds,
};

/// Default deterministic seed driving the Currency Wars market showcase.
pub const DEFAULT_MARKET_SHOWCASE_SEED: u64 = 0x4357_2026_1550_0049;

/// Typed showcase verification report returned by [`run_currency_wars_market_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report exposes independent readiness booleans for verification gates"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyWarsMarketReport {
    /// Deterministic seed used for the showcase.
    pub seed: u64,
    /// Number of pod seats simulated (`4`).
    pub seat_count: usize,
    /// Number of economy/market rounds simulated.
    pub rounds_simulated: u32,
    /// Total immutable ledger transactions recorded.
    pub transactions_recorded: usize,
    /// Number of interest tiers verified (`0..=5` = `6` tiers).
    pub interest_tiers_verified: usize,
    /// Number of shop odds level brackets verified (`3..=10` = `8` levels).
    pub shop_levels_verified: usize,
    /// Whether `9×1★ -> 3×2★ -> 1×3★` cascade Star-Merge passed (`4` merge events).
    pub cascade_merge_verified: bool,
    /// Exact merge events emitted during the `9×1★ -> 1×3★` cascade check.
    pub cascade_merge_events: usize,
    /// Whether Bronze (`2+`), Silver (`4+`), and Gold (`6+`) faction bonds verified.
    pub bronze_bond_verified: bool,
    /// Whether Silver (`4+`) faction bond tier verified.
    pub silver_bond_verified: bool,
    /// Whether Gold (`6+`) faction bond tier verified.
    pub gold_bond_verified: bool,
    /// Number of auction lots settled in the 4-player blind draft.
    pub auction_lots_settled: usize,
    /// Whether tie-breaking resolved deterministically with catch-up HP priority.
    pub auction_tie_break_verified: bool,
    /// Total gold refunded from escrow back to non-winning bidders.
    pub auction_escrow_refunded: u64,
    /// Total gold permanently burned during auction settlement.
    pub auction_burned: u64,
    /// Whether insufficient-funds rejection preserved ledger & escrow atomically.
    pub insufficient_funds_rejected: bool,
    /// Whether every transaction passed the strict integer conservation invariant.
    pub ledger_conserved_every_tx: bool,
    /// Always `true` — crate uses pure integer math with zero floats.
    pub zero_floats_guaranteed: bool,
    /// Final conserved ledger snapshot.
    pub final_ledger: ConservationSnapshot,
    /// `true` iff every market invariant and showcase gate passed.
    pub all_checks_passed: bool,
    /// Deterministic FNV-1a 64-bit digest sealing this report.
    pub report_digest: u64,
}

/// Runs the full offline deterministic Currency Wars market showcase.
pub fn run_currency_wars_market_showcase() -> Result<CurrencyWarsMarketReport, MarketError> {
    let seed = DEFAULT_MARKET_SHOWCASE_SEED;

    // 1. Verify interest tiers 0..=DEFAULT_INTEREST_CAP.
    let tiers = interest_tier_table(DEFAULT_INTEREST_CAP);
    let interest_ok = tiers.len() == (DEFAULT_INTEREST_CAP as usize + 1)
        && interest_for_gold(9, DEFAULT_INTEREST_CAP) == 0
        && interest_for_gold(10, DEFAULT_INTEREST_CAP) == 1
        && interest_for_gold(49, DEFAULT_INTEREST_CAP) == 4
        && interest_for_gold(50, DEFAULT_INTEREST_CAP) == 5
        && interest_for_gold(250, DEFAULT_INTEREST_CAP) == 5;

    // 2. Verify level roll odds sum strictly to 100 across levels 3..=10.
    let mut shop_levels_verified = 0usize;
    for lvl in MIN_LEVEL..=MAX_LEVEL {
        let sum: u16 = level_odds(lvl).into_iter().map(u16::from).sum();
        if sum == 100 {
            shop_levels_verified += 1;
        }
    }

    // 3. Verify 9x1* -> 3x2* -> 1x3* cascade Star-Merge.
    let pool = default_unit_pool();
    let sample_unit = pool[0].clone();
    let mut merge_board = PlayerBoard::new();
    let mut total_merges = 0usize;
    let mut last_star = StarRank::One;
    for _ in 0..9 {
        let res = merge_board.grant_unit_and_merge(sample_unit.clone(), BASE_BENCH_SLOTS, 1)?;
        total_merges += res.merges.len();
        last_star = res.final_star;
    }
    let cascade_merge_verified =
        merge_board.units.len() == 1 && last_star == StarRank::Three && total_merges == 4;

    // 4. Verify Bronze / Silver / Gold faction bonds using unique Astral Express units.
    let astral_units: Vec<_> = pool
        .iter()
        .filter(|u| u.traits.contains(&BondTrait::AstralExpress))
        .take(6)
        .cloned()
        .collect();
    let mut bond_board = PlayerBoard::new();
    let mut bond_tiers = Vec::new();
    for unit in astral_units {
        let res = bond_board.grant_unit_and_merge(unit, BASE_BENCH_SLOTS, 0)?;
        bond_board.move_unit(
            res.unit_instance_id,
            UnitPosition::OnField,
            10,
            BASE_BENCH_SLOTS,
        )?;
        let status = evaluate_bonds(&bond_board.units)
            .get(&BondTrait::AstralExpress)
            .copied();
        bond_tiers.push(status.map(|s| s.tier));
    }
    let bronze_bond_verified = bond_tiers.get(1) == Some(&Some(BondTier::Bronze));
    let silver_bond_verified = bond_tiers.get(3) == Some(&Some(BondTier::Silver));
    let gold_bond_verified = bond_tiers.get(5) == Some(&Some(BondTier::Gold));

    // 5. Run a 4-player pod multi-round market simulation + blind auction with tie-break.
    let mut market = CurrencyWarsMarket::new(MarketConfig {
        seed,
        seat_count: POD_SEAT_COUNT,
        initial_bank: 20_000,
        initial_wallet_gold: 30,
        initial_hp: 100,
        auction_burn_bps: 2_500,
    })?;
    let s0 = SeatId(0);
    let s1 = SeatId(1);
    let s2 = SeatId(2);
    let s3 = SeatId(3);

    // Reject an over-budget transfer cleanly to prove atomic insufficient-funds handling.
    let pre_bal = market.ledger().wallet_balance(s0)?;
    let insufficient_funds_rejected = matches!(
        market.transfer_gold(s0, s1, pre_bal + 100, "over_budget_probe"),
        Err(MarketError::InsufficientGold { .. })
    );

    let rounds_simulated = 4u32;
    for r in 0..rounds_simulated {
        for seat in [s0, s1, s2, s3] {
            let _ = market.roll_shop(seat)?;
            if market.seat(seat)?.board.offers.iter().any(|o| !o.sold) {
                let _ = market.buy_shop_offer(seat, 0);
            }
            let outcome = if (seat.0 as u32 + r).is_multiple_of(2) {
                RoundOutcome::Victory
            } else {
                RoundOutcome::Defeat
            };
            let _ = market.settle_round_income(seat, outcome)?;
        }
        market.advance_round();
    }

    // Set catch-up HP so tie-break between S1 and S2 awards S2 cleanly.
    market.set_seat_hp(s1, 88)?;
    market.set_seat_hp(s2, 64)?;
    let lot_unit_a = pool[20].clone(); // Tier 4
    let lot_unit_b = pool[23].clone(); // Tier 5
    market.open_auction(vec![
        AuctionLot {
            lot_id: "lot-alpha".to_owned(),
            unit: lot_unit_a,
            reserve_price: 5,
            bonus_component: Some(EquipmentComponent::Coin),
        },
        AuctionLot {
            lot_id: "lot-omega".to_owned(),
            unit: lot_unit_b,
            reserve_price: 8,
            bonus_component: Some(EquipmentComponent::Core),
        },
    ])?;

    market.submit_bid(s0, "lot-alpha", 6)?;
    market.submit_bid(s1, "lot-alpha", 12)?;
    market.submit_bid(s2, "lot-alpha", 12)?; // ties S1; S2 has lower HP -> wins!
    market.submit_bid(s3, "lot-alpha", 9)?;
    market.submit_bid(s0, "lot-omega", 10)?;
    market.submit_bid(s3, "lot-omega", 15)?;

    let settlement = market.settle_auction()?;
    let auction_tie_break_verified = settlement
        .outcomes
        .iter()
        .any(|o| o.lot_id == "lot-alpha" && o.winner == Some(s2) && o.tie_break.is_some());

    let ledger_conserved_every_tx = market.ledger().verify_all_entries().is_ok();
    let final_ledger = market.conservation_snapshot();
    let transactions_recorded = market.ledger().entries().len();

    let all_checks_passed = interest_ok
        && shop_levels_verified == 8
        && cascade_merge_verified
        && bronze_bond_verified
        && silver_bond_verified
        && gold_bond_verified
        && settlement.outcomes.len() == 2
        && auction_tie_break_verified
        && settlement.total_refunded > 0
        && settlement.total_burned > 0
        && insufficient_funds_rejected
        && ledger_conserved_every_tx
        && final_ledger.conserved;

    let mut hasher = Fnv1aHasher::new();
    hasher.write_u64(seed);
    hasher.write_u64(market.state_digest());
    hasher.write_u64(transactions_recorded as u64);
    hasher.write_u64(settlement.total_refunded);
    hasher.write_u64(settlement.total_burned);
    hasher.write_u8(u8::from(all_checks_passed));
    let report_digest = hasher.finish();

    Ok(CurrencyWarsMarketReport {
        seed,
        seat_count: POD_SEAT_COUNT,
        rounds_simulated,
        transactions_recorded,
        interest_tiers_verified: tiers.len(),
        shop_levels_verified,
        cascade_merge_verified,
        cascade_merge_events: total_merges,
        bronze_bond_verified,
        silver_bond_verified,
        gold_bond_verified,
        auction_lots_settled: settlement.outcomes.len(),
        auction_tie_break_verified,
        auction_escrow_refunded: settlement.total_refunded,
        auction_burned: settlement.total_burned,
        insufficient_funds_rejected,
        ledger_conserved_every_tx,
        zero_floats_guaranteed: true,
        final_ledger,
        all_checks_passed,
        report_digest,
    })
}

/// Runs [`run_currency_wars_market_showcase`] and returns its pretty-printed JSON payload.
pub fn run_currency_wars_market_showcase_json() -> Result<String, MarketError> {
    let report = run_currency_wars_market_showcase()?;
    serde_json::to_string_pretty(&report).map_err(|e| MarketError::Serialization(e.to_string()))
}

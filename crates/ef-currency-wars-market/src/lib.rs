//! Currency Wars shop, synthesis, `1* -> 2* -> 3*` Star-Merge, faction Bonds, and
//! 4-player blind auction market backed by a strictly conserved integer ledger.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, zero floating-point arithmetic, deterministic,
//! `serde`-serializable, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod auction;
pub mod economy;
pub mod error;
pub mod ledger;
pub mod market;
pub mod market_order_book_and_fee_bounds;
pub mod report;
pub mod roster;

pub use auction::{
    AuctionLot, AuctionLotOutcome, AuctionSettlement, AuctionTieBreak, BPS_DENOMINATOR,
    BlindAuction, POD_SEAT_COUNT, TieBreakRule, split_burn_amount,
};
pub use economy::{
    BASE_ROUND_INCOME, DEFAULT_INTEREST_CAP, INTEREST_DIVISOR, IncomeBreakdown, InterestTier,
    MAX_LEVEL, MIN_LEVEL, PlayerEconomy, ROLL_COST_GOLD, RoundOutcome, StreakState, XP_COST_GOLD,
    XP_PER_PURCHASE, interest_for_gold, interest_tier_table, level_odds, pick_cost_tier,
    streak_bonus_for, xp_to_next_level,
};
pub use error::MarketError;
pub use ledger::{
    ConservationSnapshot, FNV1A_64_OFFSET_BASIS, FNV1A_64_PRIME, Fnv1aHasher, GoldLedger,
    LedgerEntry, LedgerTxKind, MarketRng, SeatId,
};
pub use market::{CurrencyWarsMarket, MarketConfig, RefreshOutcome, SeatState};
pub use market_order_book_and_fee_bounds::{
    MARKET_BOUNDS_KANI_HARNESS_COUNT, MAX_MARKET_FEE_BPS, MAX_ORDER_QUANTITY, MAX_ORDER_UNIT_PRICE,
    MarketOrderBoundsError, OrderGrossQuote, TradeFeeSettlement, clamp_market_fee_bps_pure,
    settle_trade_fee_pure, validate_order_gross_pure,
};
pub use report::{
    CurrencyWarsMarketReport, DEFAULT_MARKET_SHOWCASE_SEED, run_currency_wars_market_showcase,
    run_currency_wars_market_showcase_json,
};
pub use roster::{
    BASE_BENCH_SLOTS, BondStatus, BondTier, BondTrait, EquipmentComponent, MAX_EQUIPMENT_SLOTS,
    MergeEvent, PlayerBoard, PurchaseResult, RosterUnit, SHOP_SLOTS, SharedUnitPool, ShopOffer,
    StarRank, SynthesizedItem, UnitPosition, UnitTemplate, default_copies_for_tier,
    default_unit_pool, evaluate_bonds, synthesize_components,
};

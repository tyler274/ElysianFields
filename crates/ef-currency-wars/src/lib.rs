//! Headless Currency Wars economy, shop, star-merge, bond, equipment synthesis, and co-op raid ledger engine.

pub mod coop;
pub mod economy;
pub mod equipment;
pub mod error;
pub mod roster;

pub use coop::{
    ArchenemyBossPlan, CoOpRaidLedger, CoOpSeatState, GoldTransferSummary, MAX_COOP_SEATS,
    MIN_COOP_SEATS,
};
pub use economy::{
    BASE_ROUND_INCOME, DEFAULT_INTEREST_CAP, EconomyWallet, IncomeBreakdown, InvestmentStrategy,
    MAX_LEVEL, MIN_LEVEL, RoundOutcome, ShopLockState, StreakState, XP_COST_GOLD, XP_PER_PURCHASE,
    level_odds, streak_bonus_for, xp_to_next_level,
};
pub use equipment::{EquipmentComponent, MAX_EQUIPMENT_SLOTS, SynthesizedEquipment, synthesize};
pub use error::CurrencyError;
pub use roster::{
    BASE_BENCH_SLOTS, BondBreakpoint, BondStatus, BondTrait, CurrencyBoard, CurrencyRng,
    OfferState, PurchaseOutcome, ROLL_COST_GOLD, RollOutcome, RosterUnit, SHOP_SLOTS, ShopOffer,
    StarRank, UnitPosition, UnitTemplate, default_unit_pool, evaluate_bonds,
};

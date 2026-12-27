//! Pure-integer Currency Wars market order price/quantity validation,
//! basis-point fee ceiling clamping (`0..=2_000` bps), and exact trade fee
//! settlement conservation (`seller_net + fee == gross`).
//!
//! Reuses [`BPS_DENOMINATOR`]. Zero Bevy, zero floats, zero unordered maps,
//! zero wall-clock calls, zero RNG, zero local hash helpers, and
//! `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::auction::BPS_DENOMINATOR;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const MARKET_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Hard ceiling on market trade fee in basis points (`2_000` = `20.00%`).
pub const MAX_MARKET_FEE_BPS: u16 = 2_000;

/// Maximum permitted unit price per market order.
pub const MAX_ORDER_UNIT_PRICE: u64 = 1_000_000_000;

/// Maximum permitted unit quantity per market order.
pub const MAX_ORDER_QUANTITY: u64 = 1_000_000;

/// Errors emitted by market order validation guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MarketOrderBoundsError {
    /// Order unit price must be strictly positive.
    #[error("market order unit_price must be greater than zero")]
    ZeroPrice,

    /// Order quantity must be strictly positive.
    #[error("market order quantity must be greater than zero")]
    ZeroQuantity,

    /// Order unit price exceeded [`MAX_ORDER_UNIT_PRICE`].
    #[error("market order unit_price {price} exceeds cap {cap}")]
    PriceExceedsCap {
        /// Supplied unit price.
        price: u64,
        /// Inclusive upper bound.
        cap: u64,
    },

    /// Order quantity exceeded [`MAX_ORDER_QUANTITY`].
    #[error("market order quantity {quantity} exceeds cap {cap}")]
    QuantityExceedsCap {
        /// Supplied quantity.
        quantity: u64,
        /// Inclusive upper bound.
        cap: u64,
    },

    /// Multiplying `unit_price * quantity` overflowed `u64`.
    #[error("market order gross total overflowed u64")]
    GrossOverflow,
}

/// Validated order price/quantity pair and exact gross total.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderGrossQuote {
    /// Validated per-unit price (`1..=MAX_ORDER_UNIT_PRICE`).
    pub unit_price: u64,
    /// Validated unit quantity (`1..=MAX_ORDER_QUANTITY`).
    pub quantity: u64,
    /// Exact product `unit_price * quantity` (checked `u64`).
    pub gross_total: u64,
}

/// Conserved trade fee settlement split satisfying `seller_net + fee == gross`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeFeeSettlement {
    /// Original gross trade amount.
    pub gross: u64,
    /// Market fee deducted (`floor(gross * applied_fee_bps / 10_000)`).
    pub fee: u64,
    /// Net amount credited to the seller (`gross - fee`).
    pub seller_net: u64,
    /// Clamped fee rate in `0..=MAX_MARKET_FEE_BPS`.
    pub applied_fee_bps: u16,
}

/// Clamps a raw fee rate into `0..=MAX_MARKET_FEE_BPS` (`20%`).
#[must_use]
pub const fn clamp_market_fee_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > MAX_MARKET_FEE_BPS {
        MAX_MARKET_FEE_BPS
    } else {
        raw_bps
    }
}

/// Validates order price and quantity bounds and computes checked gross total.
pub const fn validate_order_gross_pure(
    unit_price: u64,
    quantity: u64,
) -> Result<OrderGrossQuote, MarketOrderBoundsError> {
    if unit_price == 0 {
        return Err(MarketOrderBoundsError::ZeroPrice);
    }
    if quantity == 0 {
        return Err(MarketOrderBoundsError::ZeroQuantity);
    }
    if unit_price > MAX_ORDER_UNIT_PRICE {
        return Err(MarketOrderBoundsError::PriceExceedsCap {
            price: unit_price,
            cap: MAX_ORDER_UNIT_PRICE,
        });
    }
    if quantity > MAX_ORDER_QUANTITY {
        return Err(MarketOrderBoundsError::QuantityExceedsCap {
            quantity,
            cap: MAX_ORDER_QUANTITY,
        });
    }
    match unit_price.checked_mul(quantity) {
        Some(gross_total) => Ok(OrderGrossQuote {
            unit_price,
            quantity,
            gross_total,
        }),
        None => Err(MarketOrderBoundsError::GrossOverflow),
    }
}

/// Settles a gross trade amount with clamped basis-point fee, guaranteeing
/// exact conservation `seller_net + fee == gross` with zero mint, loss, or overflow.
#[must_use]
pub const fn settle_trade_fee_pure(gross: u64, raw_fee_bps: u16) -> TradeFeeSettlement {
    let applied_fee_bps = clamp_market_fee_bps_pure(raw_fee_bps);
    let fee = (((gross as u128) * (applied_fee_bps as u128)) / (BPS_DENOMINATOR as u128)) as u64;
    let seller_net = gross - fee;
    TradeFeeSettlement {
        gross,
        fee,
        seller_net,
        applied_fee_bps,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_trade_fee_settlement_conserves_exact_gross() {
        let gross = kani::any::<u64>();
        let raw_fee_bps = kani::any::<u16>();
        let s = settle_trade_fee_pure(gross, raw_fee_bps);

        assert!(s.applied_fee_bps <= MAX_MARKET_FEE_BPS);
        assert!(s.fee <= gross);
        assert!(s.seller_net <= gross);
        assert_eq!((s.seller_net as u128) + (s.fee as u128), gross as u128);
    }

    #[kani::proof]
    fn prove_order_validation_bounds_and_overflow_safe() {
        let unit_price = kani::any::<u64>();
        let quantity = kani::any::<u64>();
        let res = validate_order_gross_pure(unit_price, quantity);
        let prod = (unit_price as u128) * (quantity as u128);
        let expected_ok = unit_price >= 1
            && unit_price <= MAX_ORDER_UNIT_PRICE
            && quantity >= 1
            && quantity <= MAX_ORDER_QUANTITY
            && prod <= (u64::MAX as u128);

        assert_eq!(res.is_ok(), expected_ok);
        if let Ok(quote) = res {
            assert_eq!(quote.gross_total as u128, prod);
        }
    }
}

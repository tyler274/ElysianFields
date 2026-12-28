//! G144.65 QA audit suite for `ef-currency-wars-market`:
//! - Order gross price/quantity caps and overflow rejection
//! - Exact trade fee settlement conservation (`seller_net + fee == gross`) across extreme inputs
//! - Market fee basis-point ceiling clamping (`0..=2_000` bps)

#![forbid(unsafe_code)]

use ef_currency_wars_market::{
    MAX_MARKET_FEE_BPS, MAX_ORDER_QUANTITY, MAX_ORDER_UNIT_PRICE, MarketOrderBoundsError,
    clamp_market_fee_bps_pure, settle_trade_fee_pure, validate_order_gross_pure,
};

#[test]
fn market_order_bounds_and_gross_overflow_guards_fail_closed() {
    assert!(matches!(
        validate_order_gross_pure(0, 10),
        Err(MarketOrderBoundsError::ZeroPrice)
    ));
    assert!(matches!(
        validate_order_gross_pure(10, 0),
        Err(MarketOrderBoundsError::ZeroQuantity)
    ));
    assert!(matches!(
        validate_order_gross_pure(MAX_ORDER_UNIT_PRICE + 1, 1),
        Err(MarketOrderBoundsError::PriceExceedsCap { .. })
    ));
    assert!(matches!(
        validate_order_gross_pure(1, MAX_ORDER_QUANTITY + 1),
        Err(MarketOrderBoundsError::QuantityExceedsCap { .. })
    ));
    let quote =
        validate_order_gross_pure(MAX_ORDER_UNIT_PRICE, MAX_ORDER_QUANTITY).expect("max valid");
    assert_eq!(quote.gross_total, MAX_ORDER_UNIT_PRICE * MAX_ORDER_QUANTITY);
}

#[test]
fn trade_fee_settlement_conserves_gross_and_clamps_fee_bps() {
    assert_eq!(clamp_market_fee_bps_pure(u16::MAX), MAX_MARKET_FEE_BPS);
    assert_eq!(clamp_market_fee_bps_pure(250), 250);

    for (gross, fee_bps) in [
        (0_u64, 0_u16),
        (1, 1_500),
        (10_000, 750),
        (999_999_999, 5_000),
        (u64::MAX, u16::MAX),
    ] {
        let s = settle_trade_fee_pure(gross, fee_bps);
        assert!(s.applied_fee_bps <= MAX_MARKET_FEE_BPS);
        assert_eq!(
            u128::from(s.seller_net) + u128::from(s.fee),
            u128::from(gross)
        );
    }
}

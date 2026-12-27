use ef_currency_wars_market::market_order_book_and_fee_bounds::{
    MARKET_BOUNDS_KANI_HARNESS_COUNT, MAX_MARKET_FEE_BPS, MAX_ORDER_QUANTITY, MAX_ORDER_UNIT_PRICE,
    MarketOrderBoundsError, clamp_market_fee_bps_pure, settle_trade_fee_pure,
    validate_order_gross_pure,
};

#[test]
fn order_validation_rejects_zero_cap_and_overflow_inputs() {
    assert_eq!(MARKET_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        validate_order_gross_pure(0, 10),
        Err(MarketOrderBoundsError::ZeroPrice)
    );
    assert_eq!(
        validate_order_gross_pure(10, 0),
        Err(MarketOrderBoundsError::ZeroQuantity)
    );
    assert_eq!(
        validate_order_gross_pure(MAX_ORDER_UNIT_PRICE + 1, 1),
        Err(MarketOrderBoundsError::PriceExceedsCap {
            price: MAX_ORDER_UNIT_PRICE + 1,
            cap: MAX_ORDER_UNIT_PRICE,
        })
    );
    assert_eq!(
        validate_order_gross_pure(1, MAX_ORDER_QUANTITY + 1),
        Err(MarketOrderBoundsError::QuantityExceedsCap {
            quantity: MAX_ORDER_QUANTITY + 1,
            cap: MAX_ORDER_QUANTITY,
        })
    );

    let ok = validate_order_gross_pure(250, 40).expect("valid order quote");
    assert_eq!(ok.gross_total, 10_000);
}

#[test]
fn trade_fee_settlement_clamps_fee_and_conserves_exact_gross() {
    assert_eq!(clamp_market_fee_bps_pure(u16::MAX), MAX_MARKET_FEE_BPS);
    assert_eq!(clamp_market_fee_bps_pure(500), 500);

    let s1 = settle_trade_fee_pure(1_000, 500);
    assert_eq!(s1.applied_fee_bps, 500);
    assert_eq!(s1.fee, 50);
    assert_eq!(s1.seller_net, 950);
    assert_eq!(s1.seller_net + s1.fee, s1.gross);

    let s_max = settle_trade_fee_pure(u64::MAX, u16::MAX);
    assert_eq!(s_max.applied_fee_bps, MAX_MARKET_FEE_BPS);
    assert_eq!(
        (s_max.seller_net as u128) + (s_max.fee as u128),
        u64::MAX as u128
    );
}

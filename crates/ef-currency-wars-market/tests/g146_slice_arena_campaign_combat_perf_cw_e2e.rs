//! G146 E2E coverage for `ef-currency-wars-market`: exact fee settlement
//! conservation (`seller_net + fee == gross`) and checked gross overflow guards.

#![forbid(unsafe_code)]

use ef_currency_wars_market::{
    MAX_MARKET_FEE_BPS, MAX_ORDER_QUANTITY, MAX_ORDER_UNIT_PRICE, MarketOrderBoundsError,
    settle_trade_fee_pure, validate_order_gross_pure,
};

#[test]
fn market_fee_settlement_conserves_exact_gross_without_overflow() {
    assert_eq!(
        validate_order_gross_pure(0, 10),
        Err(MarketOrderBoundsError::ZeroPrice)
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

    for gross in [0_u64, 1, 9_999, 1_000_000_000, u64::MAX] {
        for raw_fee in [0_u16, 250, MAX_MARKET_FEE_BPS, u16::MAX] {
            let s = settle_trade_fee_pure(gross, raw_fee);
            assert!(s.applied_fee_bps <= MAX_MARKET_FEE_BPS);
            assert_eq!(
                u128::from(s.seller_net) + u128::from(s.fee),
                u128::from(gross)
            );
        }
    }
}

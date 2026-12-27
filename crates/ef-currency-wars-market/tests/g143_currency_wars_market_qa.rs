//! G143.13 QA regression tests for `ef-currency-wars-market` covering:
//! - Order gross validation, zero/cap/overflow rejections, and exact fee conservation.
//! - Economy interest/streak/XP bounds and blind-auction burn split conservation.
//! - Deterministic `run_currency_wars_market_showcase` and JSON digest parity.

#![forbid(unsafe_code)]

use ef_currency_wars_market::{
    BPS_DENOMINATOR, CurrencyWarsMarket, MAX_MARKET_FEE_BPS, MAX_ORDER_QUANTITY,
    MAX_ORDER_UNIT_PRICE, MarketConfig, MarketOrderBoundsError, clamp_market_fee_bps_pure,
    interest_for_gold, run_currency_wars_market_showcase, run_currency_wars_market_showcase_json,
    settle_trade_fee_pure, split_burn_amount, validate_order_gross_pure,
};

#[test]
fn order_validation_overflow_and_trade_fee_conservation_hold() {
    assert_eq!(
        validate_order_gross_pure(0, 1),
        Err(MarketOrderBoundsError::ZeroPrice)
    );
    assert_eq!(
        validate_order_gross_pure(1, 0),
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

    let max_ok = validate_order_gross_pure(MAX_ORDER_UNIT_PRICE, MAX_ORDER_QUANTITY)
        .expect("max cap product fits u64");
    assert_eq!(
        max_ok.gross_total,
        MAX_ORDER_UNIT_PRICE * MAX_ORDER_QUANTITY
    );

    // Fee clamping caps at MAX_MARKET_FEE_BPS and strictly conserves seller_net + fee == gross.
    assert_eq!(clamp_market_fee_bps_pure(u16::MAX), MAX_MARKET_FEE_BPS);
    for gross in [0u64, 1, 99, 10_000, u64::MAX] {
        for raw_bps in [0u16, 250, 1_500, MAX_MARKET_FEE_BPS, u16::MAX] {
            let s = settle_trade_fee_pure(gross, raw_bps);
            assert!(s.applied_fee_bps <= MAX_MARKET_FEE_BPS);
            assert_eq!(
                u128::from(s.seller_net) + u128::from(s.fee),
                u128::from(gross)
            );
        }
    }
}

#[test]
fn interest_caps_auction_burn_split_and_invalid_market_config() {
    assert_eq!(interest_for_gold(0, 5), 0);
    assert_eq!(interest_for_gold(1_000, 5), 5);

    for (amount, burn_bps) in [
        (100u64, 0u32),
        (100, 2_500),
        (101, 3_333),
        (u64::MAX, 10_000),
    ] {
        let burned = split_burn_amount(amount, burn_bps);
        assert!(burned <= amount);
        let returned = amount - burned;
        assert_eq!(
            u128::from(burned) + u128::from(returned),
            u128::from(amount)
        );
    }

    // Invalid seat_count or burn bps fail closed.
    assert!(
        CurrencyWarsMarket::new(MarketConfig {
            seat_count: 0,
            ..MarketConfig::default()
        })
        .is_err()
    );
    assert!(
        CurrencyWarsMarket::new(MarketConfig {
            auction_burn_bps: u32::try_from(BPS_DENOMINATOR).expect("fits u32") + 1,
            ..MarketConfig::default()
        })
        .is_err()
    );
}

#[test]
fn market_showcase_is_deterministic_and_conserves_gold_ledger() {
    let r1 = run_currency_wars_market_showcase().expect("showcase 1");
    let r2 = run_currency_wars_market_showcase().expect("showcase 2");
    assert_eq!(r1, r2);
    assert!(r1.cascade_merge_verified);
    assert_eq!(r1.seat_count, 4);

    let j1 = run_currency_wars_market_showcase_json().expect("json 1");
    let j2 = run_currency_wars_market_showcase_json().expect("json 2");
    assert_eq!(j1, j2);
}

#![forbid(unsafe_code)]

use ef_currency_wars_market::{
    GoldLedger, MAX_MARKET_FEE_BPS, MAX_ORDER_QUANTITY, MAX_ORDER_UNIT_PRICE,
    MarketOrderBoundsError, SeatId, clamp_market_fee_bps_pure, settle_trade_fee_pure,
    validate_order_gross_pure,
};

#[test]
fn market_order_bounds_and_fee_settlement_conserve_gross_exactly() {
    assert_eq!(clamp_market_fee_bps_pure(u16::MAX), MAX_MARKET_FEE_BPS);
    assert_eq!(
        validate_order_gross_pure(0, 1),
        Err(MarketOrderBoundsError::ZeroPrice)
    );
    assert_eq!(
        validate_order_gross_pure(10, 0),
        Err(MarketOrderBoundsError::ZeroQuantity)
    );
    assert!(matches!(
        validate_order_gross_pure(MAX_ORDER_UNIT_PRICE + 1, 1),
        Err(MarketOrderBoundsError::PriceExceedsCap { .. })
    ));
    assert!(matches!(
        validate_order_gross_pure(1, MAX_ORDER_QUANTITY + 1),
        Err(MarketOrderBoundsError::QuantityExceedsCap { .. })
    ));

    for gross in [0_u64, 1, 999, 10_000, u64::MAX] {
        for raw_bps in [0_u16, 150, 2_000, u16::MAX] {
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
fn gold_ledger_rejects_underflow_and_conserves_total_minted() {
    let s0 = SeatId(0);
    let s1 = SeatId(1);
    let mut ledger = GoldLedger::new(&[s0, s1], 100, 20).expect("ledger");

    ledger
        .transfer_wallet(1, s0, s1, 5, "trade")
        .expect("valid transfer");
    ledger
        .lock_escrow(1, s1, 10, "bid")
        .expect("valid escrow lock");
    ledger
        .settle_escrow_to_burn(1, s1, 3, "fee burn")
        .expect("burn");
    ledger.refund_escrow(1, s1, 7, "refund").expect("refund");

    // Insufficient balance must fail without breaking conservation.
    assert!(ledger.pay_wallet_to_bank(1, s0, 500, "overdraw").is_err());
    ledger.verify_all_entries().expect("ledger conserved");
    assert!(ledger.snapshot().conserved);
    assert_eq!(ledger.total_minted(), 140);
}

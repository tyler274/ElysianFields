#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-currency-wars-market`.
//!
//! Covers order quote and fee/tax conservation exact boundaries, blind auction
//! validation/unsold/100%-burn paths, ledger error guards and genesis overflow,
//! Star-Merge/equipment/bond/pool bounds, and deterministic state/report digest
//! parity and sensitivity.

use std::collections::BTreeMap;

use ef_currency_wars_market::{
    AuctionLot, BASE_BENCH_SLOTS, BPS_DENOMINATOR, BlindAuction, BondTier, BondTrait,
    CurrencyWarsMarket, EquipmentComponent, GoldLedger, MARKET_BOUNDS_KANI_HARNESS_COUNT,
    MAX_EQUIPMENT_SLOTS, MAX_MARKET_FEE_BPS, MAX_ORDER_QUANTITY, MAX_ORDER_UNIT_PRICE,
    MarketConfig, MarketError, MarketOrderBoundsError, OrderGrossQuote, PlayerBoard, SeatId,
    SharedUnitPool, StarRank, TradeFeeSettlement, UnitPosition, clamp_market_fee_bps_pure,
    default_unit_pool, run_currency_wars_market_showcase, settle_trade_fee_pure, split_burn_amount,
    synthesize_components, validate_order_gross_pure,
};

#[test]
fn order_book_quotes_fee_conservation_and_burn_split_exact_bounds() {
    assert_eq!(MARKET_BOUNDS_KANI_HARNESS_COUNT, 2);

    // Exact upper boundaries succeed without overflowing u64.
    let max_price = validate_order_gross_pure(MAX_ORDER_UNIT_PRICE, 1).expect("max price");
    assert_eq!(max_price.gross_total, MAX_ORDER_UNIT_PRICE);
    let max_qty = validate_order_gross_pure(1, MAX_ORDER_QUANTITY).expect("max qty");
    assert_eq!(max_qty.gross_total, MAX_ORDER_QUANTITY);
    let max_both =
        validate_order_gross_pure(MAX_ORDER_UNIT_PRICE, MAX_ORDER_QUANTITY).expect("max both");
    assert_eq!(
        max_both.gross_total,
        MAX_ORDER_UNIT_PRICE * MAX_ORDER_QUANTITY
    );
    assert_eq!(
        validate_order_gross_pure(0, MAX_ORDER_QUANTITY),
        Err(MarketOrderBoundsError::ZeroPrice)
    );
    assert_eq!(
        validate_order_gross_pure(MAX_ORDER_UNIT_PRICE, 0),
        Err(MarketOrderBoundsError::ZeroQuantity)
    );

    // Quote JSON round-trip.
    let q_json = serde_json::to_string(&max_both).expect("encode quote");
    let q_back: OrderGrossQuote = serde_json::from_str(&q_json).expect("decode quote");
    assert_eq!(q_back, max_both);

    // Fee clamping and exact seller_net + fee == gross conservation.
    assert_eq!(clamp_market_fee_bps_pure(0), 0);
    assert_eq!(
        clamp_market_fee_bps_pure(MAX_MARKET_FEE_BPS),
        MAX_MARKET_FEE_BPS
    );
    assert_eq!(
        clamp_market_fee_bps_pure(MAX_MARKET_FEE_BPS + 1),
        MAX_MARKET_FEE_BPS
    );

    for (gross, raw_bps, expected_fee) in [
        (0_u64, u16::MAX, 0_u64),
        (1, MAX_MARKET_FEE_BPS, 0),
        (5, MAX_MARKET_FEE_BPS, 1),
        (10_000, MAX_MARKET_FEE_BPS, 2_000),
        (u64::MAX, 0, 0),
    ] {
        let s = settle_trade_fee_pure(gross, raw_bps);
        assert_eq!(s.fee, expected_fee);
        assert_eq!(
            u128::from(s.seller_net) + u128::from(s.fee),
            u128::from(gross)
        );
        assert!(s.applied_fee_bps <= MAX_MARKET_FEE_BPS);
    }

    let sample_s = settle_trade_fee_pure(999, 1_250);
    let s_json = serde_json::to_string(&sample_s).expect("encode settlement");
    let s_back: TradeFeeSettlement = serde_json::from_str(&s_json).expect("decode settlement");
    assert_eq!(s_back, sample_s);

    // split_burn_amount widens to u128 safely across u64::MAX.
    assert_eq!(split_burn_amount(u64::MAX, 0), 0);
    assert_eq!(
        split_burn_amount(u64::MAX, u32::try_from(BPS_DENOMINATOR).expect("fits")),
        u64::MAX
    );
    let qtr = split_burn_amount(u64::MAX, 2_500);
    assert_eq!(qtr, u64::MAX / 4);
}

#[test]
fn blind_auction_validation_unsold_lot_and_full_burn_conservation() {
    let unit = default_unit_pool()[0].clone();
    let lot = |id: &str, reserve: u64| AuctionLot {
        lot_id: id.to_owned(),
        unit: unit.clone(),
        reserve_price: reserve,
        bonus_component: None,
    };

    // Validation rejections.
    assert!(matches!(
        BlindAuction::open(1, vec![lot("a", 1)], 10_001),
        Err(MarketError::InvalidConfig(_))
    ));
    assert!(matches!(
        BlindAuction::open(1, vec![], 0),
        Err(MarketError::InvalidConfig(_))
    ));
    assert!(matches!(
        BlindAuction::open(1, vec![lot("   ", 1)], 0),
        Err(MarketError::InvalidConfig(_))
    ));
    assert!(matches!(
        BlindAuction::open(1, vec![lot("a", 0)], 0),
        Err(MarketError::InvalidConfig(_))
    ));
    assert!(matches!(
        BlindAuction::open(1, vec![lot("a", 2), lot("a", 3)], 0),
        Err(MarketError::InvalidConfig(_))
    ));

    // Auction lifecycle guards and unsold lot settlement.
    let mut market = CurrencyWarsMarket::new(MarketConfig {
        seed: 77,
        seat_count: 4,
        initial_bank: 1_000,
        initial_wallet_gold: 20,
        initial_hp: 100,
        auction_burn_bps: 10_000,
    })
    .expect("market init");
    assert!(!market.is_auction_open());
    assert_eq!(
        market.submit_bid(SeatId(0), "a", 5),
        Err(MarketError::AuctionNotOpen)
    );
    assert_eq!(market.settle_auction(), Err(MarketError::AuctionNotOpen));
    assert_eq!(market.cancel_auction(), Err(MarketError::AuctionNotOpen));

    market
        .open_auction(vec![lot("unsold", 5), lot("burned", 5)])
        .expect("open auction");
    assert!(market.is_auction_open());
    assert_eq!(
        market.open_auction(vec![lot("dup", 1)]),
        Err(MarketError::AuctionAlreadyOpen)
    );
    assert_eq!(
        market.submit_bid(SeatId(9), "burned", 5),
        Err(MarketError::SeatNotFound { seat: SeatId(9) })
    );

    market.submit_bid(SeatId(1), "burned", 12).expect("bid 12");
    let settlement = market.settle_auction().expect("settle");
    assert!(!market.is_auction_open());
    assert_eq!(settlement.total_burned, 12);
    assert_eq!(settlement.total_settled_to_bank, 0);
    assert_eq!(settlement.total_refunded, 0);
    assert_eq!(market.ledger().burned_total(), 12);
    assert_eq!(market.ledger().bank_balance(), 1_000);
    assert!(market.ledger().verify_all_entries().is_ok());

    let unsold = settlement
        .outcomes
        .iter()
        .find(|o| o.lot_id == "unsold")
        .expect("unsold outcome");
    assert_eq!(unsold.winner, None);
    assert_eq!(unsold.winning_bid, 0);
    assert!(unsold.awarded_unit.is_none());
    assert!(unsold.refunded_bids.is_empty());

    // Empty seat_hp falls back cleanly without panicking inside raw BlindAuction::settle.
    let mut raw_ledger = GoldLedger::new(&[SeatId(0), SeatId(1)], 500, 10).expect("raw ledger");
    let mut raw_auction = BlindAuction::open(2, vec![lot("tie", 3)], 0).expect("open raw");
    raw_auction
        .submit_bid(&mut raw_ledger, SeatId(0), "tie", 5)
        .expect("s0");
    raw_auction
        .submit_bid(&mut raw_ledger, SeatId(1), "tie", 5)
        .expect("s1");
    let raw_settle = raw_auction
        .settle(&mut raw_ledger, 99, &BTreeMap::new())
        .expect("settle raw");
    assert!(raw_settle.outcomes[0].winner.is_some());
    assert!(raw_ledger.verify_all_entries().is_ok());
}

#[test]
fn ledger_bounds_star_merge_equipment_pool_and_bond_invariants() {
    // Genesis validation and overflow guard.
    assert_eq!(
        GoldLedger::new(&[], 0, 0),
        Err(MarketError::InvalidSeatCount { count: 0 })
    );
    let nine_seats: Vec<SeatId> = (0..9).map(SeatId).collect();
    assert_eq!(
        GoldLedger::new(&nine_seats, 0, 0),
        Err(MarketError::InvalidSeatCount { count: 9 })
    );
    assert_eq!(
        GoldLedger::new(&[SeatId(0), SeatId(0)], 0, 0),
        Err(MarketError::DuplicateSeat { seat: SeatId(0) })
    );
    assert_eq!(
        GoldLedger::new(&[SeatId(0)], u64::MAX, 1),
        Err(MarketError::Overflow("genesis total_minted"))
    );

    let mut ledger = GoldLedger::new(&[SeatId(0), SeatId(1)], 10, 15).expect("ledger");
    assert_eq!(
        ledger.pay_bank_to_wallet(1, SeatId(0), 0, "z"),
        Err(MarketError::ZeroAmount)
    );
    assert_eq!(
        ledger.pay_wallet_to_bank(1, SeatId(0), 0, "z"),
        Err(MarketError::ZeroAmount)
    );
    assert_eq!(
        ledger.pay_wallet_to_burn(1, SeatId(0), 0, "z"),
        Err(MarketError::ZeroAmount)
    );
    assert_eq!(
        ledger.transfer_wallet(1, SeatId(0), SeatId(0), 5, "self"),
        Err(MarketError::SelfTransfer { seat: SeatId(0) })
    );
    assert_eq!(
        ledger.pay_bank_to_wallet(1, SeatId(0), 11, "over"),
        Err(MarketError::BankInsufficient {
            required: 11,
            available: 10
        })
    );
    assert_eq!(
        ledger.refund_escrow(1, SeatId(0), 1, "no escrow"),
        Err(MarketError::EscrowInsufficient {
            seat: SeatId(0),
            required: 1,
            available: 0
        })
    );
    ledger
        .pay_wallet_to_burn(1, SeatId(0), 4, "sink")
        .expect("burn");
    assert_eq!(ledger.burned_total(), 4);
    assert_eq!(ledger.wallet_balance(SeatId(0)).expect("bal"), 11);
    assert!(ledger.verify_all_entries().is_ok());

    // StarRank sell values for cost 1 vs cost > 1.
    assert_eq!(StarRank::sell_value(1, StarRank::One), 1);
    assert_eq!(StarRank::sell_value(1, StarRank::Two), 3);
    assert_eq!(StarRank::sell_value(1, StarRank::Three), 9);
    assert_eq!(StarRank::sell_value(2, StarRank::One), 2);
    assert_eq!(StarRank::sell_value(2, StarRank::Two), 5);
    assert_eq!(StarRank::sell_value(2, StarRank::Three), 17);

    // Equipment slot cap, remove_unit stash return, move_unit deployment/bench caps.
    let pool_tpls = default_unit_pool();
    let mut board = PlayerBoard::new();
    let r = board
        .grant_unit_and_merge(pool_tpls[0].clone(), BASE_BENCH_SLOTS, 1)
        .expect("grant");
    let item = synthesize_components(EquipmentComponent::Blade, EquipmentComponent::Core);
    for _ in 0..MAX_EQUIPMENT_SLOTS {
        board
            .equip_item(r.unit_instance_id, item.clone())
            .expect("equip");
    }
    assert!(matches!(
        board.equip_item(r.unit_instance_id, item),
        Err(MarketError::InvalidConfig(_))
    ));
    assert_eq!(
        board.move_unit(r.unit_instance_id, UnitPosition::Bench, 1, BASE_BENCH_SLOTS),
        Ok(())
    );
    board
        .move_unit(
            r.unit_instance_id,
            UnitPosition::OnField,
            1,
            BASE_BENCH_SLOTS,
        )
        .expect("deploy");
    let r2 = board
        .grant_unit_and_merge(pool_tpls[1].clone(), BASE_BENCH_SLOTS, 1)
        .expect("grant 2");
    assert_eq!(
        board.move_unit(
            r2.unit_instance_id,
            UnitPosition::OnField,
            1,
            BASE_BENCH_SLOTS
        ),
        Err(MarketError::DeploymentCapReached { capacity: 1 })
    );
    let _ = board.remove_unit(r.unit_instance_id).expect("remove");
    assert_eq!(board.equipment_stash.len(), MAX_EQUIPMENT_SLOTS);
    assert_eq!(
        board.remove_unit(999_999),
        Err(MarketError::UnitNotFound {
            instance_id: 999_999
        })
    );

    // Shared pool depletion and return.
    let mut small_pool = SharedUnitPool::from_templates(vec![pool_tpls[0].clone()]);
    let initial = small_pool.remaining_copies(&pool_tpls[0].unit_id);
    for _ in 0..initial {
        let _ = small_pool
            .take_copy(&pool_tpls[0].unit_id)
            .expect("take copy");
    }
    assert_eq!(
        small_pool.take_copy(&pool_tpls[0].unit_id),
        Err(MarketError::UnitPoolDepleted {
            unit_id: pool_tpls[0].unit_id.clone()
        })
    );
    small_pool.return_copies(&pool_tpls[0].unit_id, 2);
    assert_eq!(small_pool.remaining_copies(&pool_tpls[0].unit_id), 2);

    // Bond enum completeness and tier thresholds.
    assert_eq!(BondTrait::ALL.len(), 8);
    assert_eq!(BondTier::Inactive.next_threshold(), Some(2));
    assert_eq!(BondTier::Bronze.next_threshold(), Some(4));
    assert_eq!(BondTier::Silver.next_threshold(), Some(6));
    assert_eq!(BondTier::Gold.next_threshold(), None);
    assert!(BondTier::Gold.power_bonus_pct() > BondTier::Silver.power_bonus_pct());
    assert!(BondTier::Gold.shield_bonus_bps() > BondTier::Silver.shield_bonus_bps());
}

#[test]
fn deterministic_state_digest_shop_guards_and_showcase_parity() {
    let mut m1 = CurrencyWarsMarket::new_pod_4p(0xCAFE_1234, 5_000, 30).expect("m1");
    let m2 = CurrencyWarsMarket::new_pod_4p(0xCAFE_1234, 5_000, 30).expect("m2");
    let m3 = CurrencyWarsMarket::new_pod_4p(0xCAFE_1235, 5_000, 30).expect("m3");
    assert_eq!(m1.state_digest(), m2.state_digest());
    assert_ne!(m1.state_digest(), m3.state_digest());

    // Invalid and already-sold shop slots fail closed.
    assert_eq!(
        m1.buy_shop_offer(SeatId(0), 99),
        Err(MarketError::InvalidShopSlot { slot: 99 })
    );
    let _ = m1.buy_shop_offer(SeatId(0), 0).expect("buy slot 0");
    assert_eq!(
        m1.buy_shop_offer(SeatId(0), 0),
        Err(MarketError::OfferAlreadySold { slot: 0 })
    );

    // Digest reacts to round advancement, HP updates, and auction open.
    let d_before = m1.state_digest();
    m1.advance_round();
    let d_round = m1.state_digest();
    assert_ne!(d_before, d_round);
    m1.set_seat_hp(SeatId(1), 50).expect("set hp");
    let d_hp = m1.state_digest();
    assert_ne!(d_round, d_hp);
    m1.open_auction(vec![AuctionLot {
        lot_id: "lot-d".to_owned(),
        unit: default_unit_pool()[0].clone(),
        reserve_price: 3,
        bonus_component: None,
    }])
    .expect("open auction");
    assert_ne!(d_hp, m1.state_digest());

    // Showcase report parity and all_checks_passed.
    let r1 = run_currency_wars_market_showcase().expect("showcase 1");
    let r2 = run_currency_wars_market_showcase().expect("showcase 2");
    assert_eq!(r1, r2);
    assert_eq!(r1.report_digest, r2.report_digest);
    assert!(r1.all_checks_passed);
    assert!(r1.ledger_conserved_every_tx);
    assert!(r1.zero_floats_guaranteed);
}

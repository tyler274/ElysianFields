#![forbid(unsafe_code)]
//! Regression tests for Currency Wars market security, integer bounds, and atomicity audit.

use std::collections::BTreeMap;

use ef_currency_wars_market::{
    AuctionLot, BPS_DENOMINATOR, BlindAuction, CurrencyWarsMarket, GoldLedger, MarketConfig,
    MarketError, MarketRng, PlayerBoard, RosterUnit, SeatId, SharedUnitPool, StarRank,
    SynthesizedItem, UnitPosition, default_unit_pool, interest_tier_table, split_burn_amount,
};

#[test]
fn interest_tier_table_clamps_extreme_cap_without_oom() {
    let tiers = interest_tier_table(u64::MAX);
    assert_eq!(tiers.len(), 10_001);
    assert_eq!(tiers[0].min_gold, 0);
    assert_eq!(tiers[0].max_gold_inclusive, Some(9));
    assert_eq!(tiers[0].interest_gold, 0);

    let last = tiers.last().expect("table is non-empty");
    assert_eq!(last.interest_gold, 10_000);
    assert_eq!(last.max_gold_inclusive, None);

    let small = interest_tier_table(5);
    assert_eq!(small.len(), 6);
    assert_eq!(small[5].max_gold_inclusive, None);
}

#[test]
fn split_burn_amount_clamps_bps_and_tampered_auction_settle_fails_closed() {
    assert_eq!(split_burn_amount(100, u32::MAX), 100);
    assert_eq!(split_burn_amount(u64::MAX, u32::MAX), u64::MAX);
    assert_eq!(split_burn_amount(u64::MAX, 25_000), u64::MAX);

    let seats = [SeatId(0), SeatId(1)];
    let mut ledger = GoldLedger::new(&seats, 1_000, 100).expect("ledger");
    let pool = default_unit_pool();
    let mut auction = BlindAuction::open(
        1,
        vec![AuctionLot {
            lot_id: "lot-1".to_owned(),
            unit: pool[0].clone(),
            reserve_price: 5,
            bonus_component: None,
        }],
        2_500,
    )
    .expect("auction");
    auction
        .submit_bid(&mut ledger, SeatId(0), "lot-1", 40)
        .expect("bid");

    // Tamper burn_bps via JSON round-trip to bypass BlindAuction::open validation.
    let mut val = serde_json::to_value(&auction).expect("serialize auction");
    val["burn_bps"] = serde_json::json!(BPS_DENOMINATOR + 500);
    let tampered: BlindAuction = serde_json::from_value(val).expect("deserialize auction");

    let mut hp = BTreeMap::new();
    let _ = hp.insert(SeatId(0), 100);
    let _ = hp.insert(SeatId(1), 100);
    let pre_escrow = ledger.escrow_balance(SeatId(0)).expect("escrow");
    let pre_bank = ledger.bank_balance();
    let pre_burned = ledger.burned_total();

    let err = tampered.settle(&mut ledger, 7, &hp);
    assert!(matches!(err, Err(MarketError::InvalidConfig(_))));
    assert_eq!(
        ledger.escrow_balance(SeatId(0)).expect("escrow"),
        pre_escrow
    );
    assert_eq!(ledger.bank_balance(), pre_bank);
    assert_eq!(ledger.burned_total(), pre_burned);
    ledger.assert_conserved().expect("conserved");

    // Same fail-closed check via CurrencyWarsMarket preserves active_auction.
    let mut market = CurrencyWarsMarket::new(MarketConfig::default()).expect("market");
    market
        .open_auction(vec![AuctionLot {
            lot_id: "lot-m".to_owned(),
            unit: pool[0].clone(),
            reserve_price: 5,
            bonus_component: None,
        }])
        .expect("open");
    market
        .submit_bid(SeatId(0), "lot-m", 10)
        .expect("submit bid");
    let mut mval = serde_json::to_value(&market).expect("serialize market");
    mval["active_auction"]["burn_bps"] = serde_json::json!(BPS_DENOMINATOR + 1);
    let mut tampered_market: CurrencyWarsMarket =
        serde_json::from_value(mval).expect("deserialize market");
    assert!(matches!(
        tampered_market.settle_auction(),
        Err(MarketError::InvalidConfig(_))
    ));
    assert!(tampered_market.is_auction_open());
    tampered_market.assert_conserved().expect("conserved");
}

#[test]
fn recompute_stats_saturates_equipment_bonuses_without_overflow() {
    let mut unit = RosterUnit {
        instance_id: 1,
        unit_id: "probe".to_owned(),
        name: "Probe".to_owned(),
        cost: 1,
        star: StarRank::One,
        position: UnitPosition::Bench,
        traits: Vec::new(),
        base_attack: 50,
        base_hp: 100,
        effective_attack: 50,
        effective_hp: 100,
        equipment: vec![
            SynthesizedItem {
                recipe_id: "extreme+a".to_owned(),
                name: "Extreme A".to_owned(),
                attack_bonus: u32::MAX / 2 + 100,
                hp_bonus: u32::MAX,
                gold_bonus: 0,
            },
            SynthesizedItem {
                recipe_id: "extreme+b".to_owned(),
                name: "Extreme B".to_owned(),
                attack_bonus: u32::MAX / 2 + 100,
                hp_bonus: 500,
                gold_bonus: 0,
            },
        ],
    };

    unit.recompute_stats();
    assert_eq!(unit.effective_attack, u32::MAX);
    assert_eq!(unit.effective_hp, u32::MAX);

    let mut board = PlayerBoard::new();
    let empty_pool = SharedUnitPool::from_templates(Vec::new());
    let mut rng = MarketRng::new(1);
    assert!(empty_pool.is_empty());
    assert!(matches!(
        board.roll_offers(3, &empty_pool, &mut rng),
        Err(MarketError::EmptyUnitPool)
    ));
}

#[test]
fn roll_shop_on_empty_deserialized_pool_preserves_gold_and_free_rolls() {
    let market = CurrencyWarsMarket::new(MarketConfig {
        seed: 42,
        seat_count: 4,
        initial_bank: 5_000,
        initial_wallet_gold: 20,
        initial_hp: 100,
        auction_burn_bps: 2_500,
    })
    .expect("market");

    let mut val = serde_json::to_value(&market).expect("serialize");
    val["pool"]["templates"] = serde_json::json!({});
    val["pool"]["remaining"] = serde_json::json!({});
    val["seats"]["0"]["economy"]["free_rolls"] = serde_json::json!(1);

    let mut tampered: CurrencyWarsMarket = serde_json::from_value(val).expect("deserialize");
    let pre_gold = tampered.ledger().wallet_balance(SeatId(0)).expect("gold");
    let err = tampered.roll_shop(SeatId(0));
    assert_eq!(err, Err(MarketError::EmptyUnitPool));
    assert_eq!(
        tampered.ledger().wallet_balance(SeatId(0)).expect("gold"),
        pre_gold
    );
    assert_eq!(
        tampered.seat(SeatId(0)).expect("seat").economy.free_rolls,
        1
    );

    // Also verify paid roll path (free_rolls == 0) preserves wallet gold.
    tampered
        .seat_mut(SeatId(0))
        .expect("seat_mut")
        .economy
        .free_rolls = 0;
    let err_paid = tampered.roll_shop(SeatId(0));
    assert_eq!(err_paid, Err(MarketError::EmptyUnitPool));
    assert_eq!(
        tampered.ledger().wallet_balance(SeatId(0)).expect("gold"),
        pre_gold
    );
    tampered.assert_conserved().expect("conserved");
}

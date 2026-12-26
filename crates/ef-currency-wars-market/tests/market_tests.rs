//! Integration tests for `ef-currency-wars-market`.

use std::collections::BTreeMap;

use ef_currency_wars_market::{
    AuctionLot, BASE_BENCH_SLOTS, BASE_ROUND_INCOME, BondTier, BondTrait, CurrencyWarsMarket,
    DEFAULT_INTEREST_CAP, EquipmentComponent, GoldLedger, MAX_EQUIPMENT_SLOTS, MAX_LEVEL,
    MIN_LEVEL, MarketConfig, MarketError, MarketRng, POD_SEAT_COUNT, PlayerBoard, PlayerEconomy,
    ROLL_COST_GOLD, RefreshOutcome, RoundOutcome, SHOP_SLOTS, SeatId, SharedUnitPool, StarRank,
    StreakState, TieBreakRule, UnitPosition, XP_COST_GOLD, default_copies_for_tier,
    default_unit_pool, evaluate_bonds, interest_for_gold, interest_tier_table, level_odds,
    pick_cost_tier, run_currency_wars_market_showcase, run_currency_wars_market_showcase_json,
    split_burn_amount, streak_bonus_for, synthesize_components, xp_to_next_level,
};

#[test]
fn interest_tiers_step_every_10_gold_and_cap_cleanly() {
    assert_eq!(interest_for_gold(0, DEFAULT_INTEREST_CAP), 0);
    assert_eq!(interest_for_gold(9, DEFAULT_INTEREST_CAP), 0);
    assert_eq!(interest_for_gold(10, DEFAULT_INTEREST_CAP), 1);
    assert_eq!(interest_for_gold(19, DEFAULT_INTEREST_CAP), 1);
    assert_eq!(interest_for_gold(20, DEFAULT_INTEREST_CAP), 2);
    assert_eq!(interest_for_gold(30, DEFAULT_INTEREST_CAP), 3);
    assert_eq!(interest_for_gold(49, DEFAULT_INTEREST_CAP), 4);
    assert_eq!(interest_for_gold(50, DEFAULT_INTEREST_CAP), 5);
    assert_eq!(interest_for_gold(999, DEFAULT_INTEREST_CAP), 5);

    let tiers = interest_tier_table(DEFAULT_INTEREST_CAP);
    assert_eq!(tiers.len(), 6);
    assert_eq!(tiers[0].min_gold, 0);
    assert_eq!(tiers[0].max_gold_inclusive, Some(9));
    assert_eq!(tiers[5].min_gold, 50);
    assert_eq!(tiers[5].max_gold_inclusive, None);
    assert_eq!(tiers[5].interest_gold, 5);
}

#[test]
fn interest_cap_upgrade_raises_payout_without_breaking_conservation() {
    let mut market = CurrencyWarsMarket::new_pod_4p(7, 5_000, 80).unwrap();
    let s0 = SeatId(0);
    let default_income = market
        .settle_round_income(s0, RoundOutcome::Victory)
        .unwrap();
    assert_eq!(default_income.base, BASE_ROUND_INCOME);
    assert_eq!(default_income.interest, 5);
    assert_eq!(default_income.streak_bonus, 0);
    assert_eq!(default_income.total, 10);

    market.seat_mut(s0).unwrap().economy.raise_interest_cap(3);
    let upgraded_income = market
        .settle_round_income(s0, RoundOutcome::Victory)
        .unwrap();
    assert_eq!(upgraded_income.interest, 8);
    assert_eq!(upgraded_income.streak_bonus, 1);
    assert_eq!(upgraded_income.total, BASE_ROUND_INCOME + 8 + 1);
    assert!(market.ledger().verify_all_entries().is_ok());
}

#[test]
fn streak_bonus_tiers_win_and_loss_reset_on_flip() {
    let mut s = StreakState::Neutral;
    assert_eq!(streak_bonus_for(s), 0);

    s = s.advance(RoundOutcome::Victory);
    assert_eq!(s, StreakState::WinStreak(1));
    assert_eq!(streak_bonus_for(s), 0);

    s = s.advance(RoundOutcome::Victory);
    assert_eq!(streak_bonus_for(s), 1);

    s = s.advance(RoundOutcome::Victory);
    assert_eq!(streak_bonus_for(s), 1);

    s = s.advance(RoundOutcome::Victory);
    assert_eq!(streak_bonus_for(s), 2);

    s = s.advance(RoundOutcome::Victory);
    assert_eq!(streak_bonus_for(s), 3);

    s = s.advance(RoundOutcome::Defeat);
    assert_eq!(s, StreakState::LossStreak(1));
    assert_eq!(streak_bonus_for(s), 0);

    for _ in 0..4 {
        s = s.advance(RoundOutcome::Defeat);
    }
    assert_eq!(s, StreakState::LossStreak(5));
    assert_eq!(streak_bonus_for(s), 3);
}

#[test]
fn level_odds_sum_to_100_and_clamp_out_of_range() {
    for lvl in 0..=15 {
        let odds = level_odds(lvl);
        let sum: u16 = odds.into_iter().map(u16::from).sum();
        assert_eq!(sum, 100, "level {lvl} odds must sum to 100");
    }
    assert_eq!(level_odds(0), level_odds(MIN_LEVEL));
    assert_eq!(level_odds(2), level_odds(MIN_LEVEL));
    assert_eq!(level_odds(99), level_odds(MAX_LEVEL));

    assert_eq!(pick_cost_tier(0, level_odds(3)), 1);
    assert_eq!(pick_cost_tier(74, level_odds(3)), 1);
    assert_eq!(pick_cost_tier(75, level_odds(3)), 2);
    assert_eq!(pick_cost_tier(99, level_odds(3)), 2);
    assert_eq!(pick_cost_tier(99, level_odds(10)), 5);
}

#[test]
fn shop_roll_odds_distribution_matches_level_deterministically() {
    let pool = SharedUnitPool::default_pod_pool();
    let mut rng_a = MarketRng::new(0xdead_beef);
    let mut rng_b = MarketRng::new(0xdead_beef);
    let mut board_a = PlayerBoard::new();
    let mut board_b = PlayerBoard::new();

    let mut tier_counts_lv3 = [0usize; 5];
    let mut tier_counts_lv10 = [0usize; 5];

    for _ in 0..100 {
        board_a.roll_offers(3, &pool, &mut rng_a).unwrap();
        board_b.roll_offers(3, &pool, &mut rng_b).unwrap();
        assert_eq!(board_a.offers, board_b.offers);
        assert_eq!(board_a.offers.len(), SHOP_SLOTS);
        for offer in &board_a.offers {
            tier_counts_lv3[(offer.unit.cost - 1) as usize] += 1;
        }
    }
    // Level 3 must never roll tiers 3, 4, or 5.
    assert_eq!(tier_counts_lv3[2], 0);
    assert_eq!(tier_counts_lv3[3], 0);
    assert_eq!(tier_counts_lv3[4], 0);
    assert!(tier_counts_lv3[0] > tier_counts_lv3[1]);

    for _ in 0..200 {
        board_a.roll_offers(10, &pool, &mut rng_a).unwrap();
        for offer in &board_a.offers {
            tier_counts_lv10[(offer.unit.cost - 1) as usize] += 1;
        }
    }
    // Level 10 produces all five tiers, weighted toward tiers 4 and 5.
    assert!(tier_counts_lv10[3] > 150);
    assert!(tier_counts_lv10[4] > 120);
}

#[test]
fn shop_roll_respects_lock_and_free_rolls() {
    let mut market = CurrencyWarsMarket::new_pod_4p(11, 5_000, 10).unwrap();
    let s0 = SeatId(0);
    let initial_offers = market.seat(s0).unwrap().board.offers.clone();

    market.seat_mut(s0).unwrap().economy.shop_locked = true;
    assert_eq!(market.roll_shop(s0).unwrap(), RefreshOutcome::SkippedLocked);
    assert_eq!(market.seat(s0).unwrap().board.offers, initial_offers);
    assert_eq!(market.ledger().wallet_balance(s0).unwrap(), 10);

    market.seat_mut(s0).unwrap().economy.shop_locked = false;
    market.seat_mut(s0).unwrap().economy.free_rolls = 1;
    assert_eq!(market.roll_shop(s0).unwrap(), RefreshOutcome::RefreshedFree);
    assert_eq!(market.ledger().wallet_balance(s0).unwrap(), 10);
    assert_eq!(market.seat(s0).unwrap().economy.free_rolls, 0);

    assert_eq!(market.roll_shop(s0).unwrap(), RefreshOutcome::RefreshedPaid);
    assert_eq!(
        market.ledger().wallet_balance(s0).unwrap(),
        10 - ROLL_COST_GOLD
    );
    assert!(market.assert_conserved().is_ok());
}

#[test]
fn xp_leveling_carries_over_and_rejects_past_max_level() {
    let mut econ = PlayerEconomy::new();
    assert_eq!(econ.level, MIN_LEVEL);
    assert_eq!(xp_to_next_level(3), Some(4));
    assert_eq!(econ.apply_xp_purchase().unwrap(), 4);
    assert_eq!(econ.xp, 0);

    // 4 -> 5 needs 8 XP (2 purchases).
    assert_eq!(econ.apply_xp_purchase().unwrap(), 4);
    assert_eq!(econ.xp, 4);
    assert_eq!(econ.apply_xp_purchase().unwrap(), 5);

    while econ.level < MAX_LEVEL {
        let _ = econ.apply_xp_purchase().unwrap();
    }
    assert_eq!(econ.level, MAX_LEVEL);
    assert_eq!(econ.xp, 0);
    assert_eq!(xp_to_next_level(MAX_LEVEL), None);
    assert_eq!(
        econ.apply_xp_purchase(),
        Err(MarketError::MaxLevelReached { level: MAX_LEVEL })
    );
}

#[test]
fn star_merge_three_one_star_to_two_star() {
    let tpl = default_unit_pool()[0].clone();
    let mut board = PlayerBoard::new();

    let r1 = board
        .grant_unit_and_merge(tpl.clone(), BASE_BENCH_SLOTS, 1)
        .unwrap();
    let r2 = board
        .grant_unit_and_merge(tpl.clone(), BASE_BENCH_SLOTS, 1)
        .unwrap();
    assert_eq!(r1.merges.len(), 0);
    assert_eq!(r2.merges.len(), 0);
    assert_eq!(board.units.len(), 2);

    let r3 = board
        .grant_unit_and_merge(tpl.clone(), BASE_BENCH_SLOTS, 1)
        .unwrap();
    assert_eq!(r3.final_star, StarRank::Two);
    assert_eq!(r3.merges.len(), 1);
    assert_eq!(r3.merges[0].from_star, StarRank::One);
    assert_eq!(r3.merges[0].to_star, StarRank::Two);
    assert_eq!(board.units.len(), 1);
    assert_eq!(board.units[0].effective_attack, tpl.base_attack * 180 / 100);
    assert_eq!(board.units[0].effective_hp, tpl.base_hp * 180 / 100);
}

#[test]
fn cascade_merge_nine_one_star_to_three_two_star_to_one_three_star() {
    let tpl = default_unit_pool()[1].clone();
    let mut board = PlayerBoard::new();

    let mut total_merges = 0usize;
    let mut final_result = None;
    for copy_idx in 0..9 {
        let res = board
            .grant_unit_and_merge(tpl.clone(), BASE_BENCH_SLOTS, 1)
            .unwrap();
        total_merges += res.merges.len();
        if copy_idx == 8 {
            // 9th copy must trigger BOTH 1*->2* (depth 1) and 2*->3* (depth 2) in one cascade!
            assert_eq!(res.merges.len(), 2);
            assert_eq!(res.merges[0].from_star, StarRank::One);
            assert_eq!(res.merges[0].to_star, StarRank::Two);
            assert_eq!(res.merges[0].cascade_depth, 1);
            assert_eq!(res.merges[1].from_star, StarRank::Two);
            assert_eq!(res.merges[1].to_star, StarRank::Three);
            assert_eq!(res.merges[1].cascade_depth, 2);
        }
        final_result = Some(res);
    }

    let last = final_result.unwrap();
    assert_eq!(total_merges, 4);
    assert_eq!(last.final_star, StarRank::Three);
    assert_eq!(board.units.len(), 1);
    assert_eq!(board.units[0].star, StarRank::Three);
    assert_eq!(board.units[0].effective_attack, tpl.base_attack * 320 / 100);
    assert_eq!(board.units[0].effective_hp, tpl.base_hp * 320 / 100);
}

#[test]
fn full_bench_allows_purchase_that_triggers_merge() {
    let pool = default_unit_pool();
    let mut board = PlayerBoard::new();

    // Fill all 9 bench slots: 2 copies of unit[0] + 7 distinct other units.
    let target = pool[0].clone();
    let _ = board
        .grant_unit_and_merge(target.clone(), BASE_BENCH_SLOTS, 1)
        .unwrap();
    let _ = board
        .grant_unit_and_merge(target.clone(), BASE_BENCH_SLOTS, 1)
        .unwrap();
    for tpl in pool.iter().skip(1).take(7) {
        let _ = board
            .grant_unit_and_merge(tpl.clone(), BASE_BENCH_SLOTS, 1)
            .unwrap();
    }
    assert_eq!(board.bench_count(), BASE_BENCH_SLOTS);

    // Unrelated unit must fail with BenchFull.
    let err = board
        .grant_unit_and_merge(pool[10].clone(), BASE_BENCH_SLOTS, 1)
        .unwrap_err();
    assert_eq!(
        err,
        MarketError::BenchFull {
            capacity: BASE_BENCH_SLOTS
        }
    );

    // Third copy of target triggers an immediate merge and succeeds!
    let res = board
        .grant_unit_and_merge(target, BASE_BENCH_SLOTS, 1)
        .unwrap();
    assert_eq!(res.final_star, StarRank::Two);
    assert_eq!(board.bench_count(), BASE_BENCH_SLOTS - 1);
}

#[test]
fn merge_preserves_highest_priority_position_and_spills_excess_equipment() {
    let tpl = default_unit_pool()[2].clone();
    let mut board = PlayerBoard::new();
    let r1 = board
        .grant_unit_and_merge(tpl.clone(), BASE_BENCH_SLOTS, 1)
        .unwrap();
    let r2 = board
        .grant_unit_and_merge(tpl.clone(), BASE_BENCH_SLOTS, 1)
        .unwrap();

    // Deploy the second copy OnField while keeping the first on Bench.
    board
        .move_unit(
            r2.unit_instance_id,
            UnitPosition::OnField,
            3,
            BASE_BENCH_SLOTS,
        )
        .unwrap();

    let item = synthesize_components(EquipmentComponent::Blade, EquipmentComponent::Aegis);
    board.equip_item(r1.unit_instance_id, item.clone()).unwrap();
    board.equip_item(r1.unit_instance_id, item.clone()).unwrap();
    board.equip_item(r2.unit_instance_id, item.clone()).unwrap();
    board.equip_item(r2.unit_instance_id, item).unwrap();

    let r3 = board
        .grant_unit_and_merge(tpl, BASE_BENCH_SLOTS, 1)
        .unwrap();
    assert_eq!(r3.unit_instance_id, r2.unit_instance_id);
    assert_eq!(r3.merges[0].overflowed_items, 1);
    assert_eq!(board.units[0].position, UnitPosition::OnField);
    assert_eq!(board.units[0].equipment.len(), MAX_EQUIPMENT_SLOTS);
    assert_eq!(board.equipment_stash.len(), 1);
}

#[test]
fn bond_thresholds_inactive_bronze_silver_gold() {
    let astral: Vec<_> = default_unit_pool()
        .into_iter()
        .filter(|u| u.traits.contains(&BondTrait::AstralExpress))
        .take(6)
        .collect();
    assert_eq!(astral.len(), 6);

    let mut board = PlayerBoard::new();
    let expected = [
        BondTier::Inactive,
        BondTier::Bronze,
        BondTier::Bronze,
        BondTier::Silver,
        BondTier::Silver,
        BondTier::Gold,
    ];

    for (idx, tpl) in astral.into_iter().enumerate() {
        let res = board
            .grant_unit_and_merge(tpl, BASE_BENCH_SLOTS, 0)
            .unwrap();
        board
            .move_unit(
                res.unit_instance_id,
                UnitPosition::OnField,
                10,
                BASE_BENCH_SLOTS,
            )
            .unwrap();
        let status = board.active_bonds()[&BondTrait::AstralExpress];
        assert_eq!(status.unique_deployed_count, idx + 1);
        assert_eq!(status.tier, expected[idx]);
    }
}

#[test]
fn bond_evaluation_ignores_bench_and_duplicate_unit_ids() {
    let tpl = default_unit_pool()[0].clone(); // AstralExpress + XianzhouAlliance
    let mut board = PlayerBoard::new();

    let r1 = board
        .grant_unit_and_merge(tpl.clone(), BASE_BENCH_SLOTS, 0)
        .unwrap();
    let r2 = board
        .grant_unit_and_merge(tpl, BASE_BENCH_SLOTS, 0)
        .unwrap();

    // Bench units contribute zero bond count.
    assert!(evaluate_bonds(&board.units).is_empty());

    // Two copies of the same unit_id deployed count only ONCE.
    board
        .move_unit(
            r1.unit_instance_id,
            UnitPosition::OnField,
            5,
            BASE_BENCH_SLOTS,
        )
        .unwrap();
    board
        .move_unit(
            r2.unit_instance_id,
            UnitPosition::OffField,
            5,
            BASE_BENCH_SLOTS,
        )
        .unwrap();
    let bonds = evaluate_bonds(&board.units);
    assert_eq!(bonds[&BondTrait::AstralExpress].unique_deployed_count, 1);
    assert_eq!(bonds[&BondTrait::AstralExpress].tier, BondTier::Inactive);
}

#[test]
fn equipment_synthesis_is_order_independent_and_consumes_stash() {
    let ab = synthesize_components(EquipmentComponent::Coin, EquipmentComponent::Blade);
    let ba = synthesize_components(EquipmentComponent::Blade, EquipmentComponent::Coin);
    assert_eq!(ab, ba);
    assert_eq!(ab.recipe_id, "blade+coin");

    let mut market = CurrencyWarsMarket::new_pod_4p(99, 1_000, 10).unwrap();
    let s0 = SeatId(0);
    assert!(matches!(
        market.synthesize_for_seat(s0, EquipmentComponent::Coin, EquipmentComponent::Blade),
        Err(MarketError::ComponentNotOwned { .. })
    ));

    market
        .seat_mut(s0)
        .unwrap()
        .board
        .component_stash
        .extend([EquipmentComponent::Coin, EquipmentComponent::Blade]);
    let item = market
        .synthesize_for_seat(s0, EquipmentComponent::Coin, EquipmentComponent::Blade)
        .unwrap();
    assert_eq!(item, ab);
    assert!(market.seat(s0).unwrap().board.component_stash.is_empty());
    assert_eq!(market.seat(s0).unwrap().board.equipment_stash.len(), 1);
}

#[test]
fn auction_4p_blind_bidding_settles_winner_and_refunds_losers() {
    let mut market = CurrencyWarsMarket::new(MarketConfig {
        seed: 42,
        seat_count: POD_SEAT_COUNT,
        initial_bank: 5_000,
        initial_wallet_gold: 40,
        initial_hp: 100,
        auction_burn_bps: 0,
    })
    .unwrap();
    let lot_unit = default_unit_pool()[23].clone();
    market
        .open_auction(vec![AuctionLot {
            lot_id: "crown-lot".to_owned(),
            unit: lot_unit.clone(),
            reserve_price: 5,
            bonus_component: Some(EquipmentComponent::Core),
        }])
        .unwrap();

    market.submit_bid(SeatId(0), "crown-lot", 10).unwrap();
    market.submit_bid(SeatId(1), "crown-lot", 18).unwrap();
    market.submit_bid(SeatId(2), "crown-lot", 25).unwrap();
    market.submit_bid(SeatId(3), "crown-lot", 12).unwrap();

    // Verify all 65 coins are locked in escrow and conservation holds.
    assert_eq!(market.ledger().escrow_total(), 65);
    assert!(market.assert_conserved().is_ok());

    let settlement = market.settle_auction().unwrap();
    assert_eq!(settlement.outcomes.len(), 1);
    assert_eq!(settlement.outcomes[0].winner, Some(SeatId(2)));
    assert_eq!(settlement.outcomes[0].winning_bid, 25);
    assert_eq!(settlement.total_settled_to_bank, 25);
    assert_eq!(settlement.total_burned, 0);
    assert_eq!(settlement.total_refunded, 40);

    // Escrow returns to 0; losers get 100% refunded; winner paid 25 and owns unit + component.
    assert_eq!(market.ledger().escrow_total(), 0);
    assert_eq!(market.ledger().wallet_balance(SeatId(0)).unwrap(), 40);
    assert_eq!(market.ledger().wallet_balance(SeatId(1)).unwrap(), 40);
    assert_eq!(market.ledger().wallet_balance(SeatId(2)).unwrap(), 15);
    assert_eq!(market.ledger().wallet_balance(SeatId(3)).unwrap(), 40);
    assert!(
        market
            .seat(SeatId(2))
            .unwrap()
            .board
            .units
            .iter()
            .any(|u| u.unit_id == lot_unit.unit_id)
    );
    assert_eq!(
        market.seat(SeatId(2)).unwrap().board.component_stash,
        vec![EquipmentComponent::Core]
    );
    assert!(market.ledger().verify_all_entries().is_ok());
}

#[test]
fn auction_tie_break_prefers_lower_hp_then_deterministic_seed() {
    let mut market = CurrencyWarsMarket::new_pod_4p(1234, 5_000, 30).unwrap();
    market.set_seat_hp(SeatId(0), 90).unwrap();
    market.set_seat_hp(SeatId(1), 55).unwrap();
    market.set_seat_hp(SeatId(2), 55).unwrap();
    market.set_seat_hp(SeatId(3), 40).unwrap();

    let lot_unit = default_unit_pool()[19].clone();
    market
        .open_auction(vec![
            AuctionLot {
                lot_id: "hp-tie".to_owned(),
                unit: lot_unit.clone(),
                reserve_price: 5,
                bonus_component: None,
            },
            AuctionLot {
                lot_id: "hash-tie".to_owned(),
                unit: lot_unit,
                reserve_price: 5,
                bonus_component: None,
            },
        ])
        .unwrap();

    market.submit_bid(SeatId(0), "hp-tie", 10).unwrap();
    market.submit_bid(SeatId(3), "hp-tie", 10).unwrap();
    market.submit_bid(SeatId(1), "hash-tie", 10).unwrap();
    market.submit_bid(SeatId(2), "hash-tie", 10).unwrap();

    let settlement = market.settle_auction().unwrap();
    let hp_outcome = settlement
        .outcomes
        .iter()
        .find(|o| o.lot_id == "hp-tie")
        .unwrap();
    assert_eq!(hp_outcome.winner, Some(SeatId(3)));
    assert_eq!(
        hp_outcome.tie_break.as_ref().unwrap().rule,
        TieBreakRule::LowestHpCatchUp
    );

    let hash_outcome = settlement
        .outcomes
        .iter()
        .find(|o| o.lot_id == "hash-tie")
        .unwrap();
    assert_eq!(
        hash_outcome.tie_break.as_ref().unwrap().rule,
        TieBreakRule::DeterministicHash
    );
    assert!(matches!(hash_outcome.winner, Some(SeatId(1) | SeatId(2))));
    assert!(market.assert_conserved().is_ok());
}

#[test]
fn auction_burn_split_conserves_every_integer_coin() {
    assert_eq!(split_burn_amount(101, 2_500), 25); // 25% floor, remainder 76 to bank
    assert_eq!(split_burn_amount(1, 5_000), 0); // 0 burned, 1 to bank
    assert_eq!(split_burn_amount(17, 10_000), 17);

    let mut market = CurrencyWarsMarket::new(MarketConfig {
        seed: 55,
        seat_count: 4,
        initial_bank: 1_000,
        initial_wallet_gold: 30,
        initial_hp: 100,
        auction_burn_bps: 3_333,
    })
    .unwrap();
    market
        .open_auction(vec![AuctionLot {
            lot_id: "burn-lot".to_owned(),
            unit: default_unit_pool()[15].clone(),
            reserve_price: 5,
            bonus_component: None,
        }])
        .unwrap();
    market.submit_bid(SeatId(0), "burn-lot", 17).unwrap();
    market.submit_bid(SeatId(1), "burn-lot", 10).unwrap();

    let settlement = market.settle_auction().unwrap();
    let burned = settlement.total_burned;
    let to_bank = settlement.total_settled_to_bank;
    assert_eq!(burned + to_bank, 17);
    assert_eq!(market.ledger().burned_total(), burned);
    assert_eq!(market.ledger().bank_balance(), 1_000 + to_bank);
    assert!(market.ledger().verify_all_entries().is_ok());
}

#[test]
fn auction_cancel_refunds_all_escrow_to_zero() {
    let mut market = CurrencyWarsMarket::new_pod_4p(77, 2_000, 25).unwrap();
    market
        .open_auction(vec![AuctionLot {
            lot_id: "cancel-me".to_owned(),
            unit: default_unit_pool()[12].clone(),
            reserve_price: 4,
            bonus_component: None,
        }])
        .unwrap();
    market.submit_bid(SeatId(0), "cancel-me", 11).unwrap();
    market.submit_bid(SeatId(2), "cancel-me", 14).unwrap();
    assert_eq!(market.ledger().escrow_total(), 25);

    let refunded = market.cancel_auction().unwrap();
    assert_eq!(refunded, 25);
    assert_eq!(market.ledger().escrow_total(), 0);
    for seat in market.seat_ids() {
        assert_eq!(market.ledger().wallet_balance(seat).unwrap(), 25);
    }
    assert!(market.ledger().verify_all_entries().is_ok());
}

#[test]
fn auction_rejects_insufficient_funds_reserve_violation_and_duplicate_bid() {
    let mut market = CurrencyWarsMarket::new_pod_4p(88, 2_000, 10).unwrap();
    let s0 = SeatId(0);
    market
        .open_auction(vec![AuctionLot {
            lot_id: "strict-lot".to_owned(),
            unit: default_unit_pool()[10].clone(),
            reserve_price: 6,
            bonus_component: None,
        }])
        .unwrap();

    assert!(matches!(
        market.submit_bid(s0, "strict-lot", 5),
        Err(MarketError::BidBelowReserve { .. })
    ));
    assert!(matches!(
        market.submit_bid(s0, "strict-lot", 11),
        Err(MarketError::InsufficientGold { .. })
    ));
    assert!(matches!(
        market.submit_bid(s0, "missing-lot", 6),
        Err(MarketError::AuctionLotMissing { .. })
    ));

    market.submit_bid(s0, "strict-lot", 7).unwrap();
    assert!(matches!(
        market.submit_bid(s0, "strict-lot", 8),
        Err(MarketError::DuplicateBid { .. })
    ));
    assert_eq!(market.ledger().escrow_balance(s0).unwrap(), 7);
    assert_eq!(market.ledger().wallet_balance(s0).unwrap(), 3);
    assert!(market.assert_conserved().is_ok());
}

#[test]
fn insufficient_funds_rejected_for_roll_xp_and_purchase_atomically() {
    let mut market = CurrencyWarsMarket::new_pod_4p(321, 1_000, 0).unwrap();
    let s0 = SeatId(0);
    let orig_offers = market.seat(s0).unwrap().board.offers.clone();

    assert!(matches!(
        market.roll_shop(s0),
        Err(MarketError::InsufficientGold {
            required: ROLL_COST_GOLD,
            available: 0,
            ..
        })
    ));
    assert!(matches!(
        market.buy_xp(s0),
        Err(MarketError::InsufficientGold {
            required: XP_COST_GOLD,
            available: 0,
            ..
        })
    ));
    assert!(matches!(
        market.buy_shop_offer(s0, 0),
        Err(MarketError::InsufficientGold { available: 0, .. })
    ));

    assert_eq!(market.seat(s0).unwrap().board.offers, orig_offers);
    assert_eq!(market.seat(s0).unwrap().economy.xp, 0);
    assert!(market.seat(s0).unwrap().board.units.is_empty());
    assert!(market.ledger().verify_all_entries().is_ok());
}

#[test]
fn sell_unit_returns_copies_to_pool_and_conserves_ledger() {
    let mut market = CurrencyWarsMarket::new_pod_4p(654, 2_000, 20).unwrap();
    let s0 = SeatId(0);
    let bought_id = market.seat(s0).unwrap().board.offers[0]
        .unit
        .unit_id
        .clone();
    let cost = market.seat(s0).unwrap().board.offers[0].unit.cost;
    let before_pool = market.pool().remaining_copies(&bought_id);

    let purchase = market.buy_shop_offer(s0, 0).unwrap();
    assert_eq!(market.pool().remaining_copies(&bought_id), before_pool - 1);
    assert_eq!(
        market.ledger().wallet_balance(s0).unwrap(),
        20 - u64::from(cost)
    );

    let sold_for = market.sell_unit(s0, purchase.unit_instance_id).unwrap();
    assert_eq!(sold_for, u64::from(cost));
    assert_eq!(market.pool().remaining_copies(&bought_id), before_pool);
    assert_eq!(market.ledger().wallet_balance(s0).unwrap(), 20);
    assert_eq!(default_copies_for_tier(1), 22);
    assert!(market.ledger().verify_all_entries().is_ok());
}

#[test]
fn ledger_detects_tampered_conservation_invariant_via_serde() {
    let ledger = GoldLedger::new(&[SeatId(0), SeatId(1)], 500, 20).unwrap();
    assert!(ledger.assert_conserved().is_ok());

    let mut json: serde_json::Value = serde_json::to_value(&ledger).unwrap();
    let bank = json["bank"].as_u64().unwrap();
    json["bank"] = serde_json::json!(bank + 1);

    let tampered: GoldLedger = serde_json::from_value(json).unwrap();
    assert!(matches!(
        tampered.assert_conserved(),
        Err(MarketError::LedgerInvariantViolation { .. })
    ));

    let mut json2: serde_json::Value = serde_json::to_value(&ledger).unwrap();
    json2["escrow"] = serde_json::json!(5);
    let tampered_escrow: GoldLedger = serde_json::from_value(json2).unwrap();
    assert!(matches!(
        tampered_escrow.assert_conserved(),
        Err(MarketError::EscrowMismatch { .. })
    ));
}

#[test]
fn multi_round_4p_simulation_conserves_ledger_every_transaction() {
    let mut market = CurrencyWarsMarket::new(MarketConfig {
        seed: 0x2026_1550,
        seat_count: 4,
        initial_bank: 50_000,
        initial_wallet_gold: 25,
        initial_hp: 100,
        auction_burn_bps: 2_000,
    })
    .unwrap();
    let seats = market.seat_ids();
    let pool_tpls = default_unit_pool();

    for round in 1..=10u32 {
        for (idx, &seat) in seats.iter().enumerate() {
            let _ = market.buy_xp(seat);
            let _ = market.roll_shop(seat);
            for slot in 0..SHOP_SLOTS {
                let _ = market.buy_shop_offer(seat, slot);
            }
            if let Some(unit_id) = market
                .seat(seat)
                .unwrap()
                .board
                .units
                .first()
                .map(|u| u.instance_id)
            {
                let _ = market.deploy_unit(seat, unit_id, UnitPosition::OnField);
            }
            let outcome = if (idx as u32 + round).is_multiple_of(2) {
                RoundOutcome::Victory
            } else {
                RoundOutcome::Defeat
            };
            let _ = market.settle_round_income(seat, outcome).unwrap();
        }

        if round % 3 == 0 {
            let lot_tpl = pool_tpls[(round as usize) % pool_tpls.len()].clone();
            market
                .open_auction(vec![AuctionLot {
                    lot_id: format!("r{round}-lot"),
                    unit: lot_tpl,
                    reserve_price: 4,
                    bonus_component: Some(EquipmentComponent::Thread),
                }])
                .unwrap();
            for &seat in &seats {
                let bal = market.ledger().wallet_balance(seat).unwrap();
                if bal >= 6 {
                    let bid = (4 + u64::from(seat.0) * 2).min(bal);
                    market
                        .submit_bid(seat, &format!("r{round}-lot"), bid)
                        .unwrap();
                }
            }
            let _ = market.settle_auction().unwrap();
        }

        assert!(market.assert_conserved().is_ok());
        assert_eq!(market.ledger().escrow_total(), 0);
        market.advance_round();
    }

    let snap = market.conservation_snapshot();
    assert!(snap.conserved);
    assert_eq!(snap.escrow, 0);
    assert!(snap.burned > 0);
    assert_eq!(
        u128::from(snap.wallets_sum)
            + u128::from(snap.bank)
            + u128::from(snap.burned)
            + u128::from(snap.escrow),
        u128::from(snap.total_minted)
    );
    assert!(market.ledger().entries().len() > 100);
    assert!(market.ledger().verify_all_entries().is_ok());
}

#[test]
fn deterministic_replay_produces_identical_digest() {
    let run = || {
        let mut m = CurrencyWarsMarket::new_pod_4p(0x9988_7766, 10_000, 30).unwrap();
        let seats = m.seat_ids();
        for _ in 0..3 {
            for &seat in &seats {
                let _ = m.roll_shop(seat).unwrap();
                let _ = m.buy_shop_offer(seat, 0);
                let _ = m.settle_round_income(seat, RoundOutcome::Victory).unwrap();
            }
            m.advance_round();
        }
        m.state_digest()
    };

    assert_eq!(run(), run());

    let standings: BTreeMap<SeatId, u32> = [(SeatId(0), 50), (SeatId(1), 80)].into();
    assert_eq!(standings[&SeatId(0)], 50);
}

#[test]
fn showcase_api_and_json_pass_all_gates() {
    let report = run_currency_wars_market_showcase().unwrap();
    assert!(report.all_checks_passed);
    assert!(report.cascade_merge_verified);
    assert_eq!(report.cascade_merge_events, 4);
    assert!(report.bronze_bond_verified);
    assert!(report.silver_bond_verified);
    assert!(report.gold_bond_verified);
    assert!(report.auction_tie_break_verified);
    assert!(report.insufficient_funds_rejected);
    assert!(report.ledger_conserved_every_tx);
    assert!(report.zero_floats_guaranteed);
    assert!(report.final_ledger.conserved);
    assert_eq!(report.shop_levels_verified, 8);
    assert_eq!(report.interest_tiers_verified, 6);

    let report2 = run_currency_wars_market_showcase().unwrap();
    assert_eq!(report, report2);

    let json = run_currency_wars_market_showcase_json().unwrap();
    let roundtrip: ef_currency_wars_market::CurrencyWarsMarketReport =
        serde_json::from_str(&json).unwrap();
    assert_eq!(roundtrip, report);
}

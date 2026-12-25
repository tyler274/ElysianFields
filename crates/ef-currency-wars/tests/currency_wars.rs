//! Integration tests for the headless Currency Wars economy, shop, merge, bond, equipment, and co-op engine.

use std::collections::BTreeSet;

use ef_currency_wars::{
    BASE_ROUND_INCOME, BondBreakpoint, BondTrait, CoOpRaidLedger, CurrencyBoard, CurrencyError,
    DEFAULT_INTEREST_CAP, EconomyWallet, EquipmentComponent, InvestmentStrategy,
    MAX_EQUIPMENT_SLOTS, MAX_LEVEL, MIN_LEVEL, OfferState, ROLL_COST_GOLD, RollOutcome,
    RoundOutcome, ShopLockState, ShopOffer, StarRank, UnitPosition, default_unit_pool,
    evaluate_bonds, level_odds, synthesize,
};
use ef_mtg_rules::PlayerId;

#[test]
fn income_base_interest_streak_and_compound_dividend() {
    let mut wallet = EconomyWallet::new(80);
    assert_eq!(wallet.interest_cap, DEFAULT_INTEREST_CAP);

    // Win 1: 5 base + min(8, 5) interest + 0 streak = 10
    let r1 = wallet.settle_round_income(RoundOutcome::Victory);
    assert_eq!(r1.base, BASE_ROUND_INCOME);
    assert_eq!(r1.interest, 5);
    assert_eq!(r1.streak_bonus, 0);
    assert_eq!(r1.total, 10);
    assert_eq!(wallet.gold, 90);

    // Raise cap by +3 via CompoundDividend (cap 5 -> 8).
    wallet.apply_investment_strategy(InvestmentStrategy::CompoundDividend {
        bonus_interest_cap: 3,
    });
    assert_eq!(wallet.interest_cap, 8);

    // Win 2: 5 base + min(9, 8) interest + 1 streak = 14
    let r2 = wallet.settle_round_income(RoundOutcome::Victory);
    assert_eq!(r2.interest, 8);
    assert_eq!(r2.streak_bonus, 1);
    assert_eq!(r2.total, 14);

    // Win 3 (still bonus 1), Win 4 (bonus 2), Win 5 (bonus 3).
    assert_eq!(
        wallet
            .settle_round_income(RoundOutcome::Victory)
            .streak_bonus,
        1
    );
    assert_eq!(
        wallet
            .settle_round_income(RoundOutcome::Victory)
            .streak_bonus,
        2
    );
    assert_eq!(
        wallet
            .settle_round_income(RoundOutcome::Victory)
            .streak_bonus,
        3
    );

    // Defeat resets streak into LossStreak(1) (bonus 0), then climbs 1 -> 1 -> 2 -> 3.
    let expected_loss_bonuses = [0, 1, 1, 2, 3, 3];
    for expected in expected_loss_bonuses {
        let breakdown = wallet.settle_round_income(RoundOutcome::Defeat);
        assert_eq!(breakdown.streak_bonus, expected);
    }
}

#[test]
fn shop_lock_free_rolls_xp_leveling_and_odds_sum_100() {
    let mut wallet = EconomyWallet::new(20);
    wallet.apply_investment_strategy(InvestmentStrategy::FreeMarketRefresh {
        free_rolls_per_plane: 1,
    });
    let mut board = CurrencyBoard::new(42);

    // First roll uses the free roll without spending gold.
    assert_eq!(board.roll_shop(&mut wallet), Ok(RollOutcome::RefreshedFree));
    assert_eq!(wallet.free_rolls, 0);
    assert_eq!(wallet.gold, 20);
    let locked_offers = board.shop.clone();

    // Locking the shop preserves offers and spends neither gold nor free rolls.
    wallet.shop_locked = ShopLockState::Locked;
    wallet.free_rolls = 2;
    assert_eq!(board.roll_shop(&mut wallet), Ok(RollOutcome::SkippedLocked));
    assert_eq!(board.shop, locked_offers);
    assert_eq!(wallet.free_rolls, 2);
    assert_eq!(wallet.gold, 20);

    // Unlocking consumes a free roll, then falls back to paid 2-gold roll.
    wallet.shop_locked = ShopLockState::Unlocked;
    assert_eq!(board.roll_shop(&mut wallet), Ok(RollOutcome::RefreshedFree));
    assert_eq!(wallet.free_rolls, 1);
    wallet.free_rolls = 0;
    assert_eq!(board.roll_shop(&mut wallet), Ok(RollOutcome::RefreshedPaid));
    assert_eq!(wallet.gold, 20 - ROLL_COST_GOLD);

    // Level odds sum to 100 across and outside 3..=10, shifting toward higher tiers.
    for lvl in 0..=15u8 {
        let odds = level_odds(lvl);
        let sum: u32 = odds.into_iter().map(u32::from).sum();
        assert_eq!(sum, 100, "level {lvl} odds must sum to 100");
    }
    assert!(level_odds(MIN_LEVEL)[0] > level_odds(MAX_LEVEL)[0]);
    assert!(level_odds(MAX_LEVEL)[4] > level_odds(MIN_LEVEL)[4]);

    // Buy XP from level 3 to level 10, checking max_deployed scaling and cap error.
    let mut xp_wallet = EconomyWallet::new(500);
    let mut last_deployed = xp_wallet.max_deployed();
    assert_eq!(last_deployed, 3);
    while xp_wallet.level < MAX_LEVEL {
        xp_wallet.buy_xp().expect("buy_xp should succeed below max");
        assert!(xp_wallet.max_deployed() >= last_deployed);
        last_deployed = xp_wallet.max_deployed();
    }
    assert_eq!(xp_wallet.level, MAX_LEVEL);
    assert_eq!(xp_wallet.max_deployed(), 10);
    assert_eq!(
        xp_wallet.buy_xp(),
        Err(CurrencyError::MaxLevelReached { level: MAX_LEVEL })
    );
}

#[test]
fn auto_merge_one_to_two_to_three_preserves_and_overflows_equipment() {
    let pool = default_unit_pool();
    let march = pool
        .iter()
        .find(|u| u.unit_id == "march_7th")
        .expect("march_7th in default pool")
        .clone();

    let mut wallet = EconomyWallet::new(100);
    let mut board = CurrencyBoard::with_pool(7, vec![march.clone()]);

    let gear_a = synthesize(
        EquipmentComponent::StarlightCore,
        EquipmentComponent::AmberPlate,
    );
    let gear_b = synthesize(
        EquipmentComponent::HuntFeather,
        EquipmentComponent::VoidPrism,
    );
    let gear_c = synthesize(
        EquipmentComponent::ElationDie,
        EquipmentComponent::HarmonicTuningFork,
    );
    let gear_d = synthesize(
        EquipmentComponent::StarlightCore,
        EquipmentComponent::StarlightCore,
    );

    // Seed two 1-star copies (one deployed OnField with 2 items, one on Bench with 2 items).
    let field_id = board.add_unit_direct(&march, StarRank::One, UnitPosition::OnField);
    let bench_id = board.add_unit_direct(&march, StarRank::One, UnitPosition::Bench);
    board
        .equip_item(field_id, gear_a.clone())
        .expect("slot 1 free");
    board
        .equip_item(field_id, gear_b.clone())
        .expect("slot 2 free");
    board
        .equip_item(bench_id, gear_c.clone())
        .expect("slot 1 free");
    board
        .equip_item(bench_id, gear_d.clone())
        .expect("slot 2 free");

    // Buy the 3rd copy to trigger a 1* -> 2* merge, preserving OnField survivor and overflowing 4th item.
    board.shop = vec![ShopOffer {
        slot: 0,
        unit: march.clone(),
        purchased: OfferState::Available,
    }];
    let merge_to_two = board
        .purchase_and_auto_merge(&mut wallet, 0)
        .expect("merge to 2-star");
    assert_eq!(merge_to_two.unit_instance_id, field_id);
    assert_eq!(merge_to_two.final_star, StarRank::Two);
    assert_eq!(merge_to_two.merges_performed, 1);
    assert_eq!(merge_to_two.overflowed_equipment, vec![gear_d.clone()]);
    assert_eq!(board.equipment_stash, vec![gear_d]);
    assert_eq!(board.units.len(), 1);
    assert_eq!(board.units[0].position, UnitPosition::OnField);
    assert_eq!(board.units[0].equipment, vec![gear_a, gear_b, gear_c]);

    // Seed two more 2-star copies and one 1-star copy; buying 2 more 1-stars cascades 1* -> 2* -> 3*.
    let _two_star_b = board.add_unit_direct(&march, StarRank::Two, UnitPosition::Bench);
    let _two_star_c = board.add_unit_direct(&march, StarRank::Two, UnitPosition::Bench);
    let _one_star_extra = board.add_unit_direct(&march, StarRank::One, UnitPosition::Bench);
    // Replace one 2-star to have exactly two 2-stars total before cascade.
    board.units.pop(); // remove _one_star_extra
    board.units.pop(); // remove _two_star_c
    board.add_unit_direct(&march, StarRank::One, UnitPosition::Bench);
    board.add_unit_direct(&march, StarRank::One, UnitPosition::Bench);

    board.shop = vec![ShopOffer {
        slot: 0,
        unit: march,
        purchased: OfferState::Available,
    }];
    let cascade = board
        .purchase_and_auto_merge(&mut wallet, 0)
        .expect("cascade merge to 3-star");
    assert_eq!(cascade.unit_instance_id, field_id);
    assert_eq!(cascade.final_star, StarRank::Three);
    assert_eq!(cascade.merges_performed, 2);
    assert_eq!(board.units.len(), 1);
    assert_eq!(board.units[0].star, StarRank::Three);
    assert_eq!(board.units[0].equipment.len(), MAX_EQUIPMENT_SLOTS);
}

#[test]
fn bonds_count_unique_deployed_and_ignore_bench() {
    let pool = default_unit_pool();
    let find = |id: &str| pool.iter().find(|u| u.unit_id == id).expect("unit exists");

    let mut board = CurrencyBoard::new(99);
    // AstralExpress units: place duplicates of march_7th across OnField/OffField plus bench units.
    board.add_unit_direct(find("march_7th"), StarRank::One, UnitPosition::OnField);
    board.add_unit_direct(find("march_7th"), StarRank::One, UnitPosition::OffField);
    board.add_unit_direct(find("dan_heng"), StarRank::One, UnitPosition::Bench);

    let b1 = evaluate_bonds(&board.units);
    assert_eq!(b1[&BondTrait::AstralExpress].count, 1);
    assert_eq!(
        b1[&BondTrait::AstralExpress].breakpoint,
        BondBreakpoint::Inactive
    );

    // Move dan_heng OffField -> 2 unique deployed (Bronze).
    let dan_id = board.units[2].instance_id;
    let wallet = EconomyWallet {
        level: 10,
        ..EconomyWallet::new(0)
    };
    board
        .set_position(dan_id, UnitPosition::OffField, &wallet)
        .expect("deploy dan_heng");
    let b2 = evaluate_bonds(&board.units);
    assert_eq!(b2[&BondTrait::AstralExpress].count, 2);
    assert_eq!(
        b2[&BondTrait::AstralExpress].breakpoint,
        BondBreakpoint::Bronze
    );

    // Add 2 more unique AstralExpress deployed -> 4 (Silver).
    board.add_unit_direct(find("asta"), StarRank::One, UnitPosition::OnField);
    board.add_unit_direct(find("misha"), StarRank::One, UnitPosition::OffField);
    let b4 = evaluate_bonds(&board.units);
    assert_eq!(b4[&BondTrait::AstralExpress].count, 4);
    assert_eq!(
        b4[&BondTrait::AstralExpress].breakpoint,
        BondBreakpoint::Silver
    );

    // Add 2 more unique AstralExpress deployed -> 6 (Gold).
    board.add_unit_direct(find("stelle"), StarRank::One, UnitPosition::OnField);
    board.add_unit_direct(find("welt"), StarRank::One, UnitPosition::OffField);
    let b6 = evaluate_bonds(&board.units);
    assert_eq!(b6[&BondTrait::AstralExpress].count, 6);
    assert_eq!(
        b6[&BondTrait::AstralExpress].breakpoint,
        BondBreakpoint::Gold
    );
}

#[test]
fn equipment_synthesis_symmetric_all_36_pairs_and_slot_cap() {
    let mut unique_ids = BTreeSet::new();
    for a in EquipmentComponent::ALL {
        for b in EquipmentComponent::ALL {
            let ab = synthesize(a, b);
            let ba = synthesize(b, a);
            assert_eq!(ab, ba, "synthesis must be symmetric for ({a:?}, {b:?})");
            assert!(ab.components[0] <= ab.components[1]);
            unique_ids.insert(ab.id);
        }
    }
    // 6 choose 2 + 6 self-pairs = 21 distinct recipes.
    assert_eq!(unique_ids.len(), 21);

    let mut board = CurrencyBoard::new(1);
    let template = default_unit_pool().remove(0);
    let uid = board.add_unit_direct(&template, StarRank::One, UnitPosition::OnField);
    let item = synthesize(
        EquipmentComponent::AmberPlate,
        EquipmentComponent::HarmonicTuningFork,
    );

    for _ in 0..MAX_EQUIPMENT_SLOTS {
        board
            .equip_item(uid, item.clone())
            .expect("within equipment cap");
    }
    assert_eq!(
        board.equip_item(uid, item),
        Err(CurrencyError::EquipmentSlotsFull {
            instance_id: uid,
            max_slots: MAX_EQUIPMENT_SLOTS,
        })
    );
}

#[test]
fn coop_ledger_transfer_cap_component_gift_and_pooled_gold_bonds() {
    // Reject invalid seat counts and duplicates.
    assert_eq!(
        CoOpRaidLedger::new(vec![], 10, 1),
        Err(CurrencyError::InvalidSeatCount { count: 0 })
    );
    assert_eq!(
        CoOpRaidLedger::new(
            vec![
                PlayerId(1),
                PlayerId(2),
                PlayerId(3),
                PlayerId(4),
                PlayerId(5)
            ],
            10,
            1
        ),
        Err(CurrencyError::InvalidSeatCount { count: 5 })
    );
    assert_eq!(
        CoOpRaidLedger::new(vec![PlayerId(1), PlayerId(1)], 10, 1),
        Err(CurrencyError::DuplicateSeat {
            player: PlayerId(1)
        })
    );

    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut ledger = CoOpRaidLedger::new(players, 30, 123).expect("valid 4-seat raid");

    // Apply CoOpSyndicate bonus to Player 1 and transfer within a plane cap of 10.
    ledger
        .apply_investment_strategy(
            PlayerId(1),
            InvestmentStrategy::CoOpSyndicate {
                transfer_bonus_gold: 3,
            },
        )
        .expect("apply syndicate");
    let receipt = ledger
        .transfer_gold(PlayerId(1), PlayerId(2), 7, 10)
        .expect("first transfer ok");
    assert_eq!(receipt.sent, 7);
    assert_eq!(receipt.syndicate_bonus, 3);
    assert_eq!(receipt.received, 10);
    assert_eq!(ledger.seat(PlayerId(1)).expect("p1").wallet.gold, 23);
    assert_eq!(ledger.seat(PlayerId(2)).expect("p2").wallet.gold, 40);

    // Exceeding the remaining plane cap (3) fails closed.
    assert_eq!(
        ledger.transfer_gold(PlayerId(1), PlayerId(2), 4, 10),
        Err(CurrencyError::TransferCapExceeded {
            player: PlayerId(1),
            attempted: 4,
            remaining: 3,
            cap: 10,
        })
    );

    // Resetting plane transfers allows another transfer.
    ledger.reset_plane_transfers();
    assert!(
        ledger
            .transfer_gold(PlayerId(1), PlayerId(3), 5, 10)
            .is_ok()
    );

    // Gift a component from Player 1 to Player 4.
    ledger
        .seat_mut(PlayerId(1))
        .expect("p1")
        .component_stash
        .push(EquipmentComponent::ElationDie);
    ledger
        .gift_component(PlayerId(1), PlayerId(4), EquipmentComponent::ElationDie)
        .expect("gift ok");
    assert!(
        ledger
            .seat(PlayerId(1))
            .expect("p1")
            .component_stash
            .is_empty()
    );
    assert_eq!(
        ledger.seat(PlayerId(4)).expect("p4").component_stash,
        vec![EquipmentComponent::ElationDie]
    );
    assert_eq!(
        ledger.gift_component(PlayerId(1), PlayerId(4), EquipmentComponent::ElationDie),
        Err(CurrencyError::ComponentNotInStash {
            player: PlayerId(1),
            component: EquipmentComponent::ElationDie,
        })
    );

    // Pool unique deployed GeniusSociety units across all 4 seats to unlock Gold (6).
    let pool = default_unit_pool();
    let find = |id: &str| pool.iter().find(|u| u.unit_id == id).expect("unit exists");
    let assignments = [
        (PlayerId(1), "herta"),
        (PlayerId(1), "asta"),
        (PlayerId(2), "screwllum"),
        (PlayerId(3), "welt"),
        (PlayerId(4), "jing_yuan"),
        (PlayerId(4), "ruan_mei"),
    ];
    for (player, unit_id) in assignments {
        ledger
            .seat_mut(player)
            .expect("seat exists")
            .board
            .add_unit_direct(find(unit_id), StarRank::One, UnitPosition::OnField);
    }
    // Duplicate herta on seat 2 must not push count past 6.
    ledger
        .seat_mut(PlayerId(2))
        .expect("p2")
        .board
        .add_unit_direct(find("herta"), StarRank::One, UnitPosition::OffField);

    let pooled_bonds = ledger.evaluate_coop_bonds();
    assert_eq!(pooled_bonds[&BondTrait::GeniusSociety].count, 6);
    assert_eq!(
        pooled_bonds[&BondTrait::GeniusSociety].breakpoint,
        BondBreakpoint::Gold
    );
}

#[test]
fn archenemy_boss_scaling_defeat_penalty_and_serde_roundtrip() {
    let solo = CoOpRaidLedger::new(vec![PlayerId(1)], 10, 55).expect("solo");
    let squad = CoOpRaidLedger::new(
        vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
        10,
        55,
    )
    .expect("squad");

    let solo_boss = solo.scale_archenemy_boss("Echo of Ruin", 1000, 120);
    let squad_boss = squad.scale_archenemy_boss("Echo of Ruin", 1000, 120);

    assert_eq!(solo_boss.seat_count, 1);
    assert_eq!(solo_boss.max_hp, 1000);
    assert_eq!(solo_boss.toughness, 120);

    assert_eq!(squad_boss.seat_count, 4);
    assert_eq!(squad_boss.max_hp, 3250);
    assert_eq!(squad_boss.toughness, 300);
    assert!(squad_boss.max_hp > squad_boss.phase_2_hp_threshold);
    assert!(squad_boss.phase_2_hp_threshold > squad_boss.phase_3_hp_threshold);
    assert!(squad_boss.phase_3_hp_threshold > 0);

    // Defeat penalty scales with both surviving enemies and plane depth.
    assert_eq!(CoOpRaidLedger::squad_hp_penalty_on_defeat(0, 3), 0);
    assert!(
        CoOpRaidLedger::squad_hp_penalty_on_defeat(4, 2)
            > CoOpRaidLedger::squad_hp_penalty_on_defeat(2, 2)
    );
    assert!(
        CoOpRaidLedger::squad_hp_penalty_on_defeat(3, 3)
            > CoOpRaidLedger::squad_hp_penalty_on_defeat(3, 1)
    );

    // Full ledger serde_json snapshot round-trip preserves exact state.
    let mut rich = squad;
    rich.seat_mut(PlayerId(1))
        .expect("p1")
        .component_stash
        .push(EquipmentComponent::VoidPrism);
    {
        let seat = rich.seat_mut(PlayerId(1)).expect("p1");
        seat.board
            .roll_shop(&mut seat.wallet)
            .expect("roll shop ok");
    }
    let json = serde_json::to_string(&rich).expect("serialize ledger");
    let decoded: CoOpRaidLedger = serde_json::from_str(&json).expect("deserialize ledger");
    assert_eq!(decoded, rich);
}

#[test]
fn deterministic_shop_rolls_reproduce_identically() {
    let mut w1 = EconomyWallet::new(20);
    let mut w2 = EconomyWallet::new(20);
    let mut b1 = CurrencyBoard::new(2026);
    let mut b2 = CurrencyBoard::new(2026);

    assert_eq!(b1.roll_shop(&mut w1), Ok(RollOutcome::RefreshedPaid));
    assert_eq!(b2.roll_shop(&mut w2), Ok(RollOutcome::RefreshedPaid));
    assert_eq!(b1.shop, b2.shop);
    assert_eq!(b1.rng, b2.rng);
}

#[test]
fn default_unit_pool_covers_all_tiers_and_six_per_trait() {
    let pool = default_unit_pool();
    for tier in 1..=5u8 {
        assert!(
            pool.iter().any(|u| u.cost == tier),
            "cost tier {tier} must be populated"
        );
    }
    for trait_kind in BondTrait::ALL {
        let count = pool
            .iter()
            .filter(|u| u.traits.contains(&trait_kind))
            .map(|u| u.unit_id.as_str())
            .collect::<BTreeSet<_>>()
            .len();
        assert!(
            count >= 6,
            "trait {trait_kind:?} must have at least 6 unique units (found {count})"
        );
    }
}

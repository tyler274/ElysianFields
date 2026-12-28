#![forbid(unsafe_code)]
//! G143.53 QA suite for `ef-currency-wars`: economy bounds, exact currency
//! conversion/sink/faucet conservation, co-op transfer caps, and equipment symmetry.

use ef_currency_wars::{
    BASE_ROUND_INCOME, CoOpRaidLedger, CurrencyBoundsError, CurrencyError, DEFAULT_INTEREST_CAP,
    EquipmentComponent, FaucetAllowanceState, InvestmentStrategy, MAX_CURRENCY_BALANCE,
    MAX_DAILY_FAUCET_CAP, MAX_LEVEL, MAX_SEASON_FAUCET_CAP, RoundOutcome, StreakState,
    clamp_fee_bps_pure, convert_currency_exact_pure, grant_faucet_reward_pure, level_odds,
    spend_sink_pure, streak_bonus_for, synthesize,
};
use ef_mtg_rules::PlayerId;

#[test]
fn economy_interest_streak_xp_and_level_odds_conserve_bounds() {
    for lvl in 0u8..=255 {
        let odds = level_odds(lvl);
        let sum: u16 = odds.iter().map(|&v| u16::from(v)).sum();
        assert_eq!(sum, 100, "level_odds({lvl}) must sum to 100");
    }
    assert_eq!(level_odds(0), level_odds(3));
    assert_eq!(level_odds(255), level_odds(MAX_LEVEL));

    let mut wallet = ef_currency_wars::EconomyWallet::new(0);
    let b1 = wallet.settle_round_income(RoundOutcome::Victory);
    assert_eq!(b1.base, BASE_ROUND_INCOME);
    assert_eq!(b1.interest, 0);
    assert_eq!(b1.streak_bonus, 0);
    assert_eq!(wallet.streak, StreakState::WinStreak(1));
    assert_eq!(streak_bonus_for(wallet.streak), 0);

    // Push past interest cap and verify pre-payout interest capping.
    wallet.gold = 999;
    let b2 = wallet.settle_round_income(RoundOutcome::Victory);
    assert_eq!(b2.interest, DEFAULT_INTEREST_CAP);
    assert_eq!(b2.streak_bonus, 1);

    // Saturation safety at u32::MAX.
    wallet.gold = u32::MAX;
    let b3 = wallet.settle_round_income(RoundOutcome::Defeat);
    assert_eq!(wallet.gold, u32::MAX);
    assert_eq!(wallet.streak, StreakState::LossStreak(1));
    assert_eq!(b3.streak_bonus, 0);

    // Level up all the way to MAX_LEVEL and confirm XP resets to 0 and further buys fail closed.
    let mut xp_wallet = ef_currency_wars::EconomyWallet::new(10_000);
    for _ in 0..100 {
        if xp_wallet.level >= MAX_LEVEL {
            break;
        }
        xp_wallet.buy_xp().expect("sufficient gold for xp");
    }
    assert_eq!(xp_wallet.level, MAX_LEVEL);
    assert_eq!(xp_wallet.xp, 0);
    assert!(matches!(
        xp_wallet.buy_xp(),
        Err(CurrencyError::MaxLevelReached { level: MAX_LEVEL })
    ));
}

#[test]
fn conversion_sink_and_faucet_caps_fail_closed_with_exact_accounting() {
    assert_eq!(
        convert_currency_exact_pure(100, 0, 0, 10, 0),
        Err(CurrencyBoundsError::ZeroAmount)
    );
    assert_eq!(
        convert_currency_exact_pure(100, 0, 10, 0, 0),
        Err(CurrencyBoundsError::ZeroConversionRate)
    );
    assert_eq!(
        convert_currency_exact_pure(5, 0, 6, 2, 0),
        Err(CurrencyBoundsError::InsufficientBalance {
            available: 5,
            required: 6,
        })
    );
    assert_eq!(
        convert_currency_exact_pure(100, MAX_CURRENCY_BALANCE - 2, 30, 10, 0),
        Err(CurrencyBoundsError::BalanceCapExceeded {
            next: MAX_CURRENCY_BALANCE + 1,
            max: MAX_CURRENCY_BALANCE,
        })
    );

    // Fee bps above 10_000 clamps strictly to 100%.
    assert_eq!(clamp_fee_bps_pure(u16::MAX), 10_000);
    let full_fee = convert_currency_exact_pure(107, 10, 107, 10, 25_000).expect("clamped fee");
    assert_eq!(full_fee.debited_source, 100);
    assert_eq!(full_fee.remainder_kept, 7);
    assert_eq!(full_fee.burned_fee, 10);
    assert_eq!(full_fee.credited_target, 0);
    assert_eq!(full_fee.source_after, 7);
    assert_eq!(full_fee.target_after, 10);

    // Exact source/target/remainder/fee conservation under partial fee.
    let conv = convert_currency_exact_pure(1_003, 50, 1_003, 10, 500).expect("valid conversion");
    assert_eq!(conv.debited_source + conv.remainder_kept, 1_003);
    assert_eq!(conv.source_after + conv.debited_source, 1_003);
    assert_eq!(conv.credited_target + conv.burned_fee, 100);
    assert_eq!(conv.target_after, 50 + conv.credited_target);

    // Sink debit strictly non-negative.
    assert_eq!(spend_sink_pure(40, 41), None);
    assert_eq!(spend_sink_pure(40, 40), Some(0));

    // Faucet daily rollover and seasonal/balance caps fail closed (including overflow).
    let mut faucet = FaucetAllowanceState::default();
    assert_eq!(
        grant_faucet_reward_pure(faucet, 0),
        Err(CurrencyBoundsError::ZeroAmount)
    );
    faucet = grant_faucet_reward_pure(faucet, MAX_DAILY_FAUCET_CAP).expect("full daily grant");
    assert!(matches!(
        grant_faucet_reward_pure(faucet, 1),
        Err(CurrencyBoundsError::DailyFaucetCapExceeded { .. })
    ));
    assert!(matches!(
        grant_faucet_reward_pure(faucet, u64::MAX),
        Err(CurrencyBoundsError::DailyFaucetCapExceeded { .. })
    ));
    faucet.reset_daily();
    assert_eq!(faucet.daily_minted, 0);
    assert_eq!(faucet.season_minted, MAX_DAILY_FAUCET_CAP);

    let near_season = FaucetAllowanceState {
        balance: 0,
        daily_minted: 0,
        season_minted: MAX_SEASON_FAUCET_CAP - 10,
        daily_cap: MAX_DAILY_FAUCET_CAP,
        season_cap: MAX_SEASON_FAUCET_CAP,
    };
    assert!(matches!(
        grant_faucet_reward_pure(near_season, 11),
        Err(CurrencyBoundsError::SeasonFaucetCapExceeded {
            attempted: 11,
            remaining: 10,
        })
    ));
}

#[test]
fn coop_ledger_transfer_caps_syndicate_bonus_and_equipment_symmetry() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    assert!(matches!(
        CoOpRaidLedger::new(vec![], 20, 7),
        Err(CurrencyError::InvalidSeatCount { count: 0 })
    ));
    assert!(matches!(
        CoOpRaidLedger::new(vec![p0, p1, p2, p3, PlayerId(4)], 20, 7),
        Err(CurrencyError::InvalidSeatCount { count: 5 })
    ));
    assert!(matches!(
        CoOpRaidLedger::new(vec![p0, p0], 20, 7),
        Err(CurrencyError::DuplicateSeat {
            player: PlayerId(0)
        })
    ));

    let mut ledger = CoOpRaidLedger::new(vec![p0, p1, p2, p3], 50, 42).expect("valid 4p ledger");
    assert!(matches!(
        ledger.transfer_gold(p0, p0, 5, 20),
        Err(CurrencyError::SelfTransfer {
            player: PlayerId(0)
        })
    ));
    assert!(matches!(
        ledger.transfer_gold(p0, p1, 0, 20),
        Err(CurrencyError::TransferAmountZero)
    ));

    let before_total: u32 = ledger.seats().iter().map(|s| s.wallet.gold).sum();
    let tx = ledger
        .transfer_gold(p0, p1, 15, 20)
        .expect("conserved transfer");
    assert_eq!(tx.sent, 15);
    assert_eq!(tx.syndicate_bonus, 0);
    assert_eq!(tx.received, 15);
    let after_total: u32 = ledger.seats().iter().map(|s| s.wallet.gold).sum();
    assert_eq!(after_total, before_total);

    assert!(matches!(
        ledger.transfer_gold(p0, p1, 6, 20),
        Err(CurrencyError::TransferCapExceeded {
            player: PlayerId(0),
            attempted: 6,
            remaining: 5,
            cap: 20,
        })
    ));

    ledger.reset_plane_transfers();
    ledger
        .apply_investment_strategy(
            p0,
            InvestmentStrategy::CoOpSyndicate {
                transfer_bonus_gold: 4,
            },
        )
        .expect("apply syndicate");
    let bonus_tx = ledger.transfer_gold(p0, p2, 10, 20).expect("bonus tx");
    assert_eq!(bonus_tx.syndicate_bonus, 4);
    assert_eq!(bonus_tx.received, 14);
    assert_eq!(ledger.seat(p2).expect("p2").wallet.gold, 64);

    // Equipment synthesis must be strictly symmetric across all 36 pairs.
    for &a in &EquipmentComponent::ALL {
        for &b in &EquipmentComponent::ALL {
            let ab = synthesize(a, b);
            let ba = synthesize(b, a);
            assert_eq!(ab, ba);
            assert!(ab.components[0] <= ab.components[1]);
            assert!(ab.id.is_ascii() && ab.name.is_ascii() && ab.effect_summary.is_ascii());
        }
    }

    // Archenemy scaling is strictly positive and preserves descending phase thresholds.
    let boss = ledger.scale_archenemy_boss("Solaris Warden", 1000, 400);
    assert_eq!(boss.seat_count, 4);
    assert!(boss.max_hp > 1000);
    assert!(boss.toughness > 400);
    assert!(boss.max_hp > boss.phase_2_hp_threshold);
    assert!(boss.phase_2_hp_threshold > boss.phase_3_hp_threshold);
    assert!(boss.phase_3_hp_threshold > 0);
}

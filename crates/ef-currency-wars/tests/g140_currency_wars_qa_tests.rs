#![forbid(unsafe_code)]

use ef_currency_wars::{
    BASE_ROUND_INCOME, CONVERSION_BPS_SCALE, CURRENCY_BOUNDS_KANI_HARNESS_COUNT,
    CurrencyBoundsError, CurrencyError, DEFAULT_INTEREST_CAP, EconomyWallet, FaucetAllowanceState,
    MAX_CURRENCY_BALANCE, MAX_DAILY_FAUCET_CAP, MAX_LEVEL, MAX_SEASON_FAUCET_CAP, MIN_LEVEL,
    RoundOutcome, StreakState, XP_COST_GOLD, clamp_fee_bps_pure, convert_currency_exact_pure,
    grant_faucet_reward_pure, level_odds, spend_sink_pure, streak_bonus_for,
};

#[test]
fn currency_conversion_exact_conservation_and_error_bounds() {
    assert_eq!(CURRENCY_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(CONVERSION_BPS_SCALE, 10_000);
    assert_eq!(clamp_fee_bps_pure(0), 0);
    assert_eq!(clamp_fee_bps_pure(250), 250);
    assert_eq!(clamp_fee_bps_pure(u16::MAX), CONVERSION_BPS_SCALE);

    assert_eq!(
        convert_currency_exact_pure(100, 0, 0, 5, 0),
        Err(CurrencyBoundsError::ZeroAmount)
    );
    assert_eq!(
        convert_currency_exact_pure(100, 0, 10, 0, 0),
        Err(CurrencyBoundsError::ZeroConversionRate)
    );
    assert_eq!(
        convert_currency_exact_pure(9, 0, 10, 5, 0),
        Err(CurrencyBoundsError::InsufficientBalance {
            available: 9,
            required: 10,
        })
    );
    assert_eq!(
        convert_currency_exact_pure(100, MAX_CURRENCY_BALANCE, 10, 1, 0),
        Err(CurrencyBoundsError::BalanceCapExceeded {
            next: MAX_CURRENCY_BALANCE + 10,
            max: MAX_CURRENCY_BALANCE,
        })
    );

    // Exact remainder, fee, source, and target conservation across representative fee rates.
    for fee in [0_u16, 1, 333, 5_000, 10_000, 65_000] {
        let out = convert_currency_exact_pure(1_003, 50, 1_003, 10, fee).expect("valid conversion");
        assert_eq!(out.debited_source + out.remainder_kept, 1_003);
        assert_eq!(out.source_after + out.debited_source, 1_003);
        assert_eq!(out.credited_target + out.burned_fee, 100);
        assert_eq!(out.target_after, 50 + out.credited_target);
        assert!(out.target_after <= MAX_CURRENCY_BALANCE);
    }

    // Extreme u64 amount does not overflow fee multiplication (uses u128 widening).
    let max_out = convert_currency_exact_pure(u64::MAX, 0, u64::MAX, u64::MAX / 2, 500)
        .expect("widened conversion");
    assert_eq!(max_out.debited_source + max_out.remainder_kept, u64::MAX);
    assert_eq!(max_out.credited_target + max_out.burned_fee, 2);

    // Sink debit never underflows.
    assert_eq!(spend_sink_pure(50, 50), Some(0));
    assert_eq!(spend_sink_pure(50, 51), None);
    assert_eq!(spend_sink_pure(u64::MAX, 1), Some(u64::MAX - 1));
}

#[test]
fn faucet_daily_season_and_balance_caps_fail_closed() {
    let mut state = FaucetAllowanceState::default();
    assert_eq!(state.daily_cap, MAX_DAILY_FAUCET_CAP);
    assert_eq!(state.season_cap, MAX_SEASON_FAUCET_CAP);

    assert_eq!(
        grant_faucet_reward_pure(state, 0),
        Err(CurrencyBoundsError::ZeroAmount)
    );

    state = grant_faucet_reward_pure(state, MAX_DAILY_FAUCET_CAP).expect("exact daily cap");
    assert_eq!(state.balance, MAX_DAILY_FAUCET_CAP);
    assert_eq!(
        grant_faucet_reward_pure(state, 1),
        Err(CurrencyBoundsError::DailyFaucetCapExceeded {
            attempted: 1,
            remaining: 0,
        })
    );

    state.reset_daily();
    assert_eq!(state.daily_minted, 0);
    assert_eq!(state.season_minted, MAX_DAILY_FAUCET_CAP);

    let near_season = FaucetAllowanceState {
        balance: 0,
        daily_minted: 0,
        season_minted: MAX_SEASON_FAUCET_CAP - 10,
        daily_cap: MAX_DAILY_FAUCET_CAP,
        season_cap: MAX_SEASON_FAUCET_CAP,
    };
    assert_eq!(
        grant_faucet_reward_pure(near_season, 11),
        Err(CurrencyBoundsError::SeasonFaucetCapExceeded {
            attempted: 11,
            remaining: 10,
        })
    );
    let at_season = grant_faucet_reward_pure(near_season, 10).expect("exact season cap");
    assert_eq!(at_season.season_minted, MAX_SEASON_FAUCET_CAP);

    let near_balance = FaucetAllowanceState {
        balance: MAX_CURRENCY_BALANCE - 5,
        daily_minted: 0,
        season_minted: 0,
        daily_cap: MAX_DAILY_FAUCET_CAP,
        season_cap: MAX_SEASON_FAUCET_CAP,
    };
    assert_eq!(
        grant_faucet_reward_pure(near_balance, 6),
        Err(CurrencyBoundsError::BalanceCapExceeded {
            next: MAX_CURRENCY_BALANCE + 1,
            max: MAX_CURRENCY_BALANCE,
        })
    );
}

#[test]
fn wallet_economy_level_odds_and_interest_caps_hold() {
    for lvl in 0..=u8::MAX {
        let odds = level_odds(lvl);
        let sum: u16 = odds.iter().map(|&v| u16::from(v)).sum();
        assert_eq!(sum, 100, "level_odds({lvl}) must sum to 100");
    }

    let mut wallet = EconomyWallet::new(1_000);
    assert_eq!(wallet.level, MIN_LEVEL);
    assert_eq!(wallet.interest_cap, DEFAULT_INTEREST_CAP);

    let income = wallet.settle_round_income(RoundOutcome::Victory);
    assert_eq!(income.base, BASE_ROUND_INCOME);
    assert_eq!(income.interest, DEFAULT_INTEREST_CAP);
    assert_eq!(income.streak_bonus, 0);
    assert_eq!(income.total, BASE_ROUND_INCOME + DEFAULT_INTEREST_CAP);
    assert_eq!(wallet.gold, 1_000 + income.total);

    assert_eq!(streak_bonus_for(StreakState::Neutral), 0);
    assert_eq!(streak_bonus_for(StreakState::WinStreak(2)), 1);
    assert_eq!(streak_bonus_for(StreakState::LossStreak(4)), 2);
    assert_eq!(streak_bonus_for(StreakState::WinStreak(99)), 3);

    while wallet.level < MAX_LEVEL {
        wallet.buy_xp().expect("buy xp");
    }
    assert_eq!(wallet.xp, 0);
    assert_eq!(
        wallet.buy_xp(),
        Err(CurrencyError::MaxLevelReached { level: MAX_LEVEL })
    );

    let mut broke = EconomyWallet::new(XP_COST_GOLD - 1);
    assert_eq!(
        broke.buy_xp(),
        Err(CurrencyError::InsufficientGold {
            required: XP_COST_GOLD,
            available: XP_COST_GOLD - 1,
        })
    );
}

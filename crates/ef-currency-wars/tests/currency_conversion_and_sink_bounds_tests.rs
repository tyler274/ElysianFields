//! Integration tests for
//! `ef_currency_wars::currency_conversion_and_sink_bounds`.

use ef_currency_wars::{
    CURRENCY_BOUNDS_KANI_HARNESS_COUNT, CurrencyBoundsError, FaucetAllowanceState,
    MAX_CURRENCY_BALANCE, MAX_DAILY_FAUCET_CAP, convert_currency_exact_pure,
    grant_faucet_reward_pure, spend_sink_pure,
};

#[test]
fn currency_conversion_and_sink_debits_conserve_exact_units() {
    assert_eq!(CURRENCY_BOUNDS_KANI_HARNESS_COUNT, 2);

    // 105 source at 10:1 with 5% fee -> debits 100, keeps 5 remainder, gross 10, burns 0, credits 10.
    let out = convert_currency_exact_pure(200, 50, 105, 10, 500).expect("valid conversion");
    assert_eq!(out.debited_source, 100);
    assert_eq!(out.remainder_kept, 5);
    assert_eq!(out.source_after, 100);
    assert_eq!(out.credited_target, 10);
    assert_eq!(out.burned_fee, 0);
    assert_eq!(out.target_after, 60);

    // 1000 source at 1:1 with 25% fee -> burns 250, credits 750.
    let taxed = convert_currency_exact_pure(1_000, 0, 1_000, 1, 2_500).expect("taxed ok");
    assert_eq!(taxed.burned_fee, 250);
    assert_eq!(taxed.credited_target, 750);
    assert_eq!(taxed.credited_target + taxed.burned_fee, 1_000);

    assert_eq!(
        convert_currency_exact_pure(50, 0, 0, 10, 0),
        Err(CurrencyBoundsError::ZeroAmount)
    );
    assert_eq!(
        convert_currency_exact_pure(50, 0, 10, 0, 0),
        Err(CurrencyBoundsError::ZeroConversionRate)
    );
    assert_eq!(
        convert_currency_exact_pure(50, 0, 60, 10, 0),
        Err(CurrencyBoundsError::InsufficientBalance {
            available: 50,
            required: 60
        })
    );
    assert!(matches!(
        convert_currency_exact_pure(100, MAX_CURRENCY_BALANCE, 10, 1, 0),
        Err(CurrencyBoundsError::BalanceCapExceeded { .. })
    ));

    assert_eq!(spend_sink_pure(40, 15), Some(25));
    assert_eq!(spend_sink_pure(40, 41), None);
}

#[test]
fn faucet_daily_and_season_caps_fail_closed_and_roll_over() {
    let s0 = FaucetAllowanceState::default();
    let s1 = grant_faucet_reward_pure(s0, MAX_DAILY_FAUCET_CAP).expect("daily max ok");
    assert_eq!(s1.daily_minted, MAX_DAILY_FAUCET_CAP);
    assert_eq!(s1.season_minted, MAX_DAILY_FAUCET_CAP);

    assert!(matches!(
        grant_faucet_reward_pure(s1, 1),
        Err(CurrencyBoundsError::DailyFaucetCapExceeded { .. })
    ));

    let mut next_day = s1;
    next_day.reset_daily();
    assert_eq!(next_day.daily_minted, 0);
    assert_eq!(next_day.season_minted, MAX_DAILY_FAUCET_CAP);

    let s2 = grant_faucet_reward_pure(next_day, 1_000).expect("next day mint ok");
    assert_eq!(s2.balance, MAX_DAILY_FAUCET_CAP + 1_000);

    let near_season_cap = FaucetAllowanceState {
        balance: 0,
        daily_minted: 0,
        season_minted: 990,
        daily_cap: 500,
        season_cap: 1_000,
    };
    assert!(matches!(
        grant_faucet_reward_pure(near_season_cap, 20),
        Err(CurrencyBoundsError::SeasonFaucetCapExceeded {
            attempted: 20,
            remaining: 10
        })
    ));
}

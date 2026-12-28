#![forbid(unsafe_code)]
//! G146.37 end-to-end QA suite for `ef-currency-wars`:
//! - Exact currency conversion conservation, faucet daily/season caps, and shop odds summing to 100

use ef_currency_wars::{
    CurrencyBoundsError, FaucetAllowanceState, MAX_CURRENCY_BALANCE, MAX_DAILY_FAUCET_CAP,
    convert_currency_exact_pure, grant_faucet_reward_pure, level_odds, spend_sink_pure,
};

#[test]
fn currency_wars_conversion_faucet_and_odds_conserve_exact() {
    let out = convert_currency_exact_pure(107, 10, 107, 10, 250).expect("convert");
    assert_eq!(out.debited_source + out.remainder_kept, 107);
    assert_eq!(out.target_after, 10 + out.credited_target);
    assert!(matches!(
        convert_currency_exact_pure(100, MAX_CURRENCY_BALANCE, 1, 1, 0),
        Err(CurrencyBoundsError::BalanceCapExceeded { .. })
    ));
    assert_eq!(spend_sink_pure(5, 6), None);

    let f = FaucetAllowanceState::default();
    let filled = grant_faucet_reward_pure(f, MAX_DAILY_FAUCET_CAP).expect("fill");
    assert!(matches!(
        grant_faucet_reward_pure(filled, 1),
        Err(CurrencyBoundsError::DailyFaucetCapExceeded { .. })
    ));

    for lvl in 0u8..=20 {
        let sum: u16 = level_odds(lvl).into_iter().map(u16::from).sum();
        assert_eq!(sum, 100);
    }
}

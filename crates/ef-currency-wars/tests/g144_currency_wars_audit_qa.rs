#![forbid(unsafe_code)]
//! Audit QA tests for `ef-currency-wars` currency conservation, faucet caps,
//! economy wallet leveling odds, and co-op raid transfer bounds.

use ef_currency_wars::{
    CONVERSION_BPS_SCALE, CoOpRaidLedger, CurrencyBoundsError, EconomyWallet, FaucetAllowanceState,
    InvestmentStrategy, MAX_CURRENCY_BALANCE, MAX_DAILY_FAUCET_CAP, MAX_LEVEL,
    MAX_SEASON_FAUCET_CAP, RoundOutcome, clamp_fee_bps_pure, convert_currency_exact_pure,
    grant_faucet_reward_pure, level_odds, spend_sink_pure, xp_to_next_level,
};
use ef_mtg_rules::PlayerId;

#[test]
fn currency_conversion_and_sink_conserve_exact_and_reject_overflow() {
    assert_eq!(clamp_fee_bps_pure(u16::MAX), CONVERSION_BPS_SCALE);
    assert_eq!(
        convert_currency_exact_pure(100, 0, 0, 10, 0),
        Err(CurrencyBoundsError::ZeroAmount)
    );
    assert_eq!(
        convert_currency_exact_pure(100, 0, 10, 0, 0),
        Err(CurrencyBoundsError::ZeroConversionRate)
    );
    assert_eq!(
        convert_currency_exact_pure(5, 0, 10, 2, 0),
        Err(CurrencyBoundsError::InsufficientBalance {
            available: 5,
            required: 10,
        })
    );

    let out = convert_currency_exact_pure(107, 50, 107, 10, 250).expect("valid conversion");
    assert_eq!(out.debited_source, 100);
    assert_eq!(out.remainder_kept, 7);
    assert_eq!(out.debited_source + out.remainder_kept, 107);
    assert_eq!(out.source_after, 7);
    assert_eq!(out.burned_fee, 0);
    assert_eq!(out.credited_target, 10);
    assert_eq!(out.target_after, 60);

    // Fee clamping at 100.00% burns full gross output without losing remainder.
    let full_burn = convert_currency_exact_pure(23, 0, 23, 10, 50_000).expect("clamped fee");
    assert_eq!(full_burn.remainder_kept, 3);
    assert_eq!(full_burn.burned_fee, 2);
    assert_eq!(full_burn.credited_target, 0);

    // Balance cap and u64::MAX overflow fail closed.
    assert!(matches!(
        convert_currency_exact_pure(100, u64::MAX, 10, 1, 0),
        Err(CurrencyBoundsError::BalanceCapExceeded { .. })
    ));
    assert!(matches!(
        convert_currency_exact_pure(100, MAX_CURRENCY_BALANCE, 1, 1, 0),
        Err(CurrencyBoundsError::BalanceCapExceeded { .. })
    ));

    // Sink debit never underflows.
    assert_eq!(spend_sink_pure(10, 11), None);
    assert_eq!(spend_sink_pure(10, 10), Some(0));
}

#[test]
fn faucet_caps_wallet_odds_and_coop_transfers_fail_closed() {
    let mut state = FaucetAllowanceState::default();
    assert_eq!(state.daily_cap, MAX_DAILY_FAUCET_CAP);
    assert_eq!(state.season_cap, MAX_SEASON_FAUCET_CAP);

    assert_eq!(
        grant_faucet_reward_pure(state, 0),
        Err(CurrencyBoundsError::ZeroAmount)
    );
    state = grant_faucet_reward_pure(state, MAX_DAILY_FAUCET_CAP).expect("fill daily cap");
    assert!(matches!(
        grant_faucet_reward_pure(state, 1),
        Err(CurrencyBoundsError::DailyFaucetCapExceeded { .. })
    ));
    assert!(matches!(
        grant_faucet_reward_pure(state, u64::MAX),
        Err(CurrencyBoundsError::DailyFaucetCapExceeded { .. })
    ));

    // UTC rollover clears daily_minted while preserving season_minted.
    state.reset_daily();
    assert_eq!(state.daily_minted, 0);
    assert_eq!(state.season_minted, MAX_DAILY_FAUCET_CAP);

    // Season cap overflow fails closed.
    let near_season_cap = FaucetAllowanceState {
        balance: 0,
        daily_minted: 0,
        season_minted: MAX_SEASON_FAUCET_CAP,
        daily_cap: MAX_DAILY_FAUCET_CAP,
        season_cap: MAX_SEASON_FAUCET_CAP,
    };
    assert!(matches!(
        grant_faucet_reward_pure(near_season_cap, 1),
        Err(CurrencyBoundsError::SeasonFaucetCapExceeded { .. })
    ));

    // Shop tier odds always sum to 100 across clamped and out-of-range levels.
    for lvl in 0u8..=25u8 {
        let sum: u16 = level_odds(lvl).into_iter().map(u16::from).sum();
        assert_eq!(sum, 100, "odds must sum to 100 for level {lvl}");
    }
    assert_eq!(xp_to_next_level(MAX_LEVEL), None);

    let mut wallet = EconomyWallet::new(50);
    let payout = wallet.settle_round_income(RoundOutcome::Victory);
    assert_eq!(payout.base, 5);
    assert_eq!(payout.interest, 5);
    assert_eq!(wallet.gold, 60);

    // Co-op raid seat bounds and plane transfer cap enforcement.
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    assert!(CoOpRaidLedger::new(vec![], 10, 42).is_err());
    assert!(
        CoOpRaidLedger::new(
            vec![
                PlayerId(1),
                PlayerId(2),
                PlayerId(3),
                PlayerId(4),
                PlayerId(5)
            ],
            10,
            42
        )
        .is_err()
    );

    let mut raid = CoOpRaidLedger::new(vec![p1, p2], 20, 42).expect("valid raid");
    raid.apply_investment_strategy(
        p1,
        InvestmentStrategy::CoOpSyndicate {
            transfer_bonus_gold: 2,
        },
    )
    .expect("perk");
    assert!(raid.transfer_gold(p1, p1, 1, 10).is_err());
    let summary = raid
        .transfer_gold(p1, p2, 6, 10)
        .expect("transfer within cap");
    assert_eq!(summary.sent, 6);
    assert_eq!(summary.syndicate_bonus, 2);
    assert_eq!(summary.received, 8);
    assert_eq!(raid.seat(p1).expect("p1").wallet.gold, 14);
    assert_eq!(raid.seat(p2).expect("p2").wallet.gold, 28);
    assert!(raid.transfer_gold(p1, p2, 5, 10).is_err());
    raid.reset_plane_transfers();
    assert!(raid.transfer_gold(p1, p2, 5, 10).is_ok());
}

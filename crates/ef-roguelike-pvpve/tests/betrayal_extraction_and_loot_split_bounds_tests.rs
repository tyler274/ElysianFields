use ef_roguelike_pvpve::{
    BetrayalExtractionState, BetrayalWindowError, BetrayalWindowPhase, MAX_EXTRACTION_TIMER_SECS,
    MIN_EXTRACTION_TIMER_SECS, RaidSeatOutcome, RaidSeatVaultState, clamp_extraction_timer_secs,
    settle_raider_with_starter_immunity, split_loot_exact_conserved,
};

#[test]
fn betrayal_window_fsm_and_extraction_timer_conserve_exact() {
    assert_eq!(clamp_extraction_timer_secs(0), MIN_EXTRACTION_TIMER_SECS);
    assert_eq!(
        clamp_extraction_timer_secs(9_999),
        MAX_EXTRACTION_TIMER_SECS
    );

    let mut st = BetrayalExtractionState::new(60);
    assert_eq!(
        st.declare_betrayal(0),
        Err(BetrayalWindowError::InvalidPhase {
            phase: BetrayalWindowPhase::LockedCoOp,
        })
    );
    st.open_betrayal_window().expect("open");
    st.declare_betrayal(2).expect("seat 2 betrays");
    assert_eq!(
        st.declare_betrayal(2),
        Err(BetrayalWindowError::AlreadyBetrayed { seat: 2 })
    );
    assert_eq!(
        st.declare_betrayal(4),
        Err(BetrayalWindowError::SeatOutOfBounds { seat: 4 })
    );
    st.start_extraction().expect("extract");
    st.tick_extraction(25).expect("tick 25");
    assert!(st.is_timer_conserved());
    assert_eq!(st.remaining_secs, 35);
    assert_eq!(st.elapsed_secs, 25);
    st.tick_extraction(100).expect("tick past zero");
    assert!(st.is_timer_conserved());
    assert_eq!(st.remaining_secs, 0);
    assert_eq!(st.elapsed_secs, 60);
    assert_eq!(st.phase, BetrayalWindowPhase::Resolved);
    assert_ne!(st.digest_u64(), 0);
}

#[test]
fn loot_split_conserves_exact_total_and_starter_decks_remain_immune() {
    assert_eq!(
        split_loot_exact_conserved(100, [0, 0, 0, 0]),
        Err(BetrayalWindowError::ZeroTotalWeights)
    );
    let shares = split_loot_exact_conserved(100, [1, 1, 1, 0]).expect("3-way split");
    assert_eq!(shares, [34, 33, 33, 0]);
    assert_eq!(shares.iter().sum::<u64>(), 100);

    let big = split_loot_exact_conserved(u64::MAX, [7, 5, 3, 1]).expect("max split");
    assert_eq!(
        big.iter().fold(0_u128, |a, &b| a + u128::from(b)),
        u128::from(u64::MAX)
    );

    let mut seat = RaidSeatVaultState::new(1, 2);
    seat.banked_materials = 500;
    seat.pending_raid_materials = 120;
    seat.learned_design_mask = 0b1011;
    for outcome in [
        RaidSeatOutcome::Extracted,
        RaidSeatOutcome::Eliminated,
        RaidSeatOutcome::Betrayed,
    ] {
        let (settled, immune) = settle_raider_with_starter_immunity(seat, outcome);
        assert!(immune);
        assert_eq!(settled.starter_decks_count, 2);
        assert_eq!(settled.learned_design_mask, 0b1011);
    }
}

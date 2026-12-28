#![forbid(unsafe_code)]

use ef_pvpve_betrayal_engine::{
    BETRAYAL_REPUTATION_PENALTY, DEFAULT_STARTING_REPUTATION, EscrowSlotClass, SeatEscrowLedger,
    SeatExtractionOutcome, check_unanimous_ante_gate, resolve_loot_attempt_pure,
    settle_seat_escrow_pure, simulate_pvpve_raccoon_betrayal,
};

#[test]
fn escrow_protects_starters_stash_and_designs_and_enforces_unanimous_ante() {
    for protected in [
        EscrowSlotClass::StarterDeckProtected,
        EscrowSlotClass::BankedStashProtected,
        EscrowSlotClass::LearnedDesignProtected,
    ] {
        let res = resolve_loot_attempt_pure(protected, 500, 500);
        assert!(res.blocked_by_protection);
        assert_eq!(res.units_looted, 0);
    }
    let pending = resolve_loot_attempt_pure(EscrowSlotClass::RaidSatchelPending, 50, 99);
    assert!(!pending.blocked_by_protection);
    assert_eq!(pending.units_looted, 50);

    let mut base = SeatEscrowLedger::new(0);
    base.banked_stash_units = 200;
    base.learned_designs_count = 7;
    base.pending_satchel_units = 40;
    base.reputation_score = DEFAULT_STARTING_REPUTATION;

    let betrayed = settle_seat_escrow_pure(base, SeatExtractionOutcome::Betrayed);
    assert_eq!(betrayed.starter_cards_count, base.starter_cards_count);
    assert_eq!(betrayed.banked_stash_units, base.banked_stash_units);
    assert_eq!(betrayed.learned_designs_count, base.learned_designs_count);
    assert_eq!(betrayed.pending_satchel_units, 0);

    let betrayer = settle_seat_escrow_pure(base, SeatExtractionOutcome::BetrayerEliminated);
    assert_eq!(betrayer.pending_satchel_units, 0);
    assert_eq!(
        betrayer.reputation_score,
        DEFAULT_STARTING_REPUTATION - BETRAYAL_REPUTATION_PENALTY
    );

    let mut seats = [
        base,
        SeatEscrowLedger::new(1),
        SeatEscrowLedger::new(2),
        SeatEscrowLedger::new(3),
    ];
    assert!(!check_unanimous_ante_gate(&seats));
    for s in &mut seats {
        s.ante_opt_in = true;
    }
    assert!(check_unanimous_ante_gate(&seats));
}

#[test]
fn pvpve_betrayal_simulation_conserves_economy_across_branches() {
    for seed in [0_u64, 1, 2, 256, 512] {
        let a = simulate_pvpve_raccoon_betrayal(seed);
        let b = simulate_pvpve_raccoon_betrayal(seed);
        assert!(a.economy_conserved);
        assert_eq!(a.betrayal_event.gold_stolen, b.betrayal_event.gold_stolen);
        assert_eq!(
            a.betrayal_event.bounty_pool_assigned,
            b.betrayal_event.bounty_pool_assigned
        );
    }
}

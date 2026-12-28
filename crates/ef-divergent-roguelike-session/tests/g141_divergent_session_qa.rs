//! G141.34 QA integration tests for `ef-divergent-roguelike-session`.
//!
//! Covers blessing/equation catalogs, starter-deck protection, bounded curio
//! inventory conservation, exact CurrencyLedger conservation and tamper
//! detection, StarMapGenerator floor boundaries and invariants, and
//! deterministic showcase digests.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_divergent_roguelike_session::{
    CurioPolarity, CurrencyLedger, MAX_CURIO_INVENTORY_CAP, MAX_REGULAR_FLOORS,
    MIN_CURIO_INVENTORY_CAP, MIN_DECK_SIZE, MIN_REGULAR_FLOORS, PathResonanceTier,
    RoguelikeBoundError, RunError, StarMapGenerator, WalletMode, blessing_catalog, curio_catalog,
    equation_catalog, evaluate_active_equations, evaluate_path_resonances,
    grant_curios_bounded_pure, remove_curios_bounded_pure, showcase_divergent_roguelike,
    starter_deck_for_seat, try_insert_unique_curio,
};
use ef_mtg_rules::PlayerId;

#[test]
fn catalogs_are_non_empty_pure_ascii_and_evaluations_are_deterministic() {
    let blessings = blessing_catalog();
    let equations = equation_catalog();
    let curios = curio_catalog();

    assert!(!blessings.is_empty());
    assert!(!equations.is_empty());
    assert!(!curios.is_empty());

    for b in &blessings {
        assert!(!b.id.trim().is_empty());
        assert!(!b.name.trim().is_empty());
        assert!(b.id.is_ascii() && b.name.is_ascii() && b.summary.is_ascii());
    }
    for eq in &equations {
        assert!(!eq.id.trim().is_empty());
        assert!(!eq.name.trim().is_empty());
        assert!(eq.id.is_ascii() && eq.name.is_ascii() && eq.summary.is_ascii());
    }
    assert!(curios.iter().any(|c| c.polarity == CurioPolarity::Positive));
    assert!(curios.iter().any(|c| c.polarity == CurioPolarity::Negative));
    assert!(curios.iter().any(|c| c.polarity == CurioPolarity::Weighted));

    let res_a = evaluate_path_resonances(&blessings);
    let res_b = evaluate_path_resonances(&blessings);
    assert_eq!(res_a, res_b);
    assert!(!res_a.is_empty());
    assert!(res_a.iter().all(|r| r.tier != PathResonanceTier::None));

    let eq_a = evaluate_active_equations(&blessings);
    let eq_b = evaluate_active_equations(&blessings);
    assert_eq!(eq_a, eq_b);
    assert!(!eq_a.is_empty());
}

#[test]
fn starter_decks_satisfy_min_size_and_have_non_empty_ids() {
    for seat in 0..4 {
        let deck = starter_deck_for_seat(seat);
        assert!(deck.len() >= MIN_DECK_SIZE);
        for card in &deck {
            assert!(!card.card_id.trim().is_empty());
            assert!(!card.name.trim().is_empty());
            assert!(card.card_id.is_ascii() && card.name.is_ascii());
        }
    }
    // Identical seat index produces deterministic starter deck.
    assert_eq!(starter_deck_for_seat(0), starter_deck_for_seat(0));
}

#[test]
fn curio_bounds_conserve_counts_and_reject_blank_duplicate_and_full_inserts() {
    // Cap is clamped into [MIN_CURIO_INVENTORY_CAP, MAX_CURIO_INVENTORY_CAP].
    let low = grant_curios_bounded_pure(0, 0, 5);
    assert_eq!(low.cap, MIN_CURIO_INVENTORY_CAP);
    assert_eq!(low.granted + low.rejected, 5);
    assert_eq!(low.count_after, 1);

    let high = grant_curios_bounded_pure(60, 500, 10);
    assert_eq!(high.cap, MAX_CURIO_INVENTORY_CAP);
    assert_eq!(high.granted, 4);
    assert_eq!(high.rejected, 6);
    assert_eq!(high.granted + high.rejected, 10);
    assert_eq!(high.count_after, MAX_CURIO_INVENTORY_CAP);

    assert_eq!(remove_curios_bounded_pure(3, 10), 0);
    assert_eq!(remove_curios_bounded_pure(5, 2), 3);

    let mut inv = BTreeSet::new();
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "   "),
        Err(RoguelikeBoundError::EmptyCurioId)
    );
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio_alpha"), Ok(1));
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "curio_alpha"),
        Err(RoguelikeBoundError::DuplicateCurioId {
            curio_id: "curio_alpha".to_owned(),
        })
    );
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio_beta"), Ok(2));
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "curio_gamma"),
        Err(RoguelikeBoundError::CurioInventoryFull { count: 2, cap: 2 })
    );
}

#[test]
fn currency_ledger_conserves_fragments_across_tax_interest_and_rejects_tampering() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut ledger = CurrencyLedger::new(WalletMode::Individual, &[p1, p2], 100);
    ledger.verify_conservation().expect("initial conservation");

    let (net, tax) = ledger.mint_with_tax(p1, 100, 1_250).expect("mint with tax");
    assert_eq!(net + tax, 100);
    assert_eq!(tax, 12);
    assert_eq!(net, 88);
    ledger.verify_conservation().expect("post-tax conservation");

    let interest = ledger.accrue_interest(p1, 500).expect("accrue interest");
    assert!(interest > 0);
    ledger
        .verify_conservation()
        .expect("post-interest conservation");

    ledger.transfer(p1, p2, 50).expect("transfer p1 -> p2");
    ledger
        .verify_conservation()
        .expect("post-transfer conservation");

    assert_eq!(
        ledger.transfer(p1, p1, 1),
        Err(RunError::SelfTransfer { player: p1 })
    );
    assert!(matches!(
        ledger.spend(p1, u64::MAX / 2),
        Err(RunError::InsufficientFragments { .. })
    ));

    // Tampered wallet balance breaks exact conservation invariant.
    ledger
        .player_balances
        .insert(p1, ledger.balance_for(p1) + 1);
    assert!(matches!(
        ledger.verify_conservation(),
        Err(RunError::ConservationViolated { .. })
    ));
}

#[test]
fn star_map_generator_enforces_floor_bounds_and_deterministic_invariants() {
    assert_eq!(
        StarMapGenerator::generate(7, MIN_REGULAR_FLOORS - 1),
        Err(RunError::InvalidFloorCount {
            floors: MIN_REGULAR_FLOORS - 1,
        })
    );
    assert_eq!(
        StarMapGenerator::generate(7, MAX_REGULAR_FLOORS + 1),
        Err(RunError::InvalidFloorCount {
            floors: MAX_REGULAR_FLOORS + 1,
        })
    );

    let map_a = StarMapGenerator::generate(0x005E_ED42, MIN_REGULAR_FLOORS).expect("min floor map");
    let map_b =
        StarMapGenerator::generate(0x005E_ED42, MIN_REGULAR_FLOORS).expect("repeat min map");
    assert_eq!(map_a, map_b);
    map_a.verify_invariants().expect("min map invariants");

    let map_max =
        StarMapGenerator::generate(0x005E_ED42, MAX_REGULAR_FLOORS).expect("max floor map");
    map_max.verify_invariants().expect("max map invariants");
}

#[test]
fn showcase_run_is_deterministic_and_passes_all_invariants() {
    let run_a = showcase_divergent_roguelike();
    let run_b = showcase_divergent_roguelike();
    assert!(run_a.invariants_verified);
    assert_eq!(run_a.replay_digest, run_b.replay_digest);
    assert_eq!(run_a, run_b);
    assert!(run_a.nodes_cleared > 0);
}

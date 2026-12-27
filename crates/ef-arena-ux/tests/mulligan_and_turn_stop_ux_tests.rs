//! Integration tests for `ef_arena_ux::mulligan_and_turn_stop_ux`.

use std::collections::BTreeSet;

use ef_arena_ux::{
    BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINDECK_CARDS, BO3_TOTAL_POOL_CARDS, Bo3DecklistPool,
    ControlMode, MULLIGAN_TURN_STOP_KANI_HARNESS_COUNT, MulliganSideboardError, PriorityStopConfig,
    StackStopPolicy, TurnStopOverrideDecision, apply_bo3_swap_pure,
    apply_london_mulligan_partition, compute_london_mulligan_pure, evaluate_phase_stop_with_config,
    evaluate_turn_stop_override_pure,
};
use ef_mtg_rules::{BeginningStep, EndingStep, StepOrPhase};

#[test]
fn london_mulligan_conserves_hand_and_library_counts() {
    assert_eq!(MULLIGAN_TURN_STOP_KANI_HARNESS_COUNT, 2);

    let p0 = compute_london_mulligan_pure(60, 0, 0);
    assert!(p0.valid);
    assert_eq!(p0.kept_hand, 7);
    assert_eq!(p0.remaining_library, 53);

    let p2 = compute_london_mulligan_pure(60, 2, 2);
    assert!(p2.valid);
    assert_eq!(p2.drawn_hand, 7);
    assert_eq!(p2.kept_hand, 5);
    assert_eq!(p2.bottomed_cards, 2);
    assert_eq!(p2.remaining_library, 55);
    assert_eq!(p2.kept_hand + p2.remaining_library, 60);

    assert!(!compute_london_mulligan_pure(60, 8, 7).valid);
    assert!(!compute_london_mulligan_pure(60, 2, 1).valid);

    let library: Vec<u32> = (8..=60).collect();
    let hand: Vec<u32> = (1..=7).collect();
    let out = apply_london_mulligan_partition(&library, &hand, &[2, 6], 2).unwrap();
    assert_eq!(out.kept_hand_ids, vec![1, 3, 4, 5, 7]);
    assert_eq!(out.resulting_library_ids.len(), 55);
    assert_eq!(
        out.kept_hand_ids.len() + out.resulting_library_ids.len(),
        60
    );

    assert!(matches!(
        apply_london_mulligan_partition(&library, &hand, &[99], 1),
        Err(MulliganSideboardError::BottomCardNotInHand { card_id: 99 })
    ));
    assert!(matches!(
        apply_london_mulligan_partition(&library, &hand, &[2, 2], 2),
        Err(MulliganSideboardError::DuplicateCardId { card_id: 2 })
    ));
}

#[test]
fn bo3_sideboard_swaps_preserve_60_min_15_max_and_75_total() {
    assert_eq!(BO3_MIN_MAINDECK_CARDS, 60);
    assert_eq!(BO3_MAX_SIDEBOARD_CARDS, 15);
    assert_eq!(BO3_TOTAL_POOL_CARDS, 75);

    let ok = apply_bo3_swap_pure(60, 15, 3, 3);
    assert!(ok.valid);
    assert_eq!(ok.maindeck, 60);
    assert_eq!(ok.sideboard, 15);
    assert_eq!(ok.total, 75);

    // Reject dropping maindeck below 60 or pushing sideboard above 15.
    assert!(!apply_bo3_swap_pure(60, 15, 1, 0).valid);
    assert!(!apply_bo3_swap_pure(62, 13, 3, 0).valid);

    // Valid asymmetric trim from 62/13 -> 60/15.
    let trim = apply_bo3_swap_pure(62, 13, 2, 0);
    assert!(trim.valid);
    assert_eq!(trim.maindeck, 60);
    assert_eq!(trim.sideboard, 15);
    assert_eq!(trim.total, 75);

    let mut pool = Bo3DecklistPool {
        maindeck_cards: (1..=60).collect(),
        sideboard_cards: (101..=115).collect(),
    };
    let swapped = pool.swap_cards(&[1, 2], &[101, 102]).unwrap();
    assert_eq!(swapped.total, 75);
    assert_eq!(pool.maindeck_cards.len(), 60);
    assert_eq!(pool.sideboard_cards.len(), 15);
    assert!(pool.maindeck_cards.contains(&101));
    assert!(pool.sideboard_cards.contains(&1));

    assert!(matches!(
        pool.swap_cards(&[999], &[103]),
        Err(MulliganSideboardError::MissingSwapCard { card_id: 999 })
    ));
}

#[test]
fn per_phase_turn_stop_overrides_interact_cleanly_with_autopass() {
    assert_eq!(
        evaluate_turn_stop_override_pure(true, false, 0),
        TurnStopOverrideDecision::PauseFullControl
    );
    assert_eq!(
        evaluate_turn_stop_override_pure(false, true, 0),
        TurnStopOverrideDecision::PauseExplicitStop
    );
    assert_eq!(
        evaluate_turn_stop_override_pure(false, false, 2),
        TurnStopOverrideDecision::PauseLegalActionAvailable
    );
    assert_eq!(
        evaluate_turn_stop_override_pure(false, false, 0),
        TurnStopOverrideDecision::AutoPass
    );

    let mut own_stops = BTreeSet::new();
    let upkeep = StepOrPhase::Beginning(BeginningStep::Upkeep);
    let end_step = StepOrPhase::Ending(EndingStep::End);
    let _ = own_stops.insert(upkeep);
    let mut opp_stops = BTreeSet::new();
    let _ = opp_stops.insert(end_step);
    let cfg = PriorityStopConfig {
        control_mode: ControlMode::SmartPass,
        own_turn_stops: own_stops,
        opponent_turn_stops: opp_stops,
        stack_stop_policy: StackStopPolicy::PauseOnlyIfLegalResponse,
    };

    assert_eq!(
        evaluate_phase_stop_with_config(upkeep, true, 0, &cfg),
        TurnStopOverrideDecision::PauseExplicitStop
    );
    assert_eq!(
        evaluate_phase_stop_with_config(upkeep, false, 0, &cfg),
        TurnStopOverrideDecision::AutoPass
    );
    assert_eq!(
        evaluate_phase_stop_with_config(end_step, false, 0, &cfg),
        TurnStopOverrideDecision::PauseExplicitStop
    );
    assert_eq!(
        evaluate_phase_stop_with_config(StepOrPhase::PrecombatMain, true, 1, &cfg),
        TurnStopOverrideDecision::PauseLegalActionAvailable
    );
}

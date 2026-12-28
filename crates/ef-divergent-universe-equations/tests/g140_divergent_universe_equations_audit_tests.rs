#![forbid(unsafe_code)]

//! Targeted audit regression tests for bounded composite occurrence recursion,
//! wide `u64` weighted outcome selection (wasm32-identical), and saturating
//! starting fragment accounting.

use ef_divergent_universe_equations::{
    AscensionLevel, ChoiceCost, DivergentRunState, OccurrenceChoice, OccurrenceEvent, OccurrenceId,
    OccurrenceOutcome, OutcomeTableEntry, SplitMix64, SpoilerTier, select_weighted_outcome,
    starter_equation_catalog,
};

#[test]
fn deeply_nested_composite_occurrence_does_not_overflow_stack() {
    let mut nested = OccurrenceOutcome::GrantFragments(5);
    for _ in 0..80 {
        nested = OccurrenceOutcome::Composite(vec![nested]);
    }
    let catalog = vec![OccurrenceEvent {
        id: OccurrenceId::new("occ-deep"),
        title: "Deep Chain".to_owned(),
        spoiler_tier: SpoilerTier::EarlyBook,
        prompt: "Nested outcome stress test.".to_owned(),
        choices: vec![OccurrenceChoice {
            label: "Resolve".to_owned(),
            cost: ChoiceCost::Free,
            outcomes: vec![OutcomeTableEntry {
                weight: 1,
                outcome: nested,
            }],
        }],
    }];

    let mut run = DivergentRunState::new(
        7,
        AscensionLevel::ZERO,
        SpoilerTier::EarlyBook,
        starter_equation_catalog(),
    );
    let before = run.fragments;
    let outcome = run
        .resolve_occurrence_choice(&catalog, &OccurrenceId::new("occ-deep"), 0)
        .expect("bounded recursion completes cleanly");
    assert!(outcome.is_some());
    assert_eq!(run.fragments, before);
}

#[test]
fn weighted_outcome_handles_weights_exceeding_u32_max() {
    let entries = vec![
        OutcomeTableEntry {
            weight: u32::MAX,
            outcome: OccurrenceOutcome::GrantFragments(1),
        },
        OutcomeTableEntry {
            weight: u32::MAX,
            outcome: OccurrenceOutcome::GrantFragments(2),
        },
        OutcomeTableEntry {
            weight: 0,
            outcome: OccurrenceOutcome::Nothing,
        },
    ];
    let mut rng = SplitMix64::new(0x1234_5678_9ABC_DEF0);
    let mut saw_first = false;
    let mut saw_second = false;
    for _ in 0..64 {
        let (idx, _) = select_weighted_outcome(&entries, &mut rng).expect("non-zero weight");
        assert!(
            idx == 0 || idx == 1,
            "zero-weight entry must never be selected"
        );
        if idx == 0 {
            saw_first = true;
        } else {
            saw_second = true;
        }
    }
    assert!(saw_first && saw_second);
}

#[test]
fn all_zero_weights_and_empty_entries_return_none() {
    let mut rng = SplitMix64::new(42);
    assert!(select_weighted_outcome(&[], &mut rng).is_none());
    let zeros = [OutcomeTableEntry {
        weight: 0,
        outcome: OccurrenceOutcome::Nothing,
    }];
    assert!(select_weighted_outcome(&zeros, &mut rng).is_none());
}

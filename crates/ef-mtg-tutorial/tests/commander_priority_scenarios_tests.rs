//! Integration tests for 4-player Commander priority, APNAP, tax/color-identity,
//! smart auto-pass, and Rule-0 privacy/Ante safety tutorial scenarios.

use ef_mtg_tutorial::{
    COLOR_BIT_G, COLOR_BIT_R, COLOR_BIT_U, COMMANDER_SCENARIO_COUNT, CommanderScenarioDeckState,
    CommanderScenarioId, MAX_COMPLETION_BPS, ScenarioAction, StepEvalOutcome, TOTAL_SCENARIO_STEPS,
    apnap_seating_order, commander_tax_mana, compute_completion_ratio_bps,
    default_commander_scenario_deck, evaluate_commander_cast_legality, has_four_distinct_seats,
};

#[test]
fn apnap_order_cycles_four_distinct_seats_and_rejects_duplicates() {
    for seat in 0..8u8 {
        let order = apnap_seating_order(seat);
        assert_eq!(order[0], seat % 4);
        assert!(has_four_distinct_seats(order));
    }
    assert!(!has_four_distinct_seats([0, 1, 1, 2]));
    assert!(!has_four_distinct_seats([0, 1, 2, 4]));
}

#[test]
fn commander_tax_and_color_identity_legality_checks() {
    assert_eq!(commander_tax_mana(0), 0);
    assert_eq!(commander_tax_mana(2), 4);
    assert_eq!(commander_tax_mana(5), 10);

    let ug = COLOR_BIT_U | COLOR_BIT_G;
    let legal = evaluate_commander_cast_legality(ug, COLOR_BIT_U, 2, 3, 7);
    assert!(legal.color_identity_legal);
    assert_eq!(legal.commander_tax, 4);
    assert_eq!(legal.total_mana_cost, 7);
    assert!(legal.can_afford);
    assert!(legal.legal_to_cast);

    let off_color = evaluate_commander_cast_legality(ug, COLOR_BIT_R, 0, 2, 10);
    assert!(!off_color.color_identity_legal);
    assert!(!off_color.legal_to_cast);
}

#[test]
fn complete_all_four_scenarios_with_mistake_recovery_and_digest() {
    let deck = default_commander_scenario_deck();
    assert_eq!(deck.len(), COMMANDER_SCENARIO_COUNT);

    let mut state = CommanderScenarioDeckState::new(1);
    assert_eq!(state.active_seat, 1);
    assert_eq!(state.completion_ratio_bps(), 0);

    // Wrong APNAP order returns coaching hint without advancing.
    let wrong = state.evaluate_step(
        CommanderScenarioId::ApnapFourSeatOrdering,
        0,
        ScenarioAction::OrderApnapSeats {
            order: [0, 1, 2, 3],
        },
    );
    assert!(matches!(wrong, StepEvalOutcome::Incorrect { .. }));
    assert_eq!(state.mistake_count, 1);
    assert_eq!(state.completed_step_count(), 0);

    // Out-of-range step index fails cleanly.
    assert_eq!(
        state.evaluate_step(
            CommanderScenarioId::ApnapFourSeatOrdering,
            9,
            ScenarioAction::EnableHoldPriority,
        ),
        StepEvalOutcome::InvalidStepIndex
    );

    let ug = COLOR_BIT_U | COLOR_BIT_G;
    let plan: [(CommanderScenarioId, u8, ScenarioAction); TOTAL_SCENARIO_STEPS] = [
        (
            CommanderScenarioId::ApnapFourSeatOrdering,
            0,
            ScenarioAction::OrderApnapSeats {
                order: [1, 2, 3, 0],
            },
        ),
        (
            CommanderScenarioId::ApnapFourSeatOrdering,
            1,
            ScenarioAction::OrderApnapSeats {
                order: [2, 3, 0, 1],
            },
        ),
        (
            CommanderScenarioId::ApnapFourSeatOrdering,
            2,
            ScenarioAction::EnableHoldPriority,
        ),
        (
            CommanderScenarioId::SmartAutoPassAndInterruptHold,
            0,
            ScenarioAction::AutoPassEmptyStack,
        ),
        (
            CommanderScenarioId::SmartAutoPassAndInterruptHold,
            1,
            ScenarioAction::EnableHoldPriority,
        ),
        (
            CommanderScenarioId::SmartAutoPassAndInterruptHold,
            2,
            ScenarioAction::ResolveInterruptOnStack,
        ),
        (
            CommanderScenarioId::CommanderTaxAndColorIdentity,
            0,
            ScenarioAction::VerifyCommanderTax {
                prior_casts: 2,
                submitted_tax: 4,
            },
        ),
        (
            CommanderScenarioId::CommanderTaxAndColorIdentity,
            1,
            ScenarioAction::CheckColorIdentity {
                commander_mask: ug,
                card_mask: COLOR_BIT_U,
                submitted_legal: true,
            },
        ),
        (
            CommanderScenarioId::CommanderTaxAndColorIdentity,
            2,
            ScenarioAction::CheckColorIdentity {
                commander_mask: ug,
                card_mask: COLOR_BIT_R,
                submitted_legal: false,
            },
        ),
        (
            CommanderScenarioId::Rule0PrivacyAndAnteSafety,
            0,
            ScenarioAction::ToggleDecklistClosed,
        ),
        (
            CommanderScenarioId::Rule0PrivacyAndAnteSafety,
            1,
            ScenarioAction::BlockStarterDeckFromAnte,
        ),
        (
            CommanderScenarioId::Rule0PrivacyAndAnteSafety,
            2,
            ScenarioAction::ConfirmLearnedDesignsPermanent,
        ),
    ];

    for (scenario, step, action) in plan {
        let out = state.evaluate_step(scenario, step, action);
        assert!(matches!(
            out,
            StepEvalOutcome::Passed { .. } | StepEvalOutcome::ScenarioCompleted { .. }
        ));
    }

    assert_eq!(state.completed_step_count(), TOTAL_SCENARIO_STEPS as u32);
    assert_eq!(state.completion_ratio_bps(), MAX_COMPLETION_BPS);
    assert_eq!(compute_completion_ratio_bps(5, 0), 0);
    assert_eq!(compute_completion_ratio_bps(99, 12), MAX_COMPLETION_BPS);

    // Repeating a finished step returns AlreadyCompleted idempotently.
    assert_eq!(
        state.evaluate_step(
            CommanderScenarioId::Rule0PrivacyAndAnteSafety,
            2,
            ScenarioAction::ConfirmLearnedDesignsPermanent,
        ),
        StepEvalOutcome::AlreadyCompleted {
            scenario: CommanderScenarioId::Rule0PrivacyAndAnteSafety,
            step_index: 2,
        }
    );

    let json = serde_json::to_string(&state).expect("serialize scenario state");
    let decoded: CommanderScenarioDeckState =
        serde_json::from_str(&json).expect("deserialize scenario state");
    assert_eq!(decoded, state);
    assert_eq!(decoded.digest_fnv1a(), state.digest_fnv1a());
    assert_eq!(decoded.digest_hex().len(), 16);
}

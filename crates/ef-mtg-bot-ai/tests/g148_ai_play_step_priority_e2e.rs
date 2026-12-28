//! E2E tests for deterministic AI step and APNAP priority-execution helpers.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_bot_ai::{
    AiCandidateAction, AiPlayStepInput, AiStepAction, RESPONSE_HOLD_SCORE_THRESHOLD,
    execute_ai_play_priority, execute_ai_play_step,
};
use ef_mtg_rules::{Phase, PlayerId};

#[test]
fn ai_play_step_respects_timing_hold_up_and_deterministic_tie_break() {
    let p1 = PlayerId(1);

    // Sorcery-speed spell is illegal while stack is non-empty; instant-speed still legal.
    let stack_input = AiPlayStepInput {
        seat: p1,
        current_phase: Phase::PrecombatMain,
        stack_len: 1,
        auto_pass_when_no_legal: true,
        reserve_mana_for_response: false,
        candidates: vec![
            AiCandidateAction {
                id: "wrath".to_owned(),
                is_spell: true,
                target: None,
                score: 90,
                requires_empty_stack: true,
                is_instant_speed: false,
            },
            AiCandidateAction {
                id: "counterspell".to_owned(),
                is_spell: true,
                target: Some(PlayerId(2)),
                score: 40,
                requires_empty_stack: false,
                is_instant_speed: true,
            },
        ],
    };
    let out = execute_ai_play_step(&stack_input);
    assert!(!out.passed_priority);
    assert_eq!(out.legal_candidates_considered, 1);
    assert_eq!(
        out.action,
        AiStepAction::CastSpell {
            card_id: "counterspell".to_owned(),
            target: Some(PlayerId(2)),
            priority_score: 40,
        }
    );

    // Reserve-mana hold-up skips low-score sorcery play on empty stack.
    let hold_input = AiPlayStepInput {
        seat: p1,
        current_phase: Phase::PrecombatMain,
        stack_len: 0,
        auto_pass_when_no_legal: true,
        reserve_mana_for_response: true,
        candidates: vec![AiCandidateAction {
            id: "value_rock".to_owned(),
            is_spell: true,
            target: None,
            score: RESPONSE_HOLD_SCORE_THRESHOLD - 1,
            requires_empty_stack: true,
            is_instant_speed: false,
        }],
    };
    let hold_out = execute_ai_play_step(&hold_input);
    assert!(hold_out.passed_priority);
    assert_eq!(hold_out.action, AiStepAction::PassPriorityHoldUp);

    // Deterministic tie-break chooses lexicographically smallest id.
    let tie_input = AiPlayStepInput {
        seat: p1,
        current_phase: Phase::PostcombatMain,
        stack_len: 0,
        auto_pass_when_no_legal: true,
        reserve_mana_for_response: false,
        candidates: vec![
            AiCandidateAction {
                id: "zeta_ability".to_owned(),
                is_spell: false,
                target: None,
                score: 25,
                requires_empty_stack: false,
                is_instant_speed: true,
            },
            AiCandidateAction {
                id: "alpha_ability".to_owned(),
                is_spell: false,
                target: None,
                score: 25,
                requires_empty_stack: false,
                is_instant_speed: true,
            },
        ],
    };
    assert_eq!(
        execute_ai_play_step(&tie_input).action,
        AiStepAction::ActivateAbility {
            source_id: "alpha_ability".to_owned(),
            priority_score: 25,
        }
    );
}

#[test]
fn ai_play_priority_rotates_apnap_and_stops_on_first_action() {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let seats = [p1, p2, p3, p4];
    let mut inputs = BTreeMap::new();
    let _ = inputs.insert(
        p3,
        AiPlayStepInput {
            seat: p3,
            current_phase: Phase::Ending(ef_mtg_rules::EndingStep::End),
            stack_len: 0,
            auto_pass_when_no_legal: true,
            reserve_mana_for_response: false,
            candidates: vec![AiCandidateAction {
                id: "flash_threat".to_owned(),
                is_spell: true,
                target: None,
                score: 60,
                requires_empty_stack: false,
                is_instant_speed: true,
            }],
        },
    );

    let cycle = execute_ai_play_priority(&seats, p1, &inputs, 8);
    assert!(!cycle.all_passed);
    assert_eq!(cycle.stopping_seat, Some(p3));
    assert_eq!(cycle.rounds_executed, 3);
    assert_eq!(
        cycle.actions_taken[0].action,
        AiStepAction::AutoPassNoLegalMoves
    );
    assert_eq!(
        cycle.actions_taken[1].action,
        AiStepAction::AutoPassNoLegalMoves
    );
    assert!(!cycle.actions_taken[2].passed_priority);

    // When no seat acts, cycle completes with all_passed = true.
    let empty_cycle = execute_ai_play_priority(&seats, p2, &BTreeMap::new(), 8);
    assert!(empty_cycle.all_passed);
    assert_eq!(empty_cycle.stopping_seat, None);
    assert_eq!(empty_cycle.rounds_executed, 4);
}

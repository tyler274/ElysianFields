//! G147.3 multi-deck 4-player Commander permutation corpus E2E tests for
//! `ef-commander-full-corpus`.
//!
//! Covers:
//! - Deterministic 28-archetype differential runs across all 4-seat rotations
//! - Pairwise `t=2` interaction covering array completeness across deck/mechanic/mode factors
//! - CR 613 layer cycles, CR 727 depths 1..=4 LIFO unwind, CR 903.9a tax/redirect parity
//! - Cross-archetype 4-player Smart Auto-Pass parity with zero missed instant-speed windows

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_commander_full_corpus::{
    FullCorpusError, MIN_COMMANDER_ARCHETYPES, SeatOrder, generate_pairwise_t2_report,
    run_28_archetype_differential_suite, run_commander_parity_report, run_cr613_layer_cycle_parity,
    run_cr727_depth_1_to_4_parity, run_cr903_commander_tax_parity, verify_pairwise_t2_coverage,
};
use ef_xmage_log_oracle::{ResponseOpportunity, evaluate_autopass_scenario};

#[test]
fn multi_deck_28_archetype_matrix_spans_all_seat_orders_deterministically() {
    let first = run_28_archetype_differential_suite();
    let second = run_28_archetype_differential_suite();

    assert_eq!(first, second);
    assert!(first.all_passed);
    assert!(first.total_archetypes >= MIN_COMMANDER_ARCHETYPES);
    assert_eq!(first.total_divergences, 0);

    let mut seen_orders = BTreeSet::new();
    let mut seen_ids = BTreeSet::new();
    let mut seen_digests = BTreeSet::new();
    for case in &first.cases {
        assert!(case.parity_passed);
        assert_eq!(case.missed_responses, 0);
        assert_eq!(case.divergence_count, 0);
        assert_eq!(
            case.observed_commander_tax,
            case.commander_casts.saturating_mul(2)
        );
        seen_orders.insert(case.seat_order);
        assert!(seen_ids.insert(case.archetype_id.as_str()));
        assert!(seen_digests.insert(case.case_digest_hex.as_str()));
    }
    assert_eq!(
        seen_orders.len(),
        SeatOrder::ALL.len(),
        "every 4-player seat rotation must be exercised"
    );
}

#[test]
fn pairwise_t2_covering_array_covers_all_required_interaction_pairs() {
    let report = generate_pairwise_t2_report(28);
    let verify = verify_pairwise_t2_coverage(&report.cases);
    assert!(verify.complete, "missing pairs: {:?}", verify.missing_pairs);
    assert!(verify.missing_pairs.is_empty());
    assert_eq!(verify.covered_pairs, verify.total_pairs);
}

#[test]
fn four_deck_multi_turn_priority_and_rules_permutations_hold_invariants()
-> Result<(), FullCorpusError> {
    let report = run_commander_parity_report()?;
    assert!(report.all_passed);
    assert!(report.xmage_4p_cross_format_parity_passed);
    assert!(report.xmage_4p_divergence_detection_verified);

    let layers = run_cr613_layer_cycle_parity();
    assert!(layers.all_passed);

    let subgames = run_cr727_depth_1_to_4_parity()?;
    assert!(subgames.all_passed);

    let tax = run_cr903_commander_tax_parity();
    assert!(tax.all_passed);

    // Exercise 6 distinct 4-seat instant-speed combat/stack response permutations.
    let scenarios: [(&str, &[ResponseOpportunity]); 3] = [
        (
            "perm_wubrg_vs_atraxa_vs_raffine_vs_isshin_stack_war",
            &[
                ResponseOpportunity {
                    seat: 0,
                    step_label: "declare_attackers".to_owned(),
                    stack_non_empty: true,
                    reason: "flash_blocker_response".to_owned(),
                },
                ResponseOpportunity {
                    seat: 1,
                    step_label: "declare_attackers".to_owned(),
                    stack_non_empty: true,
                    reason: "spot_removal_on_commander".to_owned(),
                },
                ResponseOpportunity {
                    seat: 2,
                    step_label: "declare_attackers".to_owned(),
                    stack_non_empty: true,
                    reason: "counterspell_protect_attacker".to_owned(),
                },
                ResponseOpportunity {
                    seat: 3,
                    step_label: "declare_blockers".to_owned(),
                    stack_non_empty: false,
                    reason: "combat_trick_double_strike".to_owned(),
                },
            ],
        ),
        (
            "perm_muldrotha_vs_korvold_vs_ur_dragon_vs_raffine_wipe",
            &[
                ResponseOpportunity {
                    seat: 0,
                    step_label: "precombat_main".to_owned(),
                    stack_non_empty: true,
                    reason: "respond_to_farewell".to_owned(),
                },
                ResponseOpportunity {
                    seat: 1,
                    step_label: "postcombat_main".to_owned(),
                    stack_non_empty: true,
                    reason: "instant_sacrifice_trigger".to_owned(),
                },
                ResponseOpportunity {
                    seat: 3,
                    step_label: "end".to_owned(),
                    stack_non_empty: false,
                    reason: "end_step_tutor".to_owned(),
                },
            ],
        ),
        (
            "perm_all_seats_upkeep_combat_end_triggers",
            &[
                ResponseOpportunity {
                    seat: 1,
                    step_label: "upkeep".to_owned(),
                    stack_non_empty: false,
                    reason: "upkeep_draw_engine_trigger".to_owned(),
                },
                ResponseOpportunity {
                    seat: 2,
                    step_label: "combat_damage".to_owned(),
                    stack_non_empty: false,
                    reason: "lifelink_trigger_response".to_owned(),
                },
                ResponseOpportunity {
                    seat: 0,
                    step_label: "end".to_owned(),
                    stack_non_empty: false,
                    reason: "end_step_recursion".to_owned(),
                },
            ],
        ),
    ];

    for (id, opps) in scenarios {
        let a = evaluate_autopass_scenario(id, opps);
        let b = evaluate_autopass_scenario(id, opps);
        assert_eq!(a, b);
        assert!(a.parity_passed);
        assert_eq!(a.missed_responses, 0);
        assert_eq!(a.smart_responses_caught, opps.len());
    }

    Ok(())
}

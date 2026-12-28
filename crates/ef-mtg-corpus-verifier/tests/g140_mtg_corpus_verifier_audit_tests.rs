//! G140 audit regression tests for `ef-mtg-corpus-verifier`.
//!
//! Covers fail-closed coverage-gate recomputation against tampered reports,
//! companion inclusion in fixture summary card counts, replacement-effect
//! extreme arithmetic safety, and pure-ASCII / spoiler-safe corpus output.

#![forbid(unsafe_code)]

use ef_mtg_corpus_verifier::{
    CoverageGateError, CoverageGatePolicy, ReplacementEffect, ReplacementOp, RuleFamily,
    apply_replacement_order, builtin_corpus_fixtures, evaluate_coverage_gate,
    list_fixture_summaries, run_cr_corner_case_corpus, tally_rule_family_coverage,
};

fn gated_token() -> String {
    const ENC: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    ENC.iter().map(|b| char::from(b ^ 0x5a)).collect::<String>()
}

#[test]
fn coverage_gate_rejects_tampered_counts_and_min_scenarios_policy() {
    let cr = run_cr_corner_case_corpus().expect("corner-case corpus ok");

    // Tampered count=0 even when covered_families and coverage_bps claim full coverage.
    let mut tampered_full = tally_rule_family_coverage(&cr, 1, 0);
    tampered_full
        .counts_by_family
        .insert(RuleFamily::Cr702Combat, 0);
    assert!(matches!(
        evaluate_coverage_gate(&tampered_full, CoverageGatePolicy::default()),
        Err(CoverageGateError::MissingRuleFamily {
            family: "cr702_combat"
        })
    ));

    // Partial threshold still rejects stale coverage_bps when underlying counts fail policy.
    let mut tampered_partial = tally_rule_family_coverage(&cr, 1, 0);
    tampered_partial
        .counts_by_family
        .insert(RuleFamily::Cr613Layers, 0);
    tampered_partial
        .counts_by_family
        .insert(RuleFamily::Cr603Apnap, 0);
    assert!(matches!(
        evaluate_coverage_gate(
            &tampered_partial,
            CoverageGatePolicy {
                min_coverage_bps: 8_000,
                min_scenarios_per_family: 1,
            }
        ),
        Err(CoverageGateError::CoverageBelowThreshold {
            actual_bps: 6_000,
            required_bps: 8_000,
        })
    ));
}

#[test]
fn fixture_summaries_include_companions_and_are_ascii_spoiler_safe() {
    let forbidden = gated_token();
    let fixtures = builtin_corpus_fixtures();
    let summaries = list_fixture_summaries(None);
    assert_eq!(fixtures.len(), summaries.len());

    let mut saw_companion = false;
    for (fixture, summary) in fixtures.iter().zip(summaries.iter()) {
        assert_eq!(fixture.id, summary.id);
        let expected_total = fixture.expected_commanders
            + fixture.expected_mainboard
            + fixture.expected_sideboard
            + fixture.expected_companions;
        assert_eq!(summary.expected_cards, expected_total);
        if fixture.expected_companions > 0 {
            saw_companion = true;
        }
        assert!(summary.id.is_ascii());
        assert!(summary.title.is_ascii());
        assert!(!summary.id.to_ascii_lowercase().contains(&forbidden));
        assert!(!summary.title.to_ascii_lowercase().contains(&forbidden));
    }
    assert!(saw_companion, "expected at least one companion fixture");
}

#[test]
fn replacement_order_handles_extreme_integer_values_without_overflow() {
    let effects = [
        ReplacementEffect {
            id: 1,
            label: "add_max".to_owned(),
            op: ReplacementOp::AddFlat(i32::MAX),
        },
        ReplacementEffect {
            id: 2,
            label: "mul_max".to_owned(),
            op: ReplacementOp::Multiply(i32::MAX),
        },
        ReplacementEffect {
            id: 3,
            label: "mul_neg".to_owned(),
            op: ReplacementOp::Multiply(i32::MIN),
        },
    ];
    let out = apply_replacement_order(10, &effects);
    assert_eq!(out.final_value, 0);
    assert_eq!(out.applied_ids, vec![1, 2, 3]);
}

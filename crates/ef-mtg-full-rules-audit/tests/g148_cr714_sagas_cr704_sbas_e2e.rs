//! E2E audit matrix tests verifying CR 714 Sagas (Read Ahead + sacrifice SBA),
//! CR 704.5d/j/q zone-level SBAs, and deterministic full-rules audit coverage.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_full_rules_audit::{
    BPS_SCALE, DEFAULT_PASS_RATE_FLOOR_BPS, FullRulesAuditReport, RuleAuditCounts,
    RuleAuditOutcome, record_rule_audit_outcome, run_full_rules_audit_showcase,
    validate_coverage_and_pass_floors, validate_fixture_suite_coverage,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId, ZoneId};
use ef_mtg_rules::saga::SagaState;
use ef_mtg_rules::state::CounterKind;
use ef_mtg_rules::turn::Phase;
use ef_mtg_rules::zones::{
    ZoneContents, ZoneKind, apply_counter_annihilation, evaporate_tokens_in_zone,
    select_legend_rule_survivor,
};

#[test]
fn expanded_cr714_and_cr704_matrix_passes_audit_accounting() {
    let mut outcomes = Vec::new();

    // 1. CR 714.3 Read Ahead + CR 714.4 / 704.5s sacrifice gate.
    let mut saga = SagaState::with_chapters(3);
    let read_ahead = saga
        .enter_with_read_ahead(ObjectId(1), PlayerId(1), 2)
        .expect("read ahead ok");
    let ch3 = saga.advance_on_precombat_main(ObjectId(1), PlayerId(1), Phase::PrecombatMain);
    let held_while_on_stack = !saga.should_sacrifice_sba();
    saga.mark_final_chapter_resolved();
    let sacrificed_after_resolution = saga.should_sacrifice_sba();
    let saga_ok = read_ahead.skipped_chapters == vec![1]
        && read_ahead.triggered.chapter == 2
        && ch3.len() == 1
        && ch3[0].chapter == 3
        && held_while_on_stack
        && sacrificed_after_resolution;
    outcomes.push(if saga_ok {
        RuleAuditOutcome::Passed
    } else {
        RuleAuditOutcome::Failed
    });

    // 2. CR 704.5d token evaporation outside battlefield only.
    let tokens: BTreeSet<ObjectId> = [ObjectId(50)].into_iter().collect();
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    bf.push_top(ObjectId(50));
    let mut gy = ZoneContents::new(ZoneId(2), ZoneKind::Graveyard, Some(PlayerId(1)));
    gy.push_top(ObjectId(50));
    gy.push_top(ObjectId(51));
    let bf_res = evaporate_tokens_in_zone(&mut bf, &tokens);
    let gy_res = evaporate_tokens_in_zone(&mut gy, &tokens);
    let token_ok = bf_res.evaporated.is_empty()
        && bf.contains(ObjectId(50))
        && gy_res.evaporated == vec![ObjectId(50)]
        && gy.objects() == [ObjectId(51)];
    outcomes.push(if token_ok {
        RuleAuditOutcome::Passed
    } else {
        RuleAuditOutcome::Failed
    });

    // 3. CR 704.5j Legend Rule owner-chosen survivor.
    let legend = select_legend_rule_survivor(
        PlayerId(1),
        "Chronicle Sentinel",
        &[ObjectId(11), ObjectId(12), ObjectId(13)],
        ObjectId(12),
    )
    .expect("legend selection ok");
    let legend_ok = legend.kept_survivor == ObjectId(12)
        && legend.sent_to_graveyard == vec![ObjectId(11), ObjectId(13)];
    outcomes.push(if legend_ok {
        RuleAuditOutcome::Passed
    } else {
        RuleAuditOutcome::Failed
    });

    // 4. CR 704.5q counter annihilation.
    let mut counters = BTreeMap::new();
    let _ = counters.insert(CounterKind::PlusOnePlusOne, 3);
    let _ = counters.insert(CounterKind::MinusOneMinusOne, 2);
    let ann = apply_counter_annihilation(&mut counters);
    let counter_ok = ann.annihilated_pairs == 2
        && counters.get(&CounterKind::PlusOnePlusOne) == Some(&1)
        && !counters.contains_key(&CounterKind::MinusOneMinusOne);
    outcomes.push(if counter_ok {
        RuleAuditOutcome::Passed
    } else {
        RuleAuditOutcome::Failed
    });

    // Integrate into full-rules audit showcase accounting.
    let report = run_full_rules_audit_showcase().expect("showcase report");
    let (cov_bps, pass_bps) =
        validate_fixture_suite_coverage(&report.fixtures).expect("fixture suite valid");
    assert_eq!((cov_bps, pass_bps), (BPS_SCALE, BPS_SCALE));

    let mut counts = RuleAuditCounts::new(
        u64::try_from(report.passed_fixtures).expect("u64"),
        u64::try_from(report.total_fixtures - report.passed_fixtures).expect("u64"),
        0,
        u64::try_from(report.total_fixtures).expect("u64"),
    )
    .expect("conserved base counts");
    for outcome in outcomes {
        counts = record_rule_audit_outcome(counts, outcome).expect("record outcome");
    }
    assert_eq!(counts.total, 116);
    assert_eq!(counts.passed, 116);
    assert_eq!(
        validate_coverage_and_pass_floors(
            counts.passed,
            counts.failed,
            counts.skipped,
            counts.total,
            BPS_SCALE,
            DEFAULT_PASS_RATE_FLOOR_BPS,
        ),
        Ok((BPS_SCALE, BPS_SCALE))
    );
}

#[test]
fn full_rules_audit_showcase_roundtrips_deterministically() {
    let first = run_full_rules_audit_showcase().expect("first run");
    let second = run_full_rules_audit_showcase().expect("second run");
    assert_eq!(first, second);
    assert_eq!(first.audit_checksum, second.audit_checksum);
    assert!(first.all_passed);
    assert_ne!(first.audit_checksum, 0);

    let encoded = serde_json::to_string(&first).expect("encode json");
    let decoded: FullRulesAuditReport = serde_json::from_str(&encoded).expect("decode json");
    assert_eq!(decoded, first);
}

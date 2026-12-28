//! Expanded 4-player Commander corner-case parity tests for `ef-commander-full-corpus`.
//!
//! Covers:
//! - CR 613 layer dependency cycles, timestamp fallbacks, and full 7-layer stack evaluation.
//! - CR 704 SBA integration (including legend rule `mech_12_legend_rule_per_controller` via the
//!   112-fixture `ef-mtg-full-rules-audit` suite).
//! - CR 903 commander replacement & tax scaling (+2 per cast, Rest in Peace redirect, shields).
//! - CR 727 recursive Shahrazad-style subgames (depths 1..=4 LIFO unwind, life halving, zone/tax
//!   isolation, max-depth cap, snapshot roundtrip, CR 104.4b loop guard).
//! - Smart Auto-Pass parity across all 4 seats, deterministic replay digests, and pure-ASCII JSON.

use std::collections::BTreeSet;

use ef_commander_full_corpus::{
    CommanderParityReport, FullCorpusError, MAX_VERIFIED_SUBGAME_DEPTH,
    run_28_archetype_differential_suite, run_commander_parity_report,
    run_commander_parity_report_json, run_cr613_layer_cycle_parity, run_cr727_depth_1_to_4_parity,
    run_cr903_commander_tax_parity,
};
use ef_mtg_full_rules_audit::{
    LoopGuardOutcome, eval_blood_moon_urborg, eval_full_seven_layers, eval_humility_opalescence,
    evaluate_mandatory_loop_guard, run_all_fixtures, run_layers_and_replacements_audit,
    run_subgames_audit,
};

#[test]
fn cr613_layers_dependencies_and_replacement_audit_all_pass_deterministically() {
    let lr1 = run_layers_and_replacements_audit();
    let lr2 = run_layers_and_replacements_audit();
    assert_eq!(lr1, lr2);
    assert!(lr1.all_passed);
    assert_eq!(lr1.passed_count, lr1.total_count);
    assert!(
        lr1.replacement_cases
            .iter()
            .find(|c| c.id == "cr614_self_replacement_first")
            .is_some_and(|c| c.passed)
    );
    assert!(
        lr1.replacement_cases
            .iter()
            .find(|c| c.id == "cr614_single_use_no_infinite_loop")
            .is_some_and(|c| c.passed && c.single_use_triggered)
    );

    let (hum_first, hum_ok) = eval_humility_opalescence(true);
    let (opal_first, opal_ok) = eval_humility_opalescence(false);
    assert!(hum_ok && opal_ok);
    assert_eq!(hum_first.detected_cycles, vec![vec![302, 303]]);
    assert_eq!(opal_first.detected_cycles, vec![vec![302, 303]]);
    assert_eq!(
        (
            hum_first.characteristics.power,
            hum_first.characteristics.toughness
        ),
        (4, 4)
    );
    assert_eq!(
        (
            opal_first.characteristics.power,
            opal_first.characteristics.toughness
        ),
        (1, 1)
    );

    let (bm_u, bm_u_ok) = eval_blood_moon_urborg(true);
    let (bm_m, bm_m_ok) = eval_blood_moon_urborg(false);
    assert!(bm_u_ok && bm_m_ok);
    assert!(bm_u.detected_cycles.is_empty() && bm_m.detected_cycles.is_empty());
    assert_eq!(bm_u.characteristics.types, vec!["Land", "Mountain"]);
    assert_eq!(bm_m.characteristics.types, vec!["Land", "Mountain"]);

    let (full, full_ok) = eval_full_seven_layers();
    assert!(full_ok);
    assert_eq!(full.characteristics.name, "Cloned Angel");
    assert_eq!(full.characteristics.power, 6);
    assert_eq!(full.characteristics.toughness, 6);
    assert_eq!(
        full.characteristics.applied_effect_ids,
        vec![10, 20, 30, 40, 50, 60, 71, 72, 73, 74]
    );

    let cycle_suite = run_cr613_layer_cycle_parity();
    assert!(cycle_suite.all_passed);
    assert_eq!(cycle_suite.digest_hex.len(), 16);
}

#[test]
fn cr704_legend_rule_and_all_112_audit_fixtures_pass_with_stable_checksum() -> Result<(), String> {
    let suite1 = run_all_fixtures().map_err(|e| e.to_string())?;
    let suite2 = run_all_fixtures().map_err(|e| e.to_string())?;
    assert_eq!(suite1, suite2);
    assert!(suite1.all_passed);
    assert_eq!(suite1.total_fixtures, 112);
    assert_eq!(suite1.passed_fixtures, 112);
    assert!(
        suite1
            .fixtures
            .iter()
            .find(|f| f.id == "mech_12_legend_rule_per_controller")
            .is_some_and(|f| f.passed && f.cr_refs.iter().any(|r| r == "CR 704.5j"))
    );
    Ok(())
}

#[test]
fn cr727_recursive_subgames_isolate_zones_tax_and_enforce_loop_guards()
-> Result<(), FullCorpusError> {
    let depth_rep = run_cr727_depth_1_to_4_parity()?;
    assert!(depth_rep.all_passed);
    assert_eq!(depth_rep.depths_tested, MAX_VERIFIED_SUBGAME_DEPTH);
    assert_eq!(depth_rep.depths_passed, MAX_VERIFIED_SUBGAME_DEPTH);
    let expected_lives = [20_i32, 10, 5, 2];
    for (case, expected_life) in depth_rep.cases.iter().zip(expected_lives) {
        assert_eq!(case.actual_loser_life, expected_life);
        assert_eq!(case.expected_loser_life, expected_life);
        assert!(case.outer_commander_tax_preserved);
    }

    let core = run_subgames_audit()?;
    assert!(core.all_passed);
    assert_eq!(core.passed_count, core.total_count);
    for required_id in [
        "cr727_single_shahrazad_halve_life",
        "cr727_nested_depth_3_lifo_unwind",
        "cr727_strict_max_depth_cap",
        "cr727_empty_unwind_rejected",
        "cr727_commander_zone_and_tax_preservation",
        "cr727_snapshot_json_roundtrip",
        "cr727_fixed_and_none_penalties",
        "cr104_4b_mandatory_loop_draw",
        "cr104_4b_optional_loop_no_draw",
        "cr104_4b_step_cap_guard",
    ] {
        assert!(
            core.cases.iter().any(|c| c.id == required_id && c.passed),
            "missing passing subgame case {required_id}"
        );
    }

    assert_eq!(
        evaluate_mandatory_loop_guard(&[1, 2, 3, 2], false, 16),
        LoopGuardOutcome::DrawByLoop {
            cycle_start: 1,
            repeat_at: 3
        }
    );
    assert_eq!(
        evaluate_mandatory_loop_guard(&[1, 2, 1], true, 16),
        LoopGuardOutcome::OptionalExitAvailable {
            cycle_start: 0,
            repeat_at: 2
        }
    );
    Ok(())
}

#[test]
fn cr903_commander_tax_and_28_archetypes_have_unique_digests_and_pure_ascii_json()
-> Result<(), FullCorpusError> {
    let tax1 = run_cr903_commander_tax_parity();
    let tax2 = run_cr903_commander_tax_parity();
    assert_eq!(tax1, tax2);
    assert!(tax1.all_passed);
    assert!(tax1.rip_vs_commander_redirect_passed);
    assert!(tax1.shield_and_commander_death_passed);

    let arch = run_28_archetype_differential_suite();
    assert!(arch.all_passed);
    assert_eq!(arch.total_archetypes, 28);
    assert_eq!(arch.total_divergences, 0);
    let unique_digests: BTreeSet<&str> = arch
        .cases
        .iter()
        .map(|c| c.case_digest_hex.as_str())
        .collect();
    assert_eq!(unique_digests.len(), 28);
    let seats_seen: BTreeSet<String> = arch
        .cases
        .iter()
        .map(|c| format!("{:?}", c.seat_order))
        .collect();
    assert_eq!(seats_seen.len(), 4);

    let j1 = run_commander_parity_report_json()?;
    let j2 = run_commander_parity_report_json()?;
    assert_eq!(j1, j2);
    assert!(j1.is_ascii(), "commander parity JSON must be pure ASCII");
    for forbidden in ["wall_clock", "elapsed_ms", "created_at", "timestamp_ms"] {
        assert!(!j1.contains(forbidden), "unexpected field {forbidden}");
    }

    let decoded: CommanderParityReport = serde_json::from_str(&j1)?;
    let r = run_commander_parity_report()?;
    assert_eq!(decoded, r);
    assert_eq!(decoded.smart_autopass.total_missed_responses, 0);
    assert!(decoded.all_passed);
    assert!(
        decoded
            .report_digest_hex
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    Ok(())
}

//! Integration tests for 4-player Commander parity suites in `ef-xmage-log-oracle`.

use ef_xmage_log_oracle::{
    ResponseOpportunity, evaluate_autopass_scenario, run_commander_oracle_parity_json,
    run_commander_oracle_parity_result, run_commander_tax_and_replacement_suite,
    run_smart_autopass_parity_suite,
};

#[test]
fn smart_autopass_catches_every_instant_response_across_four_seats() {
    let report = run_smart_autopass_parity_suite();
    assert!(report.all_passed);
    assert_eq!(report.scenarios_run, 6);
    assert_eq!(report.scenarios_passed, 6);
    assert_eq!(report.total_missed_responses, 0);
    assert!(report.total_passes_saved > 150);
    assert_eq!(report.digest_hex.len(), 16);
}

#[test]
fn smart_autopass_custom_scenario_preserves_all_seats() {
    let opps = [
        ResponseOpportunity {
            seat: 0,
            step_label: "draw".to_owned(),
            stack_non_empty: false,
            reason: "instant_draw_response".to_owned(),
        },
        ResponseOpportunity {
            seat: 3,
            step_label: "end".to_owned(),
            stack_non_empty: true,
            reason: "end_step_counter".to_owned(),
        },
    ];
    let res = evaluate_autopass_scenario("custom_seat0_seat3", &opps);
    assert!(res.parity_passed);
    assert_eq!(res.expected_responses, 2);
    assert_eq!(res.smart_responses_caught, 2);
    assert_eq!(res.missed_responses, 0);
    assert_eq!(res.manual_priority_stops, 43);
    assert_eq!(res.smart_priority_stops, 2);
    assert_eq!(res.passes_saved, 41);
}

#[test]
fn commander_tax_and_zone_replacement_parity_passes_all_cases() {
    let report = run_commander_tax_and_replacement_suite();
    assert!(report.all_passed);
    assert_eq!(report.total_cases, 5);
    assert_eq!(report.passed_cases, 5);
    assert!(report.cases.iter().any(|c| c.actual_tax == 8));
    assert!(
        report
            .cases
            .iter()
            .any(|c| c.resolved_destination == "Command")
    );
    assert!(
        report
            .cases
            .iter()
            .any(|c| c.resolved_destination == "Graveyard")
    );
}

#[test]
fn commander_oracle_parity_report_json_is_byte_deterministic() {
    let r1 = run_commander_oracle_parity_result().expect("parity report succeeds");
    assert!(r1.all_passed);
    assert!(r1.cross_format_4p_parity_passed);
    assert!(r1.divergence_detection_verified);
    assert!(r1.sample_first_divergence.is_some());

    let j1 = run_commander_oracle_parity_json().expect("json 1");
    let j2 = run_commander_oracle_parity_json().expect("json 2");
    assert_eq!(j1, j2);
    assert!(j1.contains("\"total_missed_responses\": 0"));
    assert!(j1.contains("\"all_passed\": true"));
}

#![forbid(unsafe_code)]

//! Targeted audit regression tests for bounded JSON recursion depth, bounded
//! differential fuzzing config, and duplicate/phantom seat projection detection.

use ef_diff_gameplay::fuzzer::{DiffFuzzConfig, MAX_FUZZ_SEEDS, run_differential_fuzz};
use ef_diff_gameplay::{
    AuthoritativeMatchSnapshot, AuthoritativeSeatState, DecklistExposureMode, OracleViewer,
    compare_seat_redacted_parity, diff_json_values, fnv1a_json_hash, project_redacted_client_view,
};
use serde_json::{Value, json};

fn make_deep_array(depth: usize, leaf: Value) -> Value {
    let mut cur = leaf;
    for _ in 0..depth {
        cur = json!([cur]);
    }
    cur
}

#[test]
fn state_diff_and_json_hash_cap_deep_recursion() {
    let a = make_deep_array(128, json!(1));
    let b = make_deep_array(128, json!(2));

    let divs = diff_json_values("audit", 0, &a, &b);
    assert_eq!(divs.len(), 1);
    assert_eq!(divs[0].expected, "<max_depth_exceeded>");

    let _h1 = fnv1a_json_hash(&a);
    let _h2 = fnv1a_json_hash(&b);
}

#[test]
fn privacy_oracle_flags_phantom_and_duplicate_projected_seats() {
    let auth = AuthoritativeMatchSnapshot {
        turn_number: 1,
        active_seat: 0,
        stack_count: 0,
        rule0_banlist_hash: 42,
        decklist_exposure: DecklistExposureMode::Closed,
        seats: vec![AuthoritativeSeatState {
            seat_id: 0,
            life_total: 40,
            commander_tax: 0,
            poison_counters: 0,
            commander_ids: vec![1],
            hand_card_ids: vec![10],
            decklist_card_ids: vec![1, 10],
            library_count: 98,
            hidden_library_top_ids: vec![20],
            battlefield_ids: Vec::new(),
            graveyard_ids: Vec::new(),
            exile_ids: Vec::new(),
            cosmetic_tag_hash: 7,
        }],
    };

    let mut proj = project_redacted_client_view(&auth, OracleViewer::Seat(0));
    let dup = proj.seats[0].clone();
    proj.seats.push(dup);

    let report = compare_seat_redacted_parity(&auth, &proj, false);
    assert!(!report.verdict.passed);
    assert!(
        report
            .mismatches
            .iter()
            .any(|m| m.detail == "projected seat count mismatch")
    );
    assert!(
        report
            .mismatches
            .iter()
            .any(|m| m.detail == "duplicate projected seat id")
    );
}

#[test]
fn fuzzer_clamps_excessive_seed_count() {
    let cfg = DiffFuzzConfig {
        seed_count: u32::MAX,
        steps_per_seed: 0,
        base_seed: 1,
    };
    let report = run_differential_fuzz(&cfg);
    assert_eq!(report.seeds_run, MAX_FUZZ_SEEDS);
    assert_eq!(report.total_steps, 0);
    assert!(report.passed);
}

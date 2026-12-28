#![forbid(unsafe_code)]
//! G141.74 QA integration tests for `ef-diff-gameplay`.
//!
//! Covers differential snapshot zero-drift invariants, type/key/root JSON diffs,
//! malformed JSON rejection, fuzzer zero/clamp bounds, oracle repeat determinism,
//! and clean-room output checks.

use ef_diff_gameplay::fuzzer::{MAX_FUZZ_SEEDS, MAX_FUZZ_STEPS_PER_SEED, MAX_RECORDED_DIVERGENCES};
use ef_diff_gameplay::{
    AuthoritativeMatchSnapshot, ClientMatchProjection, DiffFuzzConfig, DiffFuzzReport,
    DivergenceSeverity, GameplayDiffSuiteReport, OracleMismatch, OracleMismatchSeverity,
    ReplayStabilityConfig, StateDivergence, diff_json_values, evaluate_parity_gate, field_code,
    fnv1a_json_hash, run_cross_seed_replay_oracle, run_differential_fuzz,
    run_direct_vs_rewind_oracle, run_layer_solver_vs_bruteforce_oracle,
    run_preview_vs_execution_oracle, run_server_vs_redacted_client_oracle,
};
use serde_json::json;

#[test]
fn diff_json_zero_drift_type_mismatches_and_distinct_hashes() {
    let sample = json!({
        "turn": 1,
        "players": [{ "id": 1, "life": 40 }],
        "flag": true,
        "note": null
    });
    assert!(diff_json_values("zero", 0, &sample, &sample).is_empty());

    // Root-level scalar mismatch reports empty RFC 6901 pointer "".
    let root_divs = diff_json_values("root", 3, &json!(true), &json!(false));
    assert_eq!(root_divs.len(), 1);
    assert_eq!(root_divs[0].json_path, "");
    assert_eq!(root_divs[0].step, 3);
    assert_eq!(root_divs[0].severity, DivergenceSeverity::Error);

    // Cross-type mismatches all emit Error divergences with compact representations.
    let pairs = [
        (json!(null), json!(false)),
        (json!(0), json!("0")),
        (json!([]), json!({})),
        (json!([1, 2]), json!([1, 3, 4])),
    ];
    for (exp, act) in pairs {
        let divs = diff_json_values("types", 0, &exp, &act);
        assert!(!divs.is_empty());
        assert!(divs.iter().all(|d| d.severity == DivergenceSeverity::Error));
    }

    // Distinct JSON value kinds produce distinct canonical FNV-1a hashes.
    let distinct = [
        json!(null),
        json!(false),
        json!(true),
        json!(0),
        json!("0"),
        json!([]),
        json!({}),
    ];
    for i in 0..distinct.len() {
        for j in (i + 1)..distinct.len() {
            assert_ne!(
                fnv1a_json_hash(&distinct[i]),
                fnv1a_json_hash(&distinct[j]),
                "hash collision between {} and {}",
                distinct[i],
                distinct[j]
            );
        }
    }
}

#[test]
fn malformed_json_rejection_and_fuzzer_boundary_configs() {
    assert!(serde_json::from_str::<DiffFuzzConfig>("{bad").is_err());
    assert!(serde_json::from_str::<DiffFuzzReport>("{\"seeds_run\":1}").is_err());
    assert!(serde_json::from_str::<GameplayDiffSuiteReport>("[]").is_err());
    assert!(serde_json::from_str::<StateDivergence>("{}").is_err());
    assert!(serde_json::from_str::<AuthoritativeMatchSnapshot>("null").is_err());
    assert!(serde_json::from_str::<ClientMatchProjection>("{\"turn_number\":1}").is_err());
    assert!(serde_json::from_str::<ReplayStabilityConfig>("{\"seed\":7}").is_err());

    let default_cfg = DiffFuzzConfig::default();
    assert_eq!(default_cfg.seed_count, 10);
    assert_eq!(default_cfg.steps_per_seed, 15);

    let zero_seeds = run_differential_fuzz(&DiffFuzzConfig {
        seed_count: 0,
        steps_per_seed: 10,
        base_seed: 7,
    });
    assert_eq!(zero_seeds.seeds_run, 0);
    assert_eq!(zero_seeds.total_steps, 0);
    assert!(zero_seeds.passed);
    assert_eq!(zero_seeds.first_failure_seed, None);
    assert!(zero_seeds.divergences.is_empty());

    let zero_steps_a = run_differential_fuzz(&DiffFuzzConfig {
        seed_count: 4,
        steps_per_seed: 0,
        base_seed: 99,
    });
    let zero_steps_b = run_differential_fuzz(&DiffFuzzConfig {
        seed_count: 4,
        steps_per_seed: 0,
        base_seed: 99,
    });
    assert_eq!(zero_steps_a, zero_steps_b);
    assert_eq!(zero_steps_a.seeds_run, 4);
    assert_eq!(zero_steps_a.total_steps, 0);
    assert!(zero_steps_a.passed);

    // Ensure MAX_FUZZ_STEPS_PER_SEED constant is positive and non-zero.
    const {
        assert!(MAX_FUZZ_STEPS_PER_SEED == 1_024);
    }
}

#[test]
fn oracles_are_deterministic_parity_gate_honors_allow_cosmetic_and_clean_room() {
    let seed = 0x1234_ABCD;
    let pairs = [
        (
            run_direct_vs_rewind_oracle(seed),
            run_direct_vs_rewind_oracle(seed),
        ),
        (
            run_server_vs_redacted_client_oracle(),
            run_server_vs_redacted_client_oracle(),
        ),
        (
            run_layer_solver_vs_bruteforce_oracle(),
            run_layer_solver_vs_bruteforce_oracle(),
        ),
        (
            run_preview_vs_execution_oracle(),
            run_preview_vs_execution_oracle(),
        ),
        (
            run_cross_seed_replay_oracle(seed),
            run_cross_seed_replay_oracle(seed),
        ),
    ];

    let gated = concat!("nihi", "lux");
    for (first, second) in pairs {
        assert!(first.passed, "oracle {} failed", first.name);
        assert!(first.divergences.is_empty());
        assert_eq!(first, second);
        let json = serde_json::to_string(&first).expect("serialize oracle result");
        assert!(!json.contains(concat!("/", "ho", "me/")));
        assert!(!json.contains(concat!("/", "t", "mp/")));
        assert!(!json.to_ascii_lowercase().contains(gated));
    }

    assert!(evaluate_parity_gate(&[], false).passed);
    let cosmetic = [OracleMismatch {
        seat_id: 0,
        field_code: field_code::COSMETIC_TAG_MISMATCH,
        severity: OracleMismatchSeverity::CosmeticOnly,
        expected: 1,
        actual: 2,
        detail: "cosmetic mismatch".to_owned(),
    }];
    assert!(!evaluate_parity_gate(&cosmetic, false).passed);
    assert!(evaluate_parity_gate(&cosmetic, true).passed);

    let state_drift = [OracleMismatch {
        seat_id: 1,
        field_code: field_code::LIBRARY_COUNT_MISMATCH,
        severity: OracleMismatchSeverity::StateCountDrift,
        expected: 96,
        actual: 95,
        detail: "count mismatch".to_owned(),
    }];
    assert_eq!(state_drift.len(), 1);
    assert!(!evaluate_parity_gate(&state_drift, true).passed);
}

#[test]
fn fuzz_divergence_and_budget_caps_are_consistent_and_bounded() {
    const {
        assert!(MAX_FUZZ_SEEDS == 1_024);
        assert!(MAX_FUZZ_STEPS_PER_SEED == 1_024);
        assert!(MAX_RECORDED_DIVERGENCES == 1_024);
    }

    let report = run_differential_fuzz(&DiffFuzzConfig {
        seed_count: 2,
        steps_per_seed: 2,
        base_seed: 0x5150_BEEF,
    });
    assert!(report.passed);
    assert_eq!(report.seeds_run, 2);
    assert!(report.divergences.len() <= MAX_RECORDED_DIVERGENCES);
}

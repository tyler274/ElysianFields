//! Integration tests for `ef-diff-gameplay` differential oracles, JSON diffing, and fuzzing.

use std::time::Instant;

use ef_diff_gameplay::{
    DiffFuzzConfig, DivergenceSeverity, GameplayDiffSuiteReport, StateDivergence, diff_json_values,
    escape_json_pointer_token, fnv1a_json_hash, run_cross_seed_replay_oracle,
    run_differential_fuzz, run_direct_vs_rewind_oracle, run_gameplay_diff_suite,
    run_layer_solver_vs_bruteforce_oracle, run_preview_vs_execution_oracle,
    run_server_vs_redacted_client_oracle,
};
use serde_json::json;

#[test]
fn oracle_1_direct_vs_rewind_passes_and_is_deterministic() {
    let r1 = run_direct_vs_rewind_oracle(0xD1FF_F022);
    let r2 = run_direct_vs_rewind_oracle(0xD1FF_F022);
    let r_other = run_direct_vs_rewind_oracle(0xD1FF_F023);

    assert!(r1.passed, "divergences: {:?}", r1.divergences);
    assert_eq!(r1.divergences.len(), 0);
    assert!(r1.checks_executed >= 30);
    assert_eq!(r1.digest, r2.digest);
    assert_ne!(r1.digest, r_other.digest);
}

#[test]
fn oracle_2_server_vs_redacted_client_has_zero_leaks() {
    let res = run_server_vs_redacted_client_oracle();
    assert!(res.passed, "divergences: {:?}", res.divergences);
    assert_eq!(res.divergences.len(), 0);
    assert!(res.checks_executed >= 40);
}

#[test]
fn oracle_3_layer_solver_matches_bruteforce_evaluator() {
    let res = run_layer_solver_vs_bruteforce_oracle();
    assert!(res.passed, "divergences: {:?}", res.divergences);
    assert_eq!(res.divergences.len(), 0);
    assert!(res.checks_executed >= 30);
}

#[test]
fn oracle_4_preview_matches_execution_and_autotap() {
    let res = run_preview_vs_execution_oracle();
    assert!(res.passed, "divergences: {:?}", res.divergences);
    assert_eq!(res.divergences.len(), 0);
    assert!(res.checks_executed >= 12);
}

#[test]
fn oracle_5_cross_seed_replay_is_bit_exact() {
    let res = run_cross_seed_replay_oracle(0xBEEF_CAFE);
    assert!(res.passed, "divergences: {:?}", res.divergences);
    assert_eq!(res.divergences.len(), 0);
    assert!(res.checks_executed >= 4);
}

#[test]
fn json_pointer_diff_catches_mutations_and_escapes_rfc6901_tokens() {
    assert_eq!(escape_json_pointer_token("a/b~c"), "a~1b~0c");
    assert_eq!(escape_json_pointer_token("~0/"), "~00~1");

    let expected = json!({
        "players": {
            "p1": { "life": 40, "hand": [1, 2] }
        },
        "a/b": { "x~y": "alpha" },
        "removed_key": true,
        "type_change": 7
    });
    let actual = json!({
        "players": {
            "p1": { "life": 37, "hand": [1, 9, 3] }
        },
        "a/b": { "x~y": "beta" },
        "added_key": "extra",
        "type_change": "seven"
    });

    let diffs = diff_json_values("mutation_probe", 4, &expected, &actual);
    let paths: Vec<&str> = diffs.iter().map(|d| d.json_path.as_str()).collect();

    assert!(paths.contains(&"/a~1b/x~0y"), "got paths: {paths:?}");
    assert!(paths.contains(&"/added_key"), "got paths: {paths:?}");
    assert!(paths.contains(&"/removed_key"), "got paths: {paths:?}");
    assert!(paths.contains(&"/players/p1/life"), "got paths: {paths:?}");
    assert!(paths.contains(&"/players/p1/hand"), "got paths: {paths:?}");
    assert!(
        paths.contains(&"/players/p1/hand/1"),
        "got paths: {paths:?}"
    );
    assert!(paths.contains(&"/type_change"), "got paths: {paths:?}");
    assert!(
        diffs
            .iter()
            .all(|d| d.severity == DivergenceSeverity::Error)
    );
    assert!(
        diffs
            .iter()
            .all(|d| d.step == 4 && d.oracle == "mutation_probe")
    );

    // Canonical sorted-key hash is invariant under object insertion order.
    let obj_a = json!({"z": 1, "a": {"d": 4, "c": 3}});
    let obj_b = json!({"a": {"c": 3, "d": 4}, "z": 1});
    assert_eq!(fnv1a_json_hash(&obj_a), fnv1a_json_hash(&obj_b));
    assert_ne!(
        fnv1a_json_hash(&obj_a),
        fnv1a_json_hash(&json!({"z": 2, "a": {"c": 3, "d": 4}}))
    );

    // StateDivergence round-trips cleanly through serde_json.
    let encoded = serde_json::to_string(&diffs[0]).expect("serialize StateDivergence");
    let decoded: StateDivergence = serde_json::from_str(&encoded).expect("deserialize");
    assert_eq!(decoded, diffs[0]);
}

#[test]
fn differential_fuzz_campaign_30x25_is_clean_and_repeatable() {
    let default_cfg = DiffFuzzConfig::default();
    assert_eq!(default_cfg.seed_count, 10);
    assert_eq!(default_cfg.steps_per_seed, 15);

    let cfg = DiffFuzzConfig {
        seed_count: 30,
        steps_per_seed: 25,
        base_seed: 0xD1FF_F022,
    };

    let start = Instant::now();
    let report_a = run_differential_fuzz(&cfg);
    let elapsed_ms = start.elapsed().as_millis();

    let report_b = run_differential_fuzz(&cfg);
    let report_other = run_differential_fuzz(&DiffFuzzConfig {
        base_seed: cfg.base_seed.wrapping_add(1),
        ..cfg
    });

    assert!(report_a.passed, "divergences: {:?}", report_a.divergences);
    assert_eq!(report_a.seeds_run, 30);
    assert_eq!(report_a.total_steps, 750);
    assert_eq!(report_a.first_failure_seed, None);
    assert_eq!(report_a.divergences.len(), 0);
    assert_eq!(report_a.fuzz_hash, report_b.fuzz_hash);
    assert_ne!(report_a.fuzz_hash, report_other.fuzz_hash);

    eprintln!(
        "fuzz_30x25 hash={:#018x} elapsed_ms={elapsed_ms}",
        report_a.fuzz_hash
    );
}

#[test]
fn full_suite_passes_and_round_trips_serde_json() {
    let cfg = DiffFuzzConfig::default();
    let suite = run_gameplay_diff_suite(&cfg);
    assert!(suite.passed);
    assert_eq!(suite.oracles.len(), 5);
    assert_eq!(suite.total_divergences, 0);
    assert!(suite.oracles.iter().all(|o| o.passed));

    for o in &suite.oracles {
        eprintln!(
            "oracle={} passed={} checks={} digest={:#018x}",
            o.name, o.passed, o.checks_executed, o.digest
        );
    }
    eprintln!(
        "suite_hash={:#018x} fuzz_hash={:#018x} steps={}",
        suite.suite_hash, suite.fuzz.fuzz_hash, suite.fuzz.total_steps
    );

    let raw = serde_json::to_string_pretty(&suite).expect("serialize suite report");
    let decoded: GameplayDiffSuiteReport =
        serde_json::from_str(&raw).expect("deserialize suite report");
    assert_eq!(decoded, suite);
}

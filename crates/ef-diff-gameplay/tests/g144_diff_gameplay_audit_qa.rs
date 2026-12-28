#![forbid(unsafe_code)]
//! Audit QA tests for `ef-diff-gameplay` deterministic JSON-pointer diffing,
//! hashing stability, and replay parity oracle invariants.

use ef_diff_gameplay::{
    diff_json_values, escape_json_pointer_token, fnv1a_json_hash, run_cross_seed_replay_oracle,
};
use serde_json::json;

#[test]
fn json_pointer_diff_escaping_and_hash_are_order_independent() {
    assert_eq!(escape_json_pointer_token("a/b~c"), "a~1b~0c");
    let lhs = json!({ "b": 2, "a": 1, "nested": { "y": true, "x": [1, 2] } });
    let rhs = json!({ "nested": { "x": [1, 2], "y": true }, "a": 1, "b": 2 });
    assert_eq!(fnv1a_json_hash(&lhs), fnv1a_json_hash(&rhs));
    assert!(diff_json_values("audit", 0, &lhs, &rhs).is_empty());

    let changed = json!({ "a": 1, "b": 3, "nested": { "x": [1, 2], "y": true } });
    let deltas = diff_json_values("audit", 0, &lhs, &changed);
    assert_eq!(deltas.len(), 1);
    assert_eq!(deltas[0].json_path, "/b");
}

#[test]
fn cross_seed_replay_oracle_passes_deterministically() {
    let r1 = run_cross_seed_replay_oracle(0x5eed_cafe);
    let r2 = run_cross_seed_replay_oracle(0x5eed_cafe);
    assert!(r1.passed);
    assert_eq!(r1.digest, r2.digest);
    assert_eq!(r1.checks_executed, r2.checks_executed);
}

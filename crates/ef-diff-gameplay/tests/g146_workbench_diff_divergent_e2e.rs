//! G146.54 E2E QA suite for `ef-diff-gameplay`:
//! - Deterministic order-independent JSON hashing and mismatch pinpointing
//! - Cross-seed replay oracle reproducibility

#![forbid(unsafe_code)]

use ef_diff_gameplay::{
    diff_json_values, escape_json_pointer_token, fnv1a_json_hash, run_cross_seed_replay_oracle,
};
use serde_json::json;

#[test]
fn gameplay_diff_pinpoints_mismatches_and_oracle_stays_deterministic() {
    assert_eq!(escape_json_pointer_token("x/y~z"), "x~1y~0z");
    let a = json!({ "b": 10, "a": 20 });
    let b = json!({ "a": 20, "b": 10 });
    assert_eq!(fnv1a_json_hash(&a), fnv1a_json_hash(&b));
    assert!(diff_json_values("g146", 0, &a, &b).is_empty());

    let c = json!({ "a": 20, "b": 99 });
    let diffs = diff_json_values("g146", 0, &a, &c);
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].json_path, "/b");

    let r1 = run_cross_seed_replay_oracle(0x1460_5400);
    let r2 = run_cross_seed_replay_oracle(0x1460_5400);
    assert!(r1.passed);
    assert_eq!(r1.digest, r2.digest);
}

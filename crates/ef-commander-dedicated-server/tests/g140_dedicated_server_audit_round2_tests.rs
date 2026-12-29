#![forbid(unsafe_code)]

//! Additional regression tests for the G140 ef-commander-dedicated-server audit.

use ef_commander_dedicated_server::admission_gate::compute_admission_banlist_hash;
use ef_commander_dedicated_server::replay::{MAX_REPLAY_BYTES, verify_efreplay_jsonl};

#[test]
fn admission_banlist_hash_is_length_prefixed_against_newline_collision() {
    let single_embedded = compute_admission_banlist_hash(&["alpha\nbeta"], &[]);
    let two_separate = compute_admission_banlist_hash(&["alpha", "beta"], &[]);
    assert_ne!(single_embedded, two_separate);

    let unban_embedded = compute_admission_banlist_hash(&[], &["gamma\ndelta"]);
    let unban_separate = compute_admission_banlist_hash(&[], &["gamma", "delta"]);
    assert_ne!(unban_embedded, unban_separate);
}

#[test]
fn verify_efreplay_jsonl_rejects_oversized_single_line_payload() {
    let oversized = "x".repeat(MAX_REPLAY_BYTES + 1);
    let err = verify_efreplay_jsonl(&oversized).expect_err("oversized replay must fail closed");
    assert!(err.to_string().contains("byte limit"), "{err}");
}

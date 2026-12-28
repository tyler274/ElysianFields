# G140.96 -- MTG Corpus Indexing, Permutation, and Integrity QA

Integration QA for `ef-mtg-corpus` verifying four-seat permutation bijections and
uniqueness, partner color-identity bitmasking, deterministic corpus suite hashing and
JSON roundtrip, Rule-0 pod parity masks, and executable Judge Scenario integrity.

## Added Tests

File: `crates/ef-mtg-corpus/tests/g140_mtg_corpus_qa_tests.rs`

1. `four_seat_permutation_bijection_and_color_identity_mask_contracts`: checks all 24
   four-seat permutations are valid bijections with distinct digests, checks fail-closed
   duplicate/out-of-bounds seat errors, and verifies partner commander color-identity
   masking and upper-bit rejection.
2. `corpus_suite_determinism_seed_sensitivity_and_json_roundtrip`: runs a compact
   12-game corpus across all 6 multiplayer formats, verifying bit-identical repeat
   digests, seed sensitivity, zero invariant violations, and pure-ASCII JSON roundtrip.
3. `commander_rule0_hash_parity_and_judge_scenarios_integrity`: verifies `fnv1a_64`
   determinism and sensitivity, order-independent Rule-0 audit digests, multi-seat
   mismatch bitmasks, and deterministic execution across all 20 Judge Scenarios.

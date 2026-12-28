# G140.238: `ef-diff-gameplay` QA Verification

## Scope
Integration QA suite in `crates/ef-diff-gameplay/tests/g140_diff_gameplay_qa_tests.rs` exercising the public API of `ef-diff-gameplay` with zero source edits and zero new dependencies.

## Verified Invariants
- **RFC 6901 JSON-Pointer Diffing and Canonical Hashing**:
  - `escape_json_pointer_token` escapes `~` to `~0` and `/` to `~1`.
  - `diff_json_values` reports exact RFC 6901 paths for mutated scalars, array length/element drift, and missing/added keys.
  - `fnv1a_json_hash` is invariant under object key permutation and sensitive to value changes; `digest_sorted_card_ids` is order-independent.
- **Seat-Redacted Privacy Oracles and Severity Gating**:
  - `project_redacted_client_view` produces zero mismatches across all `DecklistExposureMode` values and all viewer roles (`Seat`, `Spectator`, `HostValidator`).
  - Tampered projections exposing hidden hands, non-commander decklists under `CommandersOnly`, or unrevealed library top cards trigger `CriticalPrivacyLeak` fail-closed even when `allow_cosmetic == true`.
  - `CosmeticOnly` drift passes only when `allow_cosmetic == true`.
- **Replay Stability Bounds and Suite Report Determinism**:
  - `bounded_replay_digest_pair` and `check_seed_replay_stability` reject `step_count == 0` and `step_count > MAX_REPLAY_STEPS` (`256`), and produce identical digests across repeated runs.
  - `run_gameplay_diff_suite` passes all 5 oracles plus fuzzing with zero divergences, identical `suite_hash` across runs, and clean `serde_json` round-trip equality.

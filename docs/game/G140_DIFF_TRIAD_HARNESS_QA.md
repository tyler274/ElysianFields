# G140.240 QA Report: `ef-diff-triad-harness`

- **Ticket**: `DAB-2578` (`[G140.240]`)
- **Branch**: `feat/g140-diff-triad-harness-qa` (local commit only; not pushed)
- **Base**: `a5df23b4` (`ef-g63-unified`)
- **Owned Files**:
  - `crates/ef-diff-triad-harness/tests/g140_diff_triad_harness_qa_tests.rs`
  - `docs/game/G140_DIFF_TRIAD_HARNESS_QA.md`
- **Source / Cargo / Rules Edits**: None

## Scope & Verification Matrix

| Area | Test | Verified Behavior |
| --- | --- | --- |
| Triad diff bounds & overflow safety | `triad_parity_bounds_overflow_and_strict_checks` | `mismatch_rate_bps_pure` widens to `u128` (`u64::MAX - 1` / `u64::MAX` = `9_999`, `u64::MAX` / `u64::MAX` = `10_000`, `1` / `u64::MAX` = `0`). `clamp_mismatch_threshold_bps_pure` clamps `u16::MAX` to `10_000`. `evaluate_domain_checks_strict` fails closed with `AccountingMismatch` when `checks_passed > checks_total` and accepts `0 / 0` with non-zero budget at `0` bps. `evaluate_triad_parity_pure` enforces `MAX_TRIAD_COMPARISON_BUDGET` (`1_000_000`). |
| Unanimous 3-of-3 quorum logic | `triad_quorum_is_strictly_unanimous_and_fail_closed` | `assemble_triad_report` requires all 3 domains (`render`, `gameplay`, `gui_a11y`) to report `DomainStatus::Passed`, `regression_delta_count == 0`, `checks_passed == checks_total`, and empty `failure_reasons`. Flipping any single domain status, adding a regression delta, appending a failure reason, or dropping `checks_passed` flips `all_domains_passed` to `false` and alters `triad_digest`. |
| Deterministic summaries & JSON | `deterministic_showcase_summaries_and_ascii_json` | Repeated `run_diff_triad_harness_showcase()` calls emit identical `triad_digest` and domain order (`Render`, `Gameplay`, `GuiA11y`). `run_diff_triad_harness_showcase_json()` emits pure-ASCII JSON that deserializes back with matching `triad_digest` and `all_domains_passed`. |

## Offline Gate Results

- `cargo fmt -p ef-diff-triad-harness -- --check`: PASS
- `cargo clippy -j 2 -p ef-diff-triad-harness --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-diff-triad-harness --offline --locked`: PASS
- `cargo test -j 2 -p ef-diff-triad-harness --offline --locked`: PASS (27/27: `lib` 0, `g140_diff_triad_harness_qa_tests` 3, `triad_diff_mismatch_and_budget_bounds_tests` 2, `triad_regression` 22, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3207 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)

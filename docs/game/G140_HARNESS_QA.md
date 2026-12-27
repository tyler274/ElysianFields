# G140.229 QA Report: `ef-harness`

- **Ticket**: `DAB-2567` (`[G140.229]`)
- **Branch**: `feat/g140-harness-qa` (local commit only; not pushed)
- **Base**: `dd414ba1` (`ef-g63-unified`)
- **Owned Files**:
  - `crates/ef-harness/tests/g140_harness_qa_tests.rs`
  - `docs/game/G140_HARNESS_QA.md`
- **Source / Cargo / Rules Edits**: None

## Scope & Verification Matrix

| Area | Test | Verified Behavior |
| --- | --- | --- |
| Runner bounds & fail-closed exhaustion | `runner_bounds_round_cap_and_retry_exhaustion_fail_closed` | `clamp_trial_count_pure` enforces `1..=10_000`; `clamp_timeout_budget_ms_pure` enforces `100..=3_600_000`. `step_trial_accounting_pure` leaves counters unchanged when exhausted; `tick_timeout_budget_pure` saturates cleanly at `u64::MAX`. `AgentLoop` enforces hard 8-round tool cap (`tool round budget exceeded`), rejects unknown tools (`ToolError::UnknownTool`), and clamps `max_failure_attempts()` floor to `1`. |
| Determinism & content-free telemetry | `stub_provider_determinism_transcript_and_content_free_telemetry` | Repeated `StubProvider::clinical_two_round_fixture` runs emit identical `TurnExecutionOutcome`, streamed deltas, tool outputs (`fixed-1-1`, `fixed-2-1`), JSONL request transcripts, and telemetry spans. Serialized `TelemetrySpan` payloads never contain prompt or answer text. |
| Accounting formatting & serde | `trial_accounting_report_formatting_and_serde_roundtrip` | `HarnessTrialAccounting` conserves `pass + fail + skip == executed <= total` and `elapsed + remaining == timeout_ms`, round-trips cleanly as pure-ASCII JSON, and all `HarnessBoundsError` `Display` strings are non-empty pure ASCII. |

## Observed Scope Notes (No `src/` Edits)

- `TelemetrySpan` derives `Deserialize` with `&'static str` fields (`span_name`, `outcome`), so JSON emitted at runtime cannot deserialize directly back into an owned `Vec<TelemetrySpan>` from a non-`'static` `String` (parse via `serde_json::Value`).
- `ef-harness` has no separate report formatter or standalone hash digest function; determinism is verified via exact struct/transcript equality and JSON serialization.

## Offline Gate Results

- `cargo fmt -p ef-harness -- --check`: PASS
- `cargo clippy -j 2 -p ef-harness --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-harness --offline --locked`: PASS
- `cargo test -j 2 -p ef-harness --offline --locked`: PASS (7/7: `lib` 0, `g140_harness_qa_tests` 3, `harness_scenarios` 2, `harness_trial_and_budget_bounds_tests` 2, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3200 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)

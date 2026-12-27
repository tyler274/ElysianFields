# G140.202: `ef-live-release-gate` QA Verification

## Scope
Integration QA suite in `crates/ef-live-release-gate/tests/g140_live_release_gate_qa_tests.rs` exercising the public API of `ef-live-release-gate` with zero source edits and zero new dependencies.

## Verified Invariants
- **Fail-Closed Quorum, Monotonic Verdicts, and Accounting Conservation**:
  - `downgrade_pure` only moves monotonically toward higher severity across all verdict pairs.
  - `evaluate_quorum_pure` fails closed on zero mandatory gates, skipped mandatory gates, failed mandatory gates, and active blockers.
  - `ReleaseGateAccounting::step_checked` conserves pass/fail/skip totals and returns `CounterOverflow` on `u32::MAX`.
- **Zero-Escape Policy and Commercial Voice Licensing Gate**:
  - `evaluate_release_gate` approves `canonical_release_gate_input()` and blocks releases when proof escape counts exceed `DEFAULT_MAX_PROOF_ESCAPES`.
  - `CANONICAL_NARRATOR_FALLBACK_UUID` matches `00613a3b-6460-4b4c-81df-13b06418310e`.
  - `evaluate_voice_licensing_gate` approves the canonical cast under `Commercial` mode and fails closed when cloned `.ogg` assets ship in the bundle or lack fallback UUID/design prompt metadata.
- **Showcase Determinism, Digest Verification, and Tamper Detection**:
  - `run_live_release_gate_showcase()` and `run_live_release_gate_showcase_json()` are byte-identical across runs, round-trip cleanly, pass `verify_digest()`, and detect signature tampering.

# G141.74 Differential Gameplay & GUI QA

Crates:
- `crates/ef-diff-gameplay` (`tests/g141_diff_gameplay_qa.rs`)
- `crates/ef-diff-gui` (`tests/g141_diff_gui_qa.rs`)

## Verified Invariants

### `ef-diff-gameplay`
1. **Zero-drift & RFC 6901 JSON diffing (`state_diff.rs`)**:
   - Identical nested JSON objects emit zero divergences.
   - Root scalar mismatches use empty RFC 6901 path `""`; cross-type mismatches (`null`/`bool`, `number`/`string`, `array`/`object`, array length/content deltas) emit `DivergenceSeverity::Error`.
   - `fnv1a_json_hash` produces distinct digests across `null`, `false`, `true`, `0`, `"0"`, `[]`, and `{}`.
2. **Malformed JSON & fuzzer bounds (`fuzzer.rs`, `privacy_oracles.rs`)**:
   - Malformed JSON inputs for `DiffFuzzConfig`, `DiffFuzzReport`, `GameplayDiffSuiteReport`, `StateDivergence`, `AuthoritativeMatchSnapshot`, `ClientMatchProjection`, and `ReplayStabilityConfig` fail closed.
   - `seed_count == 0` and `steps_per_seed == 0` run deterministically with `passed == true` and `total_steps == 0`; `MAX_FUZZ_STEPS_PER_SEED` is `1_024`.
3. **Oracle determinism, parity gating & clean-room outputs (`oracles.rs`, `privacy_oracles.rs`)**:
   - All 5 differential oracles pass deterministically across repeated runs with identical digests.
   - `evaluate_parity_gate` rejects `CosmeticOnly` when `allow_cosmetic == false`, passes it when `true`, and always rejects `StateCountDrift`.
   - Serialized oracle outputs contain no local filesystem paths or gated v4.x token.

### `ef-diff-gui`
1. **Snapshot structural diff edge cases (`snapshot.rs`)**:
   - Identical snapshots report `identical == true`, zero entries, and equal hashes.
   - Detects `GuiDiffKind::Removed` nodes and `GuiDiffKind::Changed` updates across `role`, `mode_state`, `focusable`, and `tooltip_text`.
   - Differing only in `frame_index` alters `tree_hash` while keeping structural `identical == true`.
2. **Malformed JSON & accessibility/clinic boundaries (`a11y_audit.rs`, `diff_pane_and_region_bounds.rs`)**:
   - Malformed JSON inputs for `GuiTreeSnapshot`, `GuiNodeSnapshot`, `GuiDiffReport`, `GuiInteractionScript`, `GuiReplayTrace`, `GuiDiffSuiteReport`, and `DiffPaneBoundsConfig` fail closed.
   - Clinic tokens are permitted strictly inside `DormantClinicCartridge` mode and flagged inside both `node_id` and `tooltip_text` outside clinic mode; `Main`, `Navigation`, and `Dialog` satisfy landmark checks.
3. **Empty-script replay determinism & clean-room suite JSON (`script_replay.rs`, `suite.rs`)**:
   - Empty `GuiInteractionScript` produces 1 deterministic frame with zero violations and identical `trace_hash` across runs.
   - Serialized `GuiDiffSuiteReport` contains no local filesystem paths or gated v4.x token.

## Gaps & Observations (Zero Fabricated Claims)

1. **[Resolved in G141.85]** In `crates/ef-diff-gameplay/src/fuzzer.rs`, the doc comment on `DiffFuzzReport::divergences` previously disagreed with the truncation logic; `MAX_RECORDED_DIVERGENCES` (`1_024`) is now `pub`, documented accurately on `DiffFuzzReport::divergences`, and verified via `cap_recorded_divergences_truncates_preserving_prefix` and `fuzz_divergence_and_budget_caps_are_consistent_and_bounded`.
2. **[Documented & regression-tested in G141.85]** In `crates/ef-diff-gui/src/snapshot.rs`, `diff_gui_snapshots` compares structural fields (`active_mode`, `guidance_level`, and node entries) and intentionally ignores `frame_index` and `accesskit_role_counts`; mutating either field alone changes `tree_hash` while keeping `identical == true`, whereas changing a node's `role` emits a `GuiDiffKind::Changed` entry (covered by `role_counts_and_frame_index_diff_behavior_is_explicit`).
3. Both crates maintain separate local FNV-1a 64-bit hash helpers (`Fnv1a` in `ef-diff-gameplay/src/state_diff.rs` and `fnv1a_64` in `ef-diff-gui/src/snapshot.rs`).

## Verification Results

- `cargo fmt -p ef-diff-gameplay -p ef-diff-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-diff-gameplay -p ef-diff-gui --all-targets -- -D warnings`: PASS (0 warnings, 1.36s)
- `cargo test -j 2 --offline --locked -p ef-diff-gameplay -p ef-diff-gui --lib --tests`: PASS (43/43: `ef-diff-gameplay` 23/23, `ef-diff-gui` 20/20)
- `python3 scripts/check_wall.py`: PASS (3624 file(s) scanned, 0 violations)

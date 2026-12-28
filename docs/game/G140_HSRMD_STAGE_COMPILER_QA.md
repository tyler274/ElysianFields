# G140.139: `ef-hsrmd-stage-compiler` QA Verification

## Scope
Integration QA suite in `crates/ef-hsrmd-stage-compiler/tests/g140_hsrmd_stage_compiler_qa_tests.rs` exercising the public API of `ef-hsrmd-stage-compiler` with zero source edits and zero new dependencies.

## Verified Invariants
- **Act, Scene, Cue Order, and Dialogue Line Bounds**:
  - `clamp_act_count_pure` and `validate_act_count_pure` enforce `MainBook` (`1..=MAX_MAIN_BOOK_ACTS`) and `Novella` (`NOVELLA_EXACT_ACTS == 1`).
  - `is_cue_strictly_after_pure` and `validate_cue_order_step_pure` require strictly monotonic `(act, scene, line)` progression and reject out-of-range scene indices.
  - `effective_dialogue_max_bytes_pure` and `validate_dialogue_line` reject blank lines and enforce `MAX_DIALOGUE_LINE_BYTES`.
- **Malformed Input Rejection and Spoiler Firewall**:
  - `parse_hsrmd` fails closed on empty documents, unclosed frontmatter, invalid mood labels, invalid delivery intensity, and unrecognized OmniVoice tags.
  - `classify_volume_book_ordinal` and `is_early_spoiler_firewalled_volume` gate early books (`<= EARLY_FIREWALL_MAX_BOOK_ORDINAL`), and `compile_hsrmd_to_stage` blocks a dynamically constructed restricted v4.x token inside an early-volume script.
- **Compilation Determinism, `SkipInstant` (`0 ms`), and Showcase Round-Trip**:
  - Compiling `showcase_hsrmd_script()` repeatedly produces byte-identical JSON, matching lighting presets, matching frame counts, and a clean spoiler report.
  - `run_hsrmd_stage_compiler_showcase()` verifies `skip_duration_ms == 0`, `skip_blocking_ms == 0`, `turbo_duration_ms <= normal_duration_ms`, and `early_leak_blocked_fail_closed == true`; `run_hsrmd_stage_compiler_showcase_json()` is deterministic, pure ASCII, and round-trips cleanly.

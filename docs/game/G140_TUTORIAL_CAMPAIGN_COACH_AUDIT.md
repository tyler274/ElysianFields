# G140.370 Tutorial Campaign Coach Audit

## Scope

Audited and hardened `crates/ef-tutorial-campaign-coach/src/` (7 Rust files, 2625 lines pre-fix):

- `coach.rs`
- `error.rs`
- `lessons.rs`
- `lib.rs`
- `report.rs`
- `step_gate_and_skip_unlock_bounds.rs`
- `story_to_commander_tactics.rs`

Branch: `feat/g140-tutorial-campaign-coach-audit` (base `948a89a1`). No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **`crates/ef-tutorial-campaign-coach/src/story_to_commander_tactics.rs`** (`fold_confusable`, `note_has_gated_alias`)
   - `note_has_gated_alias` previously normalized zero-width marks, fullwidth ASCII, leetspeak, and Cyrillic/Greek homoglyphs, but did not check reversed strings under Unicode bidi RTL override/isolate controls (`U+202E` RLO, `U+202B` RLE, `U+2067` RLI).
   - Added detection for `U+202E`, `U+202B`, and `U+2067` in `note_has_gated_alias` so both forward and reversed folded/collapsed keys are checked against the gated alias.
   - Extended `fold_confusable` to ignore `0x202A..=0x202E` and `0x2066..=0x2069` bidi formatting controls.

2. **`crates/ef-tutorial-campaign-coach/src/coach.rs`** (`start_lesson`, `mastery_summary`)
   - In `start_lesson`, validated lesson lookup before pushing a checkpoint and popped the checkpoint if `self.director.start_lesson(...)` returns an error, preventing orphaned checkpoints on failure.
   - Replaced unchecked `.sum()` calls in `mastery_summary` (`score_sum`, `total_independent_steps`, `total_demonstrated_steps`, `total_hints_used`, `total_invalid_attempts`) with `.fold(..., saturating_add)`.

3. **`crates/ef-tutorial-campaign-coach/src/report.rs`** (`run_tutorial_campaign_coach_showcase`)
   - Replaced unchecked `.sum()` for `total_steps_completed` with `.fold(0_usize, usize::saturating_add)`.

4. **Static Checks**
   - Verified `#![forbid(unsafe_code)]`, 0 non-ASCII bytes across all 7 `src/*.rs` files, and intact zero-escape `#[cfg(kani)]` harnesses in `step_gate_and_skip_unlock_bounds.rs` and `story_to_commander_tactics.rs`.

## Regression Tests

Added `crates/ef-tutorial-campaign-coach/tests/g140_tutorial_campaign_coach_audit_tests.rs` (2 tests):

- `tactics_spoiler_firewall_catches_bidi_reversed_gated_token`: synthesizes the gated token from ASCII bytes and verifies Books 1-4 redact RLO/RLE/RLI reversed and punctuated forms while Book 5A permits them.
- `coach_session_rejects_empty_actions_and_missing_checkpoints_cleanly`: verifies empty action rejection, inactive-lesson rejection, zero-step undo rejection, and missing checkpoint ID rejection without polluting the undo stack.

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-tutorial-campaign-coach -- --check`: PASS
- `cargo clippy -j 2 -p ef-tutorial-campaign-coach --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 14.75s)
- `cargo test -j 2 -p ef-tutorial-campaign-coach --lib --test g140_tutorial_campaign_coach_audit_tests --test g140_tutorial_campaign_coach_qa_tests --test story_to_commander_tactics_tests --test step_gate_and_skip_unlock_bounds_tests --test tutorial_coach_tests --offline --locked`: PASS (29/29; build 56.04s)
  - `src/lib.rs` unit tests: 0 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_tutorial_campaign_coach_audit_tests.rs`: 2 passed; 0 failed; 0 ignored (0.01s)
  - `tests/g140_tutorial_campaign_coach_qa_tests.rs`: 3 passed; 0 failed; 0 ignored (0.02s)
  - `tests/step_gate_and_skip_unlock_bounds_tests.rs`: 2 passed; 0 failed; 0 ignored (0.00s)
  - `tests/story_to_commander_tactics_tests.rs`: 3 passed; 0 failed; 0 ignored (0.00s)
  - `tests/tutorial_coach_tests.rs`: 19 passed; 0 failed; 0 ignored (0.07s)
- `python3 scripts/check_wall.py`: PASS (`3313 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)

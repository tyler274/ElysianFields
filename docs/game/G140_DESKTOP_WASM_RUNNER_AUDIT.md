# G140 Desktop Wasm Runner Audit

Scope: `crates/ef-desktop-wasm-runner` (branch `feat/g140-desktop-wasm-runner-audit`, base `3e535757`).

## Summary

Deep code, CLI/env validation, subpath-security, bounds, and clean-room audit of all six source modules under `crates/ef-desktop-wasm-runner/src/`:

- `src/bevy_plugin.rs` (292 lines; gated behind opt-in `bevy-plugin` feature)
- `src/canvas_and_frame_step_bounds.rs` (248 lines; 2 zero-escape `#[cfg(kani)]` harnesses untouched)
- `src/lib.rs` (41 lines)
- `src/profile.rs` (380 lines after fix)
- `src/runner.rs` (335 lines)
- `src/validation.rs` (776 lines after fix)

Crate-root `#![forbid(unsafe_code)]` is enabled, all six `src/*.rs` files contain pure ASCII only with zero `.unwrap()`, `.expect()`, `panic!`, or `unsafe`, and both zero-escape `#[cfg(kani)]` harnesses in `canvas_and_frame_step_bounds.rs` remain untouched.

## Findings and Fixes

1. **Unbounded `env` slice inspection (`src/validation.rs`)**:
   `parse_and_validate_args` capped `args.len()` at `MAX_CLI_ARGS` (`64`), but iterated over `env` with no length bound. Added `pub const MAX_ENV_VARS: usize = 1_024` and returned `RunnerError::TooManyArgs { count: env.len(), max: MAX_ENV_VARS }` when exceeded.
2. **Unicode zero-width / BiDi spoofing characters accepted in `player_id` (`src/validation.rs`)**:
   `validate_launch_config` checked only `char::is_control` on `player_id`. Added `is_forbidden_player_id_char` rejecting control chars plus `\u{200B}..=\u{200F}`, `\u{202A}..=\u{202E}`, `\u{2066}..=\u{2069}`, and `\u{FEFF}`.
3. **Leading `'+'` accepted in unsigned integer and resolution parsing (`src/validation.rs`, `src/profile.rs`)**:
   `str::parse::<u32>()` and `str::parse::<u64>()` accept signed-looking `"+..."` inputs. Added pure ASCII digit validation (`!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())`) in `parse_u32`, `parse_u64`, and `WindowResolution::parse`.

## Regression Tests Added

Added `crates/ef-desktop-wasm-runner/tests/g140_desktop_wasm_runner_audit_tests.rs` (`#![forbid(unsafe_code)]`) covering:

- `env_var_count_above_cap_fails_closed`
- `player_id_rejects_bidi_and_zero_width_spoofing_chars`
- `resolution_and_numeric_flags_reject_leading_plus_sign`

## Verification Gates (Offline, Locked)

All commands executed inside `nix develop` with `CARGO_BUILD_JOBS=2` (default features):

- `cargo fmt -p ef-desktop-wasm-runner -- --check`: PASS
- `cargo clippy -j 2 -p ef-desktop-wasm-runner --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-desktop-wasm-runner --lib --test g140_desktop_wasm_runner_audit_tests --test g140_desktop_wasm_runner_qa_tests --test canvas_and_frame_step_bounds_tests --test runner_tests --offline --locked`: PASS (28/28: lib 0, `canvas_and_frame_step_bounds_tests` 2, `g140_desktop_wasm_runner_audit_tests` 3, `g140_desktop_wasm_runner_qa_tests` 4, `runner_tests` 19)
- `python3 scripts/check_wall.py`: PASS (3363 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `Direct External Deps=0`, `Merge Candidates=0`)

## Out-of-Scope Notes

- `src/bevy_plugin.rs` (`--features bevy-plugin`) and `tests/bevy_plugin_tests.rs` were left unedited/uncompiled with default features for host RAM hygiene.
- `Cargo.toml`, `Cargo.lock`, and rules assets were not modified. No new duplicate hash or PRNG helpers were added.

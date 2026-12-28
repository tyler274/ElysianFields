# G144 Replay, Ranked Season Ops, and Board Clarity Audit

Scope: deep offline audit and targeted fixes across three crates:

- `crates/ef-replay-theater-format`
- `crates/ef-ranked-season-ops`
- `crates/ef-board-clarity-governor`

## Production Fix

- `crates/ef-ranked-season-ops/src/matchmaker.rs`:
  - `effective_rating_band`: clamped `initial_rating_band`, `band_widen_per_step`, and `max_rating_band` to non-negative values (`>= 0`) so negative configuration fields cannot shrink the band over wait time or invert into a wide positive band.
  - `check_pair_compatibility`: replaced `rating_gap > band.unsigned_abs()` with `band < 0 || rating_gap > band as u32` so negative bands fail closed cleanly.

## Audit-Clean Crates

- `crates/ef-replay-theater-format`: zero blocking production defects found. `ReplayFrameGuard` enforces non-zero `max_frames`, strict sequence monotonicity, non-decreasing timestamps, and no-mutation-on-reject; `ReplayChunkHeader` validates magic, version bounds, `MAX_CHUNK_PAYLOAD_BYTES` (`256 KiB`), IEEE CRC-32, and sequence order; `build_ante_integrity_manifest` enforces zero starter/design loss. Non-blocking note: `verify_no_hidden_leak` performs raw JSON substring matching for hidden card names, which could false-positive on short strings matching JSON keys.
- `crates/ef-board-clarity-governor`: zero blocking production defects found. `declutter_four_player_arrows` rejects zero budget, prioritizes lethal threats, and clamps to `max_visible_arrows`; `clamp_summon_silhouettes` rejects non-finite/out-of-range limits and sanitizes non-finite rectangle coordinates, opacity, and elevation; `group_token_stacks_bounded` conserves `u32::MAX` token multiplicities and caps display badges at `999`.

## Added QA Suites

All new integration test files use `#![forbid(unsafe_code)]`, pure ASCII, and zero forbidden test prefixes:

- `crates/ef-ranked-season-ops/tests/g144_ranked_matchmaker_bounds_qa.rs` (2 tests)
- `crates/ef-replay-theater-format/tests/g144_replay_bounds_determinism_qa.rs` (2 tests)
- `crates/ef-board-clarity-governor/tests/g144_clarity_arrows_occlusion_qa.rs` (2 tests)

## Offline Verification Gates

Run under `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:

- `cargo fmt -p ef-replay-theater-format -p ef-ranked-season-ops -p ef-board-clarity-governor -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-replay-theater-format -p ef-ranked-season-ops -p ef-board-clarity-governor --all-targets -- -D warnings`: PASS (0 warnings, `21.53s`)
- `cargo test -j 2 --offline --locked -p ef-replay-theater-format -p ef-ranked-season-ops -p ef-board-clarity-governor --lib --tests`: PASS (`111/111`, build `3m 32s`)
  - `ef-board-clarity-governor`: `37/37` (`lib` 0, `board_clarity_governor_tests` 21, `g140_board_clarity_governor_audit_tests` 3, `g140_board_clarity_governor_qa_tests` 3, `g142_board_clarity_qa` 4, `g143_board_clarity_governor_qa` 2, `g144_clarity_arrows_occlusion_qa` 2, `token_stack_grouping_and_cap_bounds_tests` 2)
  - `ef-ranked-season-ops`: `32/32` (`lib` 0, `g140_ranked_season_ops_audit_tests` 3, `g140_ranked_season_ops_qa_tests` 3, `g142_ranked_season_qa` 3, `g143_ranked_season_qa` 2, `g144_ranked_matchmaker_bounds_qa` 2, `rank_tier_decay_and_reward_bounds_tests` 2, `ranked_season_ops_tests` 17)
  - `ef-replay-theater-format`: `42/42` (`lib` 0, `commander_privacy_and_ante_audit_tests` 3, `frame_sequence_and_privacy_guard_tests` 4, `g140_replay_theater_format_audit_tests` 2, `g140_replay_theater_qa_tests` 4, `g142_replay_theater_qa` 3, `g143_replay_theater_format_qa` 2, `g144_replay_bounds_determinism_qa` 2, `replay_chunk_crc_and_version_bounds_tests` 2, `replay_theater_tests` 20)
- `python3 scripts/check_wall.py`: PASS (`3945 file(s) scanned, 0 violations`)

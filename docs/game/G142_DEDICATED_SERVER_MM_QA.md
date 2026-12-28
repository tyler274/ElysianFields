# G142.39 Dedicated Server and Matchmaker QA Report

Scope: targeted regression QA audit across `crates/ef-commander-dedicated-server` and `crates/ef-commander-matchmaker`, with zero `Cargo.toml` / `Cargo.lock` edits and zero production code changes required (no defects uncovered in the audited code paths).

## New Regression Test Suites

- `crates/ef-commander-dedicated-server/tests/g142_dedicated_server_timer_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `cloud_pod_lifecycle_enforces_capacity_grace_eviction_and_drain_handoff` -- verifies invalid config rejections (`max_pod_slots` out of `1..=MAX_POD_SLOTS`, zero grace/eviction ticks), duplicate pod ID and capacity rejections, invalid seat (`>= 4`) and non-monotonic tick rejections, inclusive reconnect grace boundary (`disconnect + grace` allowed, `disconnect + grace + 1` rejected with `ReconnectGraceExpired`), idle eviction targeting only empty pods, graceful `SIGTERM` drain blocking new admissions and advancing to `HandoffReady` / `Terminated`, and deterministic `handoff_digest_hex` across repeated runs.
  - `room_reconnect_token_recovery_and_explicit_leave_rotation` -- verifies post-start transient disconnects (`force_vacate == false`) preserve the seat's reconnect token while rejecting wrong/admin tokens, and post-start explicit leaves (`force_vacate == true`) rotate the token so the prior token fails closed.
  - `room_chess_clock_expiration_and_pod_isolation` -- verifies cross-room tokens cannot authenticate against a sibling pod, chess clocks do not drain during `Mulligan`, keeping hands enters `ActiveGame` where a 1s clock expires and auto-concedes once without re-expiring on subsequent ticks, and `DecklistVisibility::Closed` redacts seat decklists for peers and spectators.

- `crates/ef-commander-matchmaker/tests/g142_matchmaker_bracket_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
  - `brackets_one_through_five_stay_strictly_segregated_with_zero_spread` -- verifies 3 players in each of Brackets `1..=5` form zero pods under spread cap `0`, and adding a 4th per bracket forms exactly 5 pure single-bracket pods (`min == max`, `bracket_spread == 0`).
  - `season_leaderboard_rejects_invalid_updates_and_rolls_over_cleanly` -- verifies duplicate player, self-duel, unknown player, duplicate pod seat, and non-participant winner rejections, plus `advance_season` rollover resetting `season_games`/`season_wins` and updating `digest_hex`.
  - `tournament_bracket_enforces_uniqueness_and_deterministic_swiss_pairings` -- verifies duplicate registration rejection and deterministic round-1 Swiss pairings and `digest_hex`.
  - `matchmaker_queue_preserves_fifo_fairness_and_deterministic_digests` -- verifies longest-waiting players (`p0..=p3`) match before newer arrivals (`p4..=p7`), JSON round-trip preserves `digest_fnv1a64`, and repeated executions match bit-for-bit.

## Audit Findings

- No blocking defects found in `ef-commander-dedicated-server` or `ef-commander-matchmaker`.
- Pre-start `RoomState::disconnect_seat` frees the lobby slot and runs admin succession; post-start disconnects preserve the slot (retaining the token on transient drop and rotating it on `force_vacate == true`).
- `RoomState::tick` intentionally pauses chess-clock countdowns until `SessionPhase::ActiveGame` (after mulligans complete).

## Verification Results

- `cargo fmt -p ef-commander-dedicated-server -p ef-commander-matchmaker -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-dedicated-server -p ef-commander-matchmaker --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-commander-dedicated-server -p ef-commander-matchmaker --lib --tests`:
  - `ef-commander-dedicated-server`: **60 passed, 0 failed, 0 ignored** (`lib`: 0, `admission_gate_tests`: 5, `cloud_pod_lifecycle_tests`: 3, `commander_stress_corpus`: 2, `dedicated_server_integration`: 24, `g140_commander_dedicated_server_qa_tests`: 3, `g140_dedicated_server_audit_round2_tests`: 2, `g140_dedicated_server_audit_tests`: 3, `g141_dedicated_server_qa`: 4, `g142_dedicated_server_timer_qa`: 3, `purple_team_ante_tests`: 1, `purple_team_security_tests`: 7, `qa_full_multiplayer_commander`: 3, `replicon_security_fuzz`: 0)
  - `ef-commander-matchmaker`: **50 passed, 0 failed, 0 ignored** (`lib`: 0, `ante_visibility_and_pod_fairness_tests`: 2, `ascii_hud_snapshot_tests`: 2, `g140_commander_matchmaker_audit_tests`: 2, `g140_commander_matchmaker_qa_tests`: 3, `g141_matchmaker_qa`: 4, `g142_matchmaker_bracket_qa`: 4, `matchmaker_tests`: 30, `rule0_pod_matcher_tests`: 3)
  - Combined total: **110 passed, 0 failed, 0 ignored**
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3688 file(s) scanned, 0 violations.`

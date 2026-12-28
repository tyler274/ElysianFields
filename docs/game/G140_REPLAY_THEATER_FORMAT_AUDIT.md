# G140.328 Audit and Fix: `ef-replay-theater-format`

Pure-ASCII audit and hardening of `crates/ef-replay-theater-format/src/` covering replay schema/timeline monotonicity, hidden-information redaction, bounds/overflow, non-finite float guards, and pure-ASCII hygiene.

## Findings & Fixes

1. **Pure-ASCII & `unsafe` hygiene (PASS)**: Zero non-ASCII bytes and zero `unsafe` across all 10 source files (4,130 lines). Both `#[kani::proof]` harnesses in `replay_chunk_crc_and_version_bounds.rs` remain untouched.
2. **Empty-string false positive in seat leak check (FIXED)**:
   - `verify_no_hidden_leak` in `src/redaction.rs` checked `encoded.contains(card.as_str())` for `ReplayViewScope::Seat(viewer_seat)` without skipping empty strings (`""`), causing a false-positive `ForbiddenRedactionLeak` if any seat contained an empty card entry in `library`, opponent `hand`, or opponent `exile_face_down`.
   - Guarded both loops with `!card.is_empty()`.
3. **Floating-point & bounds safety (PASS)**: Only `SeekParitySummary::avg_deltas_replayed` uses `f64`, guarded by `if total_seeks == 0 { 0.0 }`. Binary search midpoint uses `lo + (hi - lo) / 2`; chunk header validation strictly enforces magic bytes, version bounds, payload length cap (`MAX_CHUNK_PAYLOAD_BYTES`), strict sequence monotonicity, and IEEE CRC-32.

## Files Changed

- `crates/ef-replay-theater-format/src/redaction.rs`: guarded `encoded.contains(card.as_str())` with `!card.is_empty()` in `verify_no_hidden_leak`.
- `crates/ef-replay-theater-format/tests/g140_replay_theater_format_audit_tests.rs`: 2 focused regression tests covering view-scoped redaction (spectator, seat, pre/post-conclusion judge, empty card entries) and chunk header/CRC-32/version/cap/monotonic sequence guards.
- `docs/game/G140_REPLAY_THEATER_FORMAT_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-replay-theater-format -- --check`: PASS
- `cargo clippy -j 2 -p ef-replay-theater-format --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.43s)
- `cargo test -j 2 -p ef-replay-theater-format --lib --test g140_replay_theater_format_audit_tests --offline --locked`: PASS (2/2: lib 0, `g140_replay_theater_format_audit_tests` 2/2 [0.00s])
- `python3 scripts/check_wall.py`: PASS (3265 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room diff scan: PASS

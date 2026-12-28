# G140 Match Stats Profile UX Audit (`ef-match-stats-profile-ux`)

## Scope

Audited all 3 source files under `crates/ef-match-stats-profile-ux/src/` on branch `feat/g140-match-stats-profile-ux-audit` (base `2d466e53`).

Modified files:
- `crates/ef-match-stats-profile-ux/src/lib.rs`
- `crates/ef-match-stats-profile-ux/src/commander_ratings_and_trophies.rs`

Added files:
- `crates/ef-match-stats-profile-ux/tests/g140_match_stats_profile_ux_audit_tests.rs`
- `docs/game/G140_MATCH_STATS_PROFILE_UX_AUDIT.md`

Unchanged:
- `Cargo.toml`, `Cargo.lock`, `assets/rules/`
- `crates/ef-match-stats-profile-ux/src/mmr_elo_and_history_ring_bounds.rs` (`#![forbid(unsafe_code)]`, pure ASCII, both zero-escape `#[cfg(kani)]` harnesses intact)
- Both zero-escape `#[cfg(kani)]` harnesses in `commander_ratings_and_trophies.rs` intact.

## Findings and Fixes

1. **`rate_bps` clamping (`lib.rs`)**:
   - Clamped `rate_bps` output to `0..=10_000` (`BPS_SCALE as u32`) so extreme `numerator > denominator` inputs never truncate via `as u32` or wrap subsequent `delta_vs_fair_bps` `i32` subtractions.
2. **Whitespace-padded duplicate `match_id` bypass (`lib.rs`)**:
   - Trimmed `match_id` during duplicate checks in both `PlayerProfileV1::record_match` and `PlayerProfileV1::verify`.
3. **Replay launcher path validation (`lib.rs`)**:
   - Extended `ReplayRef::validate` to reject control characters, whitespace, backslashes, and `..` / `%2e%2e` / `%2e.` / `.%2e` traversal patterns in `launcher_link`.
4. **Saturating counters and safe `avg_turn_x100` conversions (`lib.rs`, `commander_ratings_and_trophies.rs`)**:
   - Switched `+=` / `* 100` math in `summary`, `head_to_head_ledger`, and `Accumulator::push` to `saturating_add` / `saturating_mul`.
   - Replaced truncating `as u32` casts on `expected_bps` / `avg_end_turn_x100` / `avg_turn_x100` with `u32::try_from(...).unwrap_or(u32::MAX)`.

## Verification

- `cargo fmt -p ef-match-stats-profile-ux -- --check`: PASS
- `cargo clippy -j 2 -p ef-match-stats-profile-ux --lib --tests --offline --locked -- -D warnings`: PASS (1.45s)
- `cargo test -j 2 -p ef-match-stats-profile-ux --lib --tests --offline --locked`: PASS (`26` lib + `3` commander_ratings + `4` audit + `4` qa + `2` mmr_elo = `39 passed; 0 failed`)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3410 file(s) scanned, 0 violations.`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: `DRY Ratchet: PASS` (`merge_candidates=0`, `Direct External Deps=0`)

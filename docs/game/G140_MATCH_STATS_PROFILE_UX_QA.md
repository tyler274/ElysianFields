# G140.146 Match Stats & Profile UX QA (`ef-match-stats-profile-ux`)

Status: PASS
Crate: `crates/ef-match-stats-profile-ux`
Test File: `crates/ef-match-stats-profile-ux/tests/g140_match_stats_profile_ux_qa_tests.rs`

## Scope Verified

- **Match validation guards**: Rejects empty `match_id`, empty `deck_id`, `pod_size == 0`, out-of-bounds `seat_index`, out-of-bounds `placement` (`0`, `> pod_size`), `won != (placement == 1)`, malformed `ReplayRef` links (missing `.efreplay`) and SHA-256 digests, and duplicate `match_id` values.
- **Win/loss, fair-share, streaks, and filtering**: Verifies `expected_fair_win_rate_bps(0) == 0`, `rate_bps(0, 0) == 0`, out-of-order timestamp sorting for win-streak calculation, `wins + losses == total_matches`, mode filtering across `summary`, `deck_stats`, `commander_leaderboard` (contiguous ranks and tie-breaks), `head_to_head_ledger`, and full multi-predicate `ReplayFilter` queries.
- **Elo/MMR and 4-player pod bounds**: Verifies `pairwise_expected_bps` antisymmetry (`E(a, b) + E(b, a) == 10_000`), `MAX_POD_K_FACTOR` / `MAX_ELO_DELTA` clamping, exact zero-sum integer conservation across tied/reversed/mixed 4-player placements, and `[MIN_POD_RATING, MAX_POD_RATING]` clamping under extreme `0` / `u32::MAX` inputs.
- **Tamper-detecting JSON persistence and deterministic digests**: Verifies byte-identical ASCII JSON output and FNV-1a digest matching for `showcase_match_stats_profile()`, rejection of `DigestMismatch`, `TotalMatchesMismatch`, and refreshed-digest `DuplicateMatchId`, plus `CommanderMatchHistoryRing` digest determinism and JSON round-trip.
- **Privacy note**: `ef-match-stats-profile-ux` does not expose a profile privacy-redaction flag or enum; decklist/profile privacy enforcement lives in sibling crates (`ef-live-settings`, `ef-mtg-deckbuilder`, and `ef-inscryption-genre-bridge`).

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-match-stats-profile-ux -- --check`
- `cargo clippy -j 2 -p ef-match-stats-profile-ux --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-match-stats-profile-ux --offline --locked`
- `cargo test -j 2 -p ef-match-stats-profile-ux --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.

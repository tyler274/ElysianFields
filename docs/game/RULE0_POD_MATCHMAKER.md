# Rule-0 4-Player Commander Pod Matchmaker

## Overview

`crates/ef-commander-matchmaker/src/rule0_pod_matcher.rs` adds strict,
pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean Rule-0
4-player pod matchmaking on top of `ef-commander-matchmaker`'s existing
`fnv1a_64` digest re-export from `ef-core`.

## Core Invariants

1. **Exact Custom Banlist Hash (`compute_banlist_hash`)**
   - Trims, lowercases, sorts, and deduplicates house bans and house unbans,
     producing a canonical 64-bit FNV-1a digest (`EF-BANLIST-V1`).
   - Any two players with differing custom banlists are never placed in the
     same pod.
2. **Matching Decklist Visibility Policy (`PodDecklistPolicy`)**
   - Matches `Hidden`, `Open`, and `HostOnly` policies strictly per pod.
   - Named `PodDecklistPolicy` locally to respect workspace DRY deduplication
     rules without modifying `Cargo.toml` dependencies.
3. **Power-Bracket `1..=4` Variance Cap (`Rule0MatchConfig`)**
   - Clamps raw bracket inputs into `1..=4`.
   - Enforces `max(bracket) - min(bracket) <= max_bracket_spread` (default
     `1`, clamped to `0..=3`).
4. **Strict Ante Opt-In Isolation**
   - Players with `ante_opt_in == false` are never placed into pods with
     `ante_opt_in == true`.
5. **Deterministic Swiss 4-Pod Seating (`seat_swiss_4pods`)**
   - Sorts candidates by `(match_points DESC, opp_match_win_bps DESC,
     game_win_bps DESC, rating_elo DESC, player_id ASC)`.
   - Rotates seat indices deterministically by `(round - 1 + pod_index) % 4`
     and emits 16-hex FNV-1a digests for every pod and the full round.

## Formal Kani Harnesses (`RULE0_MATCHER_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_non_ante_players_never_paired_into_ante_pods`
   - Verifies that `are_4seats_rule0_compatible` holds only when all 4 seats
     share identical `ante_opt_in` values.
2. `proof_banlist_hash_mismatch_never_forms_pod`
   - Verifies that `are_4seats_rule0_compatible` holds only when all 4 seats
     share identical `banlist_hash` values.

## Verification

Offline verification covers:

- `cargo fmt -p ef-commander-matchmaker -- --check`
- `cargo clippy --offline -j 2 -p ef-commander-matchmaker --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-commander-matchmaker`
- `cargo test --offline -j 2 -p ef-commander-matchmaker -- --nocapture`
- `python3 scripts/check_wall.py`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).

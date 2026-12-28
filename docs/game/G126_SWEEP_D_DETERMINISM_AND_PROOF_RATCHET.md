# G126 Cross-Crate Sweep D: Determinism, WASM & Proof Ratchet Audit

Baseline commit: `d885c5f` (`feat/g126-sweep-d-and-pt-close`, read-only on all
24 crates, zero edits to `crates/`, `Cargo.toml`, or `Cargo.lock`).

Scope: 24 G126 pure-Rust / networking / WASM crates (`206` `.rs` files under
`src/`), executed offline with `CARGO_BUILD_JOBS=2 -j 2` in three batches of
eight crates.

## Summary

- `cargo fmt -- --check`: **24 / 24 PASS**
- `cargo clippy --all-targets --offline --locked -j 2 -- -D warnings`: **24 / 24 PASS** (`0` warnings)
- `cargo check --target wasm32-unknown-unknown --offline --locked -j 2`: **24 / 24 PASS**
- `cargo test --offline --locked -j 2`: **658 passed, 0 failed, 0 ignored** (Batch 1: `223`, Batch 2: `157`, Batch 3: `278`)
- `python3 scripts/check_proof_ratchet.py`: **PASS** (`kani_harnesses`: `235` -> **`302`**, `verus_proof_fns`: `76`, `lean_theorems`: `123`, `forbid_unsafe_game_crates`: `180`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: **`DRY Ratchet: PASS`** (`249` crates, `2226` files, `1045596` LOC, `direct_external_deps_count: 0`, `merge_candidate_count: 2`, `fnv1a_fn: 93`, `decklist_visibility_enum: 2`)
- `python3 scripts/check_wall.py`: **`2558` file(s) scanned, `0` violations**
- Purple-Team closure: **`PT-G126-01`..`PT-G126-12` all `FIXED`** (see `docs/game/PURPLE_TEAM_AUDIT_G125_G126.md`: `f6702ac` and `6fa9943`).

## Per-Crate Matrix

Determinism scan tuple order: `(std_time / rand / hash_coll / unsafe)` across
`src/**/*.rs` excluding `//` line comments.

| Batch | Crate | `src/` Files | Scan `(t/r/h/u)` | `fmt` | `clippy` | `wasm32` | Tests Passed | Failed / Ignored |
| --- | --- | ---: | --- | --- | --- | --- | ---: | --- |
| B1 | `ef-roguelike-pvpve` | `7` | `0/0/0/0` | PASS | PASS | PASS | `14` | `0 / 0` |
| B1 | `ef-live-ai-director` | `8` | `0/0/0/0` | PASS | PASS | PASS | `30` | `0 / 0` |
| B1 | `ef-wasm-web-client` | `10` | `0/0/2/2` | PASS | PASS | PASS | `53` | `0 / 0` |
| B1 | `ef-pvpve-betrayal-engine` | `6` | `0/0/0/0` | PASS | PASS | PASS | `23` | `0 / 0` |
| B1 | `ef-commander-dedicated-server` | `11` | `22/0/0/0` | PASS | PASS | PASS | `42` | `0 / 0` |
| B1 | `ef-ws-multiplayer-gateway` | `10` | `6/0/0/0` | PASS | PASS | PASS | `34` | `0 / 0` |
| B1 | `ef-mtg-corpus` | `5` | `4/0/0/0` | PASS | PASS | PASS | `9` | `0 / 0` |
| B1 | `ef-mtg-subgames` | `6` | `0/0/4/0` | PASS | PASS | PASS | `18` | `0 / 0` |
| B2 | `ef-hsr-planar-expansion` | `5` | `0/0/0/0` | PASS | PASS | PASS | `24` | `0 / 0` |
| B2 | `ef-hsr-sets` | `10` | `0/0/0/0` | PASS | PASS | PASS | `22` | `0 / 0` |
| B2 | `ef-diff-gameplay` | `6` | `0/0/0/0` | PASS | PASS | PASS | `12` | `0 / 0` |
| B2 | `ef-mtg-cards` | `5` | `0/0/0/0` | PASS | PASS | PASS | `9` | `0 / 0` |
| B2 | `ef-multiplayer-pod-server` | `8` | `0/0/0/0` | PASS | PASS | PASS | `23` | `0 / 0` |
| B2 | `ef-gemology-catalog` | `6` | `0/0/0/0` | PASS | PASS | PASS | `10` | `0 / 0` |
| B2 | `ef-mtg-corpus-verifier` | `8` | `0/0/0/0` | PASS | PASS | PASS | `17` | `0 / 0` |
| B2 | `ef-format-ruleset-engine` | `8` | `0/0/0/0` | PASS | PASS | PASS | `40` | `0 / 0` |
| B3 | `ef-mtg-bot-ai` | `9` | `0/0/0/0` | PASS | PASS | PASS | `30` | `0 / 0` |
| B3 | `ef-card-search-filter` | `12` | `0/0/0/0` | PASS | PASS | PASS | `40` | `0 / 0` |
| B3 | `ef-lapidary-extraction` | `8` | `0/0/0/0` | PASS | PASS | PASS | `20` | `0 / 0` |
| B3 | `ef-audio-director` | `8` | `0/0/0/0` | PASS | PASS | PASS | `27` | `0 / 0` |
| B3 | `ef-decklist-import` | `24` | `0/0/0/0` | PASS | PASS | PASS | `46` | `0 / 0` |
| B3 | `ef-table-chat-whispers` | `10` | `0/0/0/0` | PASS | PASS | PASS | `41` | `0 / 0` |
| B3 | `ef-commander-tcp-net` | `7` | `13/0/0/0` | PASS | PASS | PASS | `49` | `0 / 0` |
| B3 | `ef-commander-lobby` | `9` | `0/0/0/0` | PASS | PASS | PASS | `25` | `0 / 0` |
| **Total** | **24 crates** | **`206`** | **`18/24` zero-hit** | **24/24** | **24/24** | **24/24** | **`658`** | **`0 / 0`** |

## Batch Timings

- Batch 1 (`8` crates): `fmt` `3.42s`, `clippy` `111.38s`, `wasm32` `68.14s`, `test` `421.89s`
- Batch 2 (`8` crates): `fmt` `1.85s`, `clippy` `19.47s`, `wasm32` `11.34s`, `test` `141.58s`
- Batch 3 (`8` crates): `fmt` `1.67s`, `clippy` `73.92s`, `wasm32` `105.75s`, `test` `498.33s`

## Informational Static-Scan Notes (Non-Blocking)

18 of 24 crates scored `0/0/0/0`. Six crates reported expected or
non-authoritative hits outside deterministic rules kernels:

- `ef-wasm-web-client`: `2` `HashSet` lines in `src/arena_features.rs` (`audit_svg_ids`
  duplicate SVG ID counter) and `2` WASM C-ABI `unsafe` buffer operations in
  `src/wasm_ffi.rs` (`Vec::from_raw_parts`, `slice::from_raw_parts`).
- `ef-commander-dedicated-server`: `22` `std::time`/`Instant`/`SystemTime` hits in
  `src/client.rs`, `src/room.rs`, `src/server.rs`, and `src/showcase.rs` (I/O
  timeouts, chess clock ticks, showcase deadlines).
- `ef-ws-multiplayer-gateway`: `6` `std::time`/`Instant` hits in `src/gateway.rs`
  and `src/showcase.rs` (I/O and showcase deadlines).
- `ef-commander-tcp-net`: `13` `std::time`/`Instant`/`SystemTime` hits in
  `src/client.rs`, `src/server.rs`, `src/showcase.rs`, and `src/types.rs` (TCP
  I/O and clock timeouts).
- `ef-mtg-corpus`: `4` `std::time::Instant` hits in `src/corpus.rs` and
  `src/judge_scenarios.rs` (elapsed runtime telemetry).
- `ef-mtg-subgames`: `4` `HashMap` lines in `src/replacement_dag.rs` (internal
  DP memoization cache keyed by `(u16, ReplacementEvent)`).

Zero `rand::`/`thread_rng`/`fastrand`/`getrandom` hits were found across all 24
crates (`206` files).

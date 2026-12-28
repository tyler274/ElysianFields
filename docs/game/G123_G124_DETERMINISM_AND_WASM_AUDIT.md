# G123/G124 Cross-Crate Determinism, Clippy & WASM Sweep Audit

Baseline commit: `8ebc95e` (`feat/g124-cross-crate-determinism-audit`, read-only
on all crates, zero `Cargo.toml`/`Cargo.lock` edits).

Scope: 14 pure-Rust G123/G124 crates (`128` `.rs` files under `src/`),
executed offline with `CARGO_BUILD_JOBS=2 -j 2` in two 7-crate batches.

## Summary

- `clippy --offline -j 2 --all-targets -- -D warnings`: **14 / 14 PASS** (`0` warnings)
- `check --offline -j 2 --target wasm32-unknown-unknown`: **14 / 14 PASS**
- `test --offline -j 2`: **501 passed, 0 failed, 0 ignored** (Batch 1: `274`, Batch 2: `227`)
- Static determinism & safety scan (`src/**/*.rs`, excluding `//` comments):
  - `std::time` / `SystemTime` / `Instant::now`: `0` hits
  - `rand::` / `thread_rng` / `fastrand` / `getrandom`: `0` hits
  - `HashMap` / `HashSet`: `0` hits
  - `unsafe {`: `0` hits
- `python3 scripts/check_wall.py`: **`2445` file(s) scanned, `0` violations**

## Per-Crate Matrix

| Crate | `src/` Files | Determinism Scan | Clippy (`-D warnings`) | `wasm32` | Tests Passed | Failed / Ignored |
| --- | --- | --- | --- | --- | --- | --- |
| `ef-tabletop-hand-layout` | `10` | PASS (`0/0/0/0`) | PASS | PASS | `45` | `0 / 0` |
| `ef-stack-trigger-ux` | `11` | PASS (`0/0/0/0`) | PASS | PASS | `47` | `0 / 0` |
| `ef-mana-autotapper-ux` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `34` | `0 / 0` |
| `ef-arena-deckbuilder-ui` | `10` | PASS (`0/0/0/0`) | PASS | PASS | `37` | `0 / 0` |
| `ef-mobile-touch-shell` | `14` | PASS (`0/0/0/0`) | PASS | PASS | `43` | `0 / 0` |
| `ef-turn-phase-cinema-ux` | `11` | PASS (`0/0/0/0`) | PASS | PASS | `30` | `0 / 0` |
| `ef-card-search-filter` | `11` | PASS (`0/0/0/0`) | PASS | PASS | `38` | `0 / 0` |
| `ef-deck-collection-manager` | `10` | PASS (`0/0/0/0`) | PASS | PASS | `35` | `0 / 0` |
| `ef-cosmetics-playmats` | `8` | PASS (`0/0/0/0`) | PASS | PASS | `34` | `0 / 0` |
| `ef-rich-card-text` | `8` | PASS (`0/0/0/0`) | PASS | PASS | `55` | `0 / 0` |
| `ef-tabletop-audio-haptics` | `9` | PASS (`0/0/0/0`) | PASS | PASS | `32` | `0 / 0` |
| `ef-interactive-tutorial-flow` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `29` | `0 / 0` |
| `ef-mtg-tutorial` | `5` | PASS (`0/0/0/0`) | PASS | PASS | `11` | `0 / 0` |
| `ef-arena-onboarding-quests` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `31` | `0 / 0` |
| **Total (14 crates)** | **`128`** | **PASS (`0/0/0/0`)** | **14 / 14 PASS** | **14 / 14 PASS** | **`501`** | **`0 / 0`** |

Determinism scan tuple order: `(std_time / rand / hash_coll / unsafe)`.

## Batch Timings

- Batch 1 (`7` crates): `clippy` `12.03s`, `wasm32` `5.73s` (`274` tests passed)
- Batch 2 (`7` crates): `clippy` `8.57s`, `wasm32` `3.88s` (`227` tests passed)

## Findings

No nondeterminism, `unsafe`, clippy, `wasm32`, test, or clean-room wall
violations were observed across the 14 audited crates.

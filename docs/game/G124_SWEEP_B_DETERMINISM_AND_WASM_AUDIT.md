# G124 Cross-Crate Sweep B: Determinism, Clippy & WASM Audit

Baseline commit: `2588c2a` (`feat/g124-sweep-b-audit`, read-only on all 13
crates, zero `Cargo.toml`/`Cargo.lock` edits).

Scope: 13 pure-Rust core/spoiler/privacy/voice crates (`119` `.rs` files under
`src/`), audited offline with `CARGO_BUILD_JOBS=2 -j 2` in two batches.

## Summary

- `clippy --offline -j 2 --all-targets -- -D warnings`: **13 / 13 PASS** (`0` warnings)
- `check --offline -j 2 --target wasm32-unknown-unknown`: **13 / 13 PASS**
- `test --offline -j 2`: **429 passed, 0 failed, 0 ignored** (Batch 1: `244`, Batch 2: `185`)
- Static determinism & safety scan (`src/**/*.rs`, excluding `//` comments):
  - `std::time` / `SystemTime` / `Instant::now`: `0` hits
  - `rand::` / `thread_rng` / `fastrand` / `getrandom`: `0` hits
  - `HashMap` / `HashSet`: `0` hits
  - `unsafe {`: `0` hits
- `python3 scripts/check_wall.py`: **`2449` file(s) scanned, `0` violations**

## Per-Crate Matrix

| Crate | `src/` Files | Determinism Scan | Clippy (`-D warnings`) | `wasm32` | Tests Passed | Failed / Ignored |
| --- | --- | --- | --- | --- | --- | --- |
| `ef-core` | `13` | PASS (`0/0/0/0`) | PASS | PASS | `27` | `0 / 0` |
| `ef-table-chat-whispers` | `9` | PASS (`0/0/0/0`) | PASS | PASS | `36` | `0 / 0` |
| `ef-live-match-spectator-hud` | `9` | PASS (`0/0/0/0`) | PASS | PASS | `36` | `0 / 0` |
| `ef-commander-matchmaker` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `35` | `0 / 0` |
| `ef-deck-share-diff-ux` | `10` | PASS (`0/0/0/0`) | PASS | PASS | `39` | `0 / 0` |
| `ef-deck-upgrade-advisor` | `8` | PASS (`0/0/0/0`) | PASS | PASS | `35` | `0 / 0` |
| `ef-mechanic-explainer` | `9` | PASS (`0/0/0/0`) | PASS | PASS | `36` | `0 / 0` |
| `ef-arena-board-presets` | `10` | PASS (`0/0/0/0`) | PASS | PASS | `32` | `0 / 0` |
| `ef-voice-emote-director` | `11` | PASS (`0/0/0/0`) | PASS | PASS | `55` | `0 / 0` |
| `ef-hsr-story-campaign-complete` | `5` | PASS (`0/0/0/0`) | PASS | PASS | `25` | `0 / 0` |
| `ef-library-scry-tutor-ux` | `12` | PASS (`0/0/0/0`) | PASS | PASS | `32` | `0 / 0` |
| `ef-mtg-politics` | `9` | PASS (`0/0/0/0`) | PASS | PASS | `24` | `0 / 0` |
| `ef-wiki-voice-catalog` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `17` | `0 / 0` |
| **Total (13 crates)** | **`119`** | **PASS (`0/0/0/0`)** | **13 / 13 PASS** | **13 / 13 PASS** | **`429`** | **`0 / 0`** |

Determinism scan tuple order: `(std_time / rand / hash_coll / unsafe)`.

## Batch Timings

- Batch 1 (`7` crates): `clippy` `12.16s`, `wasm32` `7.95s` (`244` tests passed)
- Batch 2 (`6` crates): `clippy` `19.56s`, `wasm32` `18.26s` (`185` tests passed)

## Findings

No nondeterminism, `unsafe`, clippy, `wasm32`, test, or clean-room wall
violations were observed across the 13 audited crates.

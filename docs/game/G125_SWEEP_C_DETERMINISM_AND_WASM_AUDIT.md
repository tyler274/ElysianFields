# G125 Cross-Crate Sweep C: Determinism, WASM & Proof Ratchet Audit

Baseline commit: `6a21f6d` (`feat/g125-sweep-c-audit`, read-only on all 17
crates, zero `Cargo.toml`/`Cargo.lock` edits).

Scope: 17 G125 pure-Rust crates (`135` `.rs` files under `src/`), executed
offline with `CARGO_BUILD_JOBS=2 -j 2` in three batches.

Note: `ef-replicon-commander-sync` was verified independently on `4d17567`
(`clippy -D warnings` PASS, `wasm32` PASS, `49/49` tests passed).

## Summary

- `clippy --offline -j 2 --all-targets -- -D warnings`: **17 / 17 PASS** (`0` warnings)
- `check --offline -j 2 --target wasm32-unknown-unknown`: **17 / 17 PASS**
- `test --offline -j 2`: **409 passed, 0 failed, 0 ignored** (Batch 1: `171`, Batch 2: `124`, Batch 3: `114`)
- Static determinism & safety scan (`src/**/*.rs`, excluding `//` comments):
  - `std::time` / `SystemTime` / `Instant::now`: `0` hits
  - `rand::` / `thread_rng` / `fastrand` / `getrandom`: `0` hits
  - `HashMap` / `HashSet`: `0` hits
  - `unsafe {`: `0` hits
- `python3 scripts/check_proof_ratchet.py`: PASS (`kani_harnesses`: `225` -> **`235`**, `verus_proof_fns`: `76`, `lean_theorems`: `123`, `forbid_unsafe_game_crates`: `178` vs TCB floor `146`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: **`DRY Ratchet: PASS`** (`249` crates, `2155` files, `1025348` LOC, `direct_external_deps_count: 0`, `merge_candidate_count: 2`, `fnv1a_fn: 93`)
- `python3 scripts/check_wall.py`: **`2487` file(s) scanned, `0` violations**

## Per-Crate Matrix

| Crate | `src/` Files | Determinism Scan | Clippy (`-D warnings`) | `wasm32` | Tests Passed | Failed / Ignored |
| --- | --- | --- | --- | --- | --- | --- |
| `ef-net-transport` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `30` | `0 / 0` |
| `ef-decklist-import` | `23` | PASS (`0/0/0/0`) | PASS | PASS | `44` | `0 / 0` |
| `ef-audio-director` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `24` | `0 / 0` |
| `ef-stage3d-theater-player` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `29` | `0 / 0` |
| `ef-spectator-broadcast-ui` | `6` | PASS (`0/0/0/0`) | PASS | PASS | `21` | `0 / 0` |
| `ef-commander-lobby` | `8` | PASS (`0/0/0/0`) | PASS | PASS | `23` | `0 / 0` |
| `ef-commander-ai-playtest` | `4` | PASS (`0/0/0/0`) | PASS | PASS | `21` | `0 / 0` |
| `ef-commander-chaos-simulator` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `26` | `0 / 0` |
| `ef-commander-live-session` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `31` | `0 / 0` |
| `ef-campaign-meta` | `5` | PASS (`0/0/0/0`) | PASS | PASS | `8` | `0 / 0` |
| `ef-divergent-universe-equations` | `12` | PASS (`0/0/0/0`) | PASS | PASS | `24` | `0 / 0` |
| `ef-hoyo-model-catalog` | `6` | PASS (`0/0/0/0`) | PASS | PASS | `14` | `0 / 0` |
| `ef-card-assets` | `9` | PASS (`0/0/0/0`) | PASS | PASS | `12` | `0 / 0` |
| `ef-asset-prompt-forge` | `9` | PASS (`0/0/0/0`) | PASS | PASS | `18` | `0 / 0` |
| `ef-format-ruleset-engine` | `7` | PASS (`0/0/0/0`) | PASS | PASS | `38` | `0 / 0` |
| `ef-inscryption-genre-bridge` | `5` | PASS (`0/0/0/0`) | PASS | PASS | `22` | `0 / 0` |
| `ef-tutorial-campaign-coach` | `6` | PASS (`0/0/0/0`) | PASS | PASS | `24` | `0 / 0` |
| **Total (17 crates)** | **`135`** | **PASS (`0/0/0/0`)** | **17 / 17 PASS** | **17 / 17 PASS** | **`409`** | **`0 / 0`** |

Determinism scan tuple order: `(std_time / rand / hash_coll / unsafe)`.

## Batch Timings (Clippy / WASM32)

- Batch 1 (`6` crates): `clippy` `17.29s`, `wasm32` `15.02s`
- Batch 2 (`6` crates): `clippy` `12.67s`, `wasm32` `7.03s`
- Batch 3 (`5` crates): `wasm32` `1m 19s` (all `clippy` targets PASS)

## Findings

No nondeterminism, `unsafe`, clippy, `wasm32`, test, DRY, proof-ratchet, or
clean-room wall violations were observed across the 17 audited crates.

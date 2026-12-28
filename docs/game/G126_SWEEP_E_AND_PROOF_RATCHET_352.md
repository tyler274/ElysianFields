# G126 Sweep E Determinism Audit and Proof Ratchet Bump (`302 -> 352`)

Factual verification matrix for the 15 newly touched G126/G127/G128 zero-Bevy crates
and the `formal/proof-ratchet.json` bump at base commit `8d9aa60`.

## Proof Ratchet Summary

| Metric | Previous Floor | New Floor / Verified Count | Status |
| --- | --- | --- | --- |
| `kani_harnesses` | `302` | **`352`** (`+50`) | PASS |
| `verus_proof_fns` | `76` | `76` | PASS |
| `lean_theorems` | `123` | `123` | PASS |
| `forbid_unsafe_game_crates` | `180` | `180` | PASS |

Verified via `python3 scripts/check_proof_ratchet.py`.

## Sweep E Crate Matrix (`15 / 15` PASS)

All three batches (`B1`, `B2`, `B3`, `5` crates each) ran offline with
`CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -- --check`
- `cargo clippy --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown --offline --locked -j 2`
- `cargo test --offline --locked -j 2`

Code-only static scan excludes `//` comment lines (`std::time`, `rand::`,
`HashMap`/`HashSet`, `unsafe {`).

| Batch | Crate | `src/` Files | `time` | `rand` | `hash` | `unsafe` | `fmt` | `clippy` | `wasm32` | Tests Passed |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| B1 | `ef-campaign-meta` | 6 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 11 |
| B1 | `ef-commander-synergy-graph` | 7 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 31 |
| B1 | `ef-solari-lighting` | 9 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 31 |
| B1 | `ef-release-packager` | 8 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 53 |
| B1 | `ef-mtg-deckbuilder` | 9 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 26 |
| B2 | `ef-live-settings` | 7 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 10 |
| B2 | `ef-commander-matchmaker` | 8 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 37 |
| B2 | `ef-mtg-politics` | 10 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 27 |
| B2 | `ef-voice-cast-bridge` | 7 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 20 |
| B2 | `ef-commander-dedicated-server` | 12 | 4* | 0 | 0 | 0 | PASS | PASS | PASS | 45 |
| B3 | `bevy-weather-core` | 8 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 12 |
| B3 | `bevy-raytraced-audio` | 8 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 10 |
| B3 | `bevy-any-hair` | 9 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 18 |
| B3 | `ef-hoyo-model-catalog` | 7 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 17 |
| B3 | `ef-gemology-catalog` | 7 | 0 | 0 | 0 | 0 | PASS | PASS | PASS | 12 |

`*` Informational non-rules I/O clocks in `ef-commander-dedicated-server`:
- `src/room.rs:7`: `use std::time::{Instant, SystemTime, UNIX_EPOCH};`
- `src/showcase.rs:5`: `use std::time::{Duration, Instant};`
- `src/client.rs:9`: `use std::time::Duration;`
- `src/server.rs:9`: `use std::time::{Duration, Instant};`

## Totals

- **Batch B1**: `152 passed; 0 failed; 0 ignored`
- **Batch B2**: `139 passed; 0 failed; 0 ignored`
- **Batch B3**: `69 passed; 0 failed; 0 ignored`
- **Grand Total**: **`360 passed; 0 failed; 0 ignored`**
- **Static Scan**: `14 / 15` crates `0/0/0/0` in code; `0` `rand::`, `0` `HashMap`/`HashSet`, and `0` `unsafe {` hits across all 15 crates.

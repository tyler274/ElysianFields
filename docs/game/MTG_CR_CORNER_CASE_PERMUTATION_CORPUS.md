# MTG CR Corner-Case Permutation Corpus

Pure-ASCII specification and deterministic digest report for
`crates/ef-mtg-corpus-verifier/src/cr_corner_cases.rs`. The crate enforces
`#![forbid(unsafe_code)]`, reuses `ef-core` digests (`fnv1a_64`, `sha256_hex`),
and compiles cleanly for `wasm32-unknown-unknown` (`--lib`).

## 1. Covered Rule Families

1. **CR 613 Layers 1-7b Timestamp & Dependency Chains (`evaluate_layer_chain`)**
   - Orders continuous effects by strict CR 613 layer rank (`Copy=1`,
     `Control=2`, `Text=3`, `Type=4`, `Color=5`, `Abilities=6`, `PtSet=7`,
     `PtModify=8`).
   - Resolves same-layer dependencies (CR 613.8) and falls back to oldest
     timestamp on dependency cycles (CR 613.8b).
   - Verifies Humility + Opalescence (both timestamp orders), Blood Moon +
     Urborg dependency, dependency-cycle tie-breaking, and a full 8-layer
     cascade.

2. **CR 603.3b 4-Player APNAP Simultaneous Trigger Ordering (`order_apnap_stack`)**
   - Pushes triggers onto the LIFO stack starting at `active_seat`, then
     clockwise through remaining seats; resolves in exact reverse order.
   - Sweeps all 4 active seats (`0..=3`) with multi-trigger ordering.

3. **CR 616.1 Replacement Effect Self-Ordering (`apply_replacement_order`)**
   - Applies each replacement effect ID at most once (CR 614.5) in the affected
     player's chosen order.
   - Verifies all `3! = 6` orderings of additive + multiplicative damage
     replacements across 4 base values (`0, 1, 3, 5`) plus exile redirection.

4. **CR 903 Commander Tax, Zone Change & Pairings (`evaluate_commander_tax_sequence`)**
   - Independently tracks per-slot command-zone casts, `+2` generic tax per
     prior cast (`0` under `free_commander_tax`), graveyard/exile/hand zone
     transitions (CR 903.9), and WUBRG color-identity union (CR 903.4) across
     `Solo`, `Partner`, `ChooseABackground`, and `DoctorsCompanion`.

5. **CR 702 Combat Math & Ward Matrix (`resolve_combat_math`)**
   - Sweeps Deathtouch, Trample, First Strike, Double Strike, Indestructible,
     Protection, Lifelink, and Ward cost gating across attacker/blocker power
     and keyword combinations (`7 x 5 x 3 = 105` scenarios).

6. **Formal Verification (`#[cfg(kani)]`)**
   - `verify_trample_deathtouch_damage_conservation`: proves
     `assigned_to_blocker + trampled_to_player == attacker_power` universally
     and `assigned == 1` when `deathtouch && trample && attacker_power > 0 && blocker_toughness > 0`.
   - `verify_cr613_layer_rank_strictly_monotonic`: proves CR 613 layer ranks
     stay bounded in `1..=8` and strictly preserve ordering.

## 2. Measured Deterministic Corpus Summary

Executed via `cargo test --offline -j 2 -p ef-mtg-corpus-verifier -- --nocapture`:

| Family | Scenarios Verified |
| --- | --- |
| CR 613 layer chains | `5` |
| CR 603.3b 4p APNAP trigger orderings | `4` |
| CR 616.1 replacement self-orderings | `25` |
| CR 903 Commander pairings & tax sequences | `8` |
| CR 702 combat math & Ward sweep | `105` |
| **Total scenarios verified** | **`147`** |
| **FNV-1a 64-bit digest** | **`0xfe003444aa0e99ec`** |
| **SHA-256 digest** | **`dfd14e4a993925e7eaabe6c5e8c1c307988176643dabfb2482d859eefa82e25a`** |
| **Total crate tests passing** | **`14 passed, 0 failed, 0 ignored`** |

## 3. Verification Commands

Run offline with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p ef-mtg-corpus-verifier -- --check
cargo clippy --offline -j 2 -p ef-mtg-corpus-verifier --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown --lib -p ef-mtg-corpus-verifier
cargo test --offline -j 2 -p ef-mtg-corpus-verifier -- --nocapture
python3 scripts/check_wall.py
```

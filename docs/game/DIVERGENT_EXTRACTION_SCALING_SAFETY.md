# Divergent Universe Extraction Scaling, Gem Retention & Starter Safety

## Overview

`crates/ef-divergent-universe-equations/src/extraction_scaling_and_retention.rs`
adds pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean bounded
reward/hazard scaling equations and strict failed-extraction carryover isolation
reusing `ef_core::digest::fnv1a_64`.

## Core Guarantees

1. **Bounded Integer Scaling (`compute_extraction_scaling`)**
   - Clamps Ascension level (`A0..=A20`), equation stacks (`0..=12`), and stage
     depth (`0..=20`) with linear-plus-synergy ramps.
   - Caps `reward_multiplier_bps` at `50_000` (`5.00x`) and
     `hazard_multiplier_bps` at `40_000` (`4.00x`).
   - Uses `u128` fixed-point arithmetic to eliminate overflow across all `u64`
     base shard inputs.
2. **Strict Failed-Extraction Isolation (`settle_extraction_outcome`)**
   - `Extracted`: banks pending raid materials and adds scaled shards to the
     banked vault.
   - `Failed` / `Betrayed`: forfeits pending raid materials only; never touches
     `starter_decks_count`, `learned_design_mask`, `banked_materials`, or
     `banked_gem_shards`.
3. **Append-Only Learned Designs (`with_learned_design`)**
   - Stores learned GemCAD/Intaglio design flags in a monotonic `u64` bitmask
     with no removal API.
4. **Deterministic Digest (`digest_hex`)**
   - Emits a 16-hex FNV-1a digest reusing `ef_core::digest::fnv1a_64` (zero new
     `fn fnv1a_*` helpers).

## Formal Kani Harnesses (`EXTRACTION_SAFETY_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_failed_extraction_preserves_starters_and_designs`
   - Verifies that `Failed` and `Betrayed` settlements leave starter decks,
     learned designs, and banked stash bit-exact identical while clearing
     pending loot.
2. `proof_scaled_reward_multiplier_never_overflows_cap`
   - Verifies reward and hazard multipliers always stay inside their clamped
     basis-point caps.

## Verification

Offline verification covers:

- `cargo fmt -p ef-divergent-universe-equations -- --check`
- `cargo clippy --offline -j 2 -p ef-divergent-universe-equations --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-divergent-universe-equations`
- `cargo test --offline -j 2 -p ef-divergent-universe-equations -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).

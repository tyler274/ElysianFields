# Roguelike PvPvE Raid Extraction Loop, Starter & Design Safety

## Overview

`crates/ef-roguelike-pvpve/src/raid_extraction_and_safety.rs` adds a
pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean 4-seat
PvPvE extraction settlement contract reusing `ef_core::digest::fnv1a_64`.

## Core Guarantees

1. **Strict Pending-Satchel Isolation (`settle_raid_seat_outcome`)**
   - `Extracted`: moves `pending_raid_materials` into `banked_materials`
     (strictly non-decreasing).
   - `Eliminated` / `Betrayed`: forfeits `pending_raid_materials` only; never
     touches `starter_decks_count`, `learned_design_mask`, or
     `banked_materials`.
2. **Append-Only Permanent Learned Designs (`with_learned_design`)**
   - Stores learned GemCAD/Intaglio designs in a monotonic `u64` bitmask with
     no removal API.
3. **Deterministic 4-Seat Digest (`settle_four_seat_raid`)**
   - Emits a 16-hex FNV-1a `settlement_digest_hex` reusing
     `ef_core::digest::fnv1a_64` (zero new `fn fnv1a_*` helpers).

## Formal Kani Harnesses (`RAID_SAFETY_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_failed_or_betrayed_raid_preserves_starters_and_designs`
   - Verifies that `Eliminated` and `Betrayed` settlements leave starter
     decks, learned designs, and banked stash unchanged while zeroing pending
     loot.
2. `proof_successful_extract_banked_stash_non_decreasing`
   - Verifies that `Extracted` settlement keeps `banked_materials` strictly
     non-decreasing while preserving starters and learned designs.

## Verification

Offline verification covers:

- `cargo fmt -p ef-roguelike-pvpve -- --check`
- `cargo clippy --offline -j 2 -p ef-roguelike-pvpve --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-roguelike-pvpve`
- `cargo test --offline -j 2 -p ef-roguelike-pvpve -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).

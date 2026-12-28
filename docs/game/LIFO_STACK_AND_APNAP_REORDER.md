# LIFO Stack Chain, APNAP Trigger Reorder & Auto-Pass Interrupt Banner

This document describes the pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean
stack visualizer and trigger-ordering extensions in
`crates/ef-stack-trigger-ux/src/lifo_chain_and_apnap_reorder.rs`.

## 1. Visual LIFO Stack Chain & Target-Link Arcs

`build_lifo_chain_layout(items, params)` projects a bottom-to-top stack slice
into normalized `0..=10_000` BPS top-down card geometry (`resolves_order == 1`
at the top) plus deterministic quadratic Bezier target-link arcs distinguishing
`TargetsStackItem` from `TargetsExternal`. Every layout carries an FNV-1a
digest computed via `ef_core::digest::fnv1a_64`.

## 2. Counterspell, Redirect & Copy Highlights

`preview_stack_interaction_highlights` classifies every stack item against:

- `Counterspell` (`CR 701.5a`): marks spells valid unless `uncounterable`, and
  flags abilities as `IllegalTarget`.
- `RedirectTarget` (`CR 115.7a`): highlights items with redirectable targets.
- `CopySpell` (`CR 707.10`): highlights spells and copies as valid sources.

## 3. APNAP Seat-Grouped Drag-Reorder (CR 603.3b)

`group_triggers_apnap` partitions simultaneous triggers by controlling seat in
APNAP turn order (active player at bottom, subsequent seats above).
`reorder_seat_trigger` permits dragging only within a single seat's group
(`validate_same_seat_drag` rejects cross-seat drags), preserving an exact
bijection over that seat's trigger IDs.

## 4. Stack-Interrupt Auto-Pass Banner

`AutoPassInterruptBanner` transitions between `Hidden`, `InterruptedAutoPass`,
and `HoldingPriority` with explicit `ResumeAutoPass`, `HoldPriority`, and
`ResolveTop` actions, automatically clearing when the stack empties.

## 5. Formal Kani Verification

Two unconditional (no assumption-escape primitive) harnesses live under
`#[cfg(kani)]` in `lifo_chain_and_apnap_reorder.rs`:

1. `verify_apnap_reorder_is_bijection`: proves `apply_bounded_move_permutation`
   always yields a strict bijection on `0..len` for `len <= 8`.
2. `verify_lifo_top_index_safety`: proves `lifo_resolves_order` maps
   `len - 1 -> 1`, `0 -> len`, and never overflows or underflows.

## 6. Offline Verification Commands

```bash
cargo fmt -p ef-stack-trigger-ux -- --check
cargo clippy --offline -j 2 -p ef-stack-trigger-ux --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-stack-trigger-ux
cargo test --offline -j 2 -p ef-stack-trigger-ux
python3 scripts/check_wall.py
```

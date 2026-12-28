# G140 `ef-commander-synergy-graph` Audit

Deep code, logic, graph-bounds/cycle safety, and clean-room audit of `crates/ef-commander-synergy-graph/src/`.

## Findings and Fixes

1. **`crates/ef-commander-synergy-graph/src/bounds_and_cycle_audit.rs`**
   - Enforced `MAX_SYNERGY_NODES` (`NodeLimitExceeded`) and `MAX_SYNERGY_EDGES` (`EdgeLimitExceeded`) at the top of `BoundedSynergyGraph::traverse_dependencies_bounded` so oversized deserialized graphs fail closed.
   - Rebuilt `indeg` and `adj` directly from canonical `self.nodes` and `self.edges` (rejecting self-loops and unknown endpoints) inside `traverse_dependencies_bounded` so tampered/desynced deserialized metadata cannot smuggle phantom nodes or false cycle errors.
   - Replaced `as u32` casts and unchecked capacity math in `canonical_digest` with `u32::try_from(...).unwrap_or(u32::MAX)` and saturating arithmetic.
2. **`crates/ef-commander-synergy-graph/src/analyzer.rs`**
   - Trimmed card IDs, combo IDs, and combo pieces consistently in `build_deck_map`, `validate_combo_catalog`, `build_synergy_edges`, `find_dead_cards`, and `detect_combos`, closing whitespace-padded duplicate ID/piece bypasses.
   - Replaced unchecked `.sum()` and `n * (n - 1)` in `compute_graph_metrics` with `fold(0_u64, u64::saturating_add)` and `saturating_mul`.

## Verification Summary

- Confirmed `#![forbid(unsafe_code)]`, 100% pure ASCII across all 7 `src/*.rs` files, zero `.unwrap()` / `.expect()` / `panic!` / `unsafe`, `ef_core::digest::fnv1a_64` reuse (zero duplicate hash/PRNG helpers), and both zero-escape `#[cfg(kani)]` harnesses in `bounds_and_cycle_audit.rs` untouched.
- Added focused regression coverage in `crates/ef-commander-synergy-graph/tests/g140_commander_synergy_graph_audit_tests.rs`.

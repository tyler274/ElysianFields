# G140 Audit Report: `ef-mana-autotapper-ux`

## Scope

Audited all 8 source files under `crates/ef-mana-autotapper-ux/src/`:

- `lib.rs`
- `error.rs`
- `digest.rs`
- `showcase.rs`
- `types.rs`
- `autotapper_cost_conservation_bounds.rs`
- `planner.rs`
- `commander_autotap_solver.rs`

Baseline invariants verified: `#![forbid(unsafe_code)]` at crate root, pure ASCII across all source files, zero floating-point arithmetic, zero `unsafe` blocks, shared digest helper reused from `ef_core::digest::fnv1a_64`, and all 4 zero-escape Kani harnesses preserved intact.

## Findings and Remediations

1. **HIGH -- Unbounded exponential backtracking in `find_best_colored_assignment` (`autotapper_cost_conservation_bounds.rs`)**
   - Issue: On up to `MAX_SOLVER_SOURCES = 32` multicolor sources, recursive colored-pip matching had no node budget and could hang on dense or unpayable multicolor inputs (e.g., 16 five-color lands and 16 non-white lands against 17 white pips).
   - Fix: Added `MAX_MINIMAL_SOLVER_NODES = 4_096` node budget decremented on each recursive entry. If exhausted before finding a valid assignment, `solve_minimal_autotap` fails closed with `AutotapBoundsError::InsufficientMana`. Also corrected the digest buffer capacity hint from `* 4 + 6` to `* 4 + 8`.

2. **MEDIUM -- Unbounded cost expansion OOM in `expand_cost` (`commander_autotap_solver.rs`)**
   - Issue: `ManaSymbol::Generic(n)`, `ManaSymbol::Colorless(n)`, and `ManaSymbol::X(count)` pushed up to `u32::MAX` elements into `Vec<PaymentRequirement>`, causing immediate OOM panics on adversarial primary or hold-up costs.
   - Fix: Replaced `expand_cost` with `try_expand_cost` enforcing `MAX_EXPANDED_REQUIREMENTS = 256` with `checked_mul`/`checked_add`/`usize::try_from` before pushing. Oversized primary costs fail closed via a shared `unpayable_plan` helper; oversized hold-up reservations cleanly report as broken.

3. **MEDIUM -- Lethal pain lands accepted during hold-up checks (`commander_autotap_solver.rs`)**
   - Issue: `hold_up_dfs` (`PaymentRequirement::Generic` arm) and `hold_up_try_color` deducted `src.life_cost` with `saturating_sub` without checking `src.life_cost > 0 && src.life_cost > life_remaining`, allowing lethal pain-land taps to falsely preserve hold-up reservations.
   - Fix: Added the same `src.life_cost > 0 && src.life_cost > life_remaining` guard already enforced in `search_recursive` and `try_color_options`.
   - Note: Both primary search and hold-up search allow spending down to `0` life when `src.life_cost == life_remaining`; kept consistent across both paths rather than silently changing game-rule semantics here.

4. **MEDIUM -- Unbounded unit-step loops and unpaid-tail OOM in `AutoTapPlanner::plan_payment` (`planner.rs`)**
   - Issue: `colorless_needed` and `generic_needed` looped up to `u32::MAX` times and pushed one `ManaSymbol::Colorless(1)` or `ManaSymbol::Generic(1)` per unpaid mana, causing hangs and OOM panics on adversarial costs or `u32::MAX` floating mana.
   - Fix: Capped per-phase unit steps at `MAX_PLANNER_UNIT_STEPS = 4_096`, broke immediately when no source or floating mana could pay the next unit, and collapsed unpaid remainders larger than `MAX_UNPAID_EXPANDED_SYMBOLS = 64` into a single `Colorless(rem)` or `Generic(rem)` symbol (preserving individual unit symbols for normal costs).

5. **LOW -- Potential `u32` addition overflow in `ManaPool::total` and `pick_best_generic_source` (`types.rs`, `planner.rs`)**
   - Issue: Raw `+` on six `u32` pool amounts in `ManaPool::total` and `request.hand_color_demand.get(c) + 1` in `pick_best_generic_source` could panic in debug or wrap in release on deserialized `u32::MAX` values.
   - Fix: Switched both sites to `saturating_add`.

## Verification

Added regression suite `crates/ef-mana-autotapper-ux/tests/g140_mana_autotapper_ux_audit_tests.rs` covering all five fixes. Verified offline with `cargo fmt --check`, `cargo clippy --lib --tests --offline --locked -- -D warnings`, `cargo test --lib --tests --offline --locked`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`, and clean-room ASCII scans.

# G140.519 `ef-stack-trigger-ux` Audit Report

- **Branch**: `feat/g140-stack-trigger-ux-audit` (base `234b0d09` / `feat/g63-unified-desktop-web`)
- **Crate**: `crates/ef-stack-trigger-ux` (`#![forbid(unsafe_code)]`, 12 source modules)
- **Scope**: `crates/ef-stack-trigger-ux/src/`, `crates/ef-stack-trigger-ux/tests/g140_stack_trigger_ux_audit_tests.rs`, `docs/game/G140_STACK_TRIGGER_UX_AUDIT.md`

## Findings & Fixes

1. **`u32 as i32` sign-flip overflow bug in `TargetSelectionSession::cost_breakdown`** (`src/selection.rs`)
   - Previously cast `alt.generic`, `base_generic`, `x_total`, `commander_tax_generic`, and `entwine_generic` via `as i32` and accumulated into `i32`. Any value `> i32::MAX` wrapped negative, turning huge mana costs or commander tax into negative deltas / cost reductions.
   - Switched accumulation to `i64` with `saturating_add`, added `u32_to_i32_sat` for line-item display deltas, converted final total via `u32::try_from(generic_acc.max(0)).unwrap_or(u32::MAX)`, and switched `count_colored_pips` to `u32::try_from(...).unwrap_or(u32::MAX)`.
2. **Unbounded `resolved_history` and `StackPriorityController::from_json`** (`src/controller.rs`, `src/lib.rs`)
   - `pop_resolve` appended indefinitely to `resolved_history` with no cap. Added `MAX_RESOLVED_HISTORY = 256` with FIFO eviction (drain oldest entries when at or above cap).
   - Added `MAX_STACK_CONTROLLER_JSON_BYTES = 1024 * 1024` (re-exported from `lib.rs`) to fail closed before `serde_json::from_str` allocates on oversized JSON payloads.
3. **Regression tests added** (`tests/g140_stack_trigger_ux_audit_tests.rs`)
   - `cost_breakdown_prevents_u32_to_i32_sign_flip_on_large_costs`: verifies `u32::MAX` base, alternative, X-variable, and commander tax costs remain non-negative and saturate cleanly at `u32::MAX`.
   - `controller_resolved_history_evicts_oldest_at_cap`: verifies FIFO eviction retains exactly `MAX_RESOLVED_HISTORY` newest items.
   - `controller_from_json_rejects_oversized_payload_before_parsing`: verifies payload exceeding `MAX_STACK_CONTROLLER_JSON_BYTES` returns `StackUxError::InvalidJson`.

## Checked & Clean

- `#![forbid(unsafe_code)]` present in `src/lib.rs`; zero `unsafe`, zero `HashMap`/`HashSet`, zero `std::fs`, and 100% pure ASCII across all 12 `src/*.rs` modules and test files.
- All 4 zero-escape `#[cfg(kani)]` harnesses intact (`lifo_chain_and_apnap_reorder.rs` and `lifo_order_and_apnap_trigger_bounds.rs`; zero proof assumption escapes).
- Reuses `ef_core::digest::fnv1a_64` via `src/digest.rs`.
- `showcase.rs` contains only `.expect(...)` calls on hardcoded valid fixture constants.
- Zero `Cargo.toml`/`Cargo.lock` edits, zero spoiler tokens, zero `/home/` or `/tmp/` literal paths, zero AI attribution.

## Offline Verification Gates

- `cargo fmt -p ef-stack-trigger-ux -- --check`: PASS
- `cargo clippy -j 2 -p ef-stack-trigger-ux --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-stack-trigger-ux --lib --tests --offline --locked`: PASS (`55/55`: `0` unit, `0` `bevy_plugin_tests`, `3` `g140_stack_trigger_ux_audit_tests`, `3` `g140_stack_trigger_ux_qa_tests`, `4` `lifo_chain_and_apnap_reorder_tests`, `2` `lifo_order_and_apnap_trigger_bounds_tests`, `43` `stack_trigger_ux`)
- `python3 scripts/check_wall.py`: PASS (`3463` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)

# `ef-oracle-ability-synthesizer` AST Depth and Cost Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-oracle-ability-synthesizer/src/ability_ast_depth_and_cost_bounds.rs`.

## Reused Crate Definitions

- `crate::ir::CompiledAbilityIr` for `count_compiled_ir_nodes` and
  `validate_compiled_ir_node_budget`

## Guarantees

1. **AST Recursion Depth Clamping**: `clamp_max_ast_depth` clamps ceilings into
   `[1, 128]` (default `32`), `clamp_ast_depth` clamps depth into `0..=eff_max`, and
   `validate_ast_step` fails closed with `AstDepthExceeded`.
2. **Node-Count Budget Cap**: `clamp_ast_node_budget` clamps budgets into
   `[1, 65_536]` (default `512`). `count_compiled_ir_nodes` uses checked `u64`
   addition across all synthesized IR clauses and effects.
3. **Overflow-Safe Mana-Cost Synthesis**: `ManaCostPips::total_mana_value_checked` and
   `validate_mana_cost_synthesis` reject `u32` overflow with `ManaCostOverflow` and
   values above `min(cap, MAX_SYNTH_MANA_VALUE = 100)` with `ManaValueExceeded`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`ABILITY_SYNTH_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_ast_depth_and_node_budget_clamping`
- `kani_mana_cost_synthesis_overflow_safe_and_bounded`

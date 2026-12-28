# Oracle Rule Compiler Bytecode & Op Cap Bounds

Module: `ef_oracle_rule_compiler::rule_bytecode_and_op_cap_bounds`

## Invariants

1. **Bytecode instruction count cap clamping**:
   - `clamp_instruction_cap_pure` idempotently bounds instruction caps into `1..=MAX_BYTECODE_INSTRUCTIONS` (`4_096`), with `DEFAULT_BYTECODE_INSTRUCTION_CAP = 256`.
   - `validate_instruction_count_pure` and `validate_compiled_card_rule_count` reject empty programs and rule counts above the effective cap.
2. **Jump-target offset bounds (`target < len`)**:
   - `validate_jump_target_pure` and `validate_jump_targets_slice` reject empty programs and any jump target `>= program_len`.
3. **Fuel and operation budget clamping**:
   - `clamp_fuel_budget_pure` idempotently clamps fuel and op budgets into `MIN_EXECUTION_FUEL..=MAX_EXECUTION_FUEL` (`1..=100_000`).
   - `consume_fuel_step_pure` and `ExecutionBudgetState::step_op_pure` fail closed on fuel exhaustion or op-budget saturation while conserving `next_fuel + cost == remaining`.

## Verification

- Integration tests cover cap clamping, jump-target rejection, fuel/op budget exhaustion, and live `template_showcase_blueprints()` compiled rule bundles.
- `RULE_COMPILER_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify instruction/jump bounds and fuel/op budget conservation.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.

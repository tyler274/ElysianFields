# G140 Oracle Rule Compiler QA

Integration QA suite `crates/ef-oracle-rule-compiler/tests/g140_oracle_rule_compiler_qa_tests.rs`
validates three contracts strictly through the public API of `ef-oracle-rule-compiler`
(`#![forbid(unsafe_code)]`, pure ASCII):

1. **Malformed rule rejection and strict tokenization**:
   Confirms `compile_card_rules` rejects empty card names and emits
   `OracleCompilerError::EmptyModalOptions` for bare modal headers (`"Choose one \u{2014}"`,
   `"Choose one -"`, and `"Choose one"`) that carry neither bulleted nor inline option clauses;
   `tokenize_oracle_line_strict` rejects unclosed and stray symbol braces; and
   `normalize_self_name` replaces self-references with `CARDNAME_TOKEN`.
2. **Bytecode instruction cap, jump-target bounds, and fuel/op budget enforcement**:
   Verifies clamping helpers, `validate_instruction_count_pure`, `validate_jump_target_pure`
   and slice validation, `consume_fuel_step_pure`, fail-closed `ExecutionBudgetState::step_op_pure`
   exhaustion without state mutation, and `validate_compiled_card_rule_count` on showcase
   blueprints. (This crate bounds instruction counts, jump targets, and execution fuel/op
   budgets rather than running arbitrary recursive rule graphs.)
3. **Deterministic compilation and corpus audit digests**:
   Verifies repeat equality, exact card and clause accounting conservation, 16-hex-char
   `digest_hex`, and serde JSON round-tripping of `run_oracle_rule_compiler_showcase()`.

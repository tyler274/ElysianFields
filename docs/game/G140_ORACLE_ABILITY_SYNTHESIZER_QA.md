# G140.160: `ef-oracle-ability-synthesizer` QA Verification

## Scope
Integration QA suite in `crates/ef-oracle-ability-synthesizer/tests/g140_oracle_ability_synthesizer_qa_tests.rs` exercising the public API of `ef-oracle-ability-synthesizer` with zero source edits and zero new dependencies.

## Verified Invariants
- **AST Depth, Node Budget, and Mana Cost Synthesis Bounds**:
  - `clamp_max_ast_depth`, `clamp_ast_depth`, and `clamp_ast_node_budget` clamp cleanly into configured limits.
  - `AstBudgetState::enter_node` and `validate_ast_step` fail closed on `AstDepthExceeded` and `AstNodeBudgetExceeded`.
  - `ManaCostPips::colored_pip_count_checked` and `validate_mana_cost_synthesis` reject overflow (`ManaCostOverflow`) and ceiling violations (`ManaValueExceeded`).
  - `validate_compiled_ir_node_budget` accepts synthesized card IR within `DEFAULT_AST_NODE_BUDGET`.
- **Unsupported Clause Fallback, Reminder Stripping, and Normalization**:
  - `strip_reminder_text`, `normalize_oracle_text`, and `parse_single_keyword` normalize known rules text and return `None` for unknown keywords.
  - `synthesize_card_ir` classifies `CompilationGrade::Full`, `CompilationGrade::Partial`, and `CompilationGrade::Fallback` accurately, capturing unrecognized prose inside `unsupported_clauses`.
- **Batch Determinism, Digest Sensitivity, and Pure-ASCII Showcase Round-Trip**:
  - `OracleAbilitySynthesizer::synthesize_batch` produces identical reports across repeated runs on `showcase_sample_cards()`.
  - `compute_ir_digest` matches `CompiledAbilityIr::ir_digest`, is non-zero, and changes when card identity changes.
  - `showcase_oracle_ability_synthesizer()` is deterministic and round-trips cleanly as pure-ASCII JSON.

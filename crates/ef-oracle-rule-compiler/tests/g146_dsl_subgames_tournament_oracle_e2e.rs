//! G146 E2E coverage for `ef-oracle-rule-compiler`: control/invisible/BiDi
//! stripping during tokenization and bytecode jump/fuel bounds.

#![forbid(unsafe_code)]

use ef_oracle_rule_compiler::{
    DEFAULT_EXECUTION_FUEL, MAX_BYTECODE_INSTRUCTIONS, tokenize_oracle_line,
    validate_instruction_count_pure, validate_jump_target_pure,
};

#[test]
fn oracle_rule_compiler_sanitizes_tokens_and_guards_bytecode_bounds() {
    let clean = tokenize_oracle_line("Draw a card.");
    let polluted = tokenize_oracle_line("Draw\u{200B} a\u{202E}\x07 card.\u{FEFF}");
    assert_eq!(clean, polluted);
    assert!(
        validate_instruction_count_pure(MAX_BYTECODE_INSTRUCTIONS + 1, MAX_BYTECODE_INSTRUCTIONS)
            .is_err()
    );
    assert!(validate_jump_target_pure(5, 5).is_err());
    assert!(validate_jump_target_pure(4, 5).is_ok());
    const {
        assert!(DEFAULT_EXECUTION_FUEL > 0);
    }
}

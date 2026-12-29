//! G146 E2E coverage for `ef-oracle-ability-synthesizer`: control/invisible/BiDi
//! stripping in oracle normalization and AST depth/budget clamping.

#![forbid(unsafe_code)]

use ef_oracle_ability_synthesizer::{
    MAX_AST_DEPTH, MAX_AST_NODE_BUDGET, MIN_AST_DEPTH, MIN_AST_NODE_BUDGET, clamp_ast_depth,
    clamp_ast_node_budget, clamp_max_ast_depth, normalize_oracle_text,
};

#[test]
fn oracle_synthesizer_strips_invisible_and_clamps_ast_budgets() {
    let cleaned = normalize_oracle_text("Card", "  Draw\u{200B} a\u{202E}\x07 card.\u{FEFF}  ");
    assert_eq!(cleaned, "Draw a card.");
    assert_eq!(clamp_max_ast_depth(0), MIN_AST_DEPTH);
    assert_eq!(clamp_max_ast_depth(u32::MAX), MAX_AST_DEPTH);
    assert_eq!(clamp_ast_depth(999, MAX_AST_DEPTH), MAX_AST_DEPTH);
    assert_eq!(clamp_ast_node_budget(0), MIN_AST_NODE_BUDGET);
    assert_eq!(clamp_ast_node_budget(u64::MAX), MAX_AST_NODE_BUDGET);
}

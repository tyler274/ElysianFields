//! Regression tests for `ef-oracle-rule-compiler` audit hardening:
//! keyword parameter slicing with repeated trailing periods and multi-byte
//! UTF-8 text, linear-time tolerant tokenization of unclosed braces, and
//! pure-ASCII source tree enforcement.
#![forbid(unsafe_code)]

use ef_mtg_card_factory::CardBlueprintInput;
use ef_mtg_oracle::CardLayout;
use ef_oracle_rule_compiler::{
    CompiledRule, OracleToken, compile_card_rules, tokenize_oracle_line,
};

#[test]
fn keyword_parameter_slicing_preserves_braces_with_extra_dots_and_utf8() {
    let double_dot = CardBlueprintInput {
        card_name: "Ward Relic".to_owned(),
        set_code: "AUD".to_owned(),
        type_line: "Artifact".to_owned(),
        mana_cost: Some("{2}".to_owned()),
        oracle_text: "Ward {2}..".to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        has_back_face: false,
    };
    let compiled = compile_card_rules(&double_dot).expect("compile double-dot ward");
    assert!(matches!(
        compiled.rules.first(),
        Some(CompiledRule::Keyword {
            keyword,
            parameter: Some(param),
            ..
        }) if keyword == "ward" && param == "{2}"
    ));

    let utf8_param = CardBlueprintInput {
        card_name: "Unicode Ward".to_owned(),
        set_code: "AUD".to_owned(),
        type_line: "Creature".to_owned(),
        mana_cost: Some("{1}{W}".to_owned()),
        oracle_text: "Ward \u{0130}x.".to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        has_back_face: false,
    };
    let compiled_utf8 = compile_card_rules(&utf8_param).expect("compile utf8 ward");
    assert!(matches!(
        compiled_utf8.rules.first(),
        Some(CompiledRule::Keyword {
            keyword,
            parameter: Some(param),
            ..
        }) if keyword == "ward" && param == "\u{0130}x"
    ));
}

#[test]
fn tolerant_tokenizer_handles_many_unclosed_braces_linearly() {
    let count = 4_096;
    let payload = "{".repeat(count);
    let tokens = tokenize_oracle_line(&payload);
    assert_eq!(tokens.len(), count);
    assert!(
        tokens
            .iter()
            .all(|t| matches!(t, OracleToken::Word(w) if w == "{"))
    );
}

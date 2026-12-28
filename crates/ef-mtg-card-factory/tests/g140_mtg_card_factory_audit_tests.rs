#![forbid(unsafe_code)]

use ef_mtg_card_factory::{
    CardBlueprintInput, canonical_showcase_batch, compile_universal_card_batch,
    compile_universal_card_batch_showcase,
};
use ef_mtg_oracle::CardLayout;

#[test]
fn generated_rust_stub_lines_sanitize_newlines_controls_and_bidi() {
    let hostile_name = "Bolt\nfn pwned() {}\r\u{202E}evil\u{0000}\u{200B}!";
    let hostile_set = "S\nT\u{2066}1\u{FEFF}";
    let hostile_oracle = "Zorblax the card\n#[test] fn injected() { panic!(); }\r\u{202E}x";

    let batch = vec![CardBlueprintInput {
        card_name: hostile_name.to_owned(),
        set_code: hostile_set.to_owned(),
        type_line: "Sorcery".to_owned(),
        mana_cost: Some("{R}".to_owned()),
        oracle_text: hostile_oracle.to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        has_back_face: false,
    }];

    let report = compile_universal_card_batch(&batch);
    let spec = &report.specs[0];
    for line in &spec.rust_stub_lines {
        assert!(
            !line.contains('\n'),
            "newline leaked into stub line: {line:?}"
        );
        assert!(!line.contains('\r'), "cr leaked into stub line: {line:?}");
        for ch in line.chars() {
            assert!(!ch.is_control(), "control char {ch:?} leaked into {line:?}");
            assert!(
                !matches!(
                    ch,
                    '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{FEFF}'
                ),
                "bidi/format char U+{:04X} leaked into {line:?}",
                ch as u32
            );
        }
    }
    let header = &spec.rust_stub_lines[0];
    assert!(header.starts_with("// Card: "));
    assert!(
        spec.rust_stub_lines
            .iter()
            .any(|l| l.starts_with("fn test_card_"))
    );
}

#[test]
fn generated_test_ident_is_bounded_and_utf8_safe() {
    let long_name = format!("{}---{}", "a".repeat(200), "b".repeat(50));
    let unicode_name = "\u{2603}\u{00E9}".repeat(80);
    let trailing_sep = format!("{}!!!", "z".repeat(95));

    let batch = vec![
        CardBlueprintInput {
            card_name: long_name,
            set_code: "TST".to_owned(),
            type_line: "Artifact".to_owned(),
            mana_cost: Some("{1}".to_owned()),
            oracle_text: String::new(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: unicode_name,
            set_code: "TST".to_owned(),
            type_line: "Artifact".to_owned(),
            mana_cost: Some("{1}".to_owned()),
            oracle_text: String::new(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: trailing_sep,
            set_code: "TST".to_owned(),
            type_line: "Artifact".to_owned(),
            mana_cost: Some("{1}".to_owned()),
            oracle_text: String::new(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
    ];

    let report = compile_universal_card_batch(&batch);
    let long_ident = &report.specs[0].generated_test_name;
    assert!(long_ident.starts_with("test_card_"));
    assert_eq!(long_ident.len(), "test_card_".len() + 96);
    assert!(!long_ident.ends_with('_'));

    assert_eq!(report.specs[1].generated_test_name, "test_card_unnamed");

    let trimmed_ident = &report.specs[2].generated_test_name;
    assert!(!trimmed_ident.ends_with('_'));
    assert_eq!(trimmed_ident.len(), "test_card_".len() + 95);
}

#[test]
fn showcase_batch_preserves_runtime_em_dashes_after_ascii_escape() {
    let showcase = canonical_showcase_batch();
    let pw = showcase
        .iter()
        .find(|c| c.card_name == "Trailblaze Archivist")
        .expect("planeswalker present");
    assert!(pw.type_line.contains('\u{2014}'));
    let saga = showcase
        .iter()
        .find(|c| c.card_name == "Chronicle of Jarilo")
        .expect("saga present");
    assert!(saga.oracle_text.contains('\u{2014}'));
    let report = compile_universal_card_batch_showcase();
    assert_eq!(report.total_cards, showcase.len());
}

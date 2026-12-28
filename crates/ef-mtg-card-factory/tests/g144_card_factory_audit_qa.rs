#![forbid(unsafe_code)]

//! G144 QA suite verifying extended invisible/bidi/control-char stripping and
//! deterministic outlier ordering in `ef-mtg-card-factory`.

use ef_mtg_card_factory::{CardBlueprintInput, compile_universal_card_batch, prioritize_outliers};
use ef_mtg_oracle::CardLayout;

#[test]
fn generated_rust_stub_comments_strip_extended_invisible_and_bidi_chars() {
    let dirty_name = "So\u{00AD}l \u{061C}Ri\u{180E}ng\u{200B}\u{202E}\u{2060}\u{2065}\u{FEFF}\x07";
    let cards = vec![CardBlueprintInput {
        card_name: dirty_name.to_owned(),
        set_code: "HSR\u{2060}".to_owned(),
        type_line: "Artifact".to_owned(),
        mana_cost: Some("{1}".to_owned()),
        oracle_text: "{T}: Add {C}{C}.".to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        has_back_face: false,
    }];

    let report_a = compile_universal_card_batch(&cards);
    let report_b = compile_universal_card_batch(&cards);
    assert_eq!(report_a.report_hash, report_b.report_hash);
    assert_eq!(report_a.specs.len(), 1);

    let header_line = &report_a.specs[0].rust_stub_lines[0];
    assert!(header_line.contains("Sol Ring [HSR]"));
    for forbidden in [
        '\u{00AD}', '\u{061C}', '\u{180E}', '\u{200B}', '\u{202E}', '\u{2060}', '\u{2065}',
        '\u{FEFF}', '\x07',
    ] {
        assert!(
            !header_line.contains(forbidden),
            "comment leaked invisible/control char U+{:04X}",
            forbidden as u32
        );
    }

    let outliers = prioritize_outliers(&report_a);
    assert!(outliers.is_empty());
}

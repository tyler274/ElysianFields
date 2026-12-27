#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use ef_commander_deck_compiler::{
    CardCatalogResolver, CompilerDeckInput, CompilerError, CompilerOptions, DeckCardInput,
    MAX_CARD_QUANTITY_PER_LINE, MAX_TOTAL_COMPILED_CARDS, compile_commander_deck, fold_accents,
    parse_basic_lines,
};

#[test]
fn oversized_quantities_and_section_totals_fail_closed_without_oom() {
    let bad_line = format!("{} Plains\n", MAX_CARD_QUANTITY_PER_LINE + 1);
    assert!(matches!(
        parse_basic_lines("Overflow Deck", &bad_line),
        Err(CompilerError::InvalidDeckLine { .. })
    ));

    let resolver = CardCatalogResolver::default_offline();
    let mut input = CompilerDeckInput::new("Huge Input");
    input
        .commanders
        .push(DeckCardInput::new(1, "Atraxa, Praetors' Voice"));
    input.mainboard.push(DeckCardInput::new(u32::MAX, "Plains"));
    assert!(matches!(
        compile_commander_deck(&input, &resolver, &CompilerOptions::default()),
        Err(CompilerError::InvalidDeckLine { .. })
    ));

    let mut huge_section = CompilerDeckInput::new("Huge Section");
    huge_section
        .commanders
        .push(DeckCardInput::new(1, "Atraxa, Praetors' Voice"));
    let count = (MAX_TOTAL_COMPILED_CARDS / 200) + 2;
    for _ in 0..count {
        huge_section
            .mainboard
            .push(DeckCardInput::new(200, "Plains"));
    }
    assert!(matches!(
        compile_commander_deck(&huge_section, &resolver, &CompilerOptions::default()),
        Err(CompilerError::InvalidDeckLine { .. })
    ));
}

#[test]
fn huge_query_skips_fuzzy_dp_and_accent_folding_matches_canonical_names() {
    let resolver = CardCatalogResolver::default_offline();
    let huge_query = "a".repeat(512);
    assert!(resolver.did_you_mean(&huge_query, 3).is_empty());

    assert_eq!(fold_accents("J\u{00F6}tun Grunt"), "Jotun Grunt");
    assert_eq!(fold_accents("Lim-D\u{00FB}l's Vault"), "Lim-Dul's Vault");
    assert_eq!(fold_accents("L\u{00F3}rien Revealed"), "Lorien Revealed");
    assert_eq!(fold_accents("S\u{00E9}ance"), "Seance");
    assert!(resolver.resolve("Seance").is_some());
    assert!(resolver.resolve("Lorien Revealed").is_some());
}

#[test]
fn commander_deck_compiler_source_files_are_strictly_pure_ascii() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let entries = fs::read_dir(&src_dir).expect("read src dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).expect("read rs source");
            assert!(
                content.is_ascii(),
                "non-ASCII byte detected in {}",
                path.display()
            );
        }
    }
}

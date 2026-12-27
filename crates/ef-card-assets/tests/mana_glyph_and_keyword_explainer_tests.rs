#![forbid(unsafe_code)]
//! Integration tests for deterministic MTG mana-font glyph mapping, ARIA/shape
//! parity, and bounded Commander/MTG/HSR keyword reminder glossary lookups.

use std::collections::BTreeSet;

use ef_card_assets::{
    KEYWORD_GLOSSARY, KEYWORD_GLOSSARY_COUNT, MANA_GLYPH_KANI_HARNESS_COUNT,
    MAX_EXPLAINED_KEYWORDS, MAX_GENERIC_MANA_GLYPH, ManaSymbolKind, build_card_explainer_bundle,
    collect_bounded_keyword_reminders, lookup_keyword_reminder, parse_mana_token,
    resolve_mana_glyph, tokenize_mana_strip,
};

#[test]
fn all_mana_symbols_and_generic_zero_to_twenty_have_unique_pua_and_aria_labels() {
    assert_eq!(MANA_GLYPH_KANI_HARNESS_COUNT, 2);
    let mut seen_pua = BTreeSet::new();
    let named = [
        "{W}", "{U}", "{B}", "{R}", "{G}", "{C}", "{X}", "{T}", "{Q}", "{S}", "{P}",
    ];
    for tok in named {
        let kind = parse_mana_token(tok).expect("named token parses");
        let desc = resolve_mana_glyph(kind).expect("named glyph resolves");
        assert!(seen_pua.insert(desc.pua_codepoint));
        assert!(!desc.aria_label.is_empty());
        assert!(!desc.colorblind_shape.is_empty());
    }
    for n in 0..=MAX_GENERIC_MANA_GLYPH {
        let tok = format!("{{{n}}}");
        let kind = parse_mana_token(&tok).expect("generic token parses");
        let desc = resolve_mana_glyph(kind).expect("generic glyph resolves");
        assert!(seen_pua.insert(desc.pua_codepoint));
        assert_eq!(desc.colorblind_shape, "numeral_circle");
    }
    assert!(parse_mana_token("{21}").is_none());
    assert!(resolve_mana_glyph(ManaSymbolKind::Generic(21)).is_none());

    let (strip, d1) = tokenize_mana_strip("{2}{W}{U}{T}");
    let (_, d2) = tokenize_mana_strip("{2}{W}{U}{T}");
    assert_eq!(strip.len(), 4);
    assert_eq!(d1, d2);
    assert_eq!(d1.len(), 16);
}

#[test]
fn keyword_glossary_covers_mtg_commander_hsr_and_enforces_hard_cap() {
    assert_eq!(KEYWORD_GLOSSARY.len(), KEYWORD_GLOSSARY_COUNT);
    for key in [
        "flying",
        "vigilance",
        "lifelink",
        "deathtouch",
        "trample",
        "haste",
        "hexproof",
        "ward",
        "flash",
        "first strike",
        "commander-tax",
        "goad",
        "monarch",
        "break",
        "follow-up",
        "elation",
    ] {
        let entry = lookup_keyword_reminder(key).expect("glossary entry exists");
        assert!(!entry.reminder_text.is_empty());
        assert!(entry.reminder_text.is_ascii());
    }

    let dense = "Flying, Vigilance, Lifelink, Deathtouch, Trample, Haste, Hexproof, Ward, Flash, First Strike, Goad, Monarch, Break, Follow-Up, Elation.";
    let capped = collect_bounded_keyword_reminders(dense, 99);
    assert_eq!(capped.len(), MAX_EXPLAINED_KEYWORDS);
    assert_eq!(collect_bounded_keyword_reminders(dense, 0).len(), 0);

    let bundle = build_card_explainer_bundle("{3}{R}{G}", dense, 4);
    assert_eq!(bundle.glyphs.len(), 3);
    assert_eq!(bundle.keyword_ids.len(), 4);
    assert_eq!(bundle.digest_hex.len(), 16);
}

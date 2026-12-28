//! G148.27 E2E tests verifying zero unknown/unrendered tokens across realistic
//! multi-keyword rules text containing all G148 mechanics and mana symbols.

#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_rich_card_text::{
    MAX_KEYWORD_SPAN_DEPTH, MAX_KEYWORD_SPANS, RichTextSpan, SymbolKind, extract_hover_mechanics,
    extract_nested_keyword_spans, is_pure_ascii, render_rich_text_ascii, tokenize_oracle_text,
};

#[test]
fn multi_keyword_g148_oracle_text_has_zero_unknown_symbols_and_full_coverage() {
    let oracle = concat!(
        "First strike, double strike, deathtouch, trample, indestructible, menace, ward {2}\n",
        "Protection from red, kicker {1}{R}, convoke, delve\n",
        "Partner, Choose a Background, Companion\n",
        "Become the monarch, take the initiative, enter the Undercity, goad target creature\n",
        "Read ahead, morph {3}, manifest, disguise {2}{U}, cloak, Battle - Siege\n",
        "Pay {W}{U}{B}{R}{G}{C}{X}{2}{T}{W/U}{2/R}{B/P}{G/W/P}{S}{E} to activate."
    );

    let spans = tokenize_oracle_text(oracle, ColorblindPalette::Normal);
    let mut symbol_count = 0usize;
    for span in &spans {
        if let RichTextSpan::InlineSymbol(sym) = span {
            symbol_count += 1;
            assert!(
                !matches!(sym.kind, SymbolKind::Unknown(_)),
                "unexpected unknown mana symbol token `{}`",
                sym.raw_token
            );
        }
    }
    assert!(symbol_count >= 16, "expected >= 16 parsed inline symbols");

    let mechanics = extract_hover_mechanics(oracle, &[]);
    let expected_ids = [
        "first_strike",
        "double_strike",
        "deathtouch",
        "trample",
        "indestructible",
        "menace",
        "ward",
        "protection",
        "kicker",
        "convoke",
        "delve",
        "partner",
        "choose_a_background",
        "companion",
        "monarch",
        "initiative",
        "goad",
        "read_ahead",
        "morph",
        "manifest",
        "disguise",
        "cloak",
        "battle_siege",
    ];
    for id in expected_ids {
        assert!(
            mechanics.iter().any(|m| m == id),
            "missing extracted mechanic id `{id}` in `{mechanics:?}`"
        );
    }

    let nested = extract_nested_keyword_spans(oracle, MAX_KEYWORD_SPAN_DEPTH, MAX_KEYWORD_SPANS);
    assert!(nested.max_depth_used < MAX_KEYWORD_SPAN_DEPTH);
    assert!(nested.spans.len() <= MAX_KEYWORD_SPANS);
    assert!(
        nested
            .spans
            .iter()
            .any(|s| s.mechanic_id == "goad" && s.cr_ref == "CR 701.15")
    );
    assert!(
        nested
            .spans
            .iter()
            .any(|s| s.mechanic_id == "read_ahead" && s.cr_ref == "CR 702.155")
    );
    assert!(
        nested
            .spans
            .iter()
            .any(|s| s.mechanic_id == "battle_siege" && s.cr_ref == "CR 310.12")
    );

    let ascii = render_rich_text_ascii(oracle, Some("All rules verified offline."));
    assert!(is_pure_ascii(&ascii));
    assert!(ascii.contains("[B/P]"));
    assert!(ascii.contains("[G/W/P]"));

    let nested_again =
        extract_nested_keyword_spans(oracle, MAX_KEYWORD_SPAN_DEPTH, MAX_KEYWORD_SPANS);
    assert_eq!(nested.digest_fnv1a, nested_again.digest_fnv1a);
}

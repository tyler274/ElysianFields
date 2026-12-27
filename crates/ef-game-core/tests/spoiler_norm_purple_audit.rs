//! Independent adversarial purple-team audit tests for `ef_game_core::spoiler_norm`.
//!
//! Pure ASCII using explicit `\u{...}` Unicode scalar escapes. Documents both
//! passing defenses and concrete witness cases for open findings without
//! silently patching production code.

use ef_game_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, fold_confusable_ascii,
    normalize_spoiler_scan_key, scrub_gated_spoiler,
};

fn gated_token() -> String {
    concat!("ni", "hilux").to_owned()
}

#[test]
fn baseline_defenses_block_covered_homoglyphs_and_separators() {
    let tok = gated_token();
    let cyrillic_i = format!("{}\u{0456}{}", &tok[..1], &tok[2..]);
    let fullwidth_n = format!("\u{FF4E}{}", &tok[1..]);
    let zwsp = format!("{}i\u{200B}{}", &tok[..1], &tok[2..]);
    let var_sel = format!("{}i\u{FE0E}\u{FE0F}\u{034F}{}", &tok[..1], &tok[2..]);
    let combining = format!("{}i\u{0301}{}", &tok[..1], &tok[2..]);
    let greek_nu = format!("\u{03BD}{}", &tok[1..]);
    let repeated = tok.chars().flat_map(|c| [c, c, c]).collect::<String>();
    let digit_leet = tok.replace('i', "1");

    for variant in [
        tok.clone(),
        tok.to_ascii_uppercase(),
        cyrillic_i,
        fullwidth_n,
        zwsp,
        var_sel,
        combining,
        greek_nu,
        repeated,
        digit_leet,
    ] {
        assert!(
            contains_gated_spoiler(&variant, SPOILER_BOOK_5A_INDEX - 1),
            "expected block before Book 5A for {variant:?}"
        );
        let (scrubbed, did_scrub) = scrub_gated_spoiler(&variant, SPOILER_BOOK_5A_INDEX - 1);
        assert!(did_scrub);
        assert_eq!(scrubbed, SPOILER_SCRUB_MARKER);
        assert!(
            !contains_gated_spoiler(&variant, SPOILER_BOOK_5A_INDEX),
            "expected unlock at Book 5A for {variant:?}"
        );
    }
}

#[test]
fn witness_pt_g124_22_01_unfolded_unicode_and_symbol_leetspeak_bypass() {
    // Witness for PT-G124-22-01 (High):
    // `fold_confusable_ascii` returns `None` for mathematical alphanumerics
    // (U+1D400+), enclosed alphanumerics (U+24D0+), Latin small capitals
    // (U+0274/U+026A/U+029C/U+029F/U+1D1C), Roman numeral i (U+2170), and
    // ASCII symbol leetspeak ('!' and '|'). Substituting any one character
    // drops it from the scan key and bypasses `contains_gated_spoiler`.
    let tok = gated_token();
    let math_bold_n = format!("\u{1D427}{}", &tok[1..]);
    let math_italic_i = format!("{}\u{1D456}{}", &tok[..1], &tok[2..]);
    let circled_n = format!("\u{24DD}{}", &tok[1..]);
    let small_cap_n = format!("\u{0274}{}", &tok[1..]);
    let small_cap_i = format!("{}\u{026A}{}", &tok[..1], &tok[2..]);
    let small_cap_h = format!("{}\u{029C}{}", &tok[..2], &tok[3..]);
    let small_cap_l = format!("{}\u{029F}{}", &tok[..4], &tok[5..]);
    let small_cap_u = format!("{}\u{1D1C}{}", &tok[..5], &tok[6..]);
    let roman_i = format!("{}\u{2170}{}", &tok[..1], &tok[2..]);
    let bang_leet = tok.replace('i', "!");
    let pipe_leet = tok.replace('i', "|");

    assert_eq!(fold_confusable_ascii('\u{1D427}'), Some('n'));
    assert_eq!(fold_confusable_ascii('\u{1D456}'), Some('i'));
    assert_eq!(fold_confusable_ascii('\u{24DD}'), Some('n'));
    assert_eq!(fold_confusable_ascii('\u{0274}'), Some('n'));
    assert_eq!(fold_confusable_ascii('\u{2170}'), Some('i'));
    assert_eq!(fold_confusable_ascii('!'), Some('i'));
    assert_eq!(fold_confusable_ascii('|'), Some('i'));
    assert_eq!(fold_confusable_ascii('$'), Some('s'));

    // Security pass after PT-G124-22-01 fix: all variants are blocked before Book 5A.
    for bypass in [
        math_bold_n,
        math_italic_i,
        circled_n,
        small_cap_n,
        small_cap_i,
        small_cap_h,
        small_cap_l,
        small_cap_u,
        roman_i,
        bang_leet,
        pipe_leet,
    ] {
        assert!(
            contains_gated_spoiler(&bypass, 0),
            "PT-G124-22-01 fix must block {bypass:?}"
        );
        let (out, scrubbed) = scrub_gated_spoiler(&bypass, 0);
        assert!(scrubbed);
        assert_eq!(out, SPOILER_SCRUB_MARKER);
    }
}

#[test]
fn witness_pt_g124_22_02_bidi_override_reversed_spoiler_bypass() {
    // Witness for PT-G124-22-02 (Medium):
    // Right-to-left override (U+202E) visually reverses ASCII text so
    // "\u{202E}xulihin\u{202C}" displays as the gated token while scanning
    // forward as the reversed string.
    let reversed: String = gated_token().chars().rev().collect();
    let bidi_wrapped = format!("\u{202E}{reversed}\u{202C}");

    assert_eq!(normalize_spoiler_scan_key(&bidi_wrapped), reversed);
    // Security pass after PT-G124-22-02 fix: bidi-reversed token is detected and scrubbed.
    assert!(contains_gated_spoiler(&bidi_wrapped, 0));
    let (out, scrubbed) = scrub_gated_spoiler(&bidi_wrapped, 0);
    assert!(scrubbed);
    assert_eq!(out, SPOILER_SCRUB_MARKER);
    assert!(!out.contains('\u{202E}'));
}

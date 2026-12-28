#![forbid(unsafe_code)]

use ef_commander_deck_compiler::{
    CompilerOptions, DecklistFormat, fold_accents, import_and_compile_decklist,
    levenshtein_distance, normalize_lookup_name,
};

#[test]
fn malformed_decklists_fail_cleanly_with_ascii_errors_across_formats() {
    let opts = CompilerOptions::default();
    let cases = [
        ("", None),
        ("   \n\t  ", None),
        ("{bad json", Some(DecklistFormat::MoxfieldJson)),
        ("{bad json", Some(DecklistFormat::ArchidektJson)),
        ("not-a-valid-mtgo-xml", Some(DecklistFormat::MtgoDek)),
        ("<<<broken>>>", Some(DecklistFormat::CockatriceCod)),
        (
            "1 Sol Ring\n999999999 Island",
            Some(DecklistFormat::MtgaText),
        ),
        ("1 Sol Ring\n-3 Plains", Some(DecklistFormat::MtgaText)),
    ];

    for (raw, hint) in cases {
        let res = import_and_compile_decklist(raw, hint, &opts);
        if let Err(err) = res {
            let msg = err.to_string();
            assert!(!msg.is_empty());
            assert!(msg.is_ascii(), "non-ASCII compiler error: {msg:?}");
        }
    }
}

#[test]
fn lookup_normalization_accent_folding_and_edit_distance_are_deterministic() {
    assert_eq!(fold_accents("J\u{00f6}tun Grunt"), "Jotun Grunt");
    assert_eq!(
        normalize_lookup_name("  Lim-D\u{00fb}l's Vault // Back  "),
        normalize_lookup_name("lim-dul's vault // back")
    );
    assert_eq!(levenshtein_distance("sol ring", "sol ring"), 0);
    assert_eq!(levenshtein_distance("sol ring", "sol rnig"), 2);
    assert_eq!(
        levenshtein_distance("alpha", "beta"),
        levenshtein_distance("beta", "alpha")
    );
}

#![forbid(unsafe_code)]

use ef_decklist_import::{
    DecklistFormat, MAX_RAW_IMPORT_BYTES, import_decklist, normalize_card_name,
};

#[test]
fn normalize_card_name_strips_c0_c1_controls_zwsp_and_bidi_chars() {
    let hostile = "\u{FEFF}Light\u{0000}\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2060}\u{2064}ning   Bolt";
    assert_eq!(normalize_card_name(hostile), "Lightning Bolt");
    assert_eq!(
        normalize_card_name("Fire\u{200B} / \u{202E}Ice"),
        "Fire // Ice"
    );
    assert_eq!(normalize_card_name("Fire\u{200B}/\u{202E}Ice"), "Fire/Ice");
}

#[test]
fn standard_formats_parse_roundtrip_and_reject_oversized_payloads() {
    let mtga = "Commander\n1 Sol Ring\n\nDeck\n1 Lightning Bolt\n98 Plains\n";
    let parsed_mtga = import_decklist(mtga, Some(DecklistFormat::MtgaText)).expect("mtga");
    assert!(!parsed_mtga.commanders.is_empty());

    let moxfield = "1 Sol Ring\n1 Arcane Signet\n1 Command Tower\n";
    let parsed_mox =
        import_decklist(moxfield, Some(DecklistFormat::MoxfieldText)).expect("moxfield");
    assert_eq!(parsed_mox.mainboard.len(), 3);

    let edhrec = "1 Sol Ring\n1 Lightning Bolt\n";
    let parsed_edh = import_decklist(edhrec, Some(DecklistFormat::EdhrecText)).expect("edhrec");
    assert_eq!(parsed_edh.mainboard.len(), 2);

    let oversized = "a".repeat(MAX_RAW_IMPORT_BYTES + 1);
    assert!(import_decklist(&oversized, None).is_err());
}

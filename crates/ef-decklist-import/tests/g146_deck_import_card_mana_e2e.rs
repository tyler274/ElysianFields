#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-decklist-import`:
//! multi-format round-trips (Arena, Moxfield, MTGO `.dek`, EDHREC, CSV),
//! control/invisible/BiDi stripping in card normalization, and XML entity
//! hardening in both `escape_xml` and `unescape_xml`.

use ef_decklist_import::xml::{escape_xml, unescape_xml};
use ef_decklist_import::{DecklistFormat, export_decklist, import_decklist, normalize_card_name};

#[test]
fn internet_decklist_formats_roundtrip_core_cards() {
    let moxfield = "COMMANDER:\n1 Sol Ring\n\nDECK:\n1 Lightning Bolt\n2 Island\n";
    let imported =
        import_decklist(moxfield, Some(DecklistFormat::MoxfieldText)).expect("import moxfield");
    assert!(imported.total_cards() >= 3);

    for fmt in [
        DecklistFormat::MoxfieldText,
        DecklistFormat::MtgaText,
        DecklistFormat::MtgoDek,
        DecklistFormat::EdhrecText,
        DecklistFormat::ArchidektCsv,
    ] {
        let exported = export_decklist(&imported, fmt);
        assert!(exported.contains("Sol Ring"), "missing Sol Ring in {fmt:?}");
        assert!(
            exported.contains("Lightning Bolt"),
            "missing Lightning Bolt in {fmt:?}"
        );
        let reimported =
            import_decklist(&exported, Some(fmt)).expect("round-trip reimport succeeds");
        assert!(
            reimported.total_cards() >= 3,
            "round-trip lost cards for {fmt:?}: {}",
            reimported.total_cards()
        );
    }
}

#[test]
fn xml_escape_unescape_and_normalize_strip_controls_c1_and_bidi() {
    let dirty =
        "Sol\x00\x0b\x1b\x7f\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2066}\u{FEFF} Ring";
    assert_eq!(normalize_card_name(dirty), "Sol Ring");

    let escaped = escape_xml("A&B<C>\"D\"'E'\x00\x0b\x1b\x7f\u{0085}\u{200B}\u{202E}");
    assert_eq!(escaped, "A&amp;B&lt;C&gt;&quot;D&quot;&apos;E&apos;");

    let unescaped = unescape_xml("Sol&#x00;&#x0B;&#x85;&#x200B;&#x202E; &amp; Ring");
    assert_eq!(unescaped, "Sol & Ring");
}

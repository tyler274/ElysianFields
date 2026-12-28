#![forbid(unsafe_code)]

use ef_deck_share_diff_ux::{
    ColorPips, DeckCard, DeckExportTarget, DeckFormat, DeckSection, DeckSharePrivacyMode,
    DeckSnapshot, DeckTextExportFormat, DiffExportError, DiffKind, DiffRow, MAX_ENTRIES,
    MAX_EXPORT_LINES, ShareDiffError, SimpleDeckEntry, canonicalize_deck, diff_decks,
    format_bounded_deck_export, format_deck_delta_text, format_privacy_deck_text,
    project_deck_for_privacy,
};

#[test]
fn canonicalize_deck_fails_fast_on_excess_entries() {
    let cards: Vec<DeckCard> = (0..(MAX_ENTRIES + 50))
        .map(|i| DeckCard::new(DeckSection::Main, format!("Card {i}"), 1))
        .collect();
    let deck = DeckSnapshot::new("Oversized", DeckFormat::Casual).with_cards(cards);
    assert_eq!(
        canonicalize_deck(&deck),
        Err(ShareDiffError::TooManyEntries {
            actual: MAX_ENTRIES + 1,
            max: MAX_ENTRIES,
        })
    );
}

#[test]
fn format_bounded_deck_export_fails_fast_before_overallocating() {
    let entries: Vec<SimpleDeckEntry> = (0..(MAX_EXPORT_LINES * 4))
        .map(|i| SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: format!("Card {i}"),
            quantity: 1,
        })
        .collect();
    let err = format_bounded_deck_export(DeckExportTarget::Arena, &entries, 5)
        .expect_err("must enforce cap early");
    assert_eq!(
        err,
        DiffExportError::ExportLineCapExceeded { lines: 7, max: 5 }
    );
}

#[test]
fn format_bounded_deck_export_exact_header_plus_cards_count() {
    let entries = vec![
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Alpha".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Beta".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Gamma".to_owned(),
            quantity: 1,
        },
    ];
    let err = format_bounded_deck_export(DeckExportTarget::Arena, &entries, 3)
        .expect_err("header + 3 cards exceeds cap 3");
    assert_eq!(
        err,
        DiffExportError::ExportLineCapExceeded { lines: 4, max: 3 }
    );
}

#[test]
fn privacy_exports_strip_control_bidi_and_markup_chars() {
    let deck = DeckSnapshot::new("Sanitize Test", DeckFormat::Commander).with_cards([
        DeckCard::new(
            DeckSection::Commander,
            "Echo\x1b[31m <script>\u{202E}\"evil\"\\ Archon",
            1,
        ),
        DeckCard::new(DeckSection::Main, "Sol\r\nRing\u{202B}", 1),
    ]);
    let export = project_deck_for_privacy(&deck, DeckSharePrivacyMode::FullOpenDecklists)
        .expect("projection succeeds");

    for fmt in [
        DeckTextExportFormat::Arena,
        DeckTextExportFormat::Moxfield,
        DeckTextExportFormat::Archidekt,
    ] {
        let text = format_privacy_deck_text(&export, fmt);
        assert!(text.is_ascii());
        assert!(!text.contains('<'));
        assert!(!text.contains('>'));
        assert!(!text.contains('"'));
        assert!(!text.contains('\\'));
        assert!(!text.contains('\x1b'));
    }

    let empty = DeckSnapshot::new("Empty", DeckFormat::Commander);
    let report = diff_decks(&empty, &deck).expect("diff succeeds");
    let delta = format_deck_delta_text(
        &report,
        DeckTextExportFormat::Arena,
        DeckSharePrivacyMode::FullOpenDecklists,
    );
    assert!(delta.is_ascii());
    for line in delta
        .lines()
        .filter(|l| !l.starts_with("//") && !l.starts_with('#'))
    {
        assert!(!line.contains('<'));
        assert!(!line.contains('>'));
        assert!(!line.contains('"'));
        assert!(!line.contains('\\'));
        assert!(!line.contains('\x1b'));
    }
    assert!(delta.contains("Echo[31m scriptevil Archon"));
}

#[test]
fn reveal_commanders_only_blocks_forged_to_section_leak() {
    let base = DeckSnapshot::new("Base", DeckFormat::Commander);
    let mut report = diff_decks(&base, &base).expect("empty diff");
    report.rows.push(DiffRow {
        line_number: 1,
        kind: DiffKind::MovedSection,
        marker: '>',
        card_name: "SecretDeckCard".to_owned(),
        normalized_name: "secretdeckcard".to_owned(),
        section: DeckSection::Commander,
        from_section: Some(DeckSection::Commander),
        to_section: Some(DeckSection::Main),
        before_qty: 1,
        after_qty: 1,
        delta: 0,
        moved_qty: 1,
        mana_value: 2,
        pips: ColorPips::default(),
        is_land: false,
        display_line: "> 1 SecretDeckCard [Commander -> Main]".to_owned(),
    });

    let delta = format_deck_delta_text(
        &report,
        DeckTextExportFormat::Arena,
        DeckSharePrivacyMode::RevealCommandersOnly,
    );
    assert!(!delta.contains("SecretDeckCard"));
    assert!(delta.contains("Redacted non-commander delta rows: 1"));
}

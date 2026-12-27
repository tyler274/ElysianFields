#![forbid(unsafe_code)]
//! Integration tests for symmetric main/side/commander deck diff conservation
//! and sanitized, line-capped Arena/Moxfield/Archidekt exports.

use ef_deck_share_diff_ux::{
    DIFF_EXPORT_KANI_HARNESS_COUNT, DeckExportTarget, DeckSection, DiffExportError,
    MAX_EXPORT_LINES, SimpleDeckEntry, compute_symmetric_deck_diff, format_bounded_deck_export,
    sanitize_export_card_name,
};

#[test]
fn symmetric_diff_conserves_quantities_across_commander_main_and_sideboard() {
    assert_eq!(DIFF_EXPORT_KANI_HARNESS_COUNT, 2);

    let before = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Sol Commander".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Forest".to_owned(),
            quantity: 10,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Sol Ring".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Sideboard,
            card_name: "Veil of Summer".to_owned(),
            quantity: 2,
        },
    ];
    let after = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Sol Commander".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Forest".to_owned(),
            quantity: 12,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Arcane Signet".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Sideboard,
            card_name: "Veil of Summer".to_owned(),
            quantity: 1,
        },
    ];

    let fwd = compute_symmetric_deck_diff(&before, &after).expect("forward diff");
    let rev = compute_symmetric_deck_diff(&after, &before).expect("reverse diff");
    assert!(fwd.conserved);
    assert!(rev.conserved);
    assert_eq!(fwd.before_total, 14);
    assert_eq!(fwd.after_total, 15);
    assert_eq!(fwd.added_total, 3);
    assert_eq!(fwd.removed_total, 2);
    assert_eq!(rev.added_total, fwd.removed_total);
    assert_eq!(rev.removed_total, fwd.added_total);
    assert_eq!(fwd.commander_delta, 0);
    assert_eq!(fwd.main_delta, 2);
    assert_eq!(fwd.sideboard_delta, -1);
    assert_eq!(fwd.digest_hex.len(), 16);
}

#[test]
fn exports_sanitize_controls_markup_and_enforce_line_cap() {
    assert_eq!(
        sanitize_export_card_name("  <script>Bad\n\"Name\\Card</script>  "),
        "scriptBadNameCard/script"
    );

    let entries = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Star\tCaptain\n<VIP>".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Island".to_owned(),
            quantity: 4,
        },
        SimpleDeckEntry {
            section: DeckSection::Sideboard,
            card_name: "Negate".to_owned(),
            quantity: 2,
        },
    ];

    let arena = format_bounded_deck_export(DeckExportTarget::Arena, &entries, MAX_EXPORT_LINES)
        .expect("arena export");
    assert!(arena.contains("Commander\n1 StarCaptainVIP"));
    assert!(arena.contains("Deck\n4 Island"));
    assert!(arena.contains("Sideboard\n2 Negate"));
    assert!(!arena.contains('<') && !arena.contains('>'));

    let mox = format_bounded_deck_export(DeckExportTarget::Moxfield, &entries, MAX_EXPORT_LINES)
        .expect("moxfield export");
    assert!(mox.contains("COMMANDER:") && mox.contains("MAIN:") && mox.contains("SIDEBOARD:"));

    let arch = format_bounded_deck_export(DeckExportTarget::Archidekt, &entries, MAX_EXPORT_LINES)
        .expect("archidekt export");
    assert!(
        arch.contains("[Commander]")
            && arch.contains("[Mainboard]")
            && arch.contains("[Sideboard]")
    );

    assert_eq!(
        format_bounded_deck_export(DeckExportTarget::Arena, &entries, 3),
        Err(DiffExportError::ExportLineCapExceeded { lines: 4, max: 3 })
    );
}

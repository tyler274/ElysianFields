use ef_decklist_import::{
    CommanderPairingVerdict, CommanderSlotKind, DecklistFormat, ImportError, UniversalDeckFormat,
    detect_universal_format, export_universal_decklist, import_decklist, import_universal_decklist,
};

#[test]
fn universal_standard_eight_detect_import_and_roundtrip() {
    let fixtures: &[(UniversalDeckFormat, &str)] = &[
        (
            UniversalDeckFormat::MoxfieldText,
            "\
Name: Moxfield Fixture
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190 *E*

DECK:
1 Sol Ring (C21) 263 *F* #Ramp
1 Command Tower (C21) 284

SIDEBOARD:
1 Swan Song (THS) 65
",
        ),
        (
            UniversalDeckFormat::ArchidektText,
            "\
1x Atraxa, Praetors' Voice (2XM) 190 [Commander{top}] #Superfriends ^Have,#37d67a^
1x Sol Ring (C21) 263 [Ramp] *F*
1x Command Tower (C21) 284 [Land]
1x Swan Song (THS) 65 [Sideboard]
",
        ),
        (
            UniversalDeckFormat::EdhrecText,
            "\
Commander
1x Atraxa, Praetors' Voice

Artifacts (1)
1x Sol Ring

Lands (1)
1x Command Tower
",
        ),
        (
            UniversalDeckFormat::MtggoldfishText,
            "\
// Name: Goldfish Fixture
Commander
1 Atraxa, Praetors' Voice <190> [2XM] (E)

Deck
1 Sol Ring <263> [C21] (F)
1 Command Tower <284> [C21]

Sideboard
1 Swan Song <65> [THS]
",
        ),
        (
            UniversalDeckFormat::ScryfallJson,
            r#"{
                "name": "Scryfall Fixture",
                "entries": {
                    "commanders": [{ "count": 1, "finish": "etched", "card_digest": { "name": "Atraxa, Praetors' Voice", "set": "2xm", "collector_number": "190" } }],
                    "mainboard": [
                        { "count": 1, "finish": "foil", "card_digest": { "name": "Sol Ring", "set": "c21", "collector_number": "263" } },
                        { "count": 1, "card_digest": { "name": "Command Tower", "set": "c21", "collector_number": "284" } }
                    ],
                    "sideboard": [{ "count": 1, "card_digest": { "name": "Swan Song", "set": "ths", "collector_number": "65" } }]
                }
            }"#,
        ),
        (
            UniversalDeckFormat::MtgaText,
            "\
About
Name Arena Fixture

Commander
1 Atraxa, Praetors' Voice (MUL) 33

Companion
1 Lurrus of the Dream-Den (IKO) 226

Deck
1 Sol Ring (C21) 263
1 Command Tower (ELD) 333

Sideboard
1 Negate (MOM) 68
",
        ),
        (
            UniversalDeckFormat::MtgoDek,
            r#"<?xml version="1.0" encoding="UTF-8"?>
<Deck Name="MTGO Fixture">
  <Cards CatID="1" Quantity="1" Sideboard="false" Commander="true" Name="Atraxa, Praetors&apos; Voice"/>
  <Cards CatID="2" Quantity="1" Sideboard="false" Name="Sol Ring"/>
  <Cards CatID="3" Quantity="1" Sideboard="false" Name="Command Tower"/>
  <Cards CatID="4" Quantity="1" Sideboard="true" Name="Swan Song"/>
</Deck>"#,
        ),
        (
            UniversalDeckFormat::TappedOutText,
            "\
// NAME: TappedOut Fixture
// Commander
1x Atraxa, Praetors' Voice [2XM] *CMDR* *f-etch*
// Mainboard
1x Sol Ring [C21] *f-pre* *a* #Ramp
1x Command Tower [C21] *s*
SB: 1 Swan Song [THS]
",
        ),
    ];

    for &(expected_fmt, raw) in fixtures {
        let det = detect_universal_format(raw);
        assert_eq!(
            det.format, expected_fmt,
            "expected {expected_fmt}, got {} ({:?})",
            det.format, det.reasons
        );
        assert!(det.confidence >= 80, "low confidence for {expected_fmt}");

        let imported = import_universal_decklist(raw, None)
            .unwrap_or_else(|e| panic!("import failed for {expected_fmt}: {e}"));
        assert_eq!(imported.format, expected_fmt);
        assert!(
            imported.deck.warnings.is_empty(),
            "unexpected warnings for {expected_fmt}: {:?}",
            imported.deck.warnings
        );

        let exported = export_universal_decklist(&imported.deck, expected_fmt);
        assert!(exported.is_ascii(), "non-ASCII export for {expected_fmt}");
        let reparsed = import_universal_decklist(&exported, Some(expected_fmt))
            .unwrap_or_else(|e| panic!("roundtrip failed for {expected_fmt}: {e}\n{exported}"));
        assert_eq!(
            reparsed.deck.total_cards(),
            imported.deck.total_cards(),
            "roundtrip card count mismatch for {expected_fmt}"
        );
        assert_eq!(
            reparsed.deck.commanders.len(),
            imported.deck.commanders.len(),
            "roundtrip commander count mismatch for {expected_fmt}"
        );
    }
}

#[test]
fn mtggoldfish_comment_headers_and_collector_markers() {
    let raw = "\
// Name: Esper Midrange
// Commander
1 Tymna the Weaver <48> [C16] (F)
1 Malcolm, Keen-Eyed Navigator <79> [CMR] (E)
// Main Deck
1 Sol Ring <263> [C21]
1 Arcane Signet <234> [C21]
// Sideboard
1 Flusterstorm <55> [MH1]
";
    let det = detect_universal_format(raw);
    assert_eq!(det.format, UniversalDeckFormat::MtggoldfishText);

    let res = import_universal_decklist(raw, None).expect("mtggoldfish parses");
    assert_eq!(res.deck.deck_name.as_deref(), Some("Esper Midrange"));
    assert_eq!(res.deck.commanders.len(), 2);
    assert!(res.deck.commanders[0].foil);
    assert_eq!(res.deck.commanders[0].set_code.as_deref(), Some("C16"));
    assert_eq!(
        res.deck.commanders[0].collector_number.as_deref(),
        Some("48")
    );
    assert!(res.deck.commanders[1].etched);
    assert_eq!(res.deck.mainboard.len(), 2);
    assert_eq!(res.deck.sideboard.len(), 1);
}

#[test]
fn mtggoldfish_plain_commander_without_deck_header() {
    let raw = "\
Commander
1 Atraxa, Praetors' Voice

1 Sol Ring
1 Command Tower

Sideboard
1 Swan Song
";
    let det = detect_universal_format(raw);
    assert_eq!(det.format, UniversalDeckFormat::MtggoldfishText);
    let res = import_universal_decklist(raw, None).expect("parses");
    assert_eq!(res.deck.commanders.len(), 1);
    assert_eq!(res.deck.mainboard.len(), 2);
    assert_eq!(res.deck.sideboard.len(), 1);
    assert_eq!(res.deck.total_cards(), 4);
}

#[test]
fn tappedout_strips_extended_foil_alter_signed_and_category_tags() {
    let raw = "\
// Commander
1x Kenrith, the Returned King [ELD] *CMDR* *f-etch* #Political
// Mainboard
1x Sol Ring [C21] *f-pre* *a* *s* *p* #Ramp
1x Arcane Signet [C21] *F* #Artifact
SB: 1 Silence [M14]
";
    let res = import_universal_decklist(raw, None).expect("tappedout parses");
    assert_eq!(res.format, UniversalDeckFormat::TappedOutText);
    assert_eq!(
        res.deck.commanders[0].raw_name,
        "Kenrith, the Returned King"
    );
    assert!(res.deck.commanders[0].etched);
    assert_eq!(res.deck.commanders[0].categories, vec!["Political"]);
    assert_eq!(res.deck.mainboard[0].raw_name, "Sol Ring");
    assert!(res.deck.mainboard[0].foil);
    assert_eq!(res.deck.mainboard[0].categories, vec!["Ramp"]);
    assert_eq!(res.deck.sideboard.len(), 1);
}

#[test]
fn structured_warnings_preserve_exact_line_numbers_across_text_and_xml() {
    let goldfish = "\
Commander
1 Sol Ring
0 Zero Card
-2 Negative Card
4
99999999999999999999999999 Overflow Card
??? garbage line
";
    let res = import_universal_decklist(goldfish, Some(UniversalDeckFormat::MtggoldfishText))
        .expect("valid cards still import");
    assert_eq!(res.deck.commanders.len(), 1);
    assert_eq!(res.deck.warnings.len(), 5);
    assert_eq!(res.deck.warnings[0].line_number, Some(3));
    assert!(res.deck.warnings[0].message.contains("zero quantity"));
    assert_eq!(res.deck.warnings[1].line_number, Some(4));
    assert!(res.deck.warnings[1].message.contains("negative quantity"));
    assert_eq!(res.deck.warnings[2].line_number, Some(5));
    assert!(res.deck.warnings[2].message.contains("missing card name"));
    assert_eq!(res.deck.warnings[3].line_number, Some(6));
    assert!(res.deck.warnings[3].message.contains("overflows u32"));
    assert_eq!(res.deck.warnings[4].line_number, Some(7));

    let dek = "<?xml version=\"1.0\"?>\n<!-- multi-line\ncomment -->\n<Deck>\n  <Cards Quantity=\"1\" Sideboard=\"false\" Name=\"Sol Ring\"/>\n  <Cards Quantity=\"0\" Sideboard=\"false\" Name=\"Bad Qty\"/>\n  <Cards Quantity=\"1\" Sideboard=\"false\"/>\n</Deck>\n";
    let dek_res = import_decklist(dek, Some(DecklistFormat::MtgoDek)).expect("dek imports valid");
    assert_eq!(dek_res.mainboard.len(), 1);
    assert_eq!(dek_res.warnings.len(), 2);
    assert_eq!(dek_res.warnings[0].line_number, Some(6));
    assert_eq!(dek_res.warnings[1].line_number, Some(7));
}

#[test]
fn slot_detection_partner_partner_with_background_doctors_companion_and_companion() {
    // 1. Generic Partner + Companion
    let partner_raw = "\
Partner
1 Tymna the Weaver
1 Thrasios, Triton Hero

Companion
1 Lurrus of the Dream-Den

Deck
1 Sol Ring
";
    let partner_res = import_universal_decklist(partner_raw, None).expect("partner parses");
    assert_eq!(
        partner_res.slots.pairing_verdict,
        CommanderPairingVerdict::ValidPartnerPair
    );
    assert!(partner_res.slots.is_valid_pairing());
    assert!(partner_res.slots.has_companion());
    assert_eq!(partner_res.slots.companions.len(), 1);

    // 2. Partner with (valid matching names via oracle lookup)
    let pw_raw = "\
COMMANDER:
1 Pir, Imaginative Rascal
1 Toothy, Imaginary Friend

DECK:
1 Sol Ring
";
    let pw_deck = import_decklist(pw_raw, None).expect("pw parses");
    let pw_slots = pw_deck.detect_slots_with_oracle(|name| match name {
        "Pir, Imaginative Rascal" => {
            Some("Partner with Toothy, Imaginary Friend (When this creature enters...)")
        }
        "Toothy, Imaginary Friend" => Some("Partner with Pir, Imaginative Rascal"),
        _ => None,
    });
    assert_eq!(
        pw_slots.pairing_verdict,
        CommanderPairingVerdict::ValidPartnerWithPair
    );
    assert!(matches!(
        &pw_slots.commanders[0].slot_kind,
        CommanderSlotKind::PartnerWith { partner_name: Some(n) } if n == "Toothy, Imaginary Friend"
    ));

    // 3. Partner with mismatch emits warning + IncompatiblePair
    let mismatch_slots = pw_deck.detect_slots_with_oracle(|name| match name {
        "Pir, Imaginative Rascal" => Some("Partner with Someone Else"),
        "Toothy, Imaginary Friend" => Some("Partner with Pir, Imaginative Rascal"),
        _ => None,
    });
    assert!(matches!(
        mismatch_slots.pairing_verdict,
        CommanderPairingVerdict::IncompatiblePair { .. }
    ));
    assert!(!mismatch_slots.warnings.is_empty());

    // 4. Choose a Background + Background via tags
    let bg_raw = "\
1x Wilson, Refined Grizzly [Commander{top}] #Choose_a_Background
1x Raised by Giants [Commander{top}] #Background
1x Sol Ring [Ramp]
";
    let bg_res = import_universal_decklist(bg_raw, None).expect("bg parses");
    assert_eq!(
        bg_res.slots.pairing_verdict,
        CommanderPairingVerdict::ValidBackgroundPair
    );

    // 5. Doctor's Companion + Time Lord Doctor via oracle text
    let doc_raw = "\
COMMANDER:
1 The Tenth Doctor
1 Rose Tyler

DECK:
1 Sol Ring
";
    let doc_deck = import_decklist(doc_raw, None).expect("doc parses");
    let doc_slots = doc_deck.detect_slots_with_oracle(|name| match name {
        "The Tenth Doctor" => Some("Legendary Creature - Time Lord Doctor"),
        "Rose Tyler" => Some("Doctor's companion"),
        _ => None,
    });
    assert_eq!(
        doc_slots.pairing_verdict,
        CommanderPairingVerdict::ValidDoctorsCompanionPair
    );
}

#[test]
fn malformed_and_hostile_inputs_never_panic() {
    assert_eq!(
        import_universal_decklist("", None),
        Err(ImportError::EmptyInput)
    );
    let broken_xml = "<Deck><Cards Quantity=\"bad\" Name=\"unclosed<!--";
    assert!(import_universal_decklist(broken_xml, Some(UniversalDeckFormat::MtgoDek)).is_err());
    let broken_json = "{\"entries\": {\"mainboard\": [123, null, {}]}}";
    assert!(
        import_universal_decklist(broken_json, Some(UniversalDeckFormat::ScryfallJson)).is_err()
    );
    let hostile_text = "\u{feff}<<<>>> [[[]]] ^^^,,,\n1 Sol Ring\n";
    let ok = import_universal_decklist(hostile_text, None).expect("valid card still imported");
    assert_eq!(ok.deck.total_cards(), 1);
    assert_eq!(ok.deck.warnings.len(), 1);
}

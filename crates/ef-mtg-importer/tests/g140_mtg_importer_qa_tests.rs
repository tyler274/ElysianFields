#![forbid(unsafe_code)]

use ef_mtg_importer::{
    DecklistImportBoundsError, ImportFormat, ImporterError, MAX_COMMANDERS, MAX_IMPORT_BYTES,
    MAX_IMPORT_LINES, extract_commanders, is_allowed_import_byte, normalize_card_key,
    parse_auto_detect, parse_set_import, prepare_universal_decklist_import, sanitize_import_line,
    synthesize_set_rules, validate_commander_count_pure, validate_import_envelope_pure,
    validate_raw_import_bounds,
};

#[test]
fn universal_import_bounds_sanitization_and_commander_limits() {
    assert_eq!(MAX_IMPORT_BYTES, 262_144);
    assert_eq!(MAX_IMPORT_LINES, 2_048);
    assert_eq!(MAX_COMMANDERS, 2);

    assert!(validate_import_envelope_pure(MAX_IMPORT_BYTES, MAX_IMPORT_LINES).is_ok());
    assert_eq!(
        validate_import_envelope_pure(MAX_IMPORT_BYTES + 1, 1),
        Err(DecklistImportBoundsError::PayloadTooLarge {
            byte_len: MAX_IMPORT_BYTES + 1,
        })
    );
    assert_eq!(
        validate_import_envelope_pure(1, MAX_IMPORT_LINES + 1),
        Err(DecklistImportBoundsError::TooManyLines {
            line_count: MAX_IMPORT_LINES + 1,
        })
    );

    assert!(validate_commander_count_pure(0).is_ok());
    assert!(validate_commander_count_pure(2).is_ok());
    assert_eq!(
        validate_commander_count_pure(3),
        Err(DecklistImportBoundsError::TooManyCommanders { count: 3 })
    );

    for b in 0..=u8::MAX {
        let allowed = is_allowed_import_byte(b);
        if b < 0x20 {
            assert_eq!(allowed, matches!(b, b'\t' | b'\n' | b'\r'));
        } else if b == 0x7F || b >= 0x80 {
            assert!(!allowed);
        } else {
            assert!(allowed);
        }
    }

    assert_eq!(
        sanitize_import_line("  1 Sol\x00Ring <script>alert(1)</script>  "),
        "1 SolRing"
    );
    assert_eq!(
        sanitize_import_line("1 <SCRIPT type=\"text/javascript\">alert(1)</SCRIPT > Sol Ring"),
        "1 Sol Ring"
    );
    assert_eq!(
        sanitize_import_line("1 Sol <style>body{color:red}</STYLE> Ring"),
        "1 Sol Ring"
    );
    assert_eq!(
        sanitize_import_line("1 Sol<script>bad</script>Ring"),
        "1 Sol Ring"
    );
    assert_eq!(
        sanitize_import_line("1 Sol <script src=x/> Ring"),
        "1 Sol Ring"
    );
    assert_eq!(sanitize_import_line("1 Sol <script>unclosed"), "1 Sol");
    assert_eq!(
        sanitize_import_line("1 <scripting>keep</scripting> Sol Ring"),
        "1 keep Sol Ring"
    );
    assert_eq!(
        normalize_card_key("Urza's   Saga // <img src=x> Power_Plant-Alpha"),
        "urzas saga power plant alpha"
    );

    let oversize_bytes = "a".repeat(MAX_IMPORT_BYTES + 1);
    assert_eq!(
        validate_raw_import_bounds(&oversize_bytes),
        Err(DecklistImportBoundsError::PayloadTooLarge {
            byte_len: MAX_IMPORT_BYTES + 1,
        })
    );
    let oversize_lines = "x\n".repeat(MAX_IMPORT_LINES + 1);
    assert!(matches!(
        validate_raw_import_bounds(&oversize_lines),
        Err(DecklistImportBoundsError::TooManyLines { .. })
    ));

    let exact_lines_with_nl = "1 Sol Ring\n".repeat(MAX_IMPORT_LINES);
    assert_eq!(
        validate_raw_import_bounds(&exact_lines_with_nl),
        Ok(MAX_IMPORT_LINES)
    );
    let exact_lines_no_trailing_nl = vec!["1 Sol Ring"; MAX_IMPORT_LINES].join("\n");
    assert_eq!(
        validate_raw_import_bounds(&exact_lines_no_trailing_nl),
        Ok(MAX_IMPORT_LINES)
    );
    let one_over_no_trailing_nl = format!("{exact_lines_with_nl}1 Command Tower");
    assert_eq!(
        validate_raw_import_bounds(&one_over_no_trailing_nl),
        Err(DecklistImportBoundsError::TooManyLines {
            line_count: MAX_IMPORT_LINES + 1,
        })
    );
    let one_over_with_nl = "1 Sol Ring\n".repeat(MAX_IMPORT_LINES + 1);
    assert_eq!(
        validate_raw_import_bounds(&one_over_with_nl),
        Err(DecklistImportBoundsError::TooManyLines {
            line_count: MAX_IMPORT_LINES + 1,
        })
    );

    assert_eq!(
        extract_commanders(&["Tymna the Weaver", "  ", "<b/>", "Thrasios, Triton Hero"]),
        Ok(vec![
            "tymna the weaver".to_owned(),
            "thrasios triton hero".to_owned(),
        ])
    );
    assert_eq!(
        extract_commanders(&["Sol Ring", "sol-ring"]),
        Err(DecklistImportBoundsError::DuplicateCommander {
            key: "sol ring".to_owned(),
        })
    );
    assert_eq!(
        extract_commanders(&["A", "B", "C"]),
        Err(DecklistImportBoundsError::TooManyCommanders { count: 3 })
    );

    let env_a =
        prepare_universal_decklist_import("1 Urza's Saga\n\n1 Sol\x07 Ring\n", &["Tymna", "Kraum"])
            .expect("valid envelope a");
    let env_b =
        prepare_universal_decklist_import("1 Urza's Saga\n\n1 Sol\x07 Ring\n", &["Tymna", "Kraum"])
            .expect("valid envelope b");
    assert_eq!(env_a, env_b);
    assert_eq!(env_a.digest_u64, env_b.digest_u64);
    assert_eq!(env_a.commander_keys, vec!["tymna", "kraum"]);
    assert_eq!(env_a.sanitized_lines.len(), 2);

    let env_c = prepare_universal_decklist_import("1 Urza's Saga\n1 Sol Ring\n", &["Tymna"])
        .expect("valid envelope c");
    assert_ne!(env_a.digest_u64, env_c.digest_u64);
}

#[test]
fn multi_format_parsing_and_auto_detect_dispatch() {
    let scryfall = r#"{
        "object": "list",
        "data": [{
            "name": "Lightning Bolt",
            "set": "lea",
            "collector_number": "161",
            "layout": "normal",
            "mana_cost": "{R}",
            "type_line": "Instant",
            "oracle_text": "Lightning Bolt deals 3 damage to any target.",
            "color_identity": ["R"],
            "keywords": []
        }]
    }"#;
    let explicit = parse_set_import(ImportFormat::ScryfallList, scryfall).expect("explicit");
    let auto = parse_auto_detect(scryfall).expect("auto");
    assert_eq!(explicit, auto);
    assert_eq!(explicit.source_format, ImportFormat::ScryfallList);
    assert_eq!(explicit.cards.len(), 1);
    assert_eq!(explicit.cards[0].primary_mana_cost(), Some("{R}"));
    assert_eq!(explicit.cards[0].primary_type_line(), "Instant");

    let mtgjson_set = r#"{
        "data": {
            "code": "TST",
            "name": "Test Set",
            "cards": [{
                "name": "Counterspell",
                "number": "1",
                "layout": "normal",
                "manaCost": "{U}{U}",
                "type": "Instant",
                "text": "Counter target spell.",
                "colorIdentity": ["U"],
                "keywords": []
            }]
        }
    }"#;
    let set_parsed = parse_auto_detect(mtgjson_set).expect("mtgjson set");
    assert_eq!(set_parsed.source_format, ImportFormat::MtgJsonSet);
    assert_eq!(set_parsed.cards.len(), 1);

    let report_a = synthesize_set_rules(&set_parsed, None);
    let report_b = synthesize_set_rules(&set_parsed, None);
    assert_eq!(report_a.import_hash, report_b.import_hash);
    assert_eq!(report_a.total_cards, 1);
}

#[test]
fn deterministic_error_handling_for_malformed_and_empty_inputs() {
    assert!(matches!(
        parse_auto_detect("{not-json"),
        Err(ImporterError::InvalidJson(_))
    ));
    assert!(matches!(
        parse_auto_detect(r#"{"data":{}}"#),
        Err(ImporterError::EmptyImport)
    ));
    assert!(matches!(
        parse_auto_detect("[]"),
        Err(ImporterError::EmptyImport)
    ));
    assert!(matches!(
        parse_auto_detect(r#"{"foo":"bar"}"#),
        Err(ImporterError::UnrecognizedFormat { .. })
    ));
    assert!(matches!(
        parse_auto_detect("[42]"),
        Err(ImporterError::UnrecognizedFormat { .. })
    ));
    // Empty card arrays fail closed with EmptyImport consistently across explicit and auto-detect
    // paths while preserving MissingField precedence for blank code/name.
    assert!(matches!(
        parse_set_import(
            ImportFormat::MtgJsonSet,
            r#"{"data":{"code":"TST","cards":[]}}"#,
        ),
        Err(ImporterError::EmptyImport)
    ));
    assert!(matches!(
        parse_auto_detect(r#"{"data":{"code":"TST","cards":[]}}"#),
        Err(ImporterError::EmptyImport)
    ));
    assert!(matches!(
        parse_set_import(
            ImportFormat::MtgJsonSet,
            r#"{"data":{"code":"  ","cards":[]}}"#,
        ),
        Err(ImporterError::MissingField { field: "code", .. })
    ));
    assert!(matches!(
        parse_set_import(
            ImportFormat::MtgJsonSet,
            r#"{"data":{"code":"TST","cards":[{"name":"   "}]}}"#,
        ),
        Err(ImporterError::MissingField { field: "name", .. })
    ));
    assert!(matches!(
        parse_set_import(ImportFormat::ScryfallList, r#"{"object":"list","data":[]}"#),
        Err(ImporterError::EmptyImport)
    ));
    assert!(matches!(
        parse_auto_detect(r#"{"object":"list","data":[]}"#),
        Err(ImporterError::EmptyImport)
    ));
    assert!(matches!(
        parse_set_import(
            ImportFormat::CustomHsrSet,
            r#"{"set_code":"TST","cards":[]}"#,
        ),
        Err(ImporterError::EmptyImport)
    ));
}

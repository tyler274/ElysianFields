use ef_mtg_importer::{
    DecklistImportBoundsError, MAX_COMMANDERS, MAX_IMPORT_BYTES, MAX_IMPORT_LINES,
    extract_commanders, normalize_card_key, prepare_universal_decklist_import,
    sanitize_import_line, validate_raw_import_bounds,
};

#[test]
fn raw_import_bounds_fail_closed_before_parsing() {
    let too_big = "a".repeat(MAX_IMPORT_BYTES + 1);
    assert_eq!(
        validate_raw_import_bounds(&too_big),
        Err(DecklistImportBoundsError::PayloadTooLarge {
            byte_len: MAX_IMPORT_BYTES + 1
        })
    );

    let too_many_lines = "1 Plains\n".repeat(MAX_IMPORT_LINES + 1);
    assert!(matches!(
        validate_raw_import_bounds(&too_many_lines),
        Err(DecklistImportBoundsError::TooManyLines { .. })
    ));

    let valid = "1 Sol Ring\n1 Command Tower\n";
    assert_eq!(validate_raw_import_bounds(valid), Ok(2));
}

#[test]
fn sanitize_strips_control_chars_and_markup_injection() {
    let dirty = "\x00\x07  <script>alert(1)</script>1\tSol   Ring\x1b[31m  <b>foil</b> ";
    let clean = sanitize_import_line(dirty);
    assert!(!clean.contains('<'));
    assert!(!clean.contains('>'));
    assert!(!clean.contains('\x00'));
    assert!(!clean.contains('\x07'));
    assert!(!clean.contains('\x1b'));
    assert_eq!(clean, "1 Sol Ring[31m foil");

    assert_eq!(normalize_card_key("  Urza's   SAGA!! "), "urzas saga");
    assert_eq!(normalize_card_key("Sword_of-Fire/Ice"), "sword of fire ice");
}

#[test]
fn commander_extraction_enforces_bounds_and_rejects_duplicates() {
    assert_eq!(extract_commanders(&[]), Ok(Vec::new()));
    assert_eq!(extract_commanders(&["  ", "<br>"]), Ok(Vec::new()));
    assert_eq!(
        extract_commanders(&["Tymna the Weaver", "Kraum, Ludevic's Opus"]),
        Ok(vec![
            "tymna the weaver".to_owned(),
            "kraum ludevics opus".to_owned()
        ])
    );
    assert_eq!(
        extract_commanders(&["Sol Ring", "  sol   ring "]),
        Err(DecklistImportBoundsError::DuplicateCommander {
            key: "sol ring".to_owned()
        })
    );
    assert_eq!(
        extract_commanders(&["Cmd A", "Cmd B", "Cmd C"]),
        Err(DecklistImportBoundsError::TooManyCommanders {
            count: MAX_COMMANDERS + 1
        })
    );
}

#[test]
fn prepare_universal_decklist_import_is_deterministic_and_clean() {
    let raw = "1 Sol Ring\n\x00<script>x</script>1 Urza's Saga\n\n";
    let r1 = prepare_universal_decklist_import(raw, &["Kafka, Whispering Hand"])
        .expect("valid decklist");
    let r2 = prepare_universal_decklist_import(raw, &["kafka, whispering hand"])
        .expect("same normalized decklist");
    assert_eq!(r1.digest_u64, r2.digest_u64);
    assert_eq!(r1.sanitized_lines.len(), 2);
    assert_eq!(r1.commander_keys, vec!["kafka whispering hand"]);
}

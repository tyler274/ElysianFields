#![forbid(unsafe_code)]
//! Wave G141.66 QA suite for `ef-mtg-importer`.
//!
//! Covers:
//! - Envelope byte/line caps, commander count cap, and duplicate commander rejection
//! - Script/style/HTML markup and control-character sanitization
//! - Normalized card-key determinism and `sha256_hex` / LFS pointer integrity
//! - Deterministic `prepare_universal_decklist_import` digests

use ef_mtg_importer::{
    DecklistImportBoundsError, MAX_COMMANDERS, MAX_IMPORT_BYTES, MAX_IMPORT_LINES,
    extract_commanders, format_lfs_pointer, is_allowed_import_byte, normalize_card_key,
    prepare_universal_decklist_import, sanitize_import_line, sha256_hex,
    validate_commander_count_pure, validate_import_envelope_pure, validate_raw_import_bounds,
};

#[test]
fn universal_import_bounds_markup_sanitization_and_commanders_hold() {
    assert_eq!(
        validate_import_envelope_pure(MAX_IMPORT_BYTES + 1, 1),
        Err(DecklistImportBoundsError::PayloadTooLarge {
            byte_len: MAX_IMPORT_BYTES + 1
        })
    );
    assert_eq!(
        validate_import_envelope_pure(10, MAX_IMPORT_LINES + 1),
        Err(DecklistImportBoundsError::TooManyLines {
            line_count: MAX_IMPORT_LINES + 1
        })
    );
    assert_eq!(
        validate_commander_count_pure(MAX_COMMANDERS + 1),
        Err(DecklistImportBoundsError::TooManyCommanders {
            count: MAX_COMMANDERS + 1
        })
    );
    assert!(!is_allowed_import_byte(0x00));
    assert!(!is_allowed_import_byte(0x7F));
    assert!(is_allowed_import_byte(b'\n'));
    assert!(is_allowed_import_byte(b'A'));

    let huge_bytes = "a".repeat(MAX_IMPORT_BYTES + 1);
    assert!(matches!(
        validate_raw_import_bounds(&huge_bytes),
        Err(DecklistImportBoundsError::PayloadTooLarge { .. })
    ));
    let huge_lines = "1 Plains\n".repeat(MAX_IMPORT_LINES + 1);
    assert!(matches!(
        validate_raw_import_bounds(&huge_lines),
        Err(DecklistImportBoundsError::TooManyLines { .. })
    ));

    // Script/style blocks (including unclosed) and control chars are stripped.
    assert_eq!(
        sanitize_import_line("1 Sol <script>alert(1)</script>Ring\x00"),
        "1 Sol Ring"
    );
    assert_eq!(
        sanitize_import_line("1 Plains<STYLE>body{display:none}"),
        "1 Plains"
    );
    assert_eq!(normalize_card_key("Urza's Saga"), "urzas saga");
    assert_eq!(normalize_card_key("Fire // Ice"), "fire ice");

    // Duplicate and >2 commanders fail closed.
    assert_eq!(
        extract_commanders(&["Tymna the Weaver", "tymna the weaver"]),
        Err(DecklistImportBoundsError::DuplicateCommander {
            key: "tymna the weaver".to_owned()
        })
    );
    assert_eq!(
        extract_commanders(&["A", "B", "C"]),
        Err(DecklistImportBoundsError::TooManyCommanders { count: 3 })
    );

    let raw = "1 Sol Ring\n1 <script>evil()</script>Arcane Signet\n";
    let env_a =
        prepare_universal_decklist_import(raw, &["Tymna the Weaver", "Kraum, Ludevic's Opus"])
            .expect("env a");
    let env_b =
        prepare_universal_decklist_import(raw, &["Tymna the Weaver", "Kraum, Ludevic's Opus"])
            .expect("env b");
    assert_eq!(env_a, env_b);
    assert_eq!(env_a.commander_keys.len(), 2);
    assert!(!env_a.sanitized_lines.iter().any(|l| l.contains("evil")));
}

#[test]
fn digest_sha_hex_and_lfs_pointer_match_nist_vector() {
    // Official NIST SHA-256 vector for "abc".
    let digest = sha256_hex(b"abc");
    assert_eq!(
        digest,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let ptr = format_lfs_pointer(&digest, 3);
    assert!(ptr.contains("version https://git-lfs.github.com/spec/v1"));
    assert!(ptr.contains(&format!("oid sha256:{digest}")));
    assert!(ptr.contains("size 3"));
}

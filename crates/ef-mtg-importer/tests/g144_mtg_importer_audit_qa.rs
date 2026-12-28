//! G144.44 QA audit suite for `ef-mtg-importer`:
//! - Raw import byte/line caps fail closed before allocation
//! - Control-char and script/style markup sanitization strips adversarial payloads
//! - Commander/Partner extraction caps at 2 and rejects duplicate normalized keys
//! - SHA-256 hex digest and Git-LFS pointer determinism

#![forbid(unsafe_code)]

use ef_mtg_importer::{
    DecklistImportBoundsError, MAX_IMPORT_BYTES, MAX_IMPORT_LINES, extract_commanders,
    format_lfs_pointer, normalize_card_key, prepare_universal_decklist_import,
    sanitize_import_line, sha256_hex, validate_raw_import_bounds,
};

#[test]
fn import_bounds_sanitization_and_commander_caps_fail_closed() {
    let too_big = "a".repeat(MAX_IMPORT_BYTES + 1);
    assert!(matches!(
        validate_raw_import_bounds(&too_big),
        Err(DecklistImportBoundsError::PayloadTooLarge { .. })
    ));

    let too_many_lines = "1 Sol Ring\n".repeat(MAX_IMPORT_LINES + 1);
    assert!(matches!(
        validate_raw_import_bounds(&too_many_lines),
        Err(DecklistImportBoundsError::TooManyLines { .. })
    ));

    assert_eq!(
        sanitize_import_line("1\x00 Sol\x07 <SCRIPT>alert(1)</SCRIPT> Ring <style>x{}</style>"),
        "1 Sol Ring"
    );
    assert_eq!(sanitize_import_line("1 Card <script>unclosed"), "1 Card");
    assert_eq!(normalize_card_key("Urza's-Saga"), "urzas saga");

    assert!(matches!(
        extract_commanders(&["Alpha", "Beta", "Gamma"]),
        Err(DecklistImportBoundsError::TooManyCommanders { count: 3 })
    ));
    assert!(matches!(
        extract_commanders(&["Urza's Saga", "urzas saga"]),
        Err(DecklistImportBoundsError::DuplicateCommander { .. })
    ));
}

#[test]
fn universal_import_digest_and_lfs_pointer_are_deterministic() {
    let raw = "1 Sol Ring\n1 Command Tower\n";
    let env_a = prepare_universal_decklist_import(raw, &["Sol Ring"]).expect("import a");
    let env_b = prepare_universal_decklist_import(raw, &["Sol Ring"]).expect("import b");
    assert_eq!(env_a, env_b);
    assert_eq!(env_a.raw_line_count, 2);
    assert_eq!(env_a.commander_keys, vec!["sol ring".to_owned()]);

    let digest = sha256_hex(b"ef-g144-lfs-check");
    assert_eq!(digest.len(), 64);
    assert!(
        digest
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    let ptr = format_lfs_pointer(&digest, 17);
    assert!(ptr.contains(&format!("oid sha256:{digest}\n")));
    assert!(ptr.ends_with("size 17\n"));
}

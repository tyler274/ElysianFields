#![forbid(unsafe_code)]

use ef_mtg_importer::{
    extract_commanders, format_lfs_pointer, normalize_card_key, prepare_universal_decklist_import,
    sha256_hex, validate_raw_import_bounds,
};

#[test]
fn importer_sha_delegates_to_core_and_matches_nist_vectors() {
    let empty_digest = sha256_hex(b"");
    assert_eq!(
        empty_digest,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(empty_digest, ef_core::digest::sha256_hex(b""));

    let abc = b"abc";
    let abc_digest = sha256_hex(abc);
    assert_eq!(
        abc_digest,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(abc_digest, ef_core::digest::sha256_hex(abc));

    let multiblock: Vec<u8> = (0..512).map(|i| ((i * 13 + 7) & 0xff) as u8).collect();
    assert_eq!(
        sha256_hex(&multiblock),
        ef_core::digest::sha256_hex(&multiblock)
    );

    let ptr = format_lfs_pointer(&abc_digest, abc.len() as u64);
    assert!(ptr.starts_with("version https://git-lfs.github.com/spec/v1\n"));
    assert!(ptr.contains(&format!("oid sha256:{abc_digest}\n")));
    assert!(ptr.ends_with("size 3\n"));
}

#[test]
fn importer_envelope_sanitization_and_digest_sensitivity_hold() {
    let raw_a = "1 Sol Ring\n1 Arcane Signet\n";
    let raw_b = "1 Sol Ring\n1 Arcane Signet\n1 Command Tower\n";
    assert!(validate_raw_import_bounds(raw_a).is_ok());

    let env_a1 = prepare_universal_decklist_import(raw_a, &["Tymna the Weaver"]).expect("env a1");
    let env_a2 = prepare_universal_decklist_import(raw_a, &["Tymna the Weaver"]).expect("env a2");
    let env_b = prepare_universal_decklist_import(raw_b, &["Tymna the Weaver"]).expect("env b");
    assert_eq!(env_a1, env_a2);
    assert_ne!(env_a1.digest_u64, env_b.digest_u64);

    assert_eq!(normalize_card_key("Lim-Dul's Vault"), "lim duls vault");
    assert_eq!(
        extract_commanders(&["  Kraum, Ludevic's Opus  "]).expect("cmdr"),
        vec!["kraum ludevics opus".to_owned()]
    );
}

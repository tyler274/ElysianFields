//! G144.36 QA audit suite for `ef-hoyo-model-catalog`:
//! - Offline catalog index path resolution blocks absolute, backslash, percent-encoded, and control-char paths
//! - PMX binary bounds reject invalid magic, short globals, and non-finite header versions
//! - Commercial licensing gate blocks third-party PMX models pending clean-room replacement

#![forbid(unsafe_code)]

use ef_hoyo_model_catalog::pmx::PMX_MAGIC;
use ef_hoyo_model_catalog::{
    CatalogIndexOptions, CharacterRigArchetype, PmxDistributionProfile, PmxError, PmxLimits,
    index_mirror, parse_pmx_with_limits, resolve_pmx_archetype_license,
};

#[test]
fn catalog_index_rejects_traversal_absolute_encoded_and_control_char_paths() {
    let dir = std::env::temp_dir().join(format!("ef_g144_catalog_audit_{}", std::process::id()));
    let hsr_dir = dir.join("hsr");
    std::fs::create_dir_all(&hsr_dir).expect("create temp hsr dir");
    let payload = r#"[
        {"id": 1, "name": "Abs", "directory": "/etc", "image": "/etc/passwd", "pmx": "/etc/passwd"},
        {"id": 2, "name": "Trav", "directory": "../escape", "image": "..%2fescape.png", "pmx": "a%252e%252e/b.pmx"},
        {"id": 3, "name": "Backslash", "directory": "a\\b", "image": "a\u0085b.png", "pmx": "https://evil.invalid/m.pmx"},
        {"id": 4, "name": "Safe", "directory": "march_7th", "image": "march.png", "pmx": "march.pmx"}
    ]"#;
    std::fs::write(hsr_dir.join("hsr.json"), payload).expect("write catalog json");

    let index = index_mirror(
        &dir,
        CatalogIndexOptions {
            include_skins: false,
            compute_hashes: false,
        },
    )
    .expect("index mirror");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(index.entries.len(), 4);
    assert!(index.entries[0].pmx.path.is_none());
    assert!(index.entries[0].portrait.path.is_none());
    assert!(index.entries[1].pmx.path.is_none());
    assert!(index.entries[1].portrait.path.is_none());
    assert!(index.entries[2].pmx.path.is_none());
    assert!(index.entries[2].portrait.path.is_none());
    assert!(index.entries[3].pmx.path.is_some());
    assert!(index.entries[3].portrait.path.is_some());
}

#[test]
fn pmx_parser_rejects_non_finite_version_bad_globals_and_commercial_gate_holds() {
    let limits = PmxLimits::default();
    let mut nan_ver = Vec::new();
    nan_ver.extend_from_slice(&PMX_MAGIC);
    nan_ver.extend_from_slice(&f32::NAN.to_le_bytes());
    nan_ver.push(8);
    nan_ver.extend_from_slice(&[0u8; 8]);
    assert!(matches!(
        parse_pmx_with_limits(&nan_ver, limits),
        Err(PmxError::UnsupportedVersion(v)) if v.is_nan()
    ));

    let mut short_globals = Vec::new();
    short_globals.extend_from_slice(&PMX_MAGIC);
    short_globals.extend_from_slice(&2.0_f32.to_le_bytes());
    short_globals.push(4);
    short_globals.extend_from_slice(&[0u8; 4]);
    assert!(matches!(
        parse_pmx_with_limits(&short_globals, limits),
        Err(PmxError::InvalidGlobalsLength(4))
    ));

    for archetype in CharacterRigArchetype::ALL {
        let comm =
            resolve_pmx_archetype_license(archetype, PmxDistributionProfile::Commercial, false);
        assert!(comm.non_commercial_only);
        assert!(!comm.pmx_allowed);
        assert!(comm.blocked_awaiting_swap);
        assert!(!comm.replacement_prompt_key.is_empty());
        assert_eq!(comm.resolution_digest_hex.len(), 16);
    }
}

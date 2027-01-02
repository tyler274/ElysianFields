//! Wave G236.1 integration tests verifying 100% original HSR card-art mapping
//! coverage across all 10 Commander archetypes, basic lands, core tokens,
//! staples, and role fallbacks with fail-closed `Commercial` enforcement.

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};

use ef_card_art_audio_pipeline::{
    ArtOrigin, CardArtCacheEntry, CardArtCacheKey, CardArtDatabaseCache, CardArtResolution,
    CardArtSourceMode, DistributionProfile, sha256_hex,
};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

fn validate_ref(root: &Path, label: &str, entry: &Value) {
    let rel = entry["target_relpath"].as_str().expect("target_relpath");
    let expected_sha = entry["sha256"].as_str().expect("sha256");
    assert_eq!(
        entry["commercial_safe"].as_bool(),
        Some(true),
        "{label} must be commercial_safe"
    );
    assert_eq!(
        entry["license_tier"].as_str(),
        Some("clean_room_original"),
        "{label} must be clean_room_original"
    );
    let bytes = fs::read(root.join(rel)).unwrap_or_else(|e| panic!("missing {label} ({rel}): {e}"));
    assert_eq!(
        sha256_hex(&bytes),
        expected_sha,
        "sha256 mismatch for {label}"
    );
}

#[test]
fn all_ten_archetypes_basics_tokens_and_fallbacks_have_verified_commercial_art() {
    let root = repo_root();
    let raw = fs::read_to_string(root.join("assets/art/archetype_card_art_map.json"))
        .expect("read archetype map");
    let map: Value = serde_json::from_str(&raw).expect("parse archetype map");

    assert_eq!(map["schema_version"].as_u64(), Some(1));
    assert_eq!(map["all_commercial_safe"].as_bool(), Some(true));
    assert_eq!(map["zero_missing_slots"].as_bool(), Some(true));
    assert_eq!(map["archetype_count"].as_u64(), Some(10));

    let archetypes = map["archetypes"].as_array().expect("archetypes");
    assert_eq!(archetypes.len(), 10);

    let mut cache = CardArtDatabaseCache::new();
    let mut seq = 1u32;

    for arch in archetypes {
        let aname = arch["archetype"].as_str().expect("archetype");
        validate_ref(&root, &format!("{aname}.commander"), &arch["commander"]);
        validate_ref(
            &root,
            &format!("{aname}.default_slot_fallback"),
            &arch["default_slot_fallback"],
        );

        let sigs = arch["signature_cards"]
            .as_object()
            .expect("signature_cards");
        assert!(!sigs.is_empty(), "{aname} must have signature_cards");

        for (card_name, ref_val) in sigs {
            validate_ref(&root, &format!("{aname}.{card_name}"), ref_val);
            let rel = ref_val["target_relpath"].as_str().expect("rel");
            let sha = ref_val["sha256"].as_str().expect("sha");
            let key = CardArtCacheKey::new(
                card_name,
                "hsr",
                &seq.to_string(),
                0,
                CardArtResolution::Normal,
            );
            seq += 1;
            let _ = cache
                .insert(CardArtCacheEntry {
                    key: key.clone(),
                    origin: ArtOrigin::HsrAiGenerated,
                    sha256: sha.to_owned(),
                    byte_len: 1,
                    relative_path: rel.to_owned(),
                    mime_type: "image/jpeg".to_owned(),
                    verified: true,
                    composition_notes: None,
                })
                .expect("insert original HSR entry");

            let out = cache.resolve_for_source_mode(
                &key,
                CardArtSourceMode::OriginalHsr,
                DistributionProfile::Commercial,
            );
            assert!(
                !out.used_procedural_fallback,
                "unexpected fallback for {card_name}"
            );
            assert!(!out.commercial_blocked_reference);
            assert!(out.entry.is_some());
        }
    }

    let gate = cache.evaluate_commercial_gate(DistributionProfile::Commercial);
    assert!(gate.allowed, "commercial gate blocked: {gate:?}");
    assert_eq!(gate.blocker_count, 0);

    for section in [
        "basic_lands",
        "core_tokens",
        "core_staples",
        "role_fallbacks",
    ] {
        let tbl = map[section].as_object().expect(section);
        assert!(!tbl.is_empty(), "{section} must be non-empty");
        for (name, ref_val) in tbl {
            validate_ref(&root, &format!("{section}.{name}"), ref_val);
        }
    }
}

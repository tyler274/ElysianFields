//! Wave G239.1 integration tests for the typed `ArchetypeArtMap` loader and
//! O(1) lowercase-normalized lookup helper.

#![forbid(unsafe_code)]

use std::path::PathBuf;

use ef_card_art_audio_pipeline::{ARCHETYPE_ART_MAP_SCHEMA_VERSION, ArchetypeArtMap};

fn repo_map_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .join("assets/art/archetype_card_art_map.json")
}

#[test]
fn loads_all_ten_archetypes_and_resolves_case_insensitively() {
    let path = repo_map_path();
    let map = ArchetypeArtMap::load_from_path(&path).expect("load archetype_card_art_map.json");

    assert_eq!(map.schema_version, ARCHETYPE_ART_MAP_SCHEMA_VERSION);
    assert!(map.all_commercial_safe);
    assert!(map.zero_missing_slots);
    assert_eq!(map.archetype_count, 10);
    assert_eq!(map.archetypes().len(), 10);

    for record in map.archetypes() {
        let slug_upper = record.archetype.to_ascii_uppercase();
        assert_eq!(map.archetype(&slug_upper), Some(record));
        assert!(
            map.lookup_commander(&record.commander_name.to_ascii_uppercase())
                .is_some()
        );
        assert!(map.lookup_archetype_default(&slug_upper).is_some());
        for card_name in record.signature_cards.keys() {
            let entry = map
                .lookup_signature_card(&card_name.to_ascii_lowercase())
                .expect("signature card lookup");
            assert!(entry.commercial_safe);
            assert!(!entry.asset_id.is_empty());
            assert!(!entry.target_relpath.is_empty());
            assert!(!entry.slot_kind.is_empty());
        }
    }

    // Core sections with mixed-case lookups.
    assert!(map.lookup_basic_land("PLAINS").is_some());
    assert!(map.lookup_basic_land("wastes").is_some());
    assert!(map.lookup_token("  Treasure ").is_some());
    assert!(map.lookup_staple("SOL RING").is_some());
    assert!(map.lookup_role_fallback("EMBLEM").is_some());

    // Multi-tier fallback chain.
    let direct = map
        .resolve_card("sol ring", None, None)
        .expect("direct staple");
    assert_eq!(direct.asset_id, "art.cards.wave6.w6_artf_sol_ring_halo");

    let arch_fb = map
        .resolve_card(
            "Unknown Card XYZ",
            Some("aristocrats_tokens"),
            Some("sorcery"),
        )
        .expect("archetype fallback");
    assert_eq!(
        arch_fb,
        map.lookup_archetype_default("aristocrats_tokens").unwrap()
    );

    let role_fb = map
        .resolve_card("Unknown Card XYZ", None, Some("emblem"))
        .expect("role fallback");
    assert_eq!(role_fb, map.lookup_role_fallback("emblem").unwrap());

    let global_fb = map
        .resolve_card("Unknown Card XYZ", None, Some("nonexistent_role"))
        .expect("default fallback");
    assert_eq!(global_fb, map.lookup_role_fallback("default").unwrap());
}

#[test]
fn rejects_malformed_json_bad_schema_and_invalid_entries() {
    assert!(ArchetypeArtMap::from_json_str("{not valid json").is_err());

    let bad_schema = r#"{
        "schema_version": 99,
        "pipeline_name": "archetype_card_art_map",
        "all_commercial_safe": true,
        "archetype_count": 0,
        "unique_mapped_card_count": 0,
        "zero_missing_slots": true,
        "archetypes": [],
        "basic_lands": {},
        "core_tokens": {},
        "core_staples": {},
        "role_fallbacks": {}
    }"#;
    assert!(ArchetypeArtMap::from_json_str(bad_schema).is_err());

    let bad_path = r#"{
        "schema_version": 1,
        "pipeline_name": "archetype_card_art_map",
        "all_commercial_safe": true,
        "archetype_count": 1,
        "unique_mapped_card_count": 1,
        "zero_missing_slots": true,
        "archetypes": [{
            "archetype": "demo",
            "commander": {
                "asset_id": "a1",
                "commercial_safe": true,
                "license_tier": "clean_room_original",
                "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
                "slot_kind": "card_art_2d",
                "target_relpath": "../escape.jpg"
            },
            "commander_name": "Demo Cmdr",
            "default_slot_fallback": {
                "asset_id": "a2",
                "commercial_safe": true,
                "license_tier": "clean_room_original",
                "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
                "slot_kind": "card_art_2d",
                "target_relpath": "assets/art/demo.jpg"
            },
            "display_name": "Demo",
            "signature_cards": {}
        }],
        "basic_lands": {},
        "core_tokens": {},
        "core_staples": {},
        "role_fallbacks": {}
    }"#;
    assert!(ArchetypeArtMap::from_json_str(bad_path).is_err());

    let missing_file = PathBuf::from("nonexistent/archetype_card_art_map.json");
    assert!(ArchetypeArtMap::load_from_path(&missing_file).is_err());
}

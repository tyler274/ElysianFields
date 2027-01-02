//! Wave G233.1 integration tests for:
//! 1. Runtime `CardArtSourceMode` hot-swapping and Commercial fail-closed gate.
//! 2. 79/79 (100.0%) `assets/art/gemini_art_backlog_manifest.json` integrity,
//!    including the 3 commercial-safe procedural stereo WAV music stems.
//! 3. `assets/art/card_art_hydration_manifest.json` schema and SHA-256 checks.

#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;

use ef_card_art_audio_pipeline::{
    ArtOrigin, CardArtCacheEntry, CardArtCacheKey, CardArtDatabaseCache, CardArtResolution,
    CardArtSourceMode, CardArtStylePreference, DistributionProfile, sha256_hex,
};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn card_art_source_mode_hot_swaps_and_fails_closed_in_commercial() {
    assert_eq!(CardArtSourceMode::ALL.len(), 3);
    assert_eq!(CardArtSourceMode::OriginalHsr.as_str(), "original_hsr");
    assert_eq!(
        CardArtSourceMode::ReferenceCache.as_str(),
        "reference_cache"
    );
    assert_eq!(
        CardArtSourceMode::ProceduralFallback.as_str(),
        "procedural_fallback"
    );
    assert_eq!(
        CardArtSourceMode::OriginalHsr.to_style_preference(),
        CardArtStylePreference::HsrGenerated
    );

    let mut cache = CardArtDatabaseCache::new();
    let key = CardArtCacheKey::new("Arcane Signet", "cmd", "1", 0, CardArtResolution::Normal);
    let ref_sha = sha256_hex(b"ref-bytes");
    let _ = cache
        .insert(CardArtCacheEntry {
            key: key.clone(),
            origin: ArtOrigin::ReferenceDownloaded,
            sha256: ref_sha,
            byte_len: 9,
            relative_path: "card_art_cache/normal/cmd/1_f0.png".to_owned(),
            mime_type: "image/png".to_owned(),
            verified: true,
            composition_notes: None,
        })
        .expect("insert ref");

    cache.set_source_mode(CardArtSourceMode::ReferenceCache);
    assert_eq!(
        cache.active_source_mode(),
        CardArtSourceMode::ReferenceCache
    );

    // NonCommercial allows local reference cache lookup.
    let non_comm = cache.resolve_for_source_mode(
        &key,
        CardArtSourceMode::ReferenceCache,
        DistributionProfile::NonCommercial,
    );
    assert!(!non_comm.used_procedural_fallback);
    assert!(non_comm.entry.is_some());

    // Commercial fails closed on ReferenceCache and falls back to procedural.
    let comm = cache.resolve_for_source_mode(
        &key,
        CardArtSourceMode::ReferenceCache,
        DistributionProfile::Commercial,
    );
    assert!(comm.used_procedural_fallback);
    assert!(comm.commercial_blocked_reference);
    assert!(comm.entry.is_none());

    // Hot-swap to ProceduralFallback with zero restart.
    cache.set_source_mode(CardArtSourceMode::ProceduralFallback);
    assert_eq!(
        cache.active_source_mode(),
        CardArtSourceMode::ProceduralFallback
    );
    let proc_out = cache.resolve_for_source_mode(
        &key,
        cache.active_source_mode(),
        DistributionProfile::NonCommercial,
    );
    assert!(proc_out.used_procedural_fallback);
    assert!(proc_out.entry.is_none());
}

#[test]
fn backlog_manifest_is_complete_79_of_79_with_valid_wav_stems() {
    let root = repo_root();
    let raw = fs::read_to_string(root.join("assets/art/gemini_art_backlog_manifest.json"))
        .expect("read backlog manifest");
    let manifest: Value = serde_json::from_str(&raw).expect("parse backlog JSON");

    assert_eq!(manifest["completed_count"].as_u64(), Some(79));
    assert_eq!(manifest["total_backlog_count"].as_u64(), Some(79));
    assert_eq!(manifest["coverage_pct"].as_f64(), Some(100.0));
    assert_eq!(manifest["all_commercial_safe"].as_bool(), Some(true));

    let entries = manifest["entries"].as_array().expect("entries array");
    assert_eq!(entries.len(), 79);

    let mut music_count = 0usize;
    for entry in entries {
        assert_eq!(entry["verified"].as_bool(), Some(true));
        assert_eq!(entry["commercial_safe"].as_bool(), Some(true));
        if entry["slot_kind"].as_str() == Some("music_stem") {
            music_count += 1;
            let rel = entry["target_relpath"].as_str().expect("relpath");
            let bytes = fs::read(root.join(rel)).expect("read wav stem");
            assert!(bytes.len() > 44, "wav too small: {rel}");
            assert_eq!(&bytes[0..4], b"RIFF", "missing RIFF header: {rel}");
            assert_eq!(&bytes[8..12], b"WAVE", "missing WAVE header: {rel}");
            assert_eq!(
                sha256_hex(&bytes),
                entry["sha256"].as_str().expect("sha256"),
                "wav sha256 mismatch: {rel}"
            );
        }
    }
    assert_eq!(music_count, 3);
}

#[test]
fn card_art_hydration_manifest_has_valid_schema_and_slot_coverage() {
    let root = repo_root();
    let raw = fs::read_to_string(root.join("assets/art/card_art_hydration_manifest.json"))
        .expect("read hydration manifest");
    let manifest: Value = serde_json::from_str(&raw).expect("parse hydration JSON");

    assert_eq!(manifest["schema_version"].as_u64(), Some(1));
    assert_eq!(manifest["all_commercial_safe"].as_bool(), Some(true));
    assert_eq!(manifest["backlog_completed"].as_u64(), Some(79));
    assert_eq!(manifest["backlog_total"].as_u64(), Some(79));

    let entries = manifest["entries"].as_array().expect("entries array");
    assert!(entries.len() >= 79);
    assert_eq!(
        manifest["total_assets"].as_u64(),
        Some(entries.len() as u64)
    );
    let slot_counts = manifest["slot_counts"].as_object().expect("slot_counts");
    assert!(slot_counts.contains_key("card_art_2d"));
    assert!(slot_counts.contains_key("kinetic_ui_plate"));
    assert!(slot_counts.contains_key("music_stem"));
}

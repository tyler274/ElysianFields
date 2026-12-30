#![forbid(unsafe_code)]
//! Integration tests for `CardArtDatabaseCache`, download plan generation,
//! printing overrides, and `Commercial` fail-closed gating.

use ef_card_art_audio_pipeline::{
    ArtHydrationSource, ArtOrigin, CardArtCacheEntry, CardArtCacheKey, CardArtDatabaseCache,
    CardArtResolution, CardArtStylePreference, DistributionProfile,
    MIN_CARD_ART_DOWNLOAD_RATE_LIMIT_MS, normalize_card_name, sha256_hex,
};

#[allow(clippy::too_many_arguments)]
fn entry(
    card_name: &str,
    set_code: &str,
    collector_number: &str,
    face_idx: u8,
    resolution: CardArtResolution,
    origin: ArtOrigin,
    payload: &[u8],
    verified: bool,
) -> CardArtCacheEntry {
    CardArtCacheEntry {
        key: CardArtCacheKey::new(card_name, set_code, collector_number, face_idx, resolution),
        origin,
        sha256: sha256_hex(payload),
        byte_len: payload.len() as u64,
        relative_path: format!("card_art/{set_code}/{collector_number}_f{face_idx}.png"),
        mime_type: "image/png".to_owned(),
        verified,
        composition_notes: Some("centered heroic bust against bright horizon".to_owned()),
    }
}

#[test]
fn cache_round_trip_sha256_verify_and_printing_override() {
    let mut cache = CardArtDatabaseCache::new();
    let payload_a = b"alpha-reference-art";
    let payload_b = b"beta-hsr-generated-art";

    let ref_entry = entry(
        "Sol Ring",
        "c21",
        "263",
        0,
        CardArtResolution::Normal,
        ArtOrigin::ReferenceDownloaded,
        payload_a,
        false,
    );
    let ref_key = ref_entry.key.clone();
    let _ = cache.insert(ref_entry).expect("insert ref");
    assert!(
        cache
            .verify_entry_bytes(&ref_key, payload_a)
            .expect("verify ok")
    );
    assert!(cache.verify_entry_bytes(&ref_key, b"corrupted").is_err());
    assert!(!cache.get(&ref_key).expect("present").verified);

    let hsr_entry = entry(
        "Sol Ring",
        "hbl",
        "101",
        0,
        CardArtResolution::Normal,
        ArtOrigin::HsrAiGenerated,
        payload_b,
        true,
    );
    let _ = cache.insert(hsr_entry).expect("insert hsr");
    cache.set_preferred_printing("  Sol-Ring ", "HBL", "101");
    assert_eq!(cache.preferred_printing("sol ring"), Some("hbl:101"));
    assert_eq!(normalize_card_name("Sol - Ring"), "sol ring");

    let json = cache.to_json_pretty().expect("serialize");
    let decoded = CardArtDatabaseCache::from_json_str(&json).expect("deserialize");
    assert_eq!(decoded, cache);
}

#[test]
fn commercial_gate_allows_hsr_and_procedural_and_rejects_reference() {
    let mut cache = CardArtDatabaseCache::new();
    let _ = cache
        .insert(entry(
            "Lightning Bolt",
            "lea",
            "161",
            0,
            CardArtResolution::Normal,
            ArtOrigin::ReferenceDownloaded,
            b"ref-bolt",
            true,
        ))
        .expect("insert ref");
    let _ = cache
        .insert(entry(
            "Arcane Signet",
            "hbl",
            "200",
            0,
            CardArtResolution::Normal,
            ArtOrigin::HsrAiGenerated,
            b"hsr-signet",
            true,
        ))
        .expect("insert hsr");
    let _ = cache
        .insert(entry(
            "Island",
            "hbl",
            "301",
            0,
            CardArtResolution::Normal,
            ArtOrigin::ProceduralFallback,
            b"proc-island",
            false,
        ))
        .expect("insert proc");

    // Non-commercial local play allows all 4 origins and styles.
    let local_gate = cache.evaluate_commercial_gate(DistributionProfile::NonCommercial);
    assert!(local_gate.allowed);
    assert_eq!(local_gate.blocker_count, 0);

    let bolt_key =
        CardArtCacheKey::new("Lightning Bolt", "lea", "161", 0, CardArtResolution::Normal);
    let local_ref = cache.resolve_for_style(
        &bolt_key,
        CardArtStylePreference::CachedReference,
        DistributionProfile::NonCommercial,
    );
    assert!(!local_ref.used_procedural_fallback);
    assert!(!local_ref.commercial_blocked_reference);

    // Commercial gate fails closed on downloaded reference art.
    let comm_gate = cache.evaluate_commercial_gate(DistributionProfile::Commercial);
    assert!(!comm_gate.allowed);
    assert_eq!(comm_gate.blocker_count, 1);
    assert_eq!(
        comm_gate.blockers[0].code,
        "reference_art_forbidden_commercial"
    );

    // Commercial lookup filters out reference art and falls back procedurally.
    let comm_ref = cache.resolve_for_style(
        &bolt_key,
        CardArtStylePreference::HybridHsrWithFallback,
        DistributionProfile::Commercial,
    );
    assert!(comm_ref.commercial_blocked_reference);
    assert!(comm_ref.used_procedural_fallback);
    assert!(comm_ref.entry.is_none());

    // Commercial lookup allows verified HSR AI-generated art.
    let signet_key =
        CardArtCacheKey::new("Arcane Signet", "hbl", "200", 0, CardArtResolution::Normal);
    let comm_hsr = cache.resolve_for_style(
        &signet_key,
        CardArtStylePreference::HsrGenerated,
        DistributionProfile::Commercial,
    );
    assert!(!comm_hsr.used_procedural_fallback);
    assert_eq!(
        comm_hsr.entry.expect("hsr entry").origin,
        ArtOrigin::HsrAiGenerated
    );
}

#[test]
fn missing_queue_download_plan_rate_limit_and_coverage_summary() {
    let mut cache = CardArtDatabaseCache::new();
    let existing = entry(
        "Plains",
        "hbl",
        "1",
        0,
        CardArtResolution::Normal,
        ArtOrigin::HsrAiGenerated,
        b"plains-bytes",
        true,
    );
    let existing_key = existing.key.clone();
    let _ = cache.insert(existing).expect("insert");

    let missing_key = CardArtCacheKey::new("Swamp", "hbl", "2", 0, CardArtResolution::Large);
    let required = vec![existing_key, missing_key.clone(), missing_key.clone()];
    let queue = cache.missing_art_queue(&required);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].key, missing_key);

    // Rate limit floor enforces >= 100 ms even when caller passes 0.
    let plan = cache.build_resumable_download_plan(
        &queue,
        ArtHydrationSource::RemoteBulkTemplate {
            url_template:
                "https://example.invalid/art/{set_code}/{collector_number}/{resolution}.png"
                    .to_owned(),
        },
        10,
    );
    assert!(plan.zero_runtime_http);
    assert!(plan.supports_resume);
    assert_eq!(plan.rate_limit_ms, MIN_CARD_ART_DOWNLOAD_RATE_LIMIT_MS);
    assert_eq!(plan.items.len(), 1);
    assert_eq!(plan.estimated_min_duration_ms, 100);
    assert!(plan.items[0].source_locator.contains("hbl/2/large"));

    let cov = cache.coverage_summary(&required);
    assert_eq!(cov.total_slots, 2);
    assert_eq!(cov.cached_count, 1);
    assert_eq!(cov.missing_count, 1);
    assert_eq!(cov.coverage_pct, 50);
    assert_eq!(cov.hsr_generated_count, 1);
}

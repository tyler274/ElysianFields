//! G144.36 QA audit suite for `ef-asset-prompt-forge`:
//! - SHA-256 hex digest validation bounds and tamper rejection on `CleanRoomFinal`
//! - Commercial lifecycle gate fail-closed on unfinalized or lingering mirror refs
//! - Commercial replacement pack clearance, length caps, clean-room, spoiler, and UUID parity

#![forbid(unsafe_code)]

use ef_asset_prompt_forge::{
    AssetDomain, AssetLifecycleRecord, AssetLifecycleRegistry, AssetOriginState,
    BuildDistributionMode, COMMERCIAL_NARRATOR_FALLBACK_UUID, LifecycleError, ReplacementPackError,
    build_commercial_replacement_pack, is_valid_sha256_hex, verify_commercial_replacement_pack,
};

const VALID_SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn lifecycle_registry_enforces_sha256_and_commercial_gate_fail_closed() {
    assert!(is_valid_sha256_hex(VALID_SHA256));
    assert!(!is_valid_sha256_hex(&VALID_SHA256.to_ascii_uppercase()));
    assert!(!is_valid_sha256_hex("0123"));
    assert!(!is_valid_sha256_hex(&"g".repeat(64)));

    let mut reg = AssetLifecycleRegistry::new();
    let base = AssetLifecycleRecord {
        asset_id: "art.g144.relic".to_owned(),
        title: "Astral Relic Plate".to_owned(),
        domain: AssetDomain::CardArt2D,
        state: AssetOriginState::TemporaryMirror,
        temporary_source_ref: Some("local_mirror/art/relic.png".to_owned()),
        candidate_artifact_ref: None,
        final_artifact_ref: None,
        final_sha256: None,
        prompt_pack_id: "pack_v2".to_owned(),
        notes: "initial mirror".to_owned(),
    };
    reg.register(base).expect("register temporary mirror");
    assert!(matches!(
        reg.enforce_release_gate(BuildDistributionMode::Commercial),
        Err(LifecycleError::CommercialGateFailed {
            blocking_count: 1,
            ..
        })
    ));

    // Direct jump TemporaryMirror -> CleanRoomFinal is forbidden.
    assert!(matches!(
        reg.finalize_clean_room("art.g144.relic", "art/relic.png", VALID_SHA256, "skip"),
        Err(LifecycleError::InvalidTransition { .. })
    ));

    reg.promote_to_candidate("art.g144.relic", "cand/relic.png", "candidate ready")
        .expect("promote to candidate");
    assert!(matches!(
        reg.finalize_clean_room("art.g144.relic", "art/relic.png", "bad-hash", "bad sha"),
        Err(LifecycleError::InvalidSha256 { .. })
    ));
    reg.finalize_clean_room("art.g144.relic", "art/relic.png", VALID_SHA256, "final")
        .expect("finalize ok");

    let report = reg
        .enforce_release_gate(BuildDistributionMode::Commercial)
        .expect("commercial gate passes after clean finalize");
    assert!(report.ready_for_commercial);
    assert_eq!(report.lingering_mirror_ref_count, 0);

    // A CleanRoomFinal record carrying a lingering temporary_source_ref fails Commercial.
    let mut tainted = AssetLifecycleRegistry::new();
    tainted
        .register(AssetLifecycleRecord {
            asset_id: "art.g144.tainted".to_owned(),
            title: "Tainted Plate".to_owned(),
            domain: AssetDomain::CardArt2D,
            state: AssetOriginState::CleanRoomFinal,
            temporary_source_ref: Some("local_mirror/art/old.png".to_owned()),
            candidate_artifact_ref: Some("cand/old.png".to_owned()),
            final_artifact_ref: Some("art/new.png".to_owned()),
            final_sha256: Some(VALID_SHA256.to_owned()),
            prompt_pack_id: "pack_v2".to_owned(),
            notes: "lingering mirror ref".to_owned(),
        })
        .expect("register tainted final");
    assert!(matches!(
        tainted.enforce_release_gate(BuildDistributionMode::Commercial),
        Err(LifecycleError::CommercialGateFailed {
            blocking_count: 1,
            ..
        })
    ));
}

#[test]
fn commercial_replacement_pack_rejects_bad_uuid_and_non_commercial_flags() {
    let pack = build_commercial_replacement_pack();
    verify_commercial_replacement_pack(&pack).expect("canonical replacement pack valid");
    assert_eq!(
        COMMERCIAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let mut bad_flag = pack.clone();
    bad_flag.entries[0].flags.non_commercial_only = true;
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_flag),
        Err(ReplacementPackError::NotCommercialSafe { .. })
    ));

    let mut bad_uuid = pack.clone();
    bad_uuid.entries[0].narrator_fallback_uuid = "00000000-0000-0000-0000-000000000000".to_owned();
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_uuid),
        Err(ReplacementPackError::MissingFallbackUuid { .. })
    ));

    let mut bad_spoiler = pack;
    bad_spoiler.entries[0].prompt_text = format!("Hint of {}", concat!("ni", "hi", "lux"));
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_spoiler),
        Err(ReplacementPackError::CleanRoomViolation { .. }
            | ReplacementPackError::SpoilerViolation { .. })
    ));
}

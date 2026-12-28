#![forbid(unsafe_code)]

use ef_art_pipeline_manifest::{
    AssetSlotKind, DistributionProfile, LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID, LfsAssetEntry,
    LfsManifestV1, LicenseTier, evaluate_distribution_gate, sha256_hex,
};

#[test]
fn manifest_rejects_encoded_traversal_uri_schemes_and_unicode_separators() {
    let digest = sha256_hex(b"art-slot-payload");
    let bad_values = [
        "%2e%2e/secret",
        "slot%2fescape",
        "slot%5cescape",
        "slot%00nul",
        "%252e%252e/double",
        "file:///etc/passwd",
        "data:text/plain,abc",
        "https://example.com/a.png",
        "slot\u{2215}escape",
        "slot\u{FF0F}escape",
        "slot\u{FF3C}escape",
    ];

    for bad in bad_values {
        let entry = LfsAssetEntry::with_formatted_pointer(
            bad,
            AssetSlotKind::CardArt2d,
            &digest,
            16,
            LicenseTier::CleanRoomOriginal,
            None,
            "prompt-ok",
        )
        .expect("format pointer");
        let report = LfsManifestV1::new(vec![entry]).validate();
        assert!(!report.valid, "expected invalid manifest for {bad:?}");
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.code == "forbidden_absolute_path" || i.code == "non_ascii_field"),
            "unexpected issues for {bad:?}: {:?}",
            report.issues
        );
    }
}

#[test]
fn commercial_gate_enforces_locked_narrator_fallback_uuid() {
    let digest = sha256_hex(b"voice-stem-payload");
    assert_eq!(
        LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let missing_fallback = LfsAssetEntry::with_formatted_pointer(
        "voice-clone-1",
        AssetSlotKind::VoiceStem,
        &digest,
        18,
        LicenseTier::NonCommercialClone,
        Some("00000000-0000-0000-0000-000000000000".to_owned()),
        "prompt-voice-1",
    )
    .expect("format pointer");
    let blocked = evaluate_distribution_gate(
        &LfsManifestV1::new(vec![missing_fallback]),
        DistributionProfile::Commercial,
    );
    assert!(!blocked.allowed);
    assert!(
        blocked
            .blockers
            .iter()
            .any(|b| b.code == "missing_narrator_fallback_uuid")
    );

    let locked = LfsAssetEntry::with_formatted_pointer(
        "voice-clone-1",
        AssetSlotKind::VoiceStem,
        &digest,
        18,
        LicenseTier::NonCommercialClone,
        Some(LOCKED_COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned()),
        "prompt-voice-1",
    )
    .expect("format pointer");
    let allowed = evaluate_distribution_gate(
        &LfsManifestV1::new(vec![locked]),
        DistributionProfile::Commercial,
    );
    assert!(allowed.allowed);
    assert_eq!(allowed.fallback_routed_count, 1);
}

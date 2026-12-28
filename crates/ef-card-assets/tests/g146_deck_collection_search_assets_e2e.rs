//! G146.43 E2E tests for `ef-card-assets`.
//!
//! Covers manifest asset/voice path, traversal, percent-encoding, URI scheme,
//! and control/bidi rejection, commercial fail-closed voice fallback, Book 1-4B
//! spoiler scrubbing, and safe card-ID sanitization.

#![forbid(unsafe_code)]

use ef_card_assets::{
    AssetDistributionMode, CANONICAL_FALLBACK_NARRATOR_UUID, CardAssetPromptEntry,
    ManifestPolicyError, OpticalPromptTier, sanitize_card_id, validate_and_scrub_manifest,
};
use ef_core::spoiler_norm::SPOILER_SCRUB_MARKER;

#[test]
fn manifest_rejects_traversal_percent_encoding_schemes_and_bidi() {
    let base = CardAssetPromptEntry {
        asset_id: "hss-001".to_owned(),
        book_index: 1,
        optical_tier: OpticalPromptTier::Standard,
        prompt_text: "clean lantern portrait".to_owned(),
        voice_ref_id: "omnivoice-design-01".to_owned(),
        non_commercial_only: false,
        fallback_voice_ref: String::new(),
    };

    for bad_id in [
        "",
        "   ",
        "../secret",
        "sub/card",
        "sub\\card",
        "card%2f01",
        "card%2e%2e",
        "card%00",
        "card%25",
        "card%3a",
        "card%40",
        "card\u{202E}01",
        "card\u{200B}01",
        "card\x00",
        "file:///etc/passwd",
        "blob:https://example.invalid/x",
        "javascript:alert(1)",
    ] {
        let mut entry = base.clone();
        entry.asset_id = bad_id.to_owned();
        assert!(
            matches!(
                validate_and_scrub_manifest(AssetDistributionMode::Commercial, &[entry]),
                Err(ManifestPolicyError::InvalidIdentifier {
                    field: "asset_id",
                    ..
                })
            ),
            "expected asset_id rejection for {bad_id:?}"
        );
    }

    for bad_voice in [
        "../voice.wav",
        "voice\\clone",
        "voice%2fclone",
        "voice\u{202E}",
        "voice\x1b",
        "file:///etc/clone.wav",
        "blob:clone",
        "javascript:void(0)",
    ] {
        let mut entry = base.clone();
        entry.voice_ref_id = bad_voice.to_owned();
        assert!(
            matches!(
                validate_and_scrub_manifest(AssetDistributionMode::Commercial, &[entry]),
                Err(ManifestPolicyError::InvalidIdentifier {
                    field: "voice_ref_id",
                    ..
                })
            ),
            "expected voice_ref_id rejection for {bad_voice:?}"
        );
    }

    let mut bad_fallback = base.clone();
    bad_fallback.fallback_voice_ref = "file:///voice.wav".to_owned();
    assert!(matches!(
        validate_and_scrub_manifest(AssetDistributionMode::Commercial, &[bad_fallback]),
        Err(ManifestPolicyError::InvalidIdentifier {
            field: "fallback_voice_ref",
            ..
        })
    ));
}

#[test]
fn manifest_enforces_commercial_fallback_and_spoiler_firewall_deterministically() {
    let secret = concat!("ni", "hilux");
    let entries = vec![CardAssetPromptEntry {
        asset_id: "hss-002".to_owned(),
        book_index: 2,
        optical_tier: OpticalPromptTier::FrontTableIntaglio,
        prompt_text: format!("intaglio portrait of {secret}"),
        voice_ref_id: "wiki-clone-demo".to_owned(),
        non_commercial_only: true,
        fallback_voice_ref: String::new(),
    }];

    let r1 = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &entries)
        .expect("commercial report");
    let r2 = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &entries)
        .expect("repeat report");
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.license_fallbacks_applied, 1);
    assert_eq!(r1.spoilers_scrubbed, 1);
    assert_eq!(
        r1.entries[0].effective_voice_ref,
        CANONICAL_FALLBACK_NARRATOR_UUID
    );
    assert_eq!(r1.entries[0].scrubbed_prompt, SPOILER_SCRUB_MARKER);

    let safe = sanitize_card_id("../../../etc/passwd\u{202E}%2f");
    assert!(!safe.is_empty());
    assert!(!safe.contains(".."));
    assert!(!safe.contains('/'));
    assert!(!safe.contains('\\'));
    assert!(
        safe.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    );
}

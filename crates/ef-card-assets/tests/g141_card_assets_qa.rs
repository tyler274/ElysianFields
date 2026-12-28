//! Extended QA tests for `ef-card-assets` covering Commercial/NonCommercial
//! licensing fallback, optical prompt tag policy, spoiler scrubbing, card ID
//! sanitization, and deterministic manifest digests.

#![forbid(unsafe_code)]

use ef_card_assets::{
    AssetDistributionMode, CANONICAL_FALLBACK_NARRATOR_UUID, CardAssetPromptEntry,
    MAX_AUDIO_SAMPLE_RATE_HZ, MAX_CARD_IMAGE_DIM, MAX_SFX_DURATION_MS, ManifestPolicyError,
    OpticalPromptTier, is_commercial_asset_allowed, sanitize_card_id, validate_and_scrub_manifest,
    validate_optical_prompt_tags,
};

#[test]
fn commercial_manifest_enforces_fallback_uuid_and_book_5a_firewall() {
    assert!(!is_commercial_asset_allowed(true, true));
    assert!(is_commercial_asset_allowed(true, false));
    assert!(is_commercial_asset_allowed(false, true));

    let gated = concat!("Ni", "hi", "lux");
    let entries = vec![
        CardAssetPromptEntry {
            asset_id: "card-early".to_owned(),
            book_index: 2,
            optical_tier: OpticalPromptTier::ReversePavilionIntaglio,
            prompt_text: format!("reverse-intaglio refraction portrait mentioning {gated}"),
            voice_ref_id: "wiki-clone-voice".to_owned(),
            non_commercial_only: true,
            fallback_voice_ref: String::new(),
        },
        CardAssetPromptEntry {
            asset_id: "card-post".to_owned(),
            book_index: 5,
            optical_tier: OpticalPromptTier::EssexCrystal,
            prompt_text: format!("essex-crystal multi-layer showcase mentioning {gated}"),
            voice_ref_id: "omnivoice-design-voice".to_owned(),
            non_commercial_only: false,
            fallback_voice_ref: String::new(),
        },
    ];

    let report_a = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &entries)
        .expect("valid manifest");
    let report_b = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &entries)
        .expect("deterministic repeat");
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.license_fallbacks_applied, 1);
    assert_eq!(report_a.spoilers_scrubbed, 1);
    assert_eq!(
        report_a.entries[0].effective_voice_ref,
        CANONICAL_FALLBACK_NARRATOR_UUID
    );
    assert!(
        !report_a.entries[0]
            .scrubbed_prompt
            .to_lowercase()
            .contains(&gated.to_lowercase())
    );
    assert!(report_a.entries[0].spoiler_scrubbed);
    assert!(report_a.entries[1].scrubbed_prompt.contains(gated));
    assert!(!report_a.entries[1].spoiler_scrubbed);

    let non_comm = validate_and_scrub_manifest(AssetDistributionMode::NonCommercial, &entries)
        .expect("non-commercial manifest");
    assert_eq!(non_comm.license_fallbacks_applied, 0);
    assert_eq!(non_comm.entries[0].effective_voice_ref, "wiki-clone-voice");
}

#[test]
fn optical_prompt_tags_and_card_id_sanitization_fail_closed() {
    assert!(matches!(
        validate_optical_prompt_tags(
            "card-bad-tag",
            OpticalPromptTier::EssexCrystal,
            "plain art without required tags",
        ),
        Err(ManifestPolicyError::MissingOpticalTag {
            tier: OpticalPromptTier::EssexCrystal,
            ..
        })
    ));

    let safe_id = sanitize_card_id("../evil/card?id=1");
    assert!(!safe_id.contains(".."));
    assert!(!safe_id.contains('/'));
    assert!(safe_id.is_ascii());

    const {
        assert!(MAX_CARD_IMAGE_DIM > 0);
        assert!(MAX_AUDIO_SAMPLE_RATE_HZ >= 24_000);
        assert!(MAX_SFX_DURATION_MS > 0);
    }
}

//! Integration tests for card-asset commercial licensing gates, optical intaglio
//! prompt tag validation, and Book 1-4B Unicode confusable spoiler scrubbing.

use ef_card_assets::{
    AssetDistributionMode, CANONICAL_FALLBACK_NARRATOR_UUID, CardAssetPromptEntry,
    ManifestPolicyError, OpticalPromptTier, validate_and_scrub_manifest,
    validate_optical_prompt_tags,
};
use ef_core::spoiler_norm::SPOILER_SCRUB_MARKER;

#[test]
fn optical_prompt_tiers_enforce_required_tags() {
    assert!(
        validate_optical_prompt_tags("a", OpticalPromptTier::Standard, "clean portrait").is_ok()
    );
    assert!(
        validate_optical_prompt_tags("b", OpticalPromptTier::FrontTableIntaglio, "intaglio gold")
            .is_ok()
    );
    assert_eq!(
        validate_optical_prompt_tags(
            "c",
            OpticalPromptTier::ReversePavilionIntaglio,
            "missing optical words"
        ),
        Err(ManifestPolicyError::MissingOpticalTag {
            asset_id: "c".to_owned(),
            tier: OpticalPromptTier::ReversePavilionIntaglio,
            missing_tag: "reverse-intaglio",
        })
    );
    assert!(
        validate_optical_prompt_tags(
            "d",
            OpticalPromptTier::EssexCrystal,
            "essex-crystal multi-layer refraction"
        )
        .is_ok()
    );
}

#[test]
fn commercial_gate_and_unicode_spoiler_scrub_work_end_to_end() {
    let secret = concat!("ni", "hilux");
    let cyrillic_spoiled = format!("Portrait of {}\u{0456}{}", &secret[..1], &secret[2..]);
    let fullwidth_spoiled = format!("reverse-intaglio refraction \u{FF4E}{}", &secret[1..]);

    let entries = vec![
        CardAssetPromptEntry {
            asset_id: "card-book1-clone".to_owned(),
            book_index: 0,
            optical_tier: OpticalPromptTier::Standard,
            prompt_text: cyrillic_spoiled,
            voice_ref_id: "wiki-clone-stelle".to_owned(),
            non_commercial_only: true,
            fallback_voice_ref: String::new(),
        },
        CardAssetPromptEntry {
            asset_id: "card-book4b-rev".to_owned(),
            book_index: 4,
            optical_tier: OpticalPromptTier::ReversePavilionIntaglio,
            prompt_text: fullwidth_spoiled,
            voice_ref_id: "omnivoice-design-01".to_owned(),
            non_commercial_only: false,
            fallback_voice_ref: String::new(),
        },
        CardAssetPromptEntry {
            asset_id: "card-book5a-open".to_owned(),
            book_index: 5,
            optical_tier: OpticalPromptTier::EssexCrystal,
            prompt_text: format!("essex-crystal multi-layer reveal of {secret}"),
            voice_ref_id: "omnivoice-design-02".to_owned(),
            non_commercial_only: false,
            fallback_voice_ref: String::new(),
        },
    ];

    let comm = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &entries).unwrap();
    let repeat = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &entries).unwrap();
    assert_eq!(comm.digest_hex, repeat.digest_hex);
    assert_eq!(comm.license_fallbacks_applied, 1);
    assert_eq!(comm.spoilers_scrubbed, 2);
    assert_eq!(
        comm.entries[0].effective_voice_ref,
        CANONICAL_FALLBACK_NARRATOR_UUID
    );
    assert_eq!(comm.entries[0].scrubbed_prompt, SPOILER_SCRUB_MARKER);
    assert_eq!(comm.entries[1].scrubbed_prompt, SPOILER_SCRUB_MARKER);
    assert!(!comm.entries[2].spoiler_scrubbed);

    let non_comm =
        validate_and_scrub_manifest(AssetDistributionMode::NonCommercial, &entries).unwrap();
    assert_eq!(non_comm.license_fallbacks_applied, 0);
    assert_eq!(non_comm.entries[0].effective_voice_ref, "wiki-clone-stelle");
    assert_eq!(non_comm.spoilers_scrubbed, 2);
}

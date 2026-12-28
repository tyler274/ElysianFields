#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use ef_card_assets::{
    AssetDistributionMode, CANONICAL_FALLBACK_NARRATOR_UUID, CardAssetBuildConfig, CardAssetError,
    CardAssetPromptEntry, MAX_AUDIO_SAMPLE_RATE_HZ, MAX_CARD_IMAGE_DIM, MAX_SFX_DURATION_MS,
    OpticalPromptTier, penacony_mythic_asset_inputs, render_card_thumbnail_png,
    render_foil_mask_png, sanitize_card_id, validate_and_scrub_manifest,
};

#[test]
fn image_generators_and_config_enforce_dimension_and_audio_caps() {
    let base = CardAssetBuildConfig::default();
    assert!(base.validate().is_ok());

    for bad in [
        CardAssetBuildConfig {
            thumb_width: MAX_CARD_IMAGE_DIM + 1,
            ..base.clone()
        },
        CardAssetBuildConfig {
            thumb_height: MAX_CARD_IMAGE_DIM + 1,
            ..base.clone()
        },
        CardAssetBuildConfig {
            audio_sample_rate_hz: MAX_AUDIO_SAMPLE_RATE_HZ + 1,
            ..base.clone()
        },
        CardAssetBuildConfig {
            sfx_duration_ms: MAX_SFX_DURATION_MS + 1,
            ..base
        },
    ] {
        assert!(matches!(
            bad.validate(),
            Err(CardAssetError::InvalidConfig { .. })
        ));
    }

    let sample = &penacony_mythic_asset_inputs()[0];
    assert!(matches!(
        render_card_thumbnail_png(sample, MAX_CARD_IMAGE_DIM + 1, 16),
        Err(CardAssetError::InvalidImageBuffer { .. })
    ));
    assert!(matches!(
        render_foil_mask_png(sample, 16, u32::MAX),
        Err(CardAssetError::InvalidImageBuffer { .. })
    ));
}

#[test]
fn sanitize_card_id_strips_path_traversal_and_special_chars() {
    assert_eq!(sanitize_card_id("../../etc/passwd"), "etc-passwd");
    assert_eq!(sanitize_card_id("..\\..\\evil\\card"), "evil-card");
    assert_eq!(sanitize_card_id("///...///"), "card");
}

#[test]
fn commercial_manifest_uses_canonical_narrator_uuid_on_fallback() {
    let entry = CardAssetPromptEntry {
        asset_id: "pen-001".to_owned(),
        book_index: 0,
        optical_tier: OpticalPromptTier::FrontTableIntaglio,
        prompt_text: "Fine intaglio engraving".to_owned(),
        voice_ref_id: "wiki_clone_voice".to_owned(),
        non_commercial_only: true,
        fallback_voice_ref: String::new(),
    };
    let report = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &[entry])
        .expect("validate manifest");
    assert_eq!(report.license_fallbacks_applied, 1);
    assert_eq!(
        report.entries[0].effective_voice_ref,
        CANONICAL_FALLBACK_NARRATOR_UUID
    );
    assert_eq!(
        CANONICAL_FALLBACK_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}

#[test]
fn card_assets_source_files_are_strictly_pure_ascii() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let entries = fs::read_dir(&src_dir).expect("read src dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).expect("read rs source");
            assert!(
                content.is_ascii(),
                "non-ASCII byte detected in {}",
                path.display()
            );
        }
    }
}

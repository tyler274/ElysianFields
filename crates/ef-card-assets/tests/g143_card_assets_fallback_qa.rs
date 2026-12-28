#![forbid(unsafe_code)]

//! G143 QA verifying card asset ID sanitization, config bounds, fallback voice UUID
//! resolution, PNG/SVG checksum determinism, and pure-ASCII rendering invariants.

use ef_card_assets::{
    AssetDistributionMode, CANONICAL_FALLBACK_NARRATOR_UUID, CardAssetBuildConfig,
    CardAssetPromptEntry, MAX_AUDIO_SAMPLE_RATE_HZ, MAX_CARD_IMAGE_DIM, MAX_SFX_DURATION_MS,
    OpticalPromptTier, adler32, crc32_ieee, penacony_asset_inputs, render_card_svg,
    render_card_thumbnail_png, resolve_fallback_voice_ref, sanitize_card_id,
    validate_and_scrub_manifest,
};

#[test]
fn card_id_sanitization_config_bounds_and_fallback_uuid_are_strict() {
    assert_eq!(sanitize_card_id("///...!!!"), "card");
    assert_eq!(sanitize_card_id("  Alpha_Beta/01? "), "alpha_beta-01");
    assert!(sanitize_card_id("../../../secret\0id").is_ascii());

    assert_eq!(
        resolve_fallback_voice_ref("   "),
        CANONICAL_FALLBACK_NARRATOR_UUID
    );
    assert_eq!(
        resolve_fallback_voice_ref("  custom-fallback  "),
        "custom-fallback"
    );

    let default_cfg = CardAssetBuildConfig::default();
    assert!(default_cfg.validate().is_ok());

    let bad_dim = CardAssetBuildConfig {
        thumb_width: 0,
        ..default_cfg
    };
    assert!(bad_dim.validate().is_err());

    let bad_over_dim = CardAssetBuildConfig {
        thumb_height: MAX_CARD_IMAGE_DIM + 1,
        ..default_cfg
    };
    assert!(bad_over_dim.validate().is_err());

    let bad_atlas = CardAssetBuildConfig {
        max_atlas_dim: 300,
        ..default_cfg
    };
    assert!(bad_atlas.validate().is_err());

    let bad_rate = CardAssetBuildConfig {
        audio_sample_rate_hz: MAX_AUDIO_SAMPLE_RATE_HZ + 1,
        ..default_cfg
    };
    assert!(bad_rate.validate().is_err());

    let bad_dur = CardAssetBuildConfig {
        sfx_duration_ms: MAX_SFX_DURATION_MS + 1,
        ..default_cfg
    };
    assert!(bad_dur.validate().is_err());
}

#[test]
fn card_svg_png_and_manifest_outputs_are_deterministic_and_ascii_safe() {
    let inputs = penacony_asset_inputs();
    let sample = inputs.first().expect("penacony inputs must be non-empty");

    let svg_a = render_card_svg(sample);
    let svg_b = render_card_svg(sample);
    assert_eq!(svg_a, svg_b);
    assert!(svg_a.starts_with("<svg "));
    assert!(svg_a.contains("</svg>"));
    assert!(svg_a.is_ascii(), "rendered card SVG must stay pure ASCII");

    let png_a = render_card_thumbnail_png(sample, 32, 44).expect("valid png");
    let png_b = render_card_thumbnail_png(sample, 32, 44).expect("deterministic png");
    assert_eq!(png_a, png_b);
    assert_eq!(
        &png_a[..8],
        &[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n']
    );
    assert!(render_card_thumbnail_png(sample, 0, 44).is_err());
    assert!(render_card_thumbnail_png(sample, MAX_CARD_IMAGE_DIM + 1, 44).is_err());

    // Known IEEE CRC-32 and Adler-32 check values.
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);

    // Blank voice_ref_id triggers fail-closed fallback UUID even when non_commercial_only=false.
    let entries = vec![CardAssetPromptEntry {
        asset_id: "card-empty-voice".to_owned(),
        book_index: 1,
        optical_tier: OpticalPromptTier::FrontTableIntaglio,
        prompt_text: "front-table intaglio engraved emblem".to_owned(),
        voice_ref_id: "   ".to_owned(),
        non_commercial_only: false,
        fallback_voice_ref: String::new(),
    }];
    let report = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &entries)
        .expect("valid manifest");
    assert_eq!(report.license_fallbacks_applied, 1);
    assert_eq!(
        report.entries[0].effective_voice_ref,
        CANONICAL_FALLBACK_NARRATOR_UUID
    );
}

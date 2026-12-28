#![forbid(unsafe_code)]

//! Integration QA covering Commercial IP-clean manifest gating, narrator fallback
//! UUID resolution, Book 1-4B spoiler scrubbing (runtime hex bytes), optical
//! prompt tag validation, mana-glyph/keyword bounds, and deterministic digests.

use ef_card_assets::{
    AssetDistributionMode, CANONICAL_FALLBACK_NARRATOR_UUID, CardAssetPromptEntry,
    MAX_EXPLAINED_KEYWORDS, MAX_GENERIC_MANA_GLYPH, ManifestPolicyError, OpticalPromptTier,
    capped_keyword_count_pure, fnv1a_64, generic_mana_pua_pure, is_commercial_asset_allowed,
    parse_mana_token, resolve_fallback_voice_len, resolve_fallback_voice_ref, resolve_mana_glyph,
    sanitize_card_id, validate_and_scrub_manifest, validate_optical_prompt_tags,
};

fn runtime_gated_token() -> String {
    let bytes: [u8; 7] = [0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    String::from_utf8(bytes.to_vec()).expect("valid ascii token")
}

#[test]
fn commercial_gate_fallback_uuid_and_optical_prompt_tags_hold() {
    assert_eq!(
        CANONICAL_FALLBACK_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(!is_commercial_asset_allowed(true, true));
    assert!(is_commercial_asset_allowed(true, false));
    assert!(is_commercial_asset_allowed(false, true));
    assert!(is_commercial_asset_allowed(false, false));

    assert_eq!(
        resolve_fallback_voice_ref("   "),
        CANONICAL_FALLBACK_NARRATOR_UUID
    );
    assert_eq!(resolve_fallback_voice_ref("custom-voice"), "custom-voice");
    assert_eq!(
        resolve_fallback_voice_len(0),
        CANONICAL_FALLBACK_NARRATOR_UUID.len()
    );

    assert!(
        validate_optical_prompt_tags(
            "card_01",
            OpticalPromptTier::EssexCrystal,
            "essex-crystal multi-layer refraction"
        )
        .is_ok()
    );
    assert_eq!(
        validate_optical_prompt_tags(
            "card_01",
            OpticalPromptTier::ReversePavilionIntaglio,
            "reverse-intaglio only"
        ),
        Err(ManifestPolicyError::MissingOpticalTag {
            asset_id: "card_01".to_owned(),
            tier: OpticalPromptTier::ReversePavilionIntaglio,
            missing_tag: "refraction",
        })
    );
}

#[test]
fn manifest_validation_scrubs_early_spoilers_and_produces_deterministic_digest() {
    let gated = runtime_gated_token();
    let entries = vec![
        CardAssetPromptEntry {
            asset_id: "card_early".to_owned(),
            book_index: 2,
            optical_tier: OpticalPromptTier::FrontTableIntaglio,
            prompt_text: format!("Intaglio portrait mentioning {gated} whisper"),
            voice_ref_id: "wiki-clone-voice".to_owned(),
            non_commercial_only: true,
            fallback_voice_ref: String::new(),
        },
        CardAssetPromptEntry {
            asset_id: "card_late".to_owned(),
            book_index: 5,
            optical_tier: OpticalPromptTier::Standard,
            prompt_text: format!("Book 5 reveal mentioning {gated}"),
            voice_ref_id: "clean-voice-id".to_owned(),
            non_commercial_only: false,
            fallback_voice_ref: String::new(),
        },
    ];

    let r1 = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &entries)
        .expect("commercial manifest 1");
    let r2 = validate_and_scrub_manifest(AssetDistributionMode::Commercial, &entries)
        .expect("commercial manifest 2");
    assert_eq!(r1, r2);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.license_fallbacks_applied, 1);
    assert_eq!(r1.spoilers_scrubbed, 1);

    let early = &r1.entries[0];
    assert!(early.license_fallback_applied);
    assert_eq!(early.effective_voice_ref, CANONICAL_FALLBACK_NARRATOR_UUID);
    assert!(early.spoiler_scrubbed);
    assert!(!early.scrubbed_prompt.to_ascii_lowercase().contains(&gated));

    let late = &r1.entries[1];
    assert!(!late.license_fallback_applied);
    assert_eq!(late.effective_voice_ref, "clean-voice-id");
    assert!(!late.spoiler_scrubbed);

    // NonCommercial mode retains the preview/clone voice reference.
    let noncomm = validate_and_scrub_manifest(AssetDistributionMode::NonCommercial, &entries)
        .expect("non-commercial manifest");
    assert_eq!(noncomm.license_fallbacks_applied, 0);
    assert_eq!(noncomm.entries[0].effective_voice_ref, "wiki-clone-voice");
}

#[test]
fn mana_glyphs_keyword_caps_and_card_id_sanitizer_stay_bounded_and_ascii() {
    for n in 0..=MAX_GENERIC_MANA_GLYPH {
        assert!(generic_mana_pua_pure(n).is_some());
    }
    assert_eq!(generic_mana_pua_pure(MAX_GENERIC_MANA_GLYPH + 1), None);
    assert_eq!(capped_keyword_count_pure(100, 999), MAX_EXPLAINED_KEYWORDS);

    for token in [
        "{W}", "{U}", "{B}", "{R}", "{G}", "{C}", "{T}", "{X}", "{12}",
    ] {
        let sym = parse_mana_token(token).expect("known mana token");
        let desc = resolve_mana_glyph(sym).expect("resolved glyph");
        assert!(desc.token.is_ascii());
        assert!(desc.aria_label.is_ascii());
        assert!(desc.colorblind_shape.is_ascii());
    }
    assert!(parse_mana_token("{21}").is_none());

    let sanitized = sanitize_card_id("Card / With .. Bad? Chars!");
    assert!(sanitized.is_ascii() && !sanitized.is_empty());
    assert_eq!(fnv1a_64(b"abc"), fnv1a_64(b"abc"));
    assert_ne!(fnv1a_64(b"abc"), fnv1a_64(b"abd"));
}

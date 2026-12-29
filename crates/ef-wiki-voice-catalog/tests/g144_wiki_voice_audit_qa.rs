#![forbid(unsafe_code)]

use ef_wiki_voice_catalog::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, DistributionProfile, NormalizationSpec, VoiceCatalogError,
    WikiFranchise, build_ffmpeg_command, build_harvest_url, contains_spoiler_token,
    resolve_licensed_route_flags, source_descriptor,
};

#[test]
fn spoiler_token_check_ignores_extended_invisible_format_chars() {
    let obfuscated = "ni\u{180E}hi\u{2061}\u{2062}\u{2063}\u{2064}\u{2065}lux";
    assert!(contains_spoiler_token(obfuscated));
    assert!(!contains_spoiler_token("clean speaker name"));
}

#[test]
fn media_path_and_harvest_character_reject_traversal_encoded_and_bidi_chars() {
    let spec = NormalizationSpec::default();
    for bad_path in [
        "../secret.ogg",
        "clips\\..\\secret.ogg",
        "clips/st\u{180E}elle.ogg",
        "clips/st\u{2063}elle.ogg",
        "clips/st\u{202E}elle.ogg",
        "clips/st\u{00AD}elle.ogg",
    ] {
        assert!(
            matches!(
                build_ffmpeg_command(bad_path, "out.wav", &spec),
                Err(VoiceCatalogError::InvalidMediaPath { .. })
            ),
            "expected media path rejection for {bad_path:?}"
        );
    }

    let hsr = source_descriptor(WikiFranchise::HonkaiStarRail);
    for bad_char in [
        "..\\Escape",
        "Kafka%2e%2e",
        "Kafka%2fAdmin",
        "Kafka%5cAdmin",
        "Kafka%00Admin",
        "Kafka%252e%252e",
        "Kafka\u{180E}Boss",
        "Kafka\u{2064}Boss",
        "Kafka\u{202E}Boss",
    ] {
        assert!(
            matches!(
                build_harvest_url(&hsr, bad_char, "{character}/Voice-Overs"),
                Err(VoiceCatalogError::InvalidCharacterName(_))
            ),
            "expected character rejection for {bad_char:?}"
        );
    }
}

#[test]
fn commercial_profile_always_falls_back_from_wiki_ogg_to_canonical_narrator() {
    let flags = resolve_licensed_route_flags(DistributionProfile::Commercial, true, false, 0, true);
    assert!(!flags.selected_non_commercial);
    assert_eq!(
        flags.resolved_fallback_len,
        COMMERCIAL_FALLBACK_NARRATOR_UUID.len()
    );
    assert!(flags.has_design_prompt);
}

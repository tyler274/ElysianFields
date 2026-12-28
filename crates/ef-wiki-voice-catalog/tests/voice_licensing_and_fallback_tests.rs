#![forbid(unsafe_code)]
//! Integration tests for wiki voice licensing enforcement, Commercial fallback
//! routing, mandatory OmniVoice design prompts, and `ef_core::spoiler_norm`
//! Book 1-4B metadata scrubbing.

use ef_core::spoiler_norm::SPOILER_SCRUB_MARKER;
use ef_wiki_voice_catalog::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, CloneClipQuality, DEFAULT_OMNIVOICE_DESIGN_PROMPT,
    DistributionProfile, VOICE_LICENSING_KANI_HARNESS_COUNT, VoiceCastEntry, VoiceClipRecord,
    VoiceSourceKind, WikiFranchise, normalize_licensed_voice_entry, resolve_licensed_voice_route,
};

fn sample_wiki_entry(display_name: &str, design_prompt: &str, fallback: &str) -> VoiceCastEntry {
    VoiceCastEntry {
        speaker_id: "stelle".to_owned(),
        display_name: display_name.to_owned(),
        franchise: WikiFranchise::HonkaiStarRail,
        source_kind: VoiceSourceKind::WikiCloned,
        non_commercial_only: false, // Intentionally wrong; normalizer must force true.
        voice_id: None,
        design_prompt: design_prompt.to_owned(),
        commercial_fallback_uuid: fallback.to_owned(),
        clips: vec![VoiceClipRecord {
            clip_id: "clip_01".to_owned(),
            source_url: "https://example.invalid/voice/stelle_01.ogg".to_owned(),
            local_path: None,
            sha256_hex: None,
            transcript: "Rules are made to be broken.".to_owned(),
            quality: CloneClipQuality::Accept,
            metrics: None,
            hydrated: false,
        }],
    }
}

#[test]
fn wiki_ogg_entry_is_forced_non_commercial_and_commercial_routes_to_canonical_fallback() {
    assert_eq!(VOICE_LICENSING_KANI_HARNESS_COUNT, 2);
    let raw = sample_wiki_entry("Stelle", "", "");
    let norm = normalize_licensed_voice_entry(&raw, 4);
    assert!(norm.non_commercial_only);
    assert_eq!(norm.design_prompt, DEFAULT_OMNIVOICE_DESIGN_PROMPT);
    assert_eq!(
        norm.fallback_narrator_uuid,
        COMMERCIAL_FALLBACK_NARRATOR_UUID
    );

    let comm = resolve_licensed_voice_route(&norm, DistributionProfile::Commercial);
    assert!(!comm.active_is_non_commercial);
    assert!(comm.used_commercial_fallback);
    assert_eq!(comm.active_voice_uuid, COMMERCIAL_FALLBACK_NARRATOR_UUID);
    assert_eq!(comm.resolution_digest_hex.len(), 16);

    let comm2 = resolve_licensed_voice_route(&norm, DistributionProfile::Commercial);
    assert_eq!(comm.resolution_digest_hex, comm2.resolution_digest_hex);

    let nc = resolve_licensed_voice_route(&norm, DistributionProfile::NonCommercial);
    assert!(nc.active_is_non_commercial);
    assert!(!nc.used_commercial_fallback);
    assert_eq!(nc.active_voice_uuid, "wiki-clone:stelle");
}

#[test]
fn metadata_spoiler_scrub_catches_cyrillic_fullwidth_and_zero_width_before_book5a() {
    let cyrillic = concat!("n", "\u{0456}", "h", "\u{0456}", "l", "u", "\u{0445}");
    let fullwidth = concat!(
        "\u{FF4E}", "\u{FF49}", "\u{FF48}", "\u{FF49}", "\u{FF4C}", "\u{FF55}", "\u{FF58}"
    );
    let zw = concat!("n", "\u{200B}", "i", "h", "i", "\u{FEFF}", "lux");

    let raw = sample_wiki_entry(
        &format!("Narrator {cyrillic}"),
        &format!("tone of {fullwidth} and {zw}"),
        COMMERCIAL_FALLBACK_NARRATOR_UUID,
    );
    let norm_early = normalize_licensed_voice_entry(&raw, 4);
    assert_eq!(norm_early.spoiler_redactions, 2);
    assert!(norm_early.display_name.contains(SPOILER_SCRUB_MARKER));
    assert!(norm_early.design_prompt.contains(SPOILER_SCRUB_MARKER));
    assert!(!norm_early.display_name.contains(cyrillic));

    let norm_book5a = normalize_licensed_voice_entry(&raw, 5);
    assert_eq!(norm_book5a.spoiler_redactions, 0);
}

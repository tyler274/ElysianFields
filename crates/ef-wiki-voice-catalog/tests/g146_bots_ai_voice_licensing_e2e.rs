//! G146.32 E2E QA suite for `ef-wiki-voice-catalog`:
//! - Raw pre-trim control/invisible/bidi and `%3a`/`%40` rejection in `format_page_title`
//! - Commercial fallback narrator UUID contract and licensing route flags

#![forbid(unsafe_code)]

use ef_wiki_voice_catalog::catalog::{COMMERCIAL_FALLBACK_NARRATOR_UUID, DistributionProfile};
use ef_wiki_voice_catalog::sources::format_page_title;
use ef_wiki_voice_catalog::voice_licensing_and_fallback::{
    FallbackRouteKind, resolve_licensed_route_flags,
};

#[test]
fn format_page_title_rejects_raw_controls_bidi_and_encoded_separators() {
    assert_eq!(
        format_page_title("Stelle", "{character}/Voice-Overs").expect("valid title"),
        "Stelle/Voice-Overs"
    );
    for bad in [
        "Stelle\u{0085}",
        "\u{200b}Stelle",
        "Ste\u{202e}lle",
        "Stelle\u{00ad}",
        "Stelle\u{061c}",
        "Stelle\u{180e}",
        "Stelle%3aVoice",
        "Stelle%40host",
        "Stelle%252e",
        "../Stelle",
    ] {
        assert!(
            format_page_title(bad, "{character}/Voice-Overs").is_err(),
            "must reject {bad:?}"
        );
    }
}

#[test]
fn wiki_ogg_voice_fails_closed_to_canonical_narrator_in_commercial_mode() {
    assert_eq!(
        COMMERCIAL_FALLBACK_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    let flags = resolve_licensed_route_flags(DistributionProfile::Commercial, true, false, 0, true);
    assert!(!flags.selected_non_commercial);
    assert_eq!(flags.fallback_route, FallbackRouteKind::CanonicalNarrator);
    assert_eq!(
        flags.resolved_fallback_len,
        COMMERCIAL_FALLBACK_NARRATOR_UUID.len()
    );
    assert!(flags.has_design_prompt);
}

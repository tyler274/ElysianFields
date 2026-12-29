#![forbid(unsafe_code)]
//! Integration tests for Voicebox cast bridge Commercial fallback routing,
//! mandatory OmniVoice design prompt, and Book 1-4B spoiler scrubbing.

use ef_voice_cast_bridge::{
    CAST_FALLBACK_KANI_HARNESS_COUNT, CAST_SPOILER_MARKER, CastRouteKind, CommercialCastInput,
    DEFAULT_CAST_DESIGN_PROMPT, DEFAULT_FALLBACK_NARRATOR_ID, DistributionProfile,
    resolve_commercial_cast_member,
};

#[test]
fn wiki_ogg_cast_member_forces_non_commercial_and_commercial_falls_back() {
    assert_eq!(CAST_FALLBACK_KANI_HARNESS_COUNT, 2);
    let input = CommercialCastInput {
        speaker_id: "march_7th".to_owned(),
        display_name: "March 7th".to_owned(),
        source_ref: "mirror/voice/march_01.ogg".to_owned(),
        non_commercial_only: false, // Intentionally wrong; gate forces true.
        design_prompt: String::new(),
        fallback_narrator_uuid: String::new(),
    };

    let comm = resolve_commercial_cast_member(&input, DistributionProfile::Commercial, 4);
    assert!(comm.non_commercial_only);
    assert_eq!(comm.route_kind, CastRouteKind::CommercialNarratorFallback);
    assert_eq!(comm.active_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(comm.fallback_narrator_uuid, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(comm.design_prompt, DEFAULT_CAST_DESIGN_PROMPT);
    assert_eq!(comm.resolution_digest_hex.len(), 16);

    let comm_dup = resolve_commercial_cast_member(&input, DistributionProfile::Commercial, 4);
    assert_eq!(comm.resolution_digest_hex, comm_dup.resolution_digest_hex);

    let nc = resolve_commercial_cast_member(&input, DistributionProfile::NonCommercial, 4);
    assert_eq!(nc.route_kind, CastRouteKind::PrimaryDirect);
    assert_eq!(nc.active_voice_id, "wiki-clone:march_7th");
}

#[test]
fn spoiler_scrub_catches_cyrillic_fullwidth_zerowidth_and_bidi_before_book5a() {
    let cyrillic = concat!("n", "\u{0456}", "h", "\u{0456}", "l", "u", "\u{0445}");
    let bidi_rlo = concat!("\u{202E}", "xu", "lihin");
    let input = CommercialCastInput {
        speaker_id: "narrator".to_owned(),
        display_name: format!("Speaker {cyrillic}"),
        source_ref: "procedural/narrator.wav".to_owned(),
        non_commercial_only: false,
        design_prompt: format!("voice of {bidi_rlo}"),
        fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
    };

    let early = resolve_commercial_cast_member(&input, DistributionProfile::Commercial, 4);
    assert_eq!(early.spoiler_redactions, 2);
    assert_eq!(early.display_name, CAST_SPOILER_MARKER);
    assert_eq!(early.design_prompt, CAST_SPOILER_MARKER);

    let book5a = resolve_commercial_cast_member(&input, DistributionProfile::Commercial, 5);
    assert_eq!(book5a.spoiler_redactions, 0);
}

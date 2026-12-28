//! Audit regression tests for ef-wiki-voice-catalog.

#![forbid(unsafe_code)]

use ef_wiki_voice_catalog::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, DistributionProfile, HarvestPolicy,
    NormalizedLicensedVoiceEntry, VoiceSourceKind, WikiFranchise, contains_spoiler_token,
    plan_harvest, resolve_licensed_voice_route, sanitize_text,
};

fn decode_gated_token() -> String {
    const MASKED: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    let bytes: Vec<u8> = MASKED.iter().map(|b| b ^ 0x5a).collect();
    String::from_utf8(bytes).expect("valid ascii token")
}

#[test]
fn spoiler_firewall_catches_zero_width_and_bidi_split_tokens() {
    let tok = decode_gated_token();
    let zwsp_split = format!("{}\u{200B}{}", &tok[..3], &tok[3..]);
    let bidi_split = format!("{}\u{202E}{}", &tok[..4], &tok[4..]);

    assert!(contains_spoiler_token(&zwsp_split));
    assert!(contains_spoiler_token(&bidi_split));

    let (clean_zwsp, hit_zwsp) = sanitize_text(&zwsp_split);
    assert!(hit_zwsp);
    assert_eq!(clean_zwsp, "[REDACTED]");

    let (clean_bidi, hit_bidi) = sanitize_text(&bidi_split);
    assert!(hit_bidi);
    assert_eq!(clean_bidi, "[REDACTED]");
}

#[test]
fn commercial_route_fails_closed_even_when_flag_tampered_false() {
    let tampered = NormalizedLicensedVoiceEntry {
        speaker_id: "tampered_clone".to_owned(),
        display_name: "Tampered".to_owned(),
        source_kind: VoiceSourceKind::WikiCloned,
        non_commercial_only: false,
        design_prompt: "Neutral studio tone.".to_owned(),
        fallback_narrator_uuid: "99999999-9999-9999-9999-999999999999".to_owned(),
        spoiler_redactions: 0,
    };

    let resolved = resolve_licensed_voice_route(&tampered, DistributionProfile::Commercial);
    assert!(resolved.used_commercial_fallback);
    assert!(!resolved.active_is_non_commercial);
    assert_eq!(
        resolved.active_voice_uuid,
        COMMERCIAL_FALLBACK_NARRATOR_UUID
    );
    assert_eq!(
        resolved.fallback_narrator_uuid,
        COMMERCIAL_FALLBACK_NARRATOR_UUID
    );
}

#[test]
fn harvest_planner_rejects_percent_encoded_traversal() {
    let policy = HarvestPolicy::online_with_delay(400, 10);
    assert!(plan_harvest(&policy, &[WikiFranchise::HonkaiStarRail], "Alice%2e%2eBob").is_err());
    assert!(plan_harvest(&policy, &[WikiFranchise::HonkaiStarRail], "Alice%2E%2EBob").is_err());
    assert!(plan_harvest(&policy, &[WikiFranchise::HonkaiStarRail], "March 7th").is_ok());
}

//! G144.36 QA audit suite for `ef-voice-cast-bridge`:
//! - Unicode C1 / percent-encoded control characters and traversal blocked in offline voice paths
//! - Non-commercial `.ogg` / cloned voices route deterministically to `00613a3b-6460-4b4c-81df-13b06418310e`
//! - Commercial spoiler firewall blocks soft hyphen, MVS, and U+2061..U+2065 obfuscated aliases

#![forbid(unsafe_code)]

use ef_stage3d_core::DistributionProfile;
use ef_voice_cast_bridge::{
    CAST_SPOILER_MARKER, CastAuditEntry, CastAuditError, CastRouteKind, CommercialCastInput,
    DEFAULT_FALLBACK_NARRATOR_ID, OfflineVoiceManifest, VoiceBridgeError, VoiceProfileRef,
    VoiceResolutionMode, audit_cast_entry_commercial_and_spoiler, resolve_commercial_cast_member,
    resolve_voice_cue, scrub_cast_metadata_spoiler,
};

#[test]
fn offline_voice_path_blocks_c1_controls_and_nested_percent_encoding() {
    for bad_path in [
        "local_mirror/voices/a\u{0085}b.zip",
        "local_mirror/voices/a%c2%85b.zip",
        "local_mirror/voices/%252e%252e/leak.zip",
        "local_mirror/voices/a\u{FF0F}b.zip",
        "https://example.invalid/voice.zip",
    ] {
        let mut manifest = OfflineVoiceManifest::new();
        manifest.insert(
            VoiceProfileRef::new(
                "probe",
                "Probe",
                "vb-probe",
                true,
                "neutral clear studio voice with even cadence",
            )
            .with_offline_asset_path(bad_path),
        );
        let res = resolve_voice_cue(&manifest, "probe", false);
        assert!(
            matches!(
                res,
                Err(VoiceBridgeError::InvalidAssetPath { .. }
                    | VoiceBridgeError::NetworkResolutionForbidden { .. })
            ),
            "expected rejection for {bad_path:?}, got {res:?}"
        );
    }
}

#[test]
fn commercial_fallback_routes_to_canonical_uuid_and_scrubs_invisible_spoilers() {
    assert_eq!(
        DEFAULT_FALLBACK_NARRATOR_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    let manifest = OfflineVoiceManifest::canonical();
    let comm_stelle = resolve_voice_cue(&manifest, "stelle", true).expect("stelle commercial ok");
    assert!(comm_stelle.fallback_applied);
    assert_eq!(
        comm_stelle.mode,
        VoiceResolutionMode::OmniVoiceDesignFallback
    );
    assert_eq!(
        comm_stelle.resolved_profile_id,
        DEFAULT_FALLBACK_NARRATOR_ID
    );
    assert_eq!(comm_stelle.offline_asset_path, None);

    let ogg_input = CommercialCastInput {
        speaker_id: "guest".to_owned(),
        display_name: "Guest".to_owned(),
        source_ref: "local_mirror/wiki/guest.OGG".to_owned(),
        non_commercial_only: false,
        design_prompt: String::new(),
        fallback_narrator_uuid: String::new(),
    };
    let resolved = resolve_commercial_cast_member(&ogg_input, DistributionProfile::Commercial, 2);
    assert!(resolved.non_commercial_only);
    assert_eq!(
        resolved.route_kind,
        CastRouteKind::CommercialNarratorFallback
    );
    assert_eq!(resolved.active_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert!(!resolved.design_prompt.is_empty());

    let obfuscated = "n\u{00AD}i\u{180E}h\u{2061}i\u{2063}l\u{2065}u\u{2060}x".to_owned();
    let (scrubbed, hit) = scrub_cast_metadata_spoiler(&obfuscated, 4);
    assert!(hit);
    assert_eq!(scrubbed, CAST_SPOILER_MARKER);

    let (_, unlocked) = scrub_cast_metadata_spoiler(&obfuscated, 5);
    assert!(!unlocked);

    let audit_err = audit_cast_entry_commercial_and_spoiler(
        DistributionProfile::Commercial,
        2,
        &CastAuditEntry {
            speaker_id: "guest".to_owned(),
            voice_id: "vb-guest".to_owned(),
            is_ogg_cloned: true,
            non_commercial_only: true,
            fallback_narrator_uuid: "11111111-2222-3333-4444-555555555555".to_owned(),
            design_prompt: "steady neutral studio voice with clear diction".to_owned(),
            subtitle_lines: vec!["Safe subtitle line.".to_owned()],
        },
    );
    assert!(matches!(
        audit_err,
        Err(CastAuditError::CommercialFallbackRequired { .. })
    ));
}

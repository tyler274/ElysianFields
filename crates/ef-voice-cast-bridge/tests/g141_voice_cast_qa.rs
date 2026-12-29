//! G141 integration QA tests for `ef-voice-cast-bridge` covering offline path
//! and URL scheme rejection, Commercial/NonCommercial voice blocking,
//! narrator fallback UUID gating, `design_prompt` ASCII bounds, and digest
//! sensitivity.

#![forbid(unsafe_code)]

use ef_voice_cast_bridge::{
    CastAuditEntry, CastAuditError, CastRouteKind, CommercialCastInput,
    DEFAULT_FALLBACK_NARRATOR_ID, DistributionProfile, MAX_DESIGN_PROMPT_BYTES,
    OfflineVoiceManifest, VoiceBridgeError, VoiceProfileRef,
    audit_cast_entry_commercial_and_spoiler, resolve_commercial_cast_member, resolve_voice_cue,
    validate_design_prompt,
};

#[test]
fn offline_manifest_blocks_network_schemes_traversal_and_missing_fallback() {
    let forbidden_paths = [
        "https://example.invalid/voice.ogg",
        "http://127.0.0.1/voice.wav",
        "file:///etc/passwd",
        "ws://localhost:9000/stream",
        "data:audio/wav;base64,AAAA",
    ];
    for uri in forbidden_paths {
        let mut manifest = OfflineVoiceManifest::new();
        manifest.insert(
            VoiceProfileRef::new("probe", "Probe", "vb-probe", true, "clear studio voice")
                .with_offline_asset_path(uri),
        );
        assert!(matches!(
            resolve_voice_cue(&manifest, "probe", false),
            Err(VoiceBridgeError::NetworkResolutionForbidden { .. })
        ));
    }

    let invalid_paths = [
        "../voices/escape.zip",
        "/abs/path/voice.zip",
        "C:/win/voice.zip",
        "voices\\backslash.zip",
        "voices/\0nul.zip",
        "   ",
    ];
    for bad in invalid_paths {
        let mut manifest = OfflineVoiceManifest::new();
        manifest.insert(
            VoiceProfileRef::new("probe", "Probe", "vb-probe", true, "clear studio voice")
                .with_offline_asset_path(bad),
        );
        assert!(matches!(
            resolve_voice_cue(&manifest, "probe", false),
            Err(VoiceBridgeError::InvalidAssetPath { .. })
        ));
    }

    // Missing offline path fails in NonCommercial mode for cloned voices.
    let mut missing_asset = OfflineVoiceManifest::new();
    missing_asset.insert(VoiceProfileRef::new(
        "probe",
        "Probe",
        "vb-probe",
        true,
        "clear studio voice",
    ));
    assert!(matches!(
        resolve_voice_cue(&missing_asset, "probe", false),
        Err(VoiceBridgeError::MissingAssetPath { .. })
    ));

    // Empty OmniVoice design prompt fails closed in Commercial mode.
    let mut empty_prompt = OfflineVoiceManifest::new();
    empty_prompt.insert(
        VoiceProfileRef::new("probe", "Probe", "vb-probe", true, "   ")
            .with_offline_asset_path("local_mirror/voices/probe.zip"),
    );
    assert!(matches!(
        resolve_voice_cue(&empty_prompt, "probe", true),
        Err(VoiceBridgeError::EmptyDesignPrompt { .. })
    ));
}

#[test]
fn commercial_gate_blocks_unbacked_ogg_clones_and_validates_design_prompt_ascii() {
    assert!(validate_design_prompt("clear warm tone").is_ok());
    assert!(validate_design_prompt("short").is_err());
    assert!(validate_design_prompt(&"a".repeat(MAX_DESIGN_PROMPT_BYTES + 1)).is_err());
    assert!(validate_design_prompt("bad \u{2014} dash prompt").is_err());
    assert!(validate_design_prompt("bad\nnewline prompt").is_err());

    let bad_uuid_entry = CastAuditEntry {
        speaker_id: "probe".to_owned(),
        voice_id: "wiki-clone:probe".to_owned(),
        is_ogg_cloned: true,
        non_commercial_only: false,
        fallback_narrator_uuid: "not-a-valid-uuid".to_owned(),
        design_prompt: "clear warm tone for studio".to_owned(),
        subtitle_lines: Vec::new(),
    };
    assert_eq!(
        audit_cast_entry_commercial_and_spoiler(
            DistributionProfile::Commercial,
            1,
            &bad_uuid_entry
        ),
        Err(CastAuditError::InvalidFallbackUuid {
            speaker_id: "probe".to_owned(),
        })
    );

    let ogg_input = CommercialCastInput {
        speaker_id: "probe".to_owned(),
        display_name: "Probe Actor".to_owned(),
        source_ref: "mirror/AUDIO/PROBE.OGG".to_owned(),
        non_commercial_only: false,
        design_prompt: "   ".to_owned(),
        fallback_narrator_uuid: "   ".to_owned(),
    };
    let res = resolve_commercial_cast_member(&ogg_input, DistributionProfile::Commercial, 1);
    assert!(res.non_commercial_only);
    assert_eq!(res.route_kind, CastRouteKind::CommercialNarratorFallback);
    assert_eq!(res.active_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(res.fallback_narrator_uuid, DEFAULT_FALLBACK_NARRATOR_ID);
    assert!(!res.design_prompt.trim().is_empty());

    let res_nc = resolve_commercial_cast_member(&ogg_input, DistributionProfile::NonCommercial, 1);
    assert_ne!(res.resolution_digest_hex, res_nc.resolution_digest_hex);
    assert_eq!(res_nc.route_kind, CastRouteKind::PrimaryDirect);
    assert_eq!(res_nc.active_voice_id, "wiki-clone:probe");
}

#[test]
fn canonical_manifest_commercial_resolutions_clear_offline_asset_paths() {
    let manifest = OfflineVoiceManifest::canonical();
    assert!(manifest.validate_all().is_ok());

    let mut cloned_count = 0usize;
    for speaker in manifest.speaker_ids() {
        let comm = resolve_voice_cue(&manifest, speaker, true).expect("commercial resolve");
        if comm.non_commercial_only {
            cloned_count += 1;
            assert!(comm.fallback_applied);
            assert_eq!(comm.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
            assert_eq!(comm.offline_asset_path, None);
            assert!(comm.omnivoice_design_prompt.is_some());
        } else {
            assert!(!comm.fallback_applied);
            assert_eq!(comm.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
        }
    }
    assert!(cloned_count >= 1);
}

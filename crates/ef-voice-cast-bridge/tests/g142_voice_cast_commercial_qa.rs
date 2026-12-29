//! G142.43 QA test suite for `ef-voice-cast-bridge`:
//! - Commercial vs NonCommercial `.ogg`-cloned voice licensing gate
//! - Fail-closed fallback to canonical Aha narrator UUID (`00613a3b-6460-4b4c-81df-13b06418310e`)
//! - Missing/malformed manifest & unsafe offline path rejection
//! - Subtitle spoiler firewall and deterministic resolution/audit digests

#![forbid(unsafe_code)]

use ef_voice_cast_bridge::{
    CAST_SPOILER_BOOK_5A_INDEX, CAST_SPOILER_MARKER, CastAuditEntry, CastAuditError, CastRouteKind,
    CommercialCastInput, DEFAULT_FALLBACK_NARRATOR_ID, DistributionProfile, OfflineVoiceManifest,
    VoiceBridgeError, VoiceResolutionMode, audit_cast_batch,
    audit_cast_entry_commercial_and_spoiler, check_commercial_fallback_allowed_pure,
    evaluate_cast_gate_pure, is_valid_narrator_uuid_exact, resolve_commercial_cast_member,
    resolve_voice_cast_cue_showcase, resolve_voice_cue, resolve_voice_cue_for_profile,
    scrub_cast_metadata_spoiler, validate_design_prompt,
};

fn restricted_term() -> String {
    concat!("ni", "hi", "lux").to_owned()
}

fn valid_audit_entry(is_ogg_cloned: bool, fallback_uuid: &str) -> CastAuditEntry {
    CastAuditEntry {
        speaker_id: "march_7th".to_owned(),
        voice_id: "vb-march-7th-en-01".to_owned(),
        is_ogg_cloned,
        non_commercial_only: false,
        fallback_narrator_uuid: fallback_uuid.to_owned(),
        design_prompt: "bright soprano female voice, lively inquisitive rhythm".to_owned(),
        subtitle_lines: vec!["Stay sharp, trailblazers.".to_owned()],
    }
}

#[test]
fn canonical_manifest_commercial_vs_non_commercial_gate_and_fallback_uuid() {
    assert_eq!(
        DEFAULT_FALLBACK_NARRATOR_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let manifest = OfflineVoiceManifest::canonical();
    assert!(!manifest.is_empty());
    assert_eq!(manifest.validate_all(), Ok(()));

    for speaker in manifest.speaker_ids() {
        let nc =
            resolve_voice_cue_for_profile(&manifest, speaker, DistributionProfile::NonCommercial)
                .expect("non-commercial cue resolves");
        let com =
            resolve_voice_cue_for_profile(&manifest, speaker, DistributionProfile::Commercial)
                .expect("commercial cue resolves");

        if speaker == "narrator" {
            assert_eq!(nc.mode, VoiceResolutionMode::NativeNarrator);
            assert_eq!(com.mode, VoiceResolutionMode::NativeNarrator);
            assert_eq!(com.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
            assert!(!com.fallback_applied);
        } else {
            assert_eq!(nc.mode, VoiceResolutionMode::ClonedOfflineProfile);
            assert!(nc.offline_asset_path.is_some());
            assert!(!nc.fallback_applied);

            assert_eq!(com.mode, VoiceResolutionMode::OmniVoiceDesignFallback);
            assert_eq!(com.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
            assert!(com.offline_asset_path.is_none());
            assert!(com.fallback_applied);
            assert!(
                com.omnivoice_design_prompt
                    .as_deref()
                    .is_some_and(|p| !p.trim().is_empty())
            );
        }
    }
}

#[test]
fn ogg_cloned_voice_forces_non_commercial_and_commercial_fallback_deterministically() {
    let flags = evaluate_cast_gate_pure(DistributionProfile::Commercial, true, false, 0);
    assert!(!flags.selected_non_commercial);
    assert_eq!(flags.route_kind, CastRouteKind::CommercialNarratorFallback);
    assert_eq!(
        flags.resolved_fallback_len,
        DEFAULT_FALLBACK_NARRATOR_ID.len()
    );

    let input = CommercialCastInput {
        speaker_id: "stelle".to_owned(),
        display_name: "Stelle".to_owned(),
        source_ref: "local_mirror/vo/stelle_line01.OGG".to_owned(),
        non_commercial_only: false,
        design_prompt: "   ".to_owned(),
        fallback_narrator_uuid: "   ".to_owned(),
    };

    let com_a = resolve_commercial_cast_member(&input, DistributionProfile::Commercial, 1);
    let com_b = resolve_commercial_cast_member(&input, DistributionProfile::Commercial, 1);
    assert_eq!(com_a, com_b);
    assert!(com_a.non_commercial_only);
    assert_eq!(com_a.route_kind, CastRouteKind::CommercialNarratorFallback);
    assert_eq!(com_a.active_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(com_a.fallback_narrator_uuid, DEFAULT_FALLBACK_NARRATOR_ID);
    assert!(!com_a.design_prompt.trim().is_empty());
    assert_eq!(com_a.resolution_digest_hex.len(), 16);

    let nc = resolve_commercial_cast_member(&input, DistributionProfile::NonCommercial, 1);
    assert!(nc.non_commercial_only);
    assert_eq!(nc.route_kind, CastRouteKind::PrimaryDirect);
    assert_eq!(nc.active_voice_id, "wiki-clone:stelle");
    assert_ne!(nc.resolution_digest_hex, com_a.resolution_digest_hex);
}

#[test]
fn cast_audit_fails_closed_on_bad_uuid_prompt_fallback_and_subtitles() {
    assert!(is_valid_narrator_uuid_exact(DEFAULT_FALLBACK_NARRATOR_ID));
    for bad_uuid in [
        "",
        "not-a-uuid",
        "00613a3b64604b4c81df13b06418310e",
        "00613a3b-6460-4b4c-81df-13b06418310g",
        "00613a3b-6460-4b4c-81df-13b06418310e0",
    ] {
        assert!(!is_valid_narrator_uuid_exact(bad_uuid));
        let entry = valid_audit_entry(true, bad_uuid);
        assert!(matches!(
            audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 1, &entry),
            Err(CastAuditError::InvalidFallbackUuid { .. })
        ));
    }

    assert!(validate_design_prompt("").is_err());
    assert!(validate_design_prompt("short").is_err());
    assert!(validate_design_prompt(&"a".repeat(513)).is_err());
    assert!(validate_design_prompt("warm \u{2014} narrator").is_err());
    assert!(validate_design_prompt("warm\tvoice prompt").is_err());
    assert_eq!(validate_design_prompt("12345678"), Ok(8));

    let wrong_fb_uuid = "11111111-2222-3333-4444-555555555555";
    assert!(!check_commercial_fallback_allowed_pure(true, true, false));
    assert!(check_commercial_fallback_allowed_pure(true, true, true));
    let wrong_fb_entry = valid_audit_entry(true, wrong_fb_uuid);
    assert!(matches!(
        audit_cast_entry_commercial_and_spoiler(
            DistributionProfile::Commercial,
            1,
            &wrong_fb_entry
        ),
        Err(CastAuditError::CommercialFallbackRequired { .. })
    ));
    // NonCommercial accepts non-canonical fallback UUID when syntax is valid.
    assert!(
        audit_cast_entry_commercial_and_spoiler(
            DistributionProfile::NonCommercial,
            1,
            &wrong_fb_entry
        )
        .is_ok()
    );

    let ok_entry = valid_audit_entry(true, DEFAULT_FALLBACK_NARRATOR_ID);
    let batch_a = audit_cast_batch(
        DistributionProfile::Commercial,
        1,
        std::slice::from_ref(&ok_entry),
    )
    .expect("valid commercial audit batch");
    let batch_b = audit_cast_batch(
        DistributionProfile::Commercial,
        1,
        std::slice::from_ref(&ok_entry),
    )
    .expect("deterministic repeat batch");
    assert_eq!(batch_a, batch_b);
    assert!(batch_a[0].fallback_applied);
    assert_eq!(batch_a[0].effective_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(batch_a[0].audit_digest_hex.len(), 16);

    // Book 1-4B blocks plain and bidi-reversed spoiler subtitles; Book 5A unlocks.
    let reversed: String = restricted_term().chars().rev().collect();
    let rlo_line = ["\u{202E}", reversed.as_str(), "\u{202C}"].concat();
    let (scrubbed, hit) = scrub_cast_metadata_spoiler(&rlo_line, 4);
    assert!(hit);
    assert_eq!(scrubbed, CAST_SPOILER_MARKER);

    let mut leaky = valid_audit_entry(false, DEFAULT_FALLBACK_NARRATOR_ID);
    leaky.subtitle_lines.push(rlo_line);
    assert!(matches!(
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 4, &leaky),
        Err(CastAuditError::SpoilerLeakInSubtitle {
            book_index: 4,
            line_index: 1,
            ..
        })
    ));
    assert!(
        audit_cast_entry_commercial_and_spoiler(
            DistributionProfile::Commercial,
            CAST_SPOILER_BOOK_5A_INDEX,
            &leaky
        )
        .is_ok()
    );
}

#[test]
fn missing_speaker_malformed_paths_and_blank_fallbacks_fail_closed() {
    let mut manifest = OfflineVoiceManifest::new();
    assert!(matches!(
        resolve_voice_cue(&manifest, "unknown_speaker", true),
        Err(VoiceBridgeError::MissingSpeaker { .. })
    ));

    for bad_url in [
        "http://example.invalid/voice.ogg",
        "https://example.invalid/voice.ogg",
        "ftp://example.invalid/voice.ogg",
        "file:///etc/passwd",
        "ws://localhost:8080/audio",
        "data:audio/wav;base64,AAAA",
    ] {
        let mut p = ef_voice_cast_bridge::VoiceProfileRef::new(
            "bad_net",
            "Bad Net",
            "vb-net",
            true,
            "clear neutral studio voice",
        )
        .with_offline_asset_path(bad_url);
        p.fallback_narrator_id = DEFAULT_FALLBACK_NARRATOR_ID.to_owned();
        manifest.insert(p);
        assert!(matches!(
            resolve_voice_cue(&manifest, "bad_net", true),
            Err(VoiceBridgeError::NetworkResolutionForbidden { .. })
        ));
    }

    for bad_path in [
        "",
        "   ",
        "voices/a\0b.zip",
        "voices/a\nb.zip",
        "voices\\stelle.zip",
        "/abs/stelle.zip",
        "C:/voices/stelle.zip",
        "voices/../secret.zip",
    ] {
        let p = ef_voice_cast_bridge::VoiceProfileRef::new(
            "bad_path",
            "Bad Path",
            "vb-path",
            true,
            "clear neutral studio voice",
        )
        .with_offline_asset_path(bad_path);
        manifest.insert(p);
        assert!(matches!(
            resolve_voice_cue(&manifest, "bad_path", false),
            Err(VoiceBridgeError::InvalidAssetPath { .. })
        ));
    }

    // Missing offline asset path fails under NonCommercial.
    let no_asset = ef_voice_cast_bridge::VoiceProfileRef::new(
        "no_asset",
        "No Asset",
        "vb-none",
        true,
        "clear neutral studio voice",
    );
    manifest.insert(no_asset);
    assert!(matches!(
        resolve_voice_cue(&manifest, "no_asset", false),
        Err(VoiceBridgeError::MissingAssetPath { .. })
    ));

    // Empty design prompt fails under Commercial.
    let blank_prompt = ef_voice_cast_bridge::VoiceProfileRef::new(
        "blank_prompt",
        "Blank Prompt",
        "vb-blank",
        true,
        "   ",
    )
    .with_offline_asset_path("local_mirror/voices/blank.voicebox.zip");
    manifest.insert(blank_prompt);
    assert!(matches!(
        resolve_voice_cue(&manifest, "blank_prompt", true),
        Err(VoiceBridgeError::EmptyDesignPrompt { .. })
    ));

    // Empty fallback UUID on both profile and manifest fails under Commercial.
    manifest.default_narrator_id = "   ".to_owned();
    let no_fallback = ef_voice_cast_bridge::VoiceProfileRef::new(
        "no_fb",
        "No Fallback",
        "vb-nofb",
        true,
        "clear neutral studio voice",
    )
    .with_fallback_narrator_id("")
    .with_offline_asset_path("local_mirror/voices/nofb.voicebox.zip");
    manifest.insert(no_fallback);
    assert!(matches!(
        resolve_voice_cue(&manifest, "no_fb", true),
        Err(VoiceBridgeError::MissingFallbackNarrator { .. })
    ));
}

#[test]
fn voice_cast_showcase_report_is_deterministic_and_monotonic() {
    let report_a = resolve_voice_cast_cue_showcase();
    let report_b = resolve_voice_cast_cue_showcase();
    assert_eq!(report_a, report_b);
    assert!(report_a.timeline_monotonic);
    assert!(report_a.commercial_fallback_count >= 1);
    assert!(report_a.timeline_end_ms > 0);
    for cue in &report_a.commercial_resolutions {
        assert_eq!(cue.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
        assert!(cue.omnivoice_design_prompt.is_some());
    }
}

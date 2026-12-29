#![forbid(unsafe_code)]

use ef_voice_cast_bridge::{
    CAST_SPOILER_MARKER, CastAuditEntry, CastAuditError, DEFAULT_FALLBACK_NARRATOR_ID,
    DistributionProfile, NonVerbalTag, OfflineVoiceManifest, VoiceBridgeError, VoiceProfileRef,
    audit_cast_entry_commercial_and_spoiler, resolve_voice_cue_for_profile,
    scrub_cast_metadata_spoiler,
};

#[test]
fn spoiler_firewall_blocks_alm_rlm_rle_bidi_and_uppercase_homoglyphs() {
    let reversed = ["xu", "lihin"].concat();
    for (label, bidi) in [
        ("ALM", "\u{061C}"),
        ("RLM", "\u{200F}"),
        ("RLE", "\u{202B}"),
        ("RLO", "\u{202E}"),
        ("RLI", "\u{2067}"),
    ] {
        let payload = format!("Echo of {bidi}{reversed}");
        let (scrubbed, redacted) = scrub_cast_metadata_spoiler(&payload, 4);
        assert!(redacted, "{label} BiDi reversal bypassed spoiler firewall");
        assert_eq!(scrubbed, CAST_SPOILER_MARKER);

        let entry = CastAuditEntry {
            speaker_id: "stelle".to_owned(),
            voice_id: "wiki-clone:stelle".to_owned(),
            is_ogg_cloned: true,
            non_commercial_only: true,
            fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
            design_prompt: "grounded deadpan alto, calm dry cadence".to_owned(),
            subtitle_lines: vec![payload],
        };
        assert!(matches!(
            audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 4, &entry),
            Err(CastAuditError::SpoilerLeakInSubtitle { .. })
        ));
    }

    // Cyrillic uppercase H (U+041D) and Greek uppercase I/X/H/N/Y homoglyphs.
    let cyr_upper_h = concat!("n", "i", "\u{041D}", "i", "l", "u", "x");
    let greek_upper = concat!(
        "\u{039D}", "\u{0399}", "\u{0397}", "i", "l", "\u{03A5}", "\u{03A7}"
    );
    for (label, payload) in [("cyr_upper_h", cyr_upper_h), ("greek_upper", greek_upper)] {
        let (scrubbed, redacted) = scrub_cast_metadata_spoiler(payload, 4);
        assert!(redacted, "{label} homoglyph bypassed spoiler firewall");
        assert_eq!(scrubbed, CAST_SPOILER_MARKER);
    }

    // Book 5A unlocks cleanly and strips non-ASCII controls.
    let (late_scrubbed, late_redacted) =
        scrub_cast_metadata_spoiler(&format!("\u{200F}{reversed}"), 5);
    assert!(!late_redacted);
    assert!(late_scrubbed.is_ascii());
}

#[test]
fn asset_path_validation_blocks_whitespace_abs_drive_control_and_schemes() {
    for bad_net in [
        "s3://bucket/voice.zip",
        "smb://server/share/voice.zip",
        "  https://example.invalid/voice.zip",
        "data:audio/wav;base64,AAAA",
    ] {
        let mut manifest = OfflineVoiceManifest::new();
        manifest.insert(
            VoiceProfileRef::new(
                "stelle",
                "Stelle",
                "vb-stelle",
                true,
                "calm grounded deadpan alto voice",
            )
            .with_offline_asset_path(bad_net),
        );
        assert!(
            matches!(
                resolve_voice_cue_for_profile(
                    &manifest,
                    "stelle",
                    DistributionProfile::NonCommercial
                ),
                Err(VoiceBridgeError::NetworkResolutionForbidden { .. })
            ),
            "expected NetworkResolutionForbidden for '{bad_net}'"
        );
    }

    for bad_path in [
        "  /etc/passwd",
        "  C:\\windows\\system32\\voice.wav",
        "  ../escape/voice.zip",
        "local_mirror/voices/\nnewline.zip",
        "local_mirror/voices/\ttab.zip",
        "local_mirror/voices/nul\0byte.zip",
    ] {
        let mut manifest = OfflineVoiceManifest::new();
        manifest.insert(
            VoiceProfileRef::new(
                "stelle",
                "Stelle",
                "vb-stelle",
                true,
                "calm grounded deadpan alto voice",
            )
            .with_offline_asset_path(bad_path),
        );
        assert!(
            matches!(
                resolve_voice_cue_for_profile(
                    &manifest,
                    "stelle",
                    DistributionProfile::NonCommercial
                ),
                Err(VoiceBridgeError::InvalidAssetPath { .. })
            ),
            "expected InvalidAssetPath for '{bad_path:?}'"
        );
    }
}

#[test]
fn pause_marker_rejects_signed_or_non_digit_values() {
    assert_eq!(
        NonVerbalTag::parse_marker("[pause:250ms]"),
        Some(NonVerbalTag::PauseMs(250))
    );
    assert_eq!(NonVerbalTag::parse_marker("[pause:+250ms]"), None);
    assert_eq!(NonVerbalTag::parse_marker("[pause:-50ms]"), None);
    assert_eq!(NonVerbalTag::parse_marker("[pause:ms]"), None);
}

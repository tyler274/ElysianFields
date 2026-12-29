#![forbid(unsafe_code)]

use ef_voice_cast_bridge::{
    CAST_SPOILER_MARKER, CastAuditEntry, CastAuditError, CastRouteKind, CommercialCastInput,
    DEFAULT_FALLBACK_NARRATOR_ID, DistributionProfile, OfflineVoiceManifest, VoiceBridgeError,
    VoiceProfileRef, audit_cast_entry_commercial_and_spoiler, resolve_commercial_cast_member,
    resolve_voice_cue_for_profile, scrub_cast_metadata_spoiler,
};

fn gated_token() -> String {
    concat!("ni", "hi", "lux").to_owned()
}

#[test]
fn offline_asset_path_rejects_invisible_and_bidi_format_chars() {
    let spoofed_paths = [
        "local_mirror/\u{202E}voices/stelle.voicebox.zip",
        "local_mirror/.\u{200B}./voices/stelle.voicebox.zip",
        "local_mirror/voices/\u{FEFF}stelle.voicebox.zip",
        "local_mirror/voices/stelle\u{061C}.voicebox.zip",
    ];
    for path in spoofed_paths {
        let mut manifest = OfflineVoiceManifest::new();
        manifest.insert(
            VoiceProfileRef::new(
                "stelle",
                "Stelle",
                "vb-stelle-en-01",
                true,
                "calm deadpan alto",
            )
            .with_offline_asset_path(path),
        );
        let err =
            resolve_voice_cue_for_profile(&manifest, "stelle", DistributionProfile::NonCommercial)
                .expect_err("invisible/bidi asset path must be rejected");
        assert!(matches!(err, VoiceBridgeError::InvalidAssetPath { .. }));
    }
}

#[test]
fn commercial_wiki_ogg_clone_always_routes_to_canonical_narrator() {
    let input = CommercialCastInput {
        speaker_id: "march_7th".to_owned(),
        display_name: "March 7th".to_owned(),
        source_ref: "local_mirror/ogg/march_7th_sample.OGG".to_owned(),
        non_commercial_only: false,
        design_prompt: "   ".to_owned(),
        fallback_narrator_uuid: String::new(),
    };

    let resolved = resolve_commercial_cast_member(&input, DistributionProfile::Commercial, 1);
    assert!(resolved.non_commercial_only);
    assert_eq!(
        resolved.route_kind,
        CastRouteKind::CommercialNarratorFallback
    );
    assert_eq!(resolved.active_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(
        resolved.fallback_narrator_uuid,
        DEFAULT_FALLBACK_NARRATOR_ID
    );
    assert!(!resolved.design_prompt.trim().is_empty());
}

#[test]
fn early_book_spoiler_scrubber_and_cast_audit_redact_obfuscated_names() {
    let token = gated_token();
    let reversed: String = token.chars().rev().collect();
    let bidi = format!("\u{202E}{reversed}");
    let (redacted, hit) = scrub_cast_metadata_spoiler(&bidi, 4);
    assert!(hit);
    assert_eq!(redacted, CAST_SPOILER_MARKER);

    let (clean, hit_book5) = scrub_cast_metadata_spoiler(&token, 5);
    assert!(!hit_book5);
    assert_eq!(clean, token);

    let err = audit_cast_entry_commercial_and_spoiler(
        DistributionProfile::Commercial,
        2,
        &CastAuditEntry {
            speaker_id: "narrator".to_owned(),
            voice_id: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
            is_ogg_cloned: false,
            non_commercial_only: false,
            fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
            design_prompt: "wry studio baritone with balanced pacing".to_owned(),
            subtitle_lines: vec![format!("Aeon {token}")],
        },
    )
    .expect_err("book 2 subtitle leak must fail closed");
    assert!(matches!(
        err,
        CastAuditError::SpoilerLeakInSubtitle {
            book_index: 2,
            line_index: 0,
            ..
        }
    ));

    let ok_book5 = audit_cast_entry_commercial_and_spoiler(
        DistributionProfile::Commercial,
        5,
        &CastAuditEntry {
            speaker_id: "stelle".to_owned(),
            voice_id: "vb-stelle-en-01".to_owned(),
            is_ogg_cloned: true,
            non_commercial_only: true,
            fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
            design_prompt: "calm deadpan alto voice with dry wit".to_owned(),
            subtitle_lines: vec![format!("Aeon {token}")],
        },
    )
    .expect("book 5 allows reveal with commercial narrator fallback");
    assert!(ok_book5.fallback_applied);
    assert_eq!(ok_book5.effective_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);
}

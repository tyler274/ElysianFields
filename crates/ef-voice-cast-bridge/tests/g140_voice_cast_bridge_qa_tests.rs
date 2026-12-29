#![forbid(unsafe_code)]

use ef_voice_cast_bridge::{
    CAST_AUDIT_KANI_HARNESS_COUNT, CAST_FALLBACK_KANI_HARNESS_COUNT, CAST_SPOILER_BOOK_5A_INDEX,
    CAST_SPOILER_MARKER, CastAuditEntry, CastAuditError, CastRouteKind, CommercialCastInput,
    DEFAULT_FALLBACK_NARRATOR_ID, DistributionProfile, MAX_DESIGN_PROMPT_BYTES,
    MIN_DESIGN_PROMPT_BYTES, OfflineVoiceManifest, VoiceCastBridgeReport, audit_cast_batch,
    audit_cast_entry_commercial_and_spoiler, check_commercial_fallback_allowed_pure,
    is_design_prompt_len_valid_pure, is_valid_narrator_uuid_exact, resolve_commercial_cast_member,
    resolve_voice_cast_cue_showcase, resolve_voice_cue_for_profile, validate_subtitle_timeline,
};

#[test]
fn commercial_vs_noncommercial_fallback_gating_and_narrator_uuid_lock() {
    assert_eq!(
        DEFAULT_FALLBACK_NARRATOR_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(is_valid_narrator_uuid_exact(DEFAULT_FALLBACK_NARRATOR_ID));
    assert!(is_valid_narrator_uuid_exact(
        "11111111-2222-3333-4444-555555555555"
    ));
    assert!(!is_valid_narrator_uuid_exact("not-a-uuid"));
    assert!(!is_valid_narrator_uuid_exact(""));
    assert_eq!(CAST_FALLBACK_KANI_HARNESS_COUNT, 2);
    assert_eq!(CAST_AUDIT_KANI_HARNESS_COUNT, 2);

    assert!(check_commercial_fallback_allowed_pure(true, true, true));
    assert!(!check_commercial_fallback_allowed_pure(true, true, false));
    assert!(check_commercial_fallback_allowed_pure(true, false, false));
    assert!(check_commercial_fallback_allowed_pure(false, true, false));

    let cast_input = CommercialCastInput {
        speaker_id: "dan_heng".to_owned(),
        display_name: "Dan Heng".to_owned(),
        source_ref: "mirror/voice/dan_heng_01.ogg".to_owned(),
        non_commercial_only: false,
        design_prompt: "composed scholarly baritone, measured cadence, dry clarity".to_owned(),
        fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
    };
    let comm_a = resolve_commercial_cast_member(&cast_input, DistributionProfile::Commercial, 1);
    let comm_b = resolve_commercial_cast_member(&cast_input, DistributionProfile::Commercial, 1);
    assert_eq!(comm_a.resolution_digest_hex, comm_b.resolution_digest_hex);
    assert_eq!(comm_a.resolution_digest_hex.len(), 16);
    assert!(comm_a.non_commercial_only);
    assert_eq!(comm_a.route_kind, CastRouteKind::CommercialNarratorFallback);
    assert_eq!(comm_a.active_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);

    let non_comm =
        resolve_commercial_cast_member(&cast_input, DistributionProfile::NonCommercial, 1);
    assert_eq!(non_comm.route_kind, CastRouteKind::PrimaryDirect);
    assert_eq!(non_comm.active_voice_id, "wiki-clone:dan_heng");

    let entry = CastAuditEntry {
        speaker_id: "stelle".to_owned(),
        voice_id: "wiki-clone:stelle".to_owned(),
        is_ogg_cloned: true,
        non_commercial_only: true,
        fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
        design_prompt: "grounded deadpan alto, calm dry cadence, studio clarity".to_owned(),
        subtitle_lines: vec!["Checking the trash can.".to_owned()],
    };
    let audit_comm =
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 1, &entry)
            .expect("commercial audit passes with valid fallback");
    assert!(audit_comm.fallback_applied);
    assert_eq!(audit_comm.effective_voice_id, DEFAULT_FALLBACK_NARRATOR_ID);

    let audit_nc =
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::NonCommercial, 1, &entry)
            .expect("non-commercial audit allows clone");
    assert!(!audit_nc.fallback_applied);
    assert_eq!(audit_nc.effective_voice_id, "wiki-clone:stelle");

    let mut bad_uuid = entry.clone();
    bad_uuid.fallback_narrator_uuid = "00000000-0000-0000-0000-000000000000".to_owned();
    assert_eq!(
        audit_cast_entry_commercial_and_spoiler(DistributionProfile::Commercial, 1, &bad_uuid),
        Err(CastAuditError::CommercialFallbackRequired {
            speaker_id: "stelle".to_owned(),
        })
    );
}

#[test]
fn manifest_validation_design_prompt_bounds_and_spoiler_firewall() {
    let manifest = OfflineVoiceManifest::canonical();
    assert!(!manifest.is_empty());
    assert!(manifest.validate_all().is_ok());

    for speaker in manifest.speaker_ids() {
        let nc =
            resolve_voice_cue_for_profile(&manifest, speaker, DistributionProfile::NonCommercial)
                .expect("resolve non-commercial");
        let comm =
            resolve_voice_cue_for_profile(&manifest, speaker, DistributionProfile::Commercial)
                .expect("resolve commercial");
        assert!(nc.resolved_profile_id.is_ascii());
        assert!(comm.resolved_profile_id.is_ascii());
        if nc.non_commercial_only {
            assert!(comm.fallback_applied);
            assert_eq!(comm.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
        }
    }

    assert!(!is_design_prompt_len_valid_pure(0));
    assert!(!is_design_prompt_len_valid_pure(
        MIN_DESIGN_PROMPT_BYTES - 1
    ));
    assert!(is_design_prompt_len_valid_pure(MIN_DESIGN_PROMPT_BYTES));
    assert!(is_design_prompt_len_valid_pure(MAX_DESIGN_PROMPT_BYTES));
    assert!(!is_design_prompt_len_valid_pure(
        MAX_DESIGN_PROMPT_BYTES + 1
    ));

    let gated_token = ["ni", "hilux"].concat();
    let spoiler_input = CommercialCastInput {
        speaker_id: "narrator".to_owned(),
        display_name: format!("Alias {gated_token}"),
        source_ref: "procedural/narrator.wav".to_owned(),
        non_commercial_only: false,
        design_prompt: "warm cosmic storyteller baritone".to_owned(),
        fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
    };
    let early = resolve_commercial_cast_member(
        &spoiler_input,
        DistributionProfile::Commercial,
        CAST_SPOILER_BOOK_5A_INDEX - 1,
    );
    assert_eq!(early.display_name, CAST_SPOILER_MARKER);
    assert!(early.spoiler_redactions >= 1);

    let late = resolve_commercial_cast_member(
        &spoiler_input,
        DistributionProfile::Commercial,
        CAST_SPOILER_BOOK_5A_INDEX,
    );
    assert_eq!(late.spoiler_redactions, 0);

    let batch_entry = CastAuditEntry {
        speaker_id: "stelle".to_owned(),
        voice_id: "wiki-clone:stelle".to_owned(),
        is_ogg_cloned: true,
        non_commercial_only: true,
        fallback_narrator_uuid: DEFAULT_FALLBACK_NARRATOR_ID.to_owned(),
        design_prompt: "grounded deadpan alto, calm dry cadence".to_owned(),
        subtitle_lines: vec![format!("Echo of {gated_token}.")],
    };
    assert!(matches!(
        audit_cast_batch(
            DistributionProfile::Commercial,
            CAST_SPOILER_BOOK_5A_INDEX - 1,
            std::slice::from_ref(&batch_entry),
        ),
        Err(CastAuditError::SpoilerLeakInSubtitle { .. })
    ));
    assert!(
        audit_cast_batch(
            DistributionProfile::Commercial,
            CAST_SPOILER_BOOK_5A_INDEX,
            &[batch_entry],
        )
        .is_ok()
    );
}

#[test]
fn showcase_determinism_subtitle_timeline_and_json_roundtrip() {
    let a = resolve_voice_cast_cue_showcase();
    let b = resolve_voice_cast_cue_showcase();
    assert_eq!(a, b);
    assert!(a.canonical_profile_count >= 4);
    assert!(a.commercial_fallback_count > 0);
    assert!(a.timeline_monotonic);
    assert!(validate_subtitle_timeline(&a.subtitle_timeline).is_ok());

    let json_a = serde_json::to_string(&a).expect("serialize showcase a");
    let json_b = serde_json::to_string(&b).expect("serialize showcase b");
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);

    let restored: VoiceCastBridgeReport =
        serde_json::from_str(&json_a).expect("deserialize showcase");
    assert_eq!(restored, a);
}

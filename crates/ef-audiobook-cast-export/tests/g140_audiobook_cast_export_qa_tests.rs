#![forbid(unsafe_code)]

//! Integration QA covering `non_commercial_only` voice licensing enforcement,
//! OmniVoice `design_prompt` gating, locked canonical narrator fallback UUID
//! (`00613a3b-6460-4b4c-81df-13b06418310e`), audio cue window bounds, and
//! deterministic `StudioSnapshotV1` showcase exports.

use ef_audio_playback_bridge::HsrAudioManifestBundle;
use ef_audiobook_cast_export::{
    AudiobookExportError, CANONICAL_NARRATOR_SPEAKER_ID, CANONICAL_NARRATOR_UUID,
    DistributionProfile, MAX_CUE_GAIN_BPS, VoiceRouteDecision, clamp_audio_cue_window_pure,
    clamp_cue_gain_bps_pure, enforce_cast_licensing, export_studio_snapshot, is_valid_uuid_shape,
    resolve_voice_route_pure, resolve_voice_uuid, run_audiobook_cast_export_showcase,
    validate_narrator_lock,
};

#[test]
fn non_commercial_only_gate_enforces_design_prompt_and_narrator_fallback() {
    assert_eq!(
        CANONICAL_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(is_valid_uuid_shape(CANONICAL_NARRATOR_UUID));
    assert!(!is_valid_uuid_shape("not-a-uuid"));

    // Pure voice routing decision matrix.
    assert_eq!(
        resolve_voice_route_pure(true, true, true),
        VoiceRouteDecision::RoutedToCanonicalFallback
    );
    assert_eq!(
        resolve_voice_route_pure(true, false, true),
        VoiceRouteDecision::ApprovedOriginal
    );
    assert_eq!(
        resolve_voice_route_pure(false, true, true),
        VoiceRouteDecision::ApprovedNonCommercialClone
    );
    assert_eq!(
        resolve_voice_route_pure(true, false, false),
        VoiceRouteDecision::RoutedToCanonicalFallback
    );

    let candidate_clone = "11111111-2222-3333-4444-555555555555";
    let (comm_uuid, comm_dec) =
        resolve_voice_uuid(DistributionProfile::Commercial, true, candidate_clone);
    assert_eq!(comm_uuid, CANONICAL_NARRATOR_UUID);
    assert_eq!(comm_dec, VoiceRouteDecision::RoutedToCanonicalFallback);

    let (noncomm_uuid, noncomm_dec) =
        resolve_voice_uuid(DistributionProfile::NonCommercial, true, candidate_clone);
    assert_eq!(noncomm_uuid, candidate_clone);
    assert_eq!(noncomm_dec, VoiceRouteDecision::ApprovedNonCommercialClone);

    let bundle = HsrAudioManifestBundle::embedded_default();
    let cast: Vec<_> = bundle.cast.values().cloned().collect();
    let narrator = validate_narrator_lock(&cast).expect("locked narrator present");
    assert_eq!(narrator.id, CANONICAL_NARRATOR_SPEAKER_ID);
    assert_eq!(narrator.voice_id, CANONICAL_NARRATOR_UUID);

    // Commercial enforcement substitutes every cloned voice with narrator UUID and
    // omits offline cloned asset paths while retaining design_prompt.
    let comm_audit = enforce_cast_licensing(&cast, DistributionProfile::Commercial)
        .expect("commercial audit passes with fallback");
    assert!(comm_audit.passed);
    assert!(comm_audit.cloned_count > 0);
    assert_eq!(
        comm_audit.fallback_substituted_count,
        comm_audit.cloned_count
    );
    for decision in comm_audit
        .decisions
        .iter()
        .filter(|d| d.non_commercial_only)
    {
        assert!(decision.fallback_applied);
        assert_eq!(decision.resolved_voice_id, CANONICAL_NARRATOR_UUID);
        assert!(decision.offline_asset_path.is_none());
        assert!(
            decision
                .omnivoice_design_prompt
                .as_deref()
                .is_some_and(|p| !p.trim().is_empty())
        );
    }

    // Missing design_prompt on a cloned voice fails closed under Commercial.
    let mut missing_prompt_cast = cast.clone();
    let cloned = missing_prompt_cast
        .iter_mut()
        .find(|e| e.is_cloned_voice())
        .expect("embedded bundle contains cloned voice");
    cloned.design_prompt.clear();
    let cloned_id = cloned.id.clone();
    assert_eq!(
        enforce_cast_licensing(&missing_prompt_cast, DistributionProfile::Commercial).unwrap_err(),
        AudiobookExportError::MissingDesignPrompt {
            speaker_id: cloned_id,
        }
    );

    // Wrong fallback UUID on a cloned voice fails closed under Commercial.
    let mut bad_fb_cast = cast;
    let cloned_fb = bad_fb_cast
        .iter_mut()
        .find(|e| e.is_cloned_voice())
        .expect("embedded bundle contains cloned voice");
    cloned_fb.fallback_voice_id = candidate_clone.to_owned();
    let cloned_fb_id = cloned_fb.id.clone();
    assert_eq!(
        enforce_cast_licensing(&bad_fb_cast, DistributionProfile::Commercial).unwrap_err(),
        AudiobookExportError::InvalidFallbackNarrator {
            speaker_id: cloned_fb_id,
            expected: CANONICAL_NARRATOR_UUID,
            actual: candidate_clone.to_owned(),
        }
    );
}

#[test]
fn audio_cue_window_and_gain_clamping_stay_in_bounds() {
    assert_eq!(clamp_cue_gain_bps_pure(u16::MAX), MAX_CUE_GAIN_BPS);
    let cue = clamp_audio_cue_window_pure(10_000, 8_000, 5_000, 15_000);
    assert_eq!(cue.offset_ms, 8_000);
    assert_eq!(cue.duration_ms, 2_000);
    assert_eq!(cue.end_ms, 10_000);
    assert_eq!(cue.gain_bps, MAX_CUE_GAIN_BPS);
    assert!(cue.clipped_or_adjusted);

    let fit = clamp_audio_cue_window_pure(10_000, 1_000, 2_000, 8_000);
    assert_eq!(fit.end_ms, 3_000);
    assert!(!fit.clipped_or_adjusted);
}

#[test]
fn commercial_snapshot_and_showcase_report_are_deterministic() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let snap = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial snapshot");
    snap.validate().expect("snapshot validates cleanly");
    assert_eq!(snap.narrator_voice_id, CANONICAL_NARRATOR_UUID);
    assert!(
        snap.cast_manifest
            .iter()
            .filter(|m| m.non_commercial_only)
            .all(|m| m.fallback_applied
                && m.voice_id == CANONICAL_NARRATOR_UUID
                && m.offline_asset_path.is_none())
    );

    let r1 = run_audiobook_cast_export_showcase();
    let r2 = run_audiobook_cast_export_showcase();
    assert_eq!(r1, r2);
    assert!(r1.all_invariants_passed);
    assert_eq!(r1.manifest_sha256_commercial, r2.manifest_sha256_commercial);
    assert_eq!(
        r1.manifest_sha256_non_commercial,
        r2.manifest_sha256_non_commercial
    );
}

//! G141.56 QA integration tests for `ef-audiobook-cast-export`.
//!
//! Covers `non_commercial_only` licensing enforcement, canonical narrator UUID
//! lock (`00613a3b-6460-4b4c-81df-13b06418310e`), pure voice route and audio cue
//! clamping bounds, Commercial/NonCommercial snapshot checksum integrity, and
//! deterministic showcase digests.

#![forbid(unsafe_code)]

use ef_audio_playback_bridge::{CastManifestEntry, HsrAudioManifestBundle};
use ef_audiobook_cast_export::{
    AudiobookExportError, CANONICAL_NARRATOR_UUID, DistributionProfile, MAX_CUE_GAIN_BPS,
    VoiceRouteDecision, clamp_audio_cue_window_pure, clamp_cue_gain_bps_pure,
    enforce_cast_licensing, export_studio_snapshot, is_valid_uuid_shape, resolve_voice_route_pure,
    resolve_voice_uuid, run_audiobook_cast_export_showcase, validate_narrator_lock,
};

const EXPECTED_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn sample_cast() -> Vec<CastManifestEntry> {
    HsrAudioManifestBundle::embedded_default()
        .cast
        .values()
        .cloned()
        .collect()
}

#[test]
fn narrator_lock_and_commercial_gate_fail_closed_on_invalid_or_cloned_voices() {
    assert_eq!(CANONICAL_NARRATOR_UUID, EXPECTED_NARRATOR_UUID);
    assert!(is_valid_uuid_shape(EXPECTED_NARRATOR_UUID));
    assert!(!is_valid_uuid_shape("not-a-uuid"));
    assert!(!is_valid_uuid_shape("00613a3b_6460_4b4c_81df_13b06418310e"));

    let mut cast = sample_cast();
    let _ = validate_narrator_lock(&cast).expect("embedded narrator lock valid");

    // Marking the canonical narrator non-commercial fails closed.
    if let Some(narrator) = cast.iter_mut().find(|c| c.id == "narrator") {
        narrator.non_commercial_only = true;
    }
    assert!(matches!(
        validate_narrator_lock(&cast),
        Err(AudiobookExportError::NarratorMarkedNonCommercial { .. })
    ));

    // Unbacked cloned voice without design_prompt fails closed under Commercial.
    let mut unbacked = sample_cast();
    unbacked.push(CastManifestEntry {
        id: "qa_unbacked_clone".to_owned(),
        canonical_name: "QA Unbacked Clone".to_owned(),
        voice_id: "11111111-2222-3333-4444-555555555555".to_owned(),
        voice_type: "cloned".to_owned(),
        non_commercial_only: true,
        design_prompt: "   ".to_owned(),
        fallback_voice_id: EXPECTED_NARRATOR_UUID.to_owned(),
        fallback_voice_name: "Narrator Fallback".to_owned(),
        style: "qa".to_owned(),
        avatar_path: None,
    });
    assert!(matches!(
        enforce_cast_licensing(&unbacked, DistributionProfile::Commercial),
        Err(AudiobookExportError::MissingDesignPrompt { speaker_id })
            if speaker_id == "qa_unbacked_clone"
    ));

    // Bad fallback UUID on a cloned voice also fails closed under Commercial.
    if let Some(last) = unbacked.last_mut() {
        last.design_prompt = "warm neutral voice".to_owned();
        last.fallback_voice_id = "99999999-2222-3333-4444-555555555555".to_owned();
    }
    assert!(matches!(
        enforce_cast_licensing(&unbacked, DistributionProfile::Commercial),
        Err(AudiobookExportError::InvalidFallbackNarrator { speaker_id, .. })
            if speaker_id == "qa_unbacked_clone"
    ));

    // Valid backed clone routes to canonical narrator UUID under Commercial and retains clone under NonCommercial.
    if let Some(last) = unbacked.last_mut() {
        last.fallback_voice_id = EXPECTED_NARRATOR_UUID.to_owned();
    }
    let comm = enforce_cast_licensing(&unbacked, DistributionProfile::Commercial)
        .expect("commercial audit passes with fallback");
    let comm_entry = comm
        .decisions
        .iter()
        .find(|d| d.speaker_id == "qa_unbacked_clone")
        .expect("clone entry present");
    assert!(comm_entry.fallback_applied);
    assert_eq!(comm_entry.resolved_voice_id, EXPECTED_NARRATOR_UUID);
    assert!(comm_entry.offline_asset_path.is_none());

    let non_comm = enforce_cast_licensing(&unbacked, DistributionProfile::NonCommercial)
        .expect("non-commercial audit passes");
    let nc_entry = non_comm
        .decisions
        .iter()
        .find(|d| d.speaker_id == "qa_unbacked_clone")
        .expect("clone entry present");
    assert!(!nc_entry.fallback_applied);
    assert_eq!(
        nc_entry.resolved_voice_id,
        "11111111-2222-3333-4444-555555555555"
    );
}

#[test]
fn pure_voice_routing_and_audio_cue_bounds_never_overflow_or_leak() {
    let clone_uuid = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
    assert_eq!(
        resolve_voice_route_pure(true, true, true),
        VoiceRouteDecision::RoutedToCanonicalFallback
    );
    assert_eq!(
        resolve_voice_route_pure(false, true, true),
        VoiceRouteDecision::ApprovedNonCommercialClone
    );
    assert_eq!(
        resolve_voice_route_pure(true, false, false),
        VoiceRouteDecision::RoutedToCanonicalFallback
    );

    let (uuid_comm, dec_comm) =
        resolve_voice_uuid(DistributionProfile::Commercial, true, clone_uuid);
    assert_eq!(uuid_comm, EXPECTED_NARRATOR_UUID);
    assert_eq!(dec_comm, VoiceRouteDecision::RoutedToCanonicalFallback);

    let (uuid_bad, dec_bad) =
        resolve_voice_uuid(DistributionProfile::NonCommercial, false, "invalid-uuid");
    assert_eq!(uuid_bad, EXPECTED_NARRATOR_UUID);
    assert_eq!(dec_bad, VoiceRouteDecision::RoutedToCanonicalFallback);

    assert_eq!(clamp_cue_gain_bps_pure(u16::MAX), MAX_CUE_GAIN_BPS);
    let clamped = clamp_audio_cue_window_pure(10_000, u64::MAX, u64::MAX, u16::MAX);
    assert_eq!(clamped.offset_ms, 10_000);
    assert_eq!(clamped.duration_ms, 0);
    assert_eq!(clamped.end_ms, 10_000);
    assert_eq!(clamped.gain_bps, MAX_CUE_GAIN_BPS);
    assert!(clamped.clipped_or_adjusted);

    let exact = clamp_audio_cue_window_pure(10_000, 2_000, 3_000, 8_000);
    assert_eq!(exact.end_ms, 5_000);
    assert!(!exact.clipped_or_adjusted);
}

#[test]
fn studio_snapshot_and_showcase_digests_are_deterministic_and_tamper_evident() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let snap_a = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial snapshot a");
    let snap_b = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial snapshot b");
    assert_eq!(snap_a.manifest_sha256, snap_b.manifest_sha256);
    assert_eq!(snap_a, snap_b);
    snap_a.verify_checksum().expect("valid checksum");

    let mut tampered = snap_a.clone();
    tampered.narrator_name = "tampered".to_owned();
    assert!(tampered.verify_checksum().is_err());

    let rep_a = run_audiobook_cast_export_showcase();
    let rep_b = run_audiobook_cast_export_showcase();
    assert!(rep_a.all_invariants_passed);
    assert_eq!(rep_a.narrator_voice_id, EXPECTED_NARRATOR_UUID);
    assert_eq!(
        rep_a.manifest_sha256_commercial,
        rep_b.manifest_sha256_commercial
    );
    assert_eq!(
        rep_a.manifest_sha256_non_commercial,
        rep_b.manifest_sha256_non_commercial
    );
    assert_ne!(
        rep_a.manifest_sha256_commercial,
        rep_a.manifest_sha256_non_commercial
    );
}

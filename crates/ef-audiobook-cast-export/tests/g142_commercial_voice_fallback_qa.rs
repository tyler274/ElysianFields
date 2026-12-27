//! Wave G142.24 QA tests for `ef-audiobook-cast-export`:
//! - Commercial fail-closed gating replacing every cloned `.ogg` voice with
//!   `00613a3b-6460-4b4c-81df-13b06418310e` and stripping offline asset paths.
//! - Tamper/injection validation across `offline_asset_path`, `stereo_pan`,
//!   `duck_db`, cue monotonicity, duplicate speakers, and Commercial flags.
//! - Narrator lock rejections and deterministic spoiler-clean JSON round-trip.

#![forbid(unsafe_code)]

use ef_audio_playback_bridge::{CastManifestEntry, HsrAudioManifestBundle};
use ef_audiobook_cast_export::{
    AudiobookExportError, CANONICAL_NARRATOR_UUID, DistributionProfile, StudioSnapshotV1,
    export_studio_snapshot, validate_narrator_lock,
};

const EXPECTED_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn reseal(mut snap: StudioSnapshotV1) -> StudioSnapshotV1 {
    snap.manifest_sha256 = snap.compute_payload_sha256().expect("compute sha256");
    snap
}

#[test]
fn commercial_export_substitutes_all_cloned_voices_and_strips_offline_paths() {
    assert_eq!(CANONICAL_NARRATOR_UUID, EXPECTED_NARRATOR_UUID);
    let bundle = HsrAudioManifestBundle::embedded_default();

    let comm = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial export");
    let non_comm = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::NonCommercial,
        None,
    )
    .expect("non-commercial export");

    let mut cloned_checked = 0usize;
    for member in &comm.cast_manifest {
        if member.non_commercial_only {
            cloned_checked += 1;
            assert!(member.fallback_applied);
            assert_eq!(member.voice_id, EXPECTED_NARRATOR_UUID);
            assert_eq!(member.voice_type, "omnivoice_design_fallback");
            assert!(member.offline_asset_path.is_none());
            assert!(
                member
                    .omnivoice_design_prompt
                    .as_deref()
                    .is_some_and(|p| !p.trim().is_empty())
            );
        }
    }
    assert!(
        cloned_checked > 0,
        "expected at least one cloned cast voice"
    );

    // Every chapter cue must resolve cleanly to the matching cast member voice_id.
    for cue in &comm.chapter_cues {
        let member = comm
            .cast_manifest
            .iter()
            .find(|m| m.speaker_id == cue.speaker_id)
            .expect("cast member exists");
        assert_eq!(cue.resolved_voice_id, member.voice_id);
        if member.non_commercial_only {
            assert_eq!(cue.resolved_voice_id, EXPECTED_NARRATOR_UUID);
        }
    }

    // NonCommercial mode retains original cloned voice IDs.
    let nc_clones_retained = non_comm
        .cast_manifest
        .iter()
        .filter(|m| m.non_commercial_only && !m.fallback_applied)
        .count();
    assert_eq!(nc_clones_retained, cloned_checked);
}

#[test]
fn snapshot_validation_rejects_unsafe_paths_bad_cues_and_commercial_leaks() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let base = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("base snapshot");
    base.validate().expect("base snapshot valid");

    // 1. Path traversal in offline_asset_path fails closed.
    let mut traversal = base.clone();
    traversal.cast_manifest[0].offline_asset_path = Some("local_mirror/../escape.zip".to_owned());
    assert!(reseal(traversal).validate().is_err());

    // 2. Network URL scheme in offline_asset_path fails closed.
    let mut net_url = base.clone();
    net_url.cast_manifest[0].offline_asset_path =
        Some("https://example.invalid/voice.zip".to_owned());
    assert!(reseal(net_url).validate().is_err());

    // 3. Out-of-range stereo_pan fails closed.
    let mut bad_pan = base.clone();
    bad_pan.chapter_cues[0].stereo_pan = 1.5;
    assert!(reseal(bad_pan).validate().is_err());

    // 4. Positive duck_db fails closed.
    let mut bad_duck = base.clone();
    bad_duck.stem_track_cues[0].duck_db = 3.0;
    assert!(reseal(bad_duck).validate().is_err());

    // 5. Inverted cue window (end_ms <= start_ms) fails closed.
    let mut bad_window = base.clone();
    let start = bad_window.chapter_cues[0].start_ms;
    bad_window.chapter_cues[0].end_ms = start;
    assert!(reseal(bad_window).validate().is_err());

    // 6. Overlapping cue start_ms < prev_end fails closed.
    if base.chapter_cues.len() >= 2 {
        let mut overlap = base.clone();
        overlap.chapter_cues[1].start_ms = 0;
        overlap.chapter_cues[1].end_ms = 100;
        assert!(reseal(overlap).validate().is_err());
    }

    // 7. Duplicate speaker_id fails closed.
    let mut dup = base.clone();
    let first_member = dup.cast_manifest[0].clone();
    dup.cast_manifest.push(first_member);
    assert!(reseal(dup).validate().is_err());

    // 8. Commercial cloned member with fallback_applied = false fails closed.
    let mut leak = base.clone();
    let clone_member = leak
        .cast_manifest
        .iter_mut()
        .find(|m| m.non_commercial_only)
        .expect("clone member present");
    clone_member.fallback_applied = false;
    assert!(matches!(
        reseal(leak).validate(),
        Err(AudiobookExportError::CommercialGateBlocked { .. })
    ));
}

#[test]
fn narrator_lock_rejects_missing_duplicate_and_mismatched_uuid() {
    assert!(matches!(
        validate_narrator_lock(&[]),
        Err(AudiobookExportError::MissingNarratorEntry)
    ));

    let bundle = HsrAudioManifestBundle::embedded_default();
    let cast: Vec<CastManifestEntry> = bundle.cast.values().cloned().collect();
    let narrator = cast
        .iter()
        .find(|c| c.id == "narrator")
        .expect("narrator present")
        .clone();

    let mut dup = cast.clone();
    dup.push(narrator.clone());
    assert!(matches!(
        validate_narrator_lock(&dup),
        Err(AudiobookExportError::InvalidManifest { .. })
    ));

    let mut bad_voice = vec![narrator.clone()];
    bad_voice[0].voice_id = "11111111-1111-1111-1111-111111111111".to_owned();
    assert!(matches!(
        validate_narrator_lock(&bad_voice),
        Err(AudiobookExportError::InvalidNarratorUuid { .. })
    ));

    let mut bad_fallback = vec![narrator];
    bad_fallback[0].fallback_voice_id = "22222222-2222-2222-2222-222222222222".to_owned();
    assert!(matches!(
        validate_narrator_lock(&bad_fallback),
        Err(AudiobookExportError::InvalidFallbackNarrator { .. })
    ));
}

#[test]
fn snapshot_json_roundtrips_deterministically_without_early_spoiler_leaks() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let restricted = ["ni", "hi", "lux"].concat();

    let comm = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial snapshot");
    let nc = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::NonCommercial,
        None,
    )
    .expect("non-commercial snapshot");

    assert_eq!(comm.manifest_sha256.len(), 64);
    assert_eq!(nc.manifest_sha256.len(), 64);
    assert_ne!(comm.manifest_sha256, nc.manifest_sha256);

    for snap in [&comm, &nc] {
        let json = snap.to_json_pretty().expect("serialize");
        assert!(
            !json.to_ascii_lowercase().contains(&restricted),
            "early-volume snapshot JSON must not leak gated v4.x token"
        );
        let decoded = StudioSnapshotV1::from_json(&json).expect("deserialize and validate");
        assert_eq!(decoded, *snap);
    }
}

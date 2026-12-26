//! Integration tests for `ef-audiobook-cast-export`.

use ef_audio_director::{AssetGateDisposition, CANONICAL_NARRATOR_FALLBACK_ID, db_to_linear};
use ef_audio_playback_bridge::{CastManifestEntry, HsrAudioManifestBundle, PronunciationEntry};
use ef_audiobook_cast_export::{
    AudiobookCastExportReport, AudiobookExportError, CANONICAL_NARRATOR_NAME,
    CANONICAL_NARRATOR_UUID, DistributionProfile, ExportPronunciationLexicon, LexiconGapKind,
    REPORT_SCHEMA_VERSION, STUDIO_SNAPSHOT_FORMAT_ID, STUDIO_SNAPSHOT_SCHEMA_VERSION,
    StudioSnapshotV1, enforce_cast_licensing, export_studio_snapshot, inspect_cast_licenses,
    run_audiobook_cast_export_showcase, run_audiobook_cast_export_showcase_json,
    validate_narrator_lock,
};
use ef_release_packager::{sha256_hex, verify_nist_vectors};
use ef_voice_cast_bridge::DEFAULT_FALLBACK_NARRATOR_ID;

fn sample_bundle() -> HsrAudioManifestBundle {
    HsrAudioManifestBundle::embedded_default()
}

fn clone_cast(bundle: &HsrAudioManifestBundle) -> Vec<CastManifestEntry> {
    bundle.cast.values().cloned().collect()
}

#[test]
fn studio_snapshot_v1_commercial_json_round_trip() {
    let bundle = sample_bundle();
    let snapshot = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial snapshot export should succeed");

    assert_eq!(snapshot.schema_version, STUDIO_SNAPSHOT_SCHEMA_VERSION);
    assert_eq!(snapshot.format, STUDIO_SNAPSHOT_FORMAT_ID);
    assert_eq!(
        snapshot.distribution_profile,
        DistributionProfile::Commercial
    );

    let json = snapshot.to_json_pretty().expect("serialize pretty JSON");
    let decoded = StudioSnapshotV1::from_json(&json).expect("round-trip JSON should validate");
    assert_eq!(decoded, snapshot);
}

#[test]
fn studio_snapshot_v1_non_commercial_json_round_trip() {
    let bundle = sample_bundle();
    let snapshot = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::NonCommercial,
        None,
    )
    .expect("non-commercial snapshot export should succeed");

    assert_eq!(
        snapshot.distribution_profile,
        DistributionProfile::NonCommercial
    );
    let json = snapshot.to_json_pretty().expect("serialize pretty JSON");
    let decoded = StudioSnapshotV1::from_json(&json).expect("round-trip JSON should validate");
    assert_eq!(decoded, snapshot);
}

#[test]
fn narrator_uuid_and_name_are_locked() {
    assert_eq!(
        CANONICAL_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(CANONICAL_NARRATOR_UUID, CANONICAL_NARRATOR_FALLBACK_ID);
    assert_eq!(CANONICAL_NARRATOR_UUID, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(CANONICAL_NARRATOR_NAME, "Aha · Calibre narrator");

    let bundle = sample_bundle();
    let cast = clone_cast(&bundle);
    let narrator = validate_narrator_lock(&cast).expect("canonical narrator lock should pass");
    assert_eq!(narrator.id, "narrator");
    assert_eq!(narrator.voice_id, CANONICAL_NARRATOR_UUID);
}

#[test]
fn narrator_lock_rejects_missing_narrator() {
    let bundle = sample_bundle();
    let cast: Vec<_> = clone_cast(&bundle)
        .into_iter()
        .filter(|entry| entry.id != "narrator")
        .collect();
    let err = validate_narrator_lock(&cast).expect_err("missing narrator must fail");
    assert_eq!(err, AudiobookExportError::MissingNarratorEntry);
}

#[test]
fn narrator_lock_rejects_wrong_uuid() {
    let bundle = sample_bundle();
    let mut cast = clone_cast(&bundle);
    let narrator = cast
        .iter_mut()
        .find(|entry| entry.id == "narrator")
        .expect("narrator present");
    narrator.voice_id = "11111111-2222-3333-4444-555555555555".to_owned();

    let err = validate_narrator_lock(&cast).expect_err("wrong narrator UUID must fail");
    assert!(matches!(
        err,
        AudiobookExportError::InvalidNarratorUuid { .. }
    ));
}

#[test]
fn narrator_lock_rejects_non_commercial_narrator() {
    let bundle = sample_bundle();
    let mut cast = clone_cast(&bundle);
    let narrator = cast
        .iter_mut()
        .find(|entry| entry.id == "narrator")
        .expect("narrator present");
    narrator.non_commercial_only = true;

    let err = validate_narrator_lock(&cast).expect_err("non-commercial narrator must be rejected");
    assert!(matches!(
        err,
        AudiobookExportError::NarratorMarkedNonCommercial { .. }
    ));
}

#[test]
fn commercial_gate_fails_closed_on_missing_design_prompt() {
    let mut bundle = sample_bundle();
    let stelle = bundle.cast.get_mut("stelle").expect("stelle present");
    stelle.design_prompt = "   ".to_owned();

    let err = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect_err("blank design_prompt must fail closed in Commercial mode");
    assert!(matches!(
        err,
        AudiobookExportError::MissingDesignPrompt { ref speaker_id } if speaker_id == "stelle"
    ));

    let cast = clone_cast(&bundle);
    let audit = inspect_cast_licenses(&cast, DistributionProfile::Commercial);
    assert!(!audit.passed);
    assert_eq!(audit.blocked_assets, vec!["vo.stelle".to_owned()]);
}

#[test]
fn commercial_gate_fails_closed_on_invalid_fallback_uuid() {
    let mut bundle = sample_bundle();
    let dan_heng = bundle.cast.get_mut("dan_heng").expect("dan_heng present");
    dan_heng.fallback_voice_id = "99999999-0000-0000-0000-000000000000".to_owned();

    let err = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect_err("non-canonical fallback UUID must fail closed in Commercial mode");
    assert!(matches!(
        err,
        AudiobookExportError::InvalidFallbackNarrator { ref speaker_id, .. }
            if speaker_id == "dan_heng"
    ));
}

#[test]
fn commercial_export_replaces_cloned_voices_without_leaking_ids_or_paths() {
    let bundle = sample_bundle();
    let original_cloned_ids: Vec<String> = bundle
        .cast
        .values()
        .filter(|entry| entry.is_cloned_voice())
        .map(|entry| entry.voice_id.clone())
        .collect();
    assert!(!original_cloned_ids.is_empty());

    let snapshot = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial export succeeds with valid fallbacks");

    let json = snapshot.to_json_pretty().expect("serialize JSON");
    for cloned_id in &original_cloned_ids {
        assert!(
            !json.contains(cloned_id),
            "Commercial snapshot leaked cloned voice_id `{cloned_id}`"
        );
    }
    assert!(
        !json.contains(".voicebox.zip"),
        "Commercial snapshot leaked offline .voicebox.zip path"
    );

    for member in &snapshot.cast_manifest {
        if member.non_commercial_only {
            assert!(member.fallback_applied);
            assert_eq!(member.voice_id, CANONICAL_NARRATOR_UUID);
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
}

#[test]
fn non_commercial_export_allows_cloned_voices_with_attribution() {
    let bundle = sample_bundle();
    let cast = clone_cast(&bundle);
    let audit = enforce_cast_licensing(&cast, DistributionProfile::NonCommercial)
        .expect("NonCommercial licensing should pass");

    assert!(audit.passed);
    assert_eq!(audit.cloned_count, 3);
    assert_eq!(audit.fallback_substituted_count, 0);
    assert_eq!(audit.attribution_required_count, 3);

    for decision in &audit.decisions {
        if decision.non_commercial_only {
            assert_eq!(
                decision.disposition,
                AssetGateDisposition::AllowedWithAttribution
            );
            assert!(!decision.fallback_applied);
            assert!(decision.offline_asset_path.is_some());
        }
    }
}

#[test]
fn omnivoice_fallback_prompt_and_tags_render_into_chapter_cues() {
    let bundle = sample_bundle();
    let snapshot = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial export should succeed");

    assert_eq!(snapshot.chapter_cues.len(), 3);
    let stelle_cue = snapshot
        .chapter_cues
        .iter()
        .find(|cue| cue.speaker_id == "stelle")
        .expect("stelle cue present");
    assert_eq!(stelle_cue.resolved_voice_id, CANONICAL_NARRATOR_UUID);
    assert!(!stelle_cue.plain_text.contains("[sigh]"));
    assert!(stelle_cue.rendered_prompt.contains("[sigh]"));
    assert!(stelle_cue.rendered_prompt.contains("Stel-uh-ron"));
    assert_eq!(stelle_cue.accessibility_caption.as_deref(), Some("(sighs)"));

    let mut prev_end = 0_u64;
    for cue in &snapshot.chapter_cues {
        assert!(cue.start_ms >= prev_end);
        assert!(cue.end_ms > cue.start_ms);
        prev_end = cue.end_ms;
    }
}

#[test]
fn stem_track_cue_sheet_exports_hoyo_mix_boss_phases_and_ducking() {
    let bundle = sample_bundle();
    let snapshot = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("commercial export should succeed");

    assert_eq!(snapshot.stem_track_cues.len(), 2);
    let phase_one = &snapshot.stem_track_cues[0];
    let phase_two = &snapshot.stem_track_cues[1];

    assert_eq!(phase_one.phase, 1);
    assert_eq!(phase_one.stem_id, "ost:crises");
    assert_eq!(
        phase_one.commercial_replacement_bed.as_deref(),
        Some("original_bed:industrial_pulse_c_min")
    );
    assert!((phase_one.duck_linear_gain - db_to_linear(-6.0)).abs() < 1e-4);

    assert_eq!(phase_two.phase, 2);
    assert_eq!(phase_two.stem_id, "ost:dawn_of_disaster");
    assert_eq!(
        phase_two.commercial_replacement_bed.as_deref(),
        Some("original_bed:orbital_boss_awakening_c_min")
    );
    assert!(
        phase_two.start_ms < phase_one.end_ms,
        "phases should crossfade"
    );
    assert!(!snapshot.music_director_events.is_empty());
}

#[test]
fn pronunciation_lexicon_canonical_and_bundle_have_zero_gaps() {
    let bundle = sample_bundle();
    let bundle_lex = ExportPronunciationLexicon::from_bundle(&bundle);
    let report = bundle_lex.detect_gaps(
        &["The Stellaron hums as Qlipoth watches an Aeon over Penacony."],
        &["Akivili", "Jarilo"],
    );
    assert!(report.passed, "expected zero gaps, got {:?}", report.gaps);
    assert_eq!(report.complete_entry_count, report.entry_count);

    let canonical = ExportPronunciationLexicon::canonical();
    let canonical_report = canonical.detect_gaps(
        &["From Belobog to Xianzhou and Amphoreus, Aha laughs quietly."],
        &["Aeon", "Stellaron"],
    );
    assert!(
        canonical_report.passed,
        "expected zero canonical gaps, got {:?}",
        canonical_report.gaps
    );
}

#[test]
fn pronunciation_gap_checker_detects_missing_proper_nouns_in_text() {
    let bundle = sample_bundle();
    let lex = ExportPronunciationLexicon::from_bundle(&bundle);
    let report = lex.detect_gaps(
        &["A ship bound for Xianzhou passed Amphoreus beneath Nanook's gaze."],
        &[],
    );

    assert!(!report.passed);
    assert_eq!(
        report.missing_terms,
        vec![
            "Amphoreus".to_owned(),
            "Nanook".to_owned(),
            "Xianzhou".to_owned()
        ]
    );
    assert!(
        report
            .gaps
            .iter()
            .all(|gap| gap.kind == LexiconGapKind::MissingProperNoun)
    );
}

#[test]
fn pronunciation_gap_checker_detects_incomplete_entry_fields() {
    let mut lex = ExportPronunciationLexicon::new();
    lex.insert(PronunciationEntry {
        term: "Screwllum".to_owned(),
        respelling: String::new(),
        ipa: String::new(),
        omnivoice_phoneme: String::new(),
    });

    let report = lex.detect_gaps(&[], &["Screwllum"]);
    assert!(!report.passed);
    assert_eq!(report.complete_entry_count, 0);
    assert_eq!(report.gaps.len(), 3);
    assert!(
        report
            .gaps
            .iter()
            .any(|g| g.kind == LexiconGapKind::MissingRespelling)
    );
    assert!(
        report
            .gaps
            .iter()
            .any(|g| g.kind == LexiconGapKind::MissingIpa)
    );
    assert!(
        report
            .gaps
            .iter()
            .any(|g| g.kind == LexiconGapKind::MissingOmnivoicePhoneme)
    );
}

#[test]
fn pronunciation_gap_checker_flags_required_missing_terms_and_strips_tags() {
    let mut lex = ExportPronunciationLexicon::canonical();
    let _ = lex.remove("Xianzhou");

    let report = lex.detect_gaps(
        &["[whisper] We leave tomorrow [pause:200ms] for Belobog."],
        &["Xianzhou", "Screwllum"],
    );
    assert!(!report.passed);
    assert_eq!(
        report.missing_terms,
        vec!["Screwllum".to_owned(), "Xianzhou".to_owned()]
    );
}

#[test]
fn manifest_sha256_matches_ef_release_packager_and_detects_tampering() {
    assert!(verify_nist_vectors());

    let bundle = sample_bundle();
    let mut snapshot = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("snapshot export succeeds");

    let mut unsigned = snapshot.clone();
    unsigned.manifest_sha256.clear();
    let expected = sha256_hex(&serde_json::to_vec(&unsigned).expect("serialize unsigned"));
    assert_eq!(snapshot.manifest_sha256, expected);
    assert_eq!(snapshot.manifest_sha256.len(), 64);
    assert!(snapshot.verify_checksum().is_ok());

    snapshot.book_title.push('!');
    let err = snapshot
        .verify_checksum()
        .expect_err("mutating snapshot payload must invalidate SHA-256");
    assert!(matches!(err, AudiobookExportError::ChecksumMismatch { .. }));
}

#[test]
fn invalid_checksum_format_is_rejected() {
    let bundle = sample_bundle();
    let mut snapshot = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("snapshot export succeeds");
    snapshot.manifest_sha256 = "NOT_A_SHA256".to_owned();

    let err = snapshot
        .verify_checksum()
        .expect_err("malformed checksum must fail");
    assert!(matches!(
        err,
        AudiobookExportError::InvalidChecksumFormat { .. }
    ));
}

#[test]
fn export_is_byte_for_byte_deterministic() {
    let bundle = sample_bundle();
    let first = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("first export");
    let second = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect("second export");

    let json_a = first.to_json_pretty().expect("json a");
    let json_b = second.to_json_pretty().expect("json b");
    assert_eq!(json_a, json_b);
    assert_eq!(first.manifest_sha256, second.manifest_sha256);
}

#[test]
fn export_rejects_unknown_boss_and_unknown_speaker() {
    let mut bundle = sample_bundle();
    let err = export_studio_snapshot(
        &bundle,
        "missing_boss",
        DistributionProfile::Commercial,
        None,
    )
    .expect_err("unknown boss should fail");
    assert!(matches!(err, AudiobookExportError::PlaybackBridge(_)));

    bundle.default_act.beats[0].speaker = "ghost_speaker".to_owned();
    let speaker_err = export_studio_snapshot(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        None,
    )
    .expect_err("unknown beat speaker should fail");
    assert!(matches!(
        speaker_err,
        AudiobookExportError::UnknownSpeaker { ref speaker_id }
            if speaker_id == "ghost_speaker"
    ));
}

#[test]
fn showcase_and_showcase_json_verify_all_invariants() {
    let report = run_audiobook_cast_export_showcase();
    assert_eq!(report.schema_version, REPORT_SCHEMA_VERSION);
    assert_eq!(report.narrator_name, CANONICAL_NARRATOR_NAME);
    assert_eq!(report.narrator_voice_id, CANONICAL_NARRATOR_UUID);
    assert!(report.all_invariants_passed);
    assert!(report.commercial_gate_status.is_passed());
    assert!(report.commercial_blocked_probe_status.is_passed());
    assert_eq!(report.commercial_fallback_count, 3);
    assert_eq!(report.non_commercial_cloned_count, 3);
    assert!(report.pronunciation_gap_report.passed);
    assert!(report.sha256_nist_vectors_status.is_passed());
    assert_ne!(
        report.manifest_sha256_commercial,
        report.manifest_sha256_non_commercial
    );

    let json = run_audiobook_cast_export_showcase_json();
    let decoded: AudiobookCastExportReport =
        serde_json::from_str(&json).expect("showcase JSON must deserialize");
    assert_eq!(decoded, report);
}

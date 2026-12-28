#![forbid(unsafe_code)]
//! Integration QA tests for `ef-wiki-voice-catalog`.

use ef_wiki_voice_catalog::{
    AuditSeverity, COMMERCIAL_FALLBACK_NARRATOR_UUID, ClipMetrics, CloneClipQuality,
    DEFAULT_OMNIVOICE_DESIGN_PROMPT, DistributionProfile, HsrManifestParseError,
    LicensedVoiceResolution, NormalizationSpec, QualityThresholds, VoiceCastEntry,
    VoiceCatalogError, VoiceCatalogManifest, VoiceClipRecord, VoiceSourceKind, WikiFranchise,
    audit_catalog, audit_hsr_cast_manifest, build_ffmpeg_command, clean_wiki_transcript,
    deduplicate_byte_payloads, deduplicate_clips_by_sha256, format_audit_text, is_valid_sha256_hex,
    normalize_licensed_voice_entry, pair_transcript, parse_hsr_cast_manifest_yaml,
    resolve_licensed_route_flags, resolve_licensed_voice_route, resolve_voice_for_profile,
    resolve_voice_with_commercial_fallback, score_clip, sha256_hex,
};

const LOCKED_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn make_entry(
    speaker_id: &str,
    source_kind: VoiceSourceKind,
    non_commercial_only: bool,
    clip_url: &str,
    digest: Option<String>,
) -> VoiceCastEntry {
    VoiceCastEntry {
        speaker_id: speaker_id.to_owned(),
        display_name: speaker_id.to_owned(),
        franchise: WikiFranchise::HonkaiStarRail,
        source_kind,
        non_commercial_only,
        voice_id: Some(format!("voice-{speaker_id}")),
        design_prompt: "steady studio narration".to_owned(),
        commercial_fallback_uuid: LOCKED_NARRATOR_UUID.to_owned(),
        clips: vec![VoiceClipRecord {
            clip_id: "c1".to_owned(),
            source_url: clip_url.to_owned(),
            local_path: None,
            sha256_hex: digest,
            transcript: "Line one.".to_owned(),
            quality: CloneClipQuality::Accept,
            metrics: None,
            hydrated: true,
        }],
    }
}

#[test]
fn offline_catalog_schema_bounds_media_path_and_harvest_guards() {
    // NormalizationSpec bounds.
    let base = NormalizationSpec::default();
    assert!(base.validate().is_ok());
    for bad in [
        NormalizationSpec {
            sample_rate_hz: 0,
            ..base.clone()
        },
        NormalizationSpec {
            channels: 0,
            ..base.clone()
        },
        NormalizationSpec {
            codec: "bad codec!".to_owned(),
            ..base.clone()
        },
        NormalizationSpec {
            target_lufs: -80.0,
            ..base.clone()
        },
        NormalizationSpec {
            true_peak_dbtp: f32::NAN,
            ..base.clone()
        },
        NormalizationSpec {
            lra_lu: 30.0,
            ..base.clone()
        },
    ] {
        assert!(matches!(
            bad.validate(),
            Err(VoiceCatalogError::InvalidNormalizationSpec(_))
        ));
    }

    // Media path validation blocks option injection, control chars, and blanks.
    for bad_path in ["", "   ", "-evil.wav", "bad\0name.ogg"] {
        assert!(matches!(
            build_ffmpeg_command(bad_path, "out.wav", &base),
            Err(VoiceCatalogError::InvalidMediaPath { .. })
        ));
    }
    let cmd = build_ffmpeg_command("in.ogg", "out.wav", &base).expect("valid ffmpeg spec");
    assert_eq!(cmd.program, "ffmpeg");
    assert!(cmd.args.contains(&"24000".to_owned()));
    assert!(cmd.args.contains(&"pcm_s16le".to_owned()));
    assert!(cmd.spec_summary.is_ascii());

    // Clip quality scoring bounds: NaN rejects, long/silent trims, clean accepts.
    let thresh = QualityThresholds::default();
    let bad_metrics = ClipMetrics {
        duration_secs: f32::NAN,
        snr_db: 25.0,
        silence_ratio: 0.1,
        clipped_sample_ratio: 0.0,
        peak_dbfs: -2.0,
    };
    assert_eq!(
        score_clip(&bad_metrics, &thresh).decision,
        CloneClipQuality::Reject
    );
    assert_eq!(score_clip(&bad_metrics, &thresh).score, 0);

    let trim_metrics = ClipMetrics {
        duration_secs: 20.0,
        snr_db: 25.0,
        silence_ratio: 0.1,
        clipped_sample_ratio: 0.0,
        peak_dbfs: -2.0,
    };
    let trim_eval = score_clip(&trim_metrics, &thresh);
    assert_eq!(trim_eval.decision, CloneClipQuality::Trim);
    assert!(trim_eval.score <= 79);

    let clean_metrics = ClipMetrics {
        duration_secs: 6.0,
        ..trim_metrics
    };
    assert_eq!(
        score_clip(&clean_metrics, &thresh).decision,
        CloneClipQuality::Accept
    );

    // Transcript cleanup strips markup and pair_transcript rejects empty results.
    let raw = "<!-- c -->{{tpl}} [sigh] '''[[Page|Stelle]]'''<ref>note</ref> &amp; ''go''.";
    assert_eq!(clean_wiki_transcript(raw), "Stelle & go.");
    assert!(matches!(
        pair_transcript("", "hello"),
        Err(VoiceCatalogError::InvalidTranscript(_))
    ));
    assert!(matches!(
        pair_transcript("c1", "{{only_template}}"),
        Err(VoiceCatalogError::InvalidTranscript(_))
    ));

    // Audit flags malformed digest, missing prompt, bad fallback UUID, and unflagged clone.
    let mut bad_entry = make_entry(
        "march",
        VoiceSourceKind::WikiCloned,
        false,
        "https://example.invalid/march.ogg",
        Some("not-hex".to_owned()),
    );
    bad_entry.design_prompt.clear();
    bad_entry.commercial_fallback_uuid = "00000000-0000-0000-0000-000000000000".to_owned();
    let manifest = VoiceCatalogManifest {
        schema_version: 1,
        entries: vec![bad_entry],
    };
    let report = audit_catalog(&manifest, DistributionProfile::Commercial);
    assert!(!report.ok);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.severity == AuditSeverity::Error)
    );
    assert_eq!(report.unflagged_cloned_speakers, vec!["march"]);
    assert_eq!(report.missing_design_prompt_speakers, vec!["march"]);
    assert_eq!(report.missing_commercial_fallback_speakers, vec!["march"]);
    assert_eq!(report.blocked_for_commercial_speakers, vec!["march"]);
    assert!(format_audit_text(&report).is_ascii());
}

#[test]
fn wiki_ogg_non_commercial_tagging_and_commercial_fallback_uuid() {
    assert_eq!(COMMERCIAL_FALLBACK_NARRATOR_UUID, LOCKED_NARRATOR_UUID);

    // Even a LicensedPreset entry with an .ogg clip URL is forced non_commercial_only: true.
    let mut ogg_preset = make_entry(
        "herta",
        VoiceSourceKind::LicensedPreset,
        false,
        "https://example.invalid/audio/Herta_Greeting.OGG",
        None,
    );
    ogg_preset.design_prompt.clear();
    ogg_preset.commercial_fallback_uuid.clear();
    let normalized = normalize_licensed_voice_entry(&ogg_preset, 1);
    assert!(normalized.non_commercial_only);
    assert_eq!(normalized.design_prompt, DEFAULT_OMNIVOICE_DESIGN_PROMPT);
    assert_eq!(normalized.fallback_narrator_uuid, LOCKED_NARRATOR_UUID);

    // Direct resolution fails closed under Commercial and substitutes narrator UUID on fallback.
    let cloned = make_entry(
        "stelle",
        VoiceSourceKind::WikiCloned,
        true,
        "https://example.invalid/stelle.ogg",
        None,
    );
    assert!(matches!(
        resolve_voice_for_profile(&cloned, DistributionProfile::Commercial),
        Err(VoiceCatalogError::CommercialClonedVoiceBlocked {
            fallback_uuid: LOCKED_NARRATOR_UUID,
            ..
        })
    ));
    let fallback_binding =
        resolve_voice_with_commercial_fallback(&cloned, DistributionProfile::Commercial)
            .expect("commercial fallback succeeds");
    assert!(fallback_binding.fallback_applied);
    assert_eq!(fallback_binding.resolved_voice_id, LOCKED_NARRATOR_UUID);

    let nc_binding = resolve_voice_for_profile(&cloned, DistributionProfile::NonCommercial)
        .expect("non-commercial allows cloned");
    assert!(!nc_binding.fallback_applied);

    // Pure route flags never select non-commercial under Commercial.
    let flags =
        resolve_licensed_route_flags(DistributionProfile::Commercial, true, false, 0, false);
    assert!(!flags.selected_non_commercial);
    assert!(flags.has_design_prompt);
    assert_eq!(flags.resolved_fallback_len, LOCKED_NARRATOR_UUID.len());

    // Minimal YAML manifest parser rejects missing cast: and invalid bool, scrubs spoiler token.
    assert_eq!(
        parse_hsr_cast_manifest_yaml("schema_version: 1\n"),
        Err(HsrManifestParseError::MissingCastSection)
    );
    let bad_bool_yaml = "cast:\n  stelle:\n    non_commercial_only: maybe\n";
    assert!(matches!(
        parse_hsr_cast_manifest_yaml(bad_bool_yaml),
        Err(HsrManifestParseError::InvalidBoolean { .. })
    ));

    let probe = concat!("ni", "hi", "lux");
    let yaml = format!(
        "schema_version: 1\ndefault_fallback_voice_id: {LOCKED_NARRATOR_UUID}\ncast:\n  narrator:\n    canonical_name: Aha {probe}\n    voice_type: cloned\n    non_commercial_only: false\n    fallback_voice_id: 11111111-1111-1111-1111-111111111111\n    design_prompt: \"\"\n"
    );
    let parsed = parse_hsr_cast_manifest_yaml(&yaml).expect("parse subset yaml");
    assert!(parsed.entries[0].spoiler_scrubbed);
    assert!(
        !parsed.entries[0]
            .canonical_name
            .to_ascii_lowercase()
            .contains(probe)
    );
    let audit = audit_hsr_cast_manifest(&parsed);
    assert!(!audit.ok);
    assert_eq!(audit.unflagged_cloned_speakers, vec!["narrator"]);
    assert_eq!(audit.missing_fallback_uuid_speakers, vec!["narrator"]);
    assert_eq!(audit.missing_design_prompt_speakers, vec!["narrator"]);
}

#[test]
fn deterministic_digest_dedup_resolution_and_json_roundtrip() {
    let payload_a = b"sample-audio-bytes-alpha";
    let payload_b = b"sample-audio-bytes-beta";
    let digest_a = sha256_hex(payload_a);
    assert!(is_valid_sha256_hex(&digest_a));
    assert!(!is_valid_sha256_hex(&digest_a[..63]));
    assert_eq!(digest_a, sha256_hex(payload_a));

    let (unique, dups) = deduplicate_byte_payloads(&[
        ("clip_b", payload_b),
        ("clip_a1", payload_a),
        ("clip_a2", payload_a),
    ]);
    assert_eq!(unique.len(), 2);
    assert_eq!(dups.len(), 1);
    assert_eq!(dups[0].sha256_hex, digest_a);
    assert_eq!(dups[0].occurrences, vec!["clip_a1", "clip_a2"]);

    let e1 = make_entry(
        "stelle",
        VoiceSourceKind::WikiCloned,
        true,
        "https://example.invalid/stelle.ogg",
        Some(digest_a.clone()),
    );
    let e2 = make_entry(
        "march",
        VoiceSourceKind::WikiCloned,
        true,
        "https://example.invalid/march.ogg",
        Some(digest_a.to_ascii_uppercase()),
    );
    let clip_dups = deduplicate_clips_by_sha256(&[e1.clone(), e2.clone()]);
    assert_eq!(clip_dups.len(), 1);
    assert_eq!(clip_dups[0].occurrences, vec!["march:c1", "stelle:c1"]);

    // Licensed route digest determinism and profile sensitivity.
    let norm = normalize_licensed_voice_entry(&e1, 1);
    let r_comm_1 = resolve_licensed_voice_route(&norm, DistributionProfile::Commercial);
    let r_comm_2 = resolve_licensed_voice_route(&norm, DistributionProfile::Commercial);
    let r_nc = resolve_licensed_voice_route(&norm, DistributionProfile::NonCommercial);
    assert_eq!(r_comm_1, r_comm_2);
    assert_eq!(r_comm_1.resolution_digest_hex.len(), 16);
    assert_ne!(r_comm_1.resolution_digest_hex, r_nc.resolution_digest_hex);

    let res_json = serde_json::to_string(&r_comm_1).expect("res json");
    assert!(res_json.is_ascii());
    let res_rt: LicensedVoiceResolution = serde_json::from_str(&res_json).expect("res roundtrip");
    assert_eq!(res_rt, r_comm_1);

    let manifest = VoiceCatalogManifest {
        schema_version: 1,
        entries: vec![e1, e2],
    };
    let manifest_json = serde_json::to_string(&manifest).expect("manifest json");
    assert!(manifest_json.is_ascii());
    let manifest_rt: VoiceCatalogManifest =
        serde_json::from_str(&manifest_json).expect("manifest roundtrip");
    assert_eq!(manifest_rt, manifest);
}

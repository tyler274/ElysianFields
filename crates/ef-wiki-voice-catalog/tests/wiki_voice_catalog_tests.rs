#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use ef_wiki_voice_catalog::{
    COMMERCIAL_FALLBACK_NARRATOR_NAME, COMMERCIAL_FALLBACK_NARRATOR_UUID, ClipMetrics,
    CloneClipQuality, DistributionProfile, HarvestPolicy, MIN_POLITE_DELAY_MS, NormalizationSpec,
    QualityThresholds, VoiceCastEntry, VoiceCatalogError, VoiceCatalogManifest, VoiceClipRecord,
    VoiceSourceKind, WikiFranchise, all_source_descriptors, audit_catalog, build_ffmpeg_command,
    build_harvest_url, clean_wiki_transcript, deduplicate_byte_payloads, format_audit_text,
    format_ffmpeg_command_text, format_harvest_plan_text, format_sources_text,
    is_english_voice_filename, is_valid_sha256_hex, pair_transcript, plan_harvest,
    render_shell_preview, resolve_voice_for_profile, resolve_voice_with_commercial_fallback,
    score_clip, sha256_hex, source_descriptor,
};

fn sample_clip(clip_id: &str, digest: Option<&str>, hydrated: bool) -> VoiceClipRecord {
    VoiceClipRecord {
        clip_id: clip_id.to_owned(),
        source_url: "https://honkai-star-rail.fandom.com/wiki/File:VO_Sample_EN.ogg".to_owned(),
        local_path: hydrated.then(|| format!("cache/{clip_id}.wav")),
        sha256_hex: digest.map(str::to_owned),
        transcript: "Ready when you are.".to_owned(),
        quality: CloneClipQuality::Accept,
        metrics: Some(ClipMetrics {
            duration_secs: 6.5,
            snr_db: 28.0,
            silence_ratio: 0.12,
            clipped_sample_ratio: 0.0,
            peak_dbfs: -1.8,
        }),
        hydrated,
    }
}

fn sample_cloned_entry(speaker_id: &str, franchise: WikiFranchise) -> VoiceCastEntry {
    VoiceCastEntry {
        speaker_id: speaker_id.to_owned(),
        display_name: speaker_id.to_owned(),
        franchise,
        source_kind: VoiceSourceKind::WikiCloned,
        non_commercial_only: true,
        voice_id: Some("11111111-2222-3333-4444-555555555555".to_owned()),
        design_prompt: "Dry, steady alto with measured deadpan cadence.".to_owned(),
        commercial_fallback_uuid: COMMERCIAL_FALLBACK_NARRATOR_UUID.to_owned(),
        clips: vec![sample_clip("vo_01", None, true)],
    }
}

#[test]
fn harvest_policy_fails_closed_offline_and_below_floor() {
    let offline = HarvestPolicy::default();
    assert!(!offline.online);
    assert!(matches!(
        plan_harvest(&offline, &[WikiFranchise::HonkaiStarRail], "Stelle"),
        Err(VoiceCatalogError::OfflinePolicyRejected)
    ));

    let too_fast = HarvestPolicy::online_with_delay(MIN_POLITE_DELAY_MS - 1, 16);
    assert!(matches!(
        plan_harvest(&too_fast, &[WikiFranchise::GenshinImpact], "Furina"),
        Err(VoiceCatalogError::RateLimitTooLow {
            requested_ms: 399,
            floor_ms: 400
        })
    ));

    let bad_cap = HarvestPolicy::online_with_delay(MIN_POLITE_DELAY_MS, 0);
    assert!(matches!(
        plan_harvest(&bad_cap, &[WikiFranchise::ZenlessZoneZero], "Anby"),
        Err(VoiceCatalogError::InvalidMaxPerChar {
            requested: 0,
            max: 500
        })
    ));

    let valid = HarvestPolicy::online_with_delay(400, 32);
    let plan = plan_harvest(&valid, &WikiFranchise::ALL, "March 7th").expect("valid plan");
    assert_eq!(plan.total_requests, 8);
    assert_eq!(plan.estimated_min_duration_ms, 7 * 400);
    assert!(format_harvest_plan_text(&plan).is_ascii());
    assert!(
        plan.requests
            .iter()
            .all(|req| req.min_delay_ms >= 400 && req.url.starts_with("https://"))
    );
}

#[test]
fn all_four_wiki_sources_urls_and_en_voice_filters() {
    let descriptors = all_source_descriptors();
    assert_eq!(descriptors.len(), 4);
    assert!(format_sources_text(&descriptors).is_ascii());

    let slugs: Vec<&str> = descriptors.iter().map(|d| d.franchise.slug()).collect();
    assert_eq!(slugs, vec!["hsr", "gi", "zzz", "wuwa"]);

    for desc in &descriptors {
        let template = &desc.voice_over_title_templates[0];
        let url = build_harvest_url(desc, "Kafka Boss", template).expect("deterministic url");
        assert!(url.starts_with(&desc.api_endpoint));
        assert!(url.contains("action=parse"));
        assert!(url.contains("Kafka_Boss"));
        assert!(is_english_voice_filename(
            desc,
            "VO_Character_Greeting_EN.ogg"
        ));
        assert!(is_english_voice_filename(desc, "File:EN_Attack_01.wav"));
        assert!(!is_english_voice_filename(
            desc,
            "VO_JA_Character_Greeting.ogg"
        ));
        assert!(!is_english_voice_filename(
            desc,
            "VO_ZH_Character_Greeting.ogg"
        ));
        assert!(!is_english_voice_filename(
            desc,
            "VO_KO_Character_Greeting.ogg"
        ));
        assert!(!is_english_voice_filename(desc, "VO_Character_SFX_Hit.ogg"));
        assert!(!is_english_voice_filename(desc, "OST_Main_Theme_BGM.ogg"));
        assert!(!is_english_voice_filename(desc, "VO_Character_EN.png"));
        assert!(!is_english_voice_filename(desc, "RandomTexture.ogg"));
    }

    let hsr = source_descriptor(WikiFranchise::HonkaiStarRail);
    assert!(matches!(
        build_harvest_url(&hsr, "../Escape", "{character}/Voice-Overs"),
        Err(VoiceCatalogError::InvalidCharacterName(_))
    ));
}

#[test]
fn clip_quality_scorer_accept_trim_reject() {
    let thresholds = QualityThresholds::default();

    let good = ClipMetrics {
        duration_secs: 7.5,
        snr_db: 32.0,
        silence_ratio: 0.10,
        clipped_sample_ratio: 0.0,
        peak_dbfs: -2.0,
    };
    let good_res = score_clip(&good, &thresholds);
    assert_eq!(good_res.decision, CloneClipQuality::Accept);
    assert!(good_res.score >= 80);

    let too_long = ClipMetrics {
        duration_secs: 22.0,
        snr_db: 28.0,
        silence_ratio: 0.15,
        clipped_sample_ratio: 0.0,
        peak_dbfs: -2.0,
    };
    let trim_res = score_clip(&too_long, &thresholds);
    assert_eq!(trim_res.decision, CloneClipQuality::Trim);
    assert!(trim_res.score <= 79);

    let noisy_silence = ClipMetrics {
        duration_secs: 6.0,
        snr_db: 26.0,
        silence_ratio: 0.55,
        clipped_sample_ratio: 0.0,
        peak_dbfs: -3.0,
    };
    assert_eq!(
        score_clip(&noisy_silence, &thresholds).decision,
        CloneClipQuality::Trim
    );

    let short = ClipMetrics {
        duration_secs: 1.8,
        snr_db: 30.0,
        silence_ratio: 0.10,
        clipped_sample_ratio: 0.0,
        peak_dbfs: -2.0,
    };
    assert_eq!(
        score_clip(&short, &thresholds).decision,
        CloneClipQuality::Reject
    );

    let noisy = ClipMetrics {
        duration_secs: 6.0,
        snr_db: 10.0,
        silence_ratio: 0.10,
        clipped_sample_ratio: 0.0,
        peak_dbfs: -2.0,
    };
    assert_eq!(
        score_clip(&noisy, &thresholds).decision,
        CloneClipQuality::Reject
    );

    let clipped = ClipMetrics {
        duration_secs: 6.0,
        snr_db: 28.0,
        silence_ratio: 0.10,
        clipped_sample_ratio: 0.05,
        peak_dbfs: 0.0,
    };
    assert_eq!(
        score_clip(&clipped, &thresholds).decision,
        CloneClipQuality::Reject
    );

    let nan_clip = ClipMetrics {
        duration_secs: f32::NAN,
        snr_db: 28.0,
        silence_ratio: 0.10,
        clipped_sample_ratio: 0.0,
        peak_dbfs: -2.0,
    };
    assert_eq!(
        score_clip(&nan_clip, &thresholds).decision,
        CloneClipQuality::Reject
    );
}

#[test]
fn transcript_pairer_strips_wiki_markup_stage_brackets_and_whitespace() {
    let raw = "  <!-- editor note --> {{Audio|VO_Test.ogg}} [laughs softly] \
               '''Watch''' the [[Astral Express|Express]]!<ref>Patch 1.0</ref> \
               <br/>  It&apos;s   ''time'' &amp; ready.  ";
    let pair = pair_transcript("vo_01", raw).expect("paired transcript");
    assert_eq!(
        pair.clean_transcript,
        "Watch the Express! It's time & ready."
    );
    assert_eq!(pair.word_count, 7);
    assert_eq!(clean_wiki_transcript("{{stub}} [sighs]"), "");
    assert!(matches!(
        pair_transcript("vo_02", "[silence]"),
        Err(VoiceCatalogError::InvalidTranscript(_))
    ));
}

#[test]
fn ffmpeg_command_spec_targets_24khz_mono_and_blocks_injection() {
    let spec = NormalizationSpec::default();
    let hostile_input = "clips/a'b; $(whoami) `id`.ogg";
    let output = "out/a'b_norm.wav";
    let cmd = build_ffmpeg_command(hostile_input, output, &spec).expect("safe argv spec");
    assert_eq!(cmd.program, "ffmpeg");
    assert_eq!(cmd.args[0], "-hide_banner");
    assert!(cmd.args.contains(&"-ac".to_owned()));
    assert!(cmd.args.contains(&"1".to_owned()));
    assert!(cmd.args.contains(&"-ar".to_owned()));
    assert!(cmd.args.contains(&"24000".to_owned()));
    assert!(cmd.args.contains(&"pcm_s16le".to_owned()));
    assert!(cmd.args.contains(&hostile_input.to_owned()));
    assert!(cmd.args.contains(&output.to_owned()));
    // Hostile input stays a single literal argv token rather than shell-split tokens.
    assert_eq!(
        cmd.args
            .iter()
            .filter(|a| a.as_str() == hostile_input)
            .count(),
        1
    );
    let preview = render_shell_preview(&cmd);
    assert!(preview.contains("'clips/a'\\''b; $(whoami) `id`.ogg'"));
    assert!(format_ffmpeg_command_text(&cmd).is_ascii());

    assert!(matches!(
        build_ffmpeg_command("-evil.ogg", "out.wav", &spec),
        Err(VoiceCatalogError::InvalidMediaPath { .. })
    ));
    assert!(matches!(
        build_ffmpeg_command("ok\0bad.ogg", "out.wav", &spec),
        Err(VoiceCatalogError::InvalidMediaPath { .. })
    ));
}

#[test]
fn sha256_matches_nist_vectors_and_deduplicates_payloads() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert!(is_valid_sha256_hex(&sha256_hex(b"test")));
    assert!(!is_valid_sha256_hex("deadbeef"));

    let (unique, dups) = deduplicate_byte_payloads(&[
        ("clip_a", b"voice-bytes-1"),
        ("clip_b", b"voice-bytes-2"),
        ("clip_c", b"voice-bytes-1"),
    ]);
    assert_eq!(unique.len(), 2);
    assert_eq!(dups.len(), 1);
    assert_eq!(dups[0].occurrences, vec!["clip_a", "clip_c"]);
    assert_eq!(dups[0].sha256_hex, sha256_hex(b"voice-bytes-1"));
}

#[test]
fn commercial_profile_fails_closed_on_cloned_voices_and_preserves_fallback_uuid() {
    assert_eq!(
        COMMERCIAL_FALLBACK_NARRATOR_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(COMMERCIAL_FALLBACK_NARRATOR_NAME.contains("Aha"));

    let cloned = sample_cloned_entry("stelle", WikiFranchise::HonkaiStarRail);
    let nc_binding =
        resolve_voice_for_profile(&cloned, DistributionProfile::NonCommercial).expect("nc ok");
    assert!(!nc_binding.fallback_applied);

    let err = resolve_voice_for_profile(&cloned, DistributionProfile::Commercial)
        .expect_err("commercial must fail closed on cloned voice");
    assert!(matches!(
        err,
        VoiceCatalogError::CommercialClonedVoiceBlocked {
            fallback_uuid: "00613a3b-6460-4b4c-81df-13b06418310e",
            ..
        }
    ));

    let fb = resolve_voice_with_commercial_fallback(&cloned, DistributionProfile::Commercial)
        .expect("fallback ok");
    assert!(fb.fallback_applied);
    assert_eq!(fb.resolved_voice_id, "00613a3b-6460-4b4c-81df-13b06418310e");
    assert!(!fb.design_prompt.is_empty());

    let mut unflagged = cloned.clone();
    unflagged.non_commercial_only = false;
    assert!(matches!(
        resolve_voice_for_profile(&unflagged, DistributionProfile::NonCommercial),
        Err(VoiceCatalogError::ClonedVoiceMissingFlag { .. })
    ));

    let mut wrong_uuid = cloned.clone();
    wrong_uuid.commercial_fallback_uuid = "99999999-9999-9999-9999-999999999999".to_owned();
    let dup_digest = sha256_hex(b"same-clip");
    let mut gi = sample_cloned_entry("furina", WikiFranchise::GenshinImpact);
    gi.clips = vec![sample_clip("vo_a", Some(&dup_digest), true)];
    let mut wuwa = sample_cloned_entry("changli", WikiFranchise::WutheringWaves);
    wuwa.clips = vec![sample_clip("vo_b", Some(&dup_digest), false)];

    let manifest = VoiceCatalogManifest {
        schema_version: 1,
        entries: vec![wrong_uuid, gi, wuwa],
    };

    let nc_audit = audit_catalog(&manifest, DistributionProfile::NonCommercial);
    assert!(!nc_audit.ok);
    assert_eq!(
        nc_audit.missing_commercial_fallback_speakers,
        vec!["stelle"]
    );
    assert_eq!(nc_audit.unhydrated_speakers, vec!["changli"]);
    assert_eq!(nc_audit.duplicate_digests.len(), 1);
    assert_eq!(nc_audit.franchise_coverage.len(), 4);
    assert!(format_audit_text(&nc_audit).is_ascii());

    let clean_manifest = VoiceCatalogManifest {
        schema_version: 1,
        entries: vec![cloned],
    };
    assert!(audit_catalog(&clean_manifest, DistributionProfile::NonCommercial).ok);
    let comm_audit = audit_catalog(&clean_manifest, DistributionProfile::Commercial);
    assert!(!comm_audit.ok);
    assert_eq!(comm_audit.blocked_for_commercial_speakers, vec!["stelle"]);
}

#[test]
fn crate_and_doc_are_pure_ascii_and_spoiler_free() {
    // Construct forbidden v4.x name from ASCII bytes so this test never embeds it literally.
    let forbidden_bytes = [0x6e_u8, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    let forbidden = String::from_utf8(forbidden_bytes.to_vec()).expect("ascii");

    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let doc_path = crate_root
        .join("../..")
        .join("docs/game/MULTI_WIKI_VOICE_CLONING_CATALOG.md");

    let paths = [
        crate_root.join("Cargo.toml"),
        crate_root.join("src/lib.rs"),
        crate_root.join("src/sources.rs"),
        crate_root.join("src/normalizer.rs"),
        crate_root.join("src/catalog.rs"),
        crate_root.join("src/main.rs"),
        crate_root.join("tests/wiki_voice_catalog_tests.rs"),
        doc_path,
    ];

    for path in &paths {
        let content = fs::read_to_string(path).expect("file readable");
        assert!(
            content.is_ascii(),
            "non-ASCII character found in {}",
            path.display()
        );
        assert!(
            !content.to_ascii_lowercase().contains(&forbidden),
            "spoiler firewall leak detected in {}",
            path.display()
        );
    }
}

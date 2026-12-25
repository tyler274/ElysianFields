//! Comprehensive unit and integration tests for `ef-voice-cast-bridge`.

use std::collections::BTreeMap;

use ef_asset_baker::VoiceboxLineCue;
use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace, StageZone,
    VocalFx, VoiceBaseline,
};
use ef_voice_cast_bridge::{
    DEFAULT_FALLBACK_NARRATOR_ID, NonVerbalTag, OfflineVoiceManifest, PronunciationLexicon,
    SubtitleCueInput, SubtitleSpan, VoiceBridgeError, VoiceProfileRef, VoiceResolutionMode,
    build_subtitle_timeline, format_tagged_line, resolve_baked_voicebox_cue,
    resolve_voice_cast_cue_showcase, resolve_voice_cue, resolve_voice_cue_for_profile,
    strip_performance_tags, validate_subtitle_timeline,
};

#[test]
fn canonical_manifest_contains_expected_cast_and_validates() {
    let manifest = OfflineVoiceManifest::canonical();
    assert_eq!(manifest.len(), 9);
    assert!(!manifest.is_empty());

    for speaker in [
        "stelle",
        "dan_heng",
        "march_7th",
        "herta",
        "bronya",
        "seele",
        "firefly",
        "sunday",
        "narrator",
    ] {
        assert!(manifest.get(speaker).is_some(), "missing {speaker}");
    }

    assert_eq!(manifest.validate_all(), Ok(()));
    assert_eq!(
        manifest.speaker_ids(),
        vec![
            "bronya",
            "dan_heng",
            "firefly",
            "herta",
            "march_7th",
            "narrator",
            "seele",
            "stelle",
            "sunday",
        ]
    );
}

#[test]
fn canonical_narrator_resolves_natively_in_both_modes() {
    let manifest = OfflineVoiceManifest::canonical();

    let nc = resolve_voice_cue(&manifest, "narrator", false).expect("non-commercial narrator");
    let com = resolve_voice_cue(&manifest, "narrator", true).expect("commercial narrator");

    assert_eq!(nc.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(nc.mode, VoiceResolutionMode::NativeNarrator);
    assert!(!nc.fallback_applied);
    assert!(!nc.non_commercial_only);
    assert_eq!(nc.distribution_profile, DistributionProfile::NonCommercial);
    assert_eq!(nc.vocal_fx, VocalFx::AeonResonance);

    assert_eq!(com.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert_eq!(com.mode, VoiceResolutionMode::NativeNarrator);
    assert!(!com.fallback_applied);
    assert_eq!(com.distribution_profile, DistributionProfile::Commercial);
}

#[test]
fn cloned_voice_uses_local_profile_non_commercial_and_falls_back_commercial() {
    let manifest = OfflineVoiceManifest::canonical();

    let nc = resolve_voice_cue(&manifest, "stelle", false).expect("non-commercial stelle");
    assert_eq!(nc.mode, VoiceResolutionMode::ClonedOfflineProfile);
    assert!(!nc.fallback_applied);
    assert!(nc.non_commercial_only);
    assert_eq!(nc.resolved_profile_id, "vb-stelle-en-01");
    assert_eq!(
        nc.offline_asset_path.as_deref(),
        Some("local_mirror/voices/stelle.voicebox.zip")
    );
    assert_eq!(nc.distribution_profile, DistributionProfile::NonCommercial);

    let com = resolve_voice_cue_for_profile(&manifest, "stelle", DistributionProfile::Commercial)
        .expect("commercial stelle fallback");
    assert_eq!(com.mode, VoiceResolutionMode::OmniVoiceDesignFallback);
    assert!(com.fallback_applied);
    assert!(com.non_commercial_only);
    assert_eq!(com.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
    assert!(com.offline_asset_path.is_none());
    assert!(
        com.omnivoice_design_prompt
            .as_deref()
            .is_some_and(|p| p.contains("deadpan"))
    );
    assert_eq!(com.distribution_profile, DistributionProfile::Commercial);
}

#[test]
fn resolve_fails_fast_on_missing_speaker() {
    let manifest = OfflineVoiceManifest::canonical();
    let err = resolve_voice_cue(&manifest, "unknown_aeon", false).expect_err("must fail");
    assert_eq!(
        err,
        VoiceBridgeError::MissingSpeaker {
            speaker_id: "unknown_aeon".to_owned(),
        }
    );
}

#[test]
fn resolve_fails_fast_on_missing_offline_asset_path_for_cloned_voice() {
    let mut manifest = OfflineVoiceManifest::new();
    manifest.insert(VoiceProfileRef::new(
        "kafka",
        "Kafka",
        "vb-kafka-en-01",
        true,
        "velvet alto voice, calm amused precision",
    ));

    let err = resolve_voice_cue(&manifest, "kafka", false).expect_err("missing path must fail");
    assert!(matches!(err, VoiceBridgeError::MissingAssetPath { .. }));
}

#[test]
fn resolve_rejects_traversal_absolute_and_backslash_asset_paths() {
    let invalid_paths = [
        "/abs/path/voice.zip",
        "local_mirror/../secret.zip",
        "local_mirror\\voices\\bad.zip",
        "C:/voices/bad.zip",
        "   ",
    ];

    for bad in invalid_paths {
        let mut manifest = OfflineVoiceManifest::new();
        manifest.insert(
            VoiceProfileRef::new("test_sp", "Test", "vb-test", true, "calm voice")
                .with_offline_asset_path(bad),
        );
        let err = resolve_voice_cue(&manifest, "test_sp", false).expect_err(bad);
        assert!(
            matches!(err, VoiceBridgeError::InvalidAssetPath { .. }),
            "expected InvalidAssetPath for `{bad}`, got {err:?}"
        );
    }
}

#[test]
fn resolve_rejects_network_urls_strictly_offline() {
    for url in [
        "https://example.invalid/stelle.zip",
        "http://example.invalid/stelle.zip",
        "file:///etc/passwd",
        "ftp://example.invalid/voice.wav",
    ] {
        let mut manifest = OfflineVoiceManifest::new();
        manifest.insert(
            VoiceProfileRef::new("net_sp", "Net", "vb-net", true, "calm voice")
                .with_offline_asset_path(url),
        );
        let err = resolve_voice_cue(&manifest, "net_sp", false).expect_err(url);
        assert!(
            matches!(err, VoiceBridgeError::NetworkResolutionForbidden { .. }),
            "expected NetworkResolutionForbidden for `{url}`, got {err:?}"
        );
    }
}

#[test]
fn resolve_commercial_fallback_fails_fast_on_empty_prompt_or_narrator() {
    let mut no_prompt = OfflineVoiceManifest::new();
    no_prompt.insert(
        VoiceProfileRef::new("p1", "P1", "vb-p1", true, "   ")
            .with_offline_asset_path("local_mirror/voices/p1.zip"),
    );
    assert!(matches!(
        resolve_voice_cue(&no_prompt, "p1", true),
        Err(VoiceBridgeError::EmptyDesignPrompt { .. })
    ));

    let mut no_narrator = OfflineVoiceManifest::new();
    no_narrator.default_narrator_id.clear();
    no_narrator.insert(
        VoiceProfileRef::new("p2", "P2", "vb-p2", true, "steady baritone")
            .with_fallback_narrator_id("  ")
            .with_offline_asset_path("local_mirror/voices/p2.zip"),
    );
    assert!(matches!(
        resolve_voice_cue(&no_narrator, "p2", true),
        Err(VoiceBridgeError::MissingFallbackNarrator { .. })
    ));
}

#[test]
fn bridge_from_stage3d_cast_entry_and_baked_voicebox_cue() {
    let cast = CastEntry {
        id: "welt".to_owned(),
        voice_id: "vb-welt-en-01".to_owned(),
        voicebox_zip: Some("local_mirror/voices/welt.voicebox.zip".to_owned()),
        avatar_path: None,
        baseline: VoiceBaseline::Measured,
        style: "calm".to_owned(),
        non_commercial_only: true,
        default_stage_zone: StageZone::StageLeft,
    };

    let mut manifest = OfflineVoiceManifest::canonical();
    manifest.insert(VoiceProfileRef::from_cast_entry(
        &cast,
        "Welt",
        "warm baritone male voice, composed mentor cadence",
    ));

    let cue = VoiceboxLineCue {
        card_id: "card-welt-01".to_owned(),
        collector_number: "001".to_owned(),
        cue_filename: "welt_enter_01.wav".to_owned(),
        sample_rate_hz: 24_000,
        frame_count: 6_000,
        cloned_voice: true,
        fallback_voice_id: Some(DEFAULT_FALLBACK_NARRATOR_ID.to_owned()),
        bytes: 12_044,
    };

    let nc =
        resolve_baked_voicebox_cue(&manifest, &cue, "welt", DistributionProfile::NonCommercial)
            .expect("non-commercial baked cue");
    assert_eq!(nc.offline_asset_path.as_deref(), Some("welt_enter_01.wav"));
    assert!(!nc.fallback_applied);

    let com = resolve_baked_voicebox_cue(&manifest, &cue, "welt", DistributionProfile::Commercial)
        .expect("commercial baked cue");
    assert!(com.fallback_applied);
    assert!(com.offline_asset_path.is_none());
    assert_eq!(com.resolved_profile_id, DEFAULT_FALLBACK_NARRATOR_ID);
}

#[test]
fn non_verbal_tag_markers_round_trip() {
    let tags = [
        NonVerbalTag::Sigh,
        NonVerbalTag::Laugh,
        NonVerbalTag::Whisper,
        NonVerbalTag::Gasp,
        NonVerbalTag::Heh,
        NonVerbalTag::PauseMs(350),
        NonVerbalTag::ToneShift("deadpan".to_owned()),
    ];

    for tag in tags {
        let marker = tag.to_omnivoice_marker();
        let parsed = NonVerbalTag::parse_marker(&marker).expect("marker must round-trip");
        assert_eq!(parsed, tag);
    }

    assert_eq!(
        NonVerbalTag::parse_marker("[PAUSE:420]"),
        Some(NonVerbalTag::PauseMs(420))
    );
    assert_eq!(NonVerbalTag::parse_marker("[unknown_marker]"), None);
}

#[test]
fn canonical_lexicon_substitutes_all_lore_terms_whole_word_only() {
    let lexicon = PronunciationLexicon::canonical();
    assert_eq!(lexicon.len(), 7);

    let input = "Xianzhou's Jarilo Penacony Amphoreus Aeon Stellaron Qlipoth aeonidae";
    let (rendered, subs) = lexicon.apply(input);

    assert!(rendered.contains("shyen-joh's"));
    assert!(rendered.contains("yah-ree-loh"));
    assert!(rendered.contains("pen-uh-koh-nee"));
    assert!(rendered.contains("am-for-ee-us"));
    assert!(rendered.contains("ee-on"));
    assert!(rendered.contains("stel-uh-ron"));
    assert!(rendered.contains("klee-poth"));
    assert!(rendered.contains("aeonidae"));
    assert_eq!(subs.len(), 7);
    assert!(subs.iter().all(|s| s.occurrences == 1));
}

#[test]
fn format_tagged_line_extracts_inline_tags_and_protects_markers_from_lexicon() {
    let lexicon = PronunciationLexicon::canonical();
    let line = format_tagged_line(
        "[sigh] Report from [Sector 7]: Aeon near Xianzhou, then [tone:aeon] Aeon again. [pause:300ms]",
        &[NonVerbalTag::Heh],
        &lexicon,
    );

    assert_eq!(
        line.tags,
        vec![
            NonVerbalTag::Heh,
            NonVerbalTag::Sigh,
            NonVerbalTag::ToneShift("aeon".to_owned()),
            NonVerbalTag::PauseMs(300),
        ]
    );
    assert_eq!(
        line.plain_text,
        "Report from [Sector 7]: Aeon near Xianzhou, then Aeon again."
    );
    assert!(line.rendered_prompt.starts_with("[heh] [sigh]"));
    assert!(line.rendered_prompt.contains("[tone:aeon] ee-on again."));
    assert!(line.rendered_prompt.ends_with("[pause:300ms]"));
    assert!(!line.rendered_prompt.contains("[tone:ee-on]"));
    assert_eq!(
        line.accessibility_caption.as_deref(),
        Some("(chuckles wryly, sighs, tone: aeon)")
    );

    let aeon_sub = line
        .lexicon_substitutions
        .iter()
        .find(|s| s.term.eq_ignore_ascii_case("aeon"))
        .expect("aeon substitution");
    assert_eq!(aeon_sub.occurrences, 2);
}

#[test]
fn subtitle_timeline_is_monotonic_clean_and_handles_overrides() {
    let cues = vec![
        SubtitleCueInput::new("c1", "Stelle", "[sigh] Look at [Sector 4] now.")
            .with_pause_after_ms(250),
        SubtitleCueInput::new("c2", "Dan Heng", "[whisper] Quiet. Stay sharp.")
            .with_duration_override_ms(1_500)
            .with_pause_after_ms(100),
        SubtitleCueInput::new("c3", "March 7th", "")
            .with_tags(vec![NonVerbalTag::Gasp])
            .with_duration_override_ms(0),
    ];

    let spans = build_subtitle_timeline(&cues, 1_000);
    assert_eq!(spans.len(), 3);
    assert_eq!(validate_subtitle_timeline(&spans), Ok(()));

    assert_eq!(spans[0].start_ms, 1_000);
    assert_eq!(spans[0].display_text, "Look at [Sector 4] now.");
    assert_eq!(spans[0].non_verbal_caption.as_deref(), Some("(sighs)"));

    assert_eq!(spans[1].start_ms, spans[0].end_ms + 250);
    assert_eq!(spans[1].end_ms - spans[1].start_ms, 1_500);
    assert_eq!(spans[1].display_text, "Quiet. Stay sharp.");
    assert_eq!(spans[1].non_verbal_caption.as_deref(), Some("(whispering)"));

    assert_eq!(spans[2].start_ms, spans[1].end_ms + 100);
    assert_eq!(spans[2].end_ms - spans[2].start_ms, 1);
    assert_eq!(spans[2].display_text, "");
    assert_eq!(spans[2].non_verbal_caption.as_deref(), Some("(gasps)"));
}

#[test]
fn subtitle_cue_bridges_stage3d_beat_entry() {
    let beat = BeatEntry {
        audio_cue_id: "beat-42".to_owned(),
        chapter_id: "ch-01".to_owned(),
        scene_id: "sc-01".to_owned(),
        speaker: "stelle".to_owned(),
        is_frame_narrator: false,
        kind: BeatKind::Dialogue,
        stage_zone: StageZone::Center,
        stereo_pan: 0.0,
        camera_shot: CameraShot::CloseupDialogue,
        lighting_mood: "cool".to_owned(),
        mood: Mood::Neutral,
        intensity: 1,
        pace: Pace::Normal,
        pause_ms: 400,
        nv_tags: vec!["[heh]".to_owned(), "[pause:200ms]".to_owned()],
        facial_expression: "neutral".to_owned(),
        blendshape_hint: BTreeMap::new(),
        vocal_fx: VocalFx::None,
        text: "Rules are made to be checked twice.".to_owned(),
        omnivoice_performance_text: None,
        qwen_performance_text: None,
        qwen_instruct: None,
    };

    let cue = SubtitleCueInput::from_beat(&beat, "Stelle");
    let spans = build_subtitle_timeline(&[cue], 0);
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].cue_id, "beat-42");
    assert_eq!(spans[0].speaker_name, "Stelle");
    assert_eq!(
        spans[0].non_verbal_caption.as_deref(),
        Some("(chuckles wryly)")
    );
    assert_eq!(validate_subtitle_timeline(&spans), Ok(()));
}

#[test]
fn validate_subtitle_timeline_catches_overlap_non_positive_and_raw_tags() {
    let overlapping = vec![
        SubtitleSpan {
            cue_id: "a".to_owned(),
            speaker_name: "Stelle".to_owned(),
            display_text: "First".to_owned(),
            start_ms: 100,
            end_ms: 500,
            non_verbal_caption: None,
        },
        SubtitleSpan {
            cue_id: "b".to_owned(),
            speaker_name: "Dan Heng".to_owned(),
            display_text: "Second".to_owned(),
            start_ms: 400,
            end_ms: 800,
            non_verbal_caption: None,
        },
    ];
    assert!(validate_subtitle_timeline(&overlapping).is_err());

    let zero_len = vec![SubtitleSpan {
        cue_id: "z".to_owned(),
        speaker_name: "Stelle".to_owned(),
        display_text: "Zero".to_owned(),
        start_ms: 200,
        end_ms: 200,
        non_verbal_caption: None,
    }];
    assert!(validate_subtitle_timeline(&zero_len).is_err());

    let dirty_text = vec![SubtitleSpan {
        cue_id: "d".to_owned(),
        speaker_name: "Stelle".to_owned(),
        display_text: "[sigh] Raw tag leaked".to_owned(),
        start_ms: 0,
        end_ms: 500,
        non_verbal_caption: None,
    }];
    assert!(validate_subtitle_timeline(&dirty_text).is_err());
    assert_eq!(
        strip_performance_tags("[sigh] Raw tag leaked"),
        "Raw tag leaked"
    );
}

#[test]
fn showcase_report_is_deterministic_and_serde_round_trips() {
    let first = resolve_voice_cast_cue_showcase();
    let second = resolve_voice_cast_cue_showcase();

    assert_eq!(first, second);
    assert_eq!(first.canonical_profile_count, 9);
    assert_eq!(first.non_commercial_resolutions.len(), 4);
    assert_eq!(first.commercial_resolutions.len(), 4);
    assert_eq!(first.commercial_fallback_count, 3);
    assert_eq!(first.lexicon_term_count, 7);
    assert_eq!(first.tagged_lines.len(), 3);
    assert_eq!(first.subtitle_timeline.len(), 3);
    assert!(first.timeline_monotonic);
    assert!(first.timeline_end_ms > 500);

    let json_a = serde_json::to_string(&first).expect("serialize report");
    let json_b = serde_json::to_string(&second).expect("serialize second report");
    assert_eq!(json_a, json_b);

    let decoded: ef_voice_cast_bridge::VoiceCastBridgeReport =
        serde_json::from_str(&json_a).expect("deserialize report");
    assert_eq!(decoded, first);
}

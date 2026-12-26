//! Integration tests for `ef-hsrmd-stage-compiler`.

use ef_hsr_story_campaign_complete::fnv1a_lower_str;
use ef_hsrmd_stage_compiler::{
    CANONICAL_OMNIVOICE_TAGS, FRAME_NARRATOR_PERSONA, FRAME_NARRATOR_SPEAKER,
    FRAME_NARRATOR_VOICE_ID, HsrmdCompileOptions, HsrmdCompilerError, HsrmdStageCompilerReport,
    OmniVoiceTagKind, audit_document_spoiler_firewall, classify_volume_book_ordinal,
    compile_hsrmd_to_stage, infer_world_album, is_early_spoiler_firewalled_volume, parse_hsrmd,
    run_hsrmd_stage_compiler_showcase, run_hsrmd_stage_compiler_showcase_json,
    showcase_hsrmd_script,
};
use ef_stage3d_core::{
    BeatKind, CameraShot, DistributionProfile, Mood, Pace, SoundCueType, StageZone, VocalFx,
};
use ef_stage3d_theater_player::{
    CameraShotKind, MusicState, PlaybackSpeedMode, WorldAlbum, validate_cue_timeline,
};
use ef_vfx_timeline::validate_choreography;

/// Builds the restricted late-v4.x alias at runtime via XOR mask `0x5A` so test sources
/// stay free of literal forbidden names.
fn restricted_alias() -> String {
    let masked: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    masked.iter().map(|b| char::from(b ^ 0x5A)).collect()
}

fn minimal_script(volume_id: &str, body: &str) -> String {
    format!(
        "---\nvolume_id: \"{volume_id}\"\nchapter_id: \"CH-01\"\nact_number: 1\nact_title: \"Test Act\"\npov: \"stelle\"\n---\n\n{body}\n"
    )
}

#[test]
fn parses_dir_cues_with_space_and_pipe_delimiters() {
    let script = minimal_script(
        "book-01",
        r#"<!-- @dir: speaker=dan-heng | mood=suspicion | intensity=1 | pace=slow | pause_ms=500 | vocal_fx=radio_comm | camera_shot=closeup_dialogue | lighting_mood=amber_alert | zone=stage_left | pan=-0.4 -->
Hold position near the bulkhead.

<!-- @dir: speaker=march_7th mood=joy intensity=2 pace=fast pause_ms=120 -->
Got it!"#,
    );

    let doc = parse_hsrmd(&script).expect("parse @dir cues");
    assert_eq!(doc.direction_cue_count, 2);
    assert_eq!(doc.turns.len(), 2);

    let t0 = &doc.turns[0];
    assert_eq!(t0.speaker, "dan_heng");
    assert!(!t0.is_frame_narrator);
    let d0 = t0.direction.as_ref().expect("dir cue 0");
    assert_eq!(d0.mood, Some(Mood::Suspicion));
    assert_eq!(d0.intensity, Some(1));
    assert_eq!(d0.pace, Some(Pace::Slow));
    assert_eq!(d0.pause_ms, Some(500));
    assert_eq!(d0.vocal_fx, Some(VocalFx::RadioComm));
    assert_eq!(d0.camera_shot, Some(CameraShot::CloseupDialogue));
    assert_eq!(d0.lighting_mood.as_deref(), Some("amber_alert"));
    assert_eq!(d0.stage_zone, Some(StageZone::StageLeft));
    assert_eq!(d0.stereo_pan, Some(-0.4));

    let t1 = &doc.turns[1];
    assert_eq!(t1.speaker, "march_7th");
    let d1 = t1.direction.as_ref().expect("dir cue 1");
    assert_eq!(d1.mood, Some(Mood::Joy));
    assert_eq!(d1.intensity, Some(2));
    assert_eq!(d1.pace, Some(Pace::Fast));
    assert_eq!(d1.pause_ms, Some(120));
}

#[test]
fn extracts_omnivoice_and_stage_tags_and_strips_clean_subtitles() {
    let script = minimal_script(
        "book-01",
        r#"<!-- @dir: speaker=stelle mood=neutral intensity=0 nv_prefix=surprise-ah nv_suffix=laughter -->
[sigh] [pause] [whisper] Maybe the rails will hold."#,
    );

    let compiled = compile_hsrmd_to_stage(&script, &HsrmdCompileOptions::default())
        .expect("compile tags cleanly");
    assert_eq!(compiled.omnivoice_tag_count, 5);

    let doc = parse_hsrmd(&script).expect("parse tags");
    let turn = &doc.turns[0];
    assert_eq!(turn.clean_text, "Maybe the rails will hold.");
    assert!(turn.omnivoice_text.contains("[surprise-ah]"));
    assert!(turn.omnivoice_text.contains("[sigh]"));
    assert!(turn.omnivoice_text.contains("[pause]"));
    assert!(turn.omnivoice_text.contains("[whisper]"));
    assert!(turn.omnivoice_text.ends_with("[laughter]"));
    assert!(
        turn.nv_tags
            .iter()
            .any(|t| t.slug == "sigh" && t.kind == OmniVoiceTagKind::CanonicalOmniVoice)
    );
    assert!(
        turn.nv_tags
            .iter()
            .any(|t| t.slug == "pause" && t.kind == OmniVoiceTagKind::StagePerformance)
    );

    let frame = &compiled.theater_timeline.frames[0];
    assert!(!frame.subtitle_text.contains("[sigh]"));
    assert!(!frame.subtitle_text.contains("[pause]"));
    assert!(!frame.subtitle_text.contains("[whisper]"));
    assert_eq!(frame.subtitle_text, "Maybe the rails will hold.");
    assert!(CANONICAL_OMNIVOICE_TAGS.contains(&"dissatisfaction-hnn"));
}

#[test]
fn rejects_unknown_omnivoice_tag_fail_closed() {
    let script = minimal_script(
        "book-01",
        "<!-- @dir: speaker=stelle -->\n[not-a-real-tag] Hello there.",
    );
    let err = parse_hsrmd(&script).expect_err("unknown tag must fail closed");
    assert!(matches!(
        err,
        HsrmdCompilerError::InvalidOmniVoiceTag { ref tag, .. } if tag == "not-a-real-tag"
    ));
}

#[test]
fn rejects_invalid_dir_vocabulary_values() {
    let bad_mood = minimal_script(
        "book-01",
        "<!-- @dir: speaker=stelle mood=euphoric -->\nHello.",
    );
    assert!(matches!(
        parse_hsrmd(&bad_mood),
        Err(HsrmdCompilerError::InvalidMood { .. })
    ));

    let bad_pace = minimal_script(
        "book-01",
        "<!-- @dir: speaker=stelle pace=glacial -->\nHello.",
    );
    assert!(matches!(
        parse_hsrmd(&bad_pace),
        Err(HsrmdCompilerError::InvalidPace { .. })
    ));

    let bad_intensity = minimal_script(
        "book-01",
        "<!-- @dir: speaker=stelle intensity=5 -->\nHello.",
    );
    assert!(matches!(
        parse_hsrmd(&bad_intensity),
        Err(HsrmdCompilerError::InvalidIntensity { .. })
    ));

    let bad_pause = minimal_script(
        "book-01",
        "<!-- @dir: speaker=stelle pause_ms=333 -->\nHello.",
    );
    assert!(matches!(
        parse_hsrmd(&bad_pause),
        Err(HsrmdCompilerError::InvalidPauseMs { .. })
    ));

    let bad_pan = minimal_script(
        "book-01",
        "<!-- @dir: speaker=stelle stereo_pan=1.8 -->\nHello.",
    );
    assert!(matches!(
        parse_hsrmd(&bad_pan),
        Err(HsrmdCompilerError::InvalidStereoPan { .. })
    ));
}

#[test]
fn boss_phase_marker_wires_lighting_camera_sound_and_vfx() {
    let script = minimal_script(
        "book-01",
        r#"The gantry trembled under static light.

<!-- @boss_phase: phase=2 boss="Doomsday Beast" track="ost.hss.boss_phase_two_transition" lighting="crimson_rupture" detail="Phase two ignition" -->
<!-- @dir: speaker=stelle mood=anger intensity=2 pace=fast -->
Brace for impact!"#,
    );

    let compiled = compile_hsrmd_to_stage(&script, &HsrmdCompileOptions::default())
        .expect("compile boss transition");
    assert_eq!(compiled.boss_transitions.len(), 1);
    let transition = &compiled.boss_transitions[0];
    assert_eq!(transition.phase, 2);
    assert_eq!(transition.boss_name.as_deref(), Some("Doomsday Beast"));
    assert_eq!(transition.lighting_preset.lighting_mood, "crimson_rupture");
    assert!(validate_choreography(&transition.choreography).is_ok());

    assert!(
        compiled
            .stage3d_act
            .sound_events
            .iter()
            .any(|ev| ev.cue_type == SoundCueType::BossPhase && ev.phase == Some(2))
    );

    let boss_frame = &compiled.theater_timeline.frames[1];
    assert_eq!(boss_frame.camera_shot, CameraShotKind::BossPhaseReveal);
    assert_eq!(boss_frame.music_state, MusicState::BossPhaseTwoTransition);
    assert!(boss_frame.vfx_choreography.is_some());
}

#[test]
fn default_prose_attributes_to_frame_narrator_persona() {
    let script = minimal_script("book-01", "Starlight pooled along the polished deck.");
    let doc = parse_hsrmd(&script).expect("parse narration");
    let turn = &doc.turns[0];
    assert_eq!(turn.speaker, FRAME_NARRATOR_SPEAKER);
    assert!(turn.is_frame_narrator);
    assert_eq!(
        turn.frame_narrator_persona.as_deref(),
        Some(FRAME_NARRATOR_PERSONA)
    );
    assert_eq!(turn.kind, BeatKind::Narration);

    let compiled = compile_hsrmd_to_stage(&script, &HsrmdCompileOptions::default())
        .expect("compile narration");
    assert_eq!(compiled.narrator_persona, FRAME_NARRATOR_PERSONA);
    assert_eq!(compiled.narrator_voice_id, FRAME_NARRATOR_VOICE_ID);
    assert_eq!(
        compiled.stage3d_act.beats[0].vocal_fx,
        VocalFx::AeonResonance
    );
}

#[test]
fn parses_script_style_speaker_lines_and_scene_breaks() {
    let script = minimal_script(
        "book-02",
        r#"STELLE: Are we sure this heater works?
DAN_HENG: Marginally.

***
<!-- @scene: id=2 title="Everwinter Gate" pov=bronya location=belobog_gate lighting_mood=frost_dawn -->
Frost drifted across the parapet."#,
    );

    let doc = parse_hsrmd(&script).expect("parse multi-scene script");
    assert_eq!(doc.scenes.len(), 2);
    assert_eq!(doc.scenes[1].scene_id, "sc-02");
    assert_eq!(doc.scenes[1].title, "Everwinter Gate");
    assert_eq!(doc.scenes[1].pov, "bronya");
    assert_eq!(doc.scenes[1].lighting_mood, "frost_dawn");
    assert_eq!(doc.turns.len(), 3);
    assert_eq!(doc.turns[0].speaker, "stelle");
    assert_eq!(doc.turns[1].speaker, "dan_heng");
    assert_eq!(doc.turns[2].speaker, "narrator");
    assert_eq!(doc.turns[2].scene_id, "sc-02");
}

#[test]
fn spoiler_firewall_blocks_restricted_alias_in_books_1_through_4b_and_novellas() {
    let alias = restricted_alias();
    let early_volumes = [
        "book-01",
        "book-02",
        "book-03",
        "book-04a",
        "book-04b",
        "n1-1-belobog",
        "nc1-curio",
    ];
    for vol in early_volumes {
        assert!(is_early_spoiler_firewalled_volume(vol).expect("known volume"));
        let script = minimal_script(vol, &format!("A quiet echo mentioned {alias}."));
        let err = compile_hsrmd_to_stage(&script, &HsrmdCompileOptions::default())
            .expect_err("early volume leak must fail closed");
        assert!(
            matches!(err, HsrmdCompilerError::SpoilerFirewallViolation { .. }),
            "expected SpoilerFirewallViolation for {vol}, got {err:?}"
        );
    }
}

#[test]
fn spoiler_firewall_blocks_restricted_alias_in_frontmatter() {
    let alias = restricted_alias();

    let bad_book_title = format!(
        "---\nvolume_id: \"book-01\"\nbook_title: \"Chronicle of {alias}\"\nact_number: 1\nact_title: \"Opening\"\npov: \"stelle\"\n---\n\nQuiet hall.\n"
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&bad_book_title, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { ref location, .. }) if location == "frontmatter.book_title"
    ));

    let bad_epigraph = format!(
        "---\nvolume_id: \"book-03\"\nact_number: 2\nact_title: \"Scrolls\"\nepigraph: \"Notes on {alias}.\"\npov: \"dan_heng\"\n---\n\nQuiet hall.\n"
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&bad_epigraph, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { ref location, .. }) if location == "frontmatter.epigraph"
    ));

    let bad_dp = format!(
        "---\nvolume_id: \"book-04b\"\nact_number: 1\nact_title: \"Finale\"\ndramatis_personae_note: \"Narrator ({alias})\"\npov: \"stelle\"\n---\n\nQuiet hall.\n"
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&bad_dp, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { ref location, .. }) if location == "frontmatter.dramatis_personae_note"
    ));
}

#[test]
fn spoiler_firewall_blocks_restricted_alias_in_stage_captions_and_boss_markers() {
    let alias = restricted_alias();

    let caption_leak = minimal_script(
        "book-02",
        &format!("<!-- @caption: \"A banner reading {alias} falls.\" -->\n"),
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&caption_leak, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { .. })
    ));

    let play_leak = minimal_script(
        "book-04a",
        &format!(
            "<!-- @play: stage=\"Shadows spell {alias} across the marble.\" -->\nQuiet bells rang."
        ),
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&play_leak, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { ref location, .. }) if location.contains("stage_caption")
    ));

    let boss_leak = minimal_script(
        "book-04b",
        &format!(
            "<!-- @boss_phase: phase=2 boss=\"{alias}\" detail=\"Second form\" -->\nThe floor shattered."
        ),
    );
    assert!(matches!(
        compile_hsrmd_to_stage(&boss_leak, &HsrmdCompileOptions::default()),
        Err(HsrmdCompilerError::SpoilerFirewallViolation { ref location, .. }) if location.contains("boss_phase")
    ));
}

#[test]
fn spoiler_firewall_catches_case_variants_and_embedded_substrings() {
    let alias = restricted_alias();
    let variants = [
        alias.to_ascii_uppercase(),
        format!("echo_{alias}_sigil"),
        format!("{alias}'s laughter"),
    ];
    for variant in variants {
        let script = minimal_script("book-01", &format!("The mural bore {variant}."));
        let err = compile_hsrmd_to_stage(&script, &HsrmdCompileOptions::default())
            .expect_err("variant leak must fail closed");
        assert!(matches!(
            err,
            HsrmdCompilerError::SpoilerFirewallViolation { .. }
        ));
    }
}

#[test]
fn spoiler_firewall_permits_restricted_alias_in_book_5_and_beyond() {
    let alias = restricted_alias();
    for vol in ["book-05a", "book-05b", "n5-1-aftermath"] {
        assert!(!is_early_spoiler_firewalled_volume(vol).expect("known late volume"));
        let script = minimal_script(vol, &format!("The chronicle openly named {alias}."));
        let compiled = compile_hsrmd_to_stage(&script, &HsrmdCompileOptions::default())
            .expect("book >= 5 must permit late reveal");
        assert!(compiled.spoiler_report.passed);
        assert!(!compiled.spoiler_report.firewall_active);
        assert!(compiled.book_ordinal >= 5);
    }
}

#[test]
fn unknown_volume_fails_closed_under_spoiler_firewall() {
    assert!(matches!(
        classify_volume_book_ordinal("mystery-unreleased-arc"),
        Err(HsrmdCompilerError::UnknownVolume { .. })
    ));
    let script = minimal_script("mystery-unreleased-arc", "Nothing leaks here.");
    let err = compile_hsrmd_to_stage(&script, &HsrmdCompileOptions::default())
        .expect_err("unknown volume must fail closed");
    assert!(matches!(err, HsrmdCompilerError::UnknownVolume { .. }));
}

#[test]
fn extra_forbidden_token_hashes_block_custom_early_aliases() {
    let secret_hash = fnv1a_lower_str("star_vault_cipher");
    let script = minimal_script("book-02", "The ledger referenced star_vault_cipher.");
    let doc = parse_hsrmd(&script).expect("parse script");
    let err = audit_document_spoiler_firewall(&doc, &[secret_hash])
        .expect_err("custom forbidden hash must block in book-02");
    assert!(matches!(
        err,
        HsrmdCompilerError::SpoilerFirewallViolation { .. }
    ));
}

#[test]
fn stage3d_timeline_maintains_parity_and_monotonic_ordering() {
    let compiled = compile_hsrmd_to_stage(
        showcase_hsrmd_script(),
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Normal1x,
            distribution_profile: DistributionProfile::NonCommercial,
            max_unlocked_book: 1,
            world_album: Some(WorldAlbum::Hss),
            extra_forbidden_hashes: Vec::new(),
        },
    )
    .expect("compile showcase");

    assert_eq!(
        compiled.theater_timeline.frames.len(),
        compiled.stage3d_act.beats.len()
    );
    assert_eq!(
        compiled.lighting_presets.len(),
        compiled.stage3d_act.beats.len()
    );
    assert!(
        validate_cue_timeline(
            &compiled.act_id,
            &compiled.theater_timeline.frames,
            PlaybackSpeedMode::Normal1x
        )
        .is_ok()
    );
    assert!(
        compiled
            .theater_timeline
            .frames
            .windows(2)
            .all(|w| w[0].frame_ms < w[1].frame_ms && w[0].end_ms <= w[1].frame_ms)
    );
}

#[test]
fn commercial_profile_routes_backed_clones_to_canonical_narrator() {
    let compiled = compile_hsrmd_to_stage(
        showcase_hsrmd_script(),
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Normal1x,
            distribution_profile: DistributionProfile::Commercial,
            max_unlocked_book: 1,
            world_album: None,
            extra_forbidden_hashes: Vec::new(),
        },
    )
    .expect("commercial fallback compile");

    assert_eq!(compiled.world_album, WorldAlbum::Hss);
    assert!(compiled.theater_timeline.commercial_gate_report.passed);
    assert!(
        compiled
            .theater_timeline
            .commercial_gate_report
            .substituted_count
            >= 4
    );
    assert!(
        compiled
            .theater_timeline
            .frames
            .iter()
            .all(|f| f.resolved_voice_id == FRAME_NARRATOR_VOICE_ID)
    );
}

#[test]
fn turbo_2x_reduces_duration_while_skip_instant_is_zero_ms() {
    let script = showcase_hsrmd_script();
    let normal = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Normal1x,
            ..HsrmdCompileOptions::default()
        },
    )
    .expect("normal");
    let turbo = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Turbo2x,
            ..HsrmdCompileOptions::default()
        },
    )
    .expect("turbo");
    let skip = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::SkipInstant,
            ..HsrmdCompileOptions::default()
        },
    )
    .expect("skip");

    assert_eq!(
        turbo.theater_timeline.frames.len(),
        normal.theater_timeline.frames.len()
    );
    assert!(turbo.total_duration_ms < normal.total_duration_ms);
    assert!(turbo.total_duration_ms > 0);
    assert_eq!(skip.total_duration_ms, 0);
    assert_eq!(skip.blocking_duration_ms, 0);
    assert!(
        skip.vfx_choreographies
            .iter()
            .all(|c| c.blocking_duration_ms == 0)
    );
    assert!(
        skip.boss_transitions
            .iter()
            .all(|b| b.choreography.blocking_duration_ms == 0)
    );
}

#[test]
fn compilation_digest_is_deterministic_and_parameter_sensitive() {
    let script = showcase_hsrmd_script();
    let a = compile_hsrmd_to_stage(script, &HsrmdCompileOptions::default()).expect("run a");
    let b = compile_hsrmd_to_stage(script, &HsrmdCompileOptions::default()).expect("run b");
    let turbo = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            speed_mode: PlaybackSpeedMode::Turbo2x,
            ..HsrmdCompileOptions::default()
        },
    )
    .expect("turbo");
    let commercial = compile_hsrmd_to_stage(
        script,
        &HsrmdCompileOptions {
            distribution_profile: DistributionProfile::Commercial,
            ..HsrmdCompileOptions::default()
        },
    )
    .expect("commercial");

    assert_eq!(a.digest, b.digest);
    assert_ne!(a.digest, turbo.digest);
    assert_ne!(a.digest, commercial.digest);
    assert_eq!(infer_world_album("book-03", None), WorldAlbum::Xlu);
    assert_eq!(infer_world_album("book-04a", None), WorldAlbum::Pnc);
}

#[test]
fn showcase_report_and_json_round_trip_satisfy_all_invariants() {
    let report = run_hsrmd_stage_compiler_showcase();
    assert_eq!(report.act_id, "book-01-act-05");
    assert_eq!(report.campaign_main_books, 7);
    assert_eq!(report.campaign_novellas, 16);
    assert_eq!(report.campaign_total_acts, 51);
    assert_eq!(report.direction_cues_parsed, 5);
    assert!(report.omnivoice_tags_extracted >= 5);
    assert_eq!(report.boss_phase_transitions, 1);
    assert!(report.vfx_choreographies_compiled >= 1);
    assert_eq!(report.skip_duration_ms, 0);
    assert_eq!(report.skip_blocking_ms, 0);
    assert!(report.spoiler_firewall_passed);
    assert!(report.early_leak_blocked_fail_closed);
    assert!(report.late_volume_reveal_permitted);
    assert!(report.commercial_gate_passed);
    assert!(
        report
            .music_states_visited
            .contains(&MusicState::BossPhaseTwoTransition)
    );
    assert_ne!(report.normal_digest, report.turbo_digest);
    assert_ne!(report.normal_digest, report.skip_digest);

    let json = run_hsrmd_stage_compiler_showcase_json().expect("showcase json");
    let decoded: HsrmdStageCompilerReport =
        serde_json::from_str(&json).expect("deserialize showcase json");
    assert_eq!(decoded, report);
}

#[test]
fn empty_script_and_missing_volume_id_fail_closed() {
    assert!(matches!(
        parse_hsrmd("   \n\n "),
        Err(HsrmdCompilerError::EmptyDocument)
    ));
    let missing_vol = "---\nact_number: 1\nact_title: \"Untitled\"\n---\n\nHello.\n";
    assert!(matches!(
        parse_hsrmd(missing_vol),
        Err(HsrmdCompilerError::MissingFrontmatterField { field: "volume_id" })
    ));
}

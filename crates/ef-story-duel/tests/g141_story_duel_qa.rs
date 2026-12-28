//! Wave G141 QA integration tests for `ef-story-duel`.
//!
//! Covers full encounter script/checkpoint lifecycle progression, chapter-indexed
//! and cross-volume spoiler firewall checks, Commercial narrator fallback UUID
//! enforcement via `ef-stage3d-core`, zero-millisecond cue skip parity, and
//! deterministic seals and serialized digests.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, CastEntry, DistributionProfile, Mood, Pace,
    STAGE3D_SCHEMA_VERSION, SceneEntry, Stage3dAct, Stage3dValidationError, StageCueWindow,
    StageZone, VocalFx, VoiceBaseline, validate_act, validate_cue_pair_monotonic_pure,
    validate_cue_timeline_slice, validate_cue_window_pure,
};
use ef_story_duel::{
    EncounterCheckpoint, MAX_ENCOUNTER_SCRIPT_STEPS, PodScriptEvent, PodSimulationReport,
    SPOILER_BOOK_5A_GATE, StoryDuelBoundsError, StoryEncounterSpec, advance_script_step_pure,
    check_dialogue_line_allowed, compute_checkpoint_seal, find_encounter,
    is_book_5a_restricted_alias_allowed_pure, is_dialogue_gate_unlocked_pure,
    restore_encounter_checkpoint, run_pod_turn_loop, run_pod_turn_loop_with_events,
    save_encounter_checkpoint, story_catalog,
};

const COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn build_commercial_act_for_encounter(
    spec: &StoryEncounterSpec,
    non_commercial_only: bool,
) -> Stage3dAct {
    let cast = vec![CastEntry {
        id: "narrator".to_owned(),
        voice_id: COMMERCIAL_NARRATOR_UUID.to_owned(),
        voicebox_zip: None,
        avatar_path: None,
        baseline: VoiceBaseline::Neutral,
        style: "frame_narrator".to_owned(),
        non_commercial_only,
        default_stage_zone: StageZone::OffstageNarrator,
    }];
    let scenes = vec![SceneEntry {
        scene_id: "scene-0".to_owned(),
        chapter_id: spec.encounter_id.clone(),
        title: spec.title.clone(),
        pov: "Stelle".to_owned(),
        location: spec.stage3d_volume_id.clone(),
        lighting_mood: "neutral".to_owned(),
        participants: vec!["narrator".to_owned()],
    }];
    let beats = spec
        .cue_hooks
        .iter()
        .map(|hook| BeatEntry {
            audio_cue_id: hook.audio_cue_id.clone(),
            chapter_id: spec.encounter_id.clone(),
            scene_id: "scene-0".to_owned(),
            speaker: "narrator".to_owned(),
            is_frame_narrator: true,
            kind: BeatKind::StageDirection,
            stage_zone: StageZone::OffstageNarrator,
            stereo_pan: 0.0,
            camera_shot: CameraShot::NarratorOverlook,
            lighting_mood: "neutral".to_owned(),
            mood: Mood::Neutral,
            intensity: 0,
            pace: Pace::Normal,
            pause_ms: 0,
            nv_tags: Vec::new(),
            facial_expression: "neutral".to_owned(),
            blendshape_hint: BTreeMap::new(),
            vocal_fx: VocalFx::None,
            text: hook.caption_preview.clone(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        })
        .collect();
    let sound_events = spec.cue_hooks.iter().map(|h| h.to_sound_event()).collect();

    Stage3dAct {
        schema_version: STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: spec.stage3d_volume_id.clone(),
        book_title: spec.title.clone(),
        act_number: spec.stage3d_act_number,
        act_title: spec.encounter_id.clone(),
        narrator_persona: "aeon_aha".to_owned(),
        narrator_voice_id: COMMERCIAL_NARRATOR_UUID.to_owned(),
        distribution_profile: DistributionProfile::Commercial,
        cast,
        scenes,
        beats,
        sound_events,
    }
}

#[test]
fn script_walk_checkpoint_tamper_matrix_and_defeat_cue_progression() {
    let mut step = 0u32;
    while step < MAX_ENCOUNTER_SCRIPT_STEPS {
        step = advance_script_step_pure(step, step + 1, MAX_ENCOUNTER_SCRIPT_STEPS)
            .expect("single-step advance must succeed");
    }
    assert_eq!(step, MAX_ENCOUNTER_SCRIPT_STEPS);
    assert_eq!(
        advance_script_step_pure(
            MAX_ENCOUNTER_SCRIPT_STEPS,
            MAX_ENCOUNTER_SCRIPT_STEPS + 1,
            MAX_ENCOUNTER_SCRIPT_STEPS,
        ),
        Err(StoryDuelBoundsError::StepOutOfBounds {
            step: MAX_ENCOUNTER_SCRIPT_STEPS + 1,
            total_steps: MAX_ENCOUNTER_SCRIPT_STEPS,
        })
    );

    let cp = save_encounter_checkpoint(7, 2, 11, 5, 24, 30, 2).expect("save valid cp");
    assert_eq!(restore_encounter_checkpoint(&cp), Ok(cp));

    let variants: [EncounterCheckpoint; 8] = [
        EncounterCheckpoint {
            encounter_id: cp.encounter_id ^ 1,
            ..cp
        },
        EncounterCheckpoint {
            book_index: cp.book_index ^ 1,
            ..cp
        },
        EncounterCheckpoint {
            chapter_index: cp.chapter_index ^ 1,
            ..cp
        },
        EncounterCheckpoint {
            script_step: cp.script_step ^ 1,
            ..cp
        },
        EncounterCheckpoint {
            total_steps: cp.total_steps ^ 1,
            ..cp
        },
        EncounterCheckpoint {
            player_life: cp.player_life ^ 1,
            ..cp
        },
        EncounterCheckpoint {
            boss_phase: cp.boss_phase ^ 1,
            ..cp
        },
        EncounterCheckpoint {
            integrity_seal: cp.integrity_seal ^ 1,
            ..cp
        },
    ];
    for tampered in variants {
        assert_eq!(
            restore_encounter_checkpoint(&tampered),
            Err(StoryDuelBoundsError::CheckpointCorrupted)
        );
    }

    let act0 = find_encounter("hss-act-00-doomsday-beast").expect("act 0 present");
    let defeat_events = [PodScriptEvent::SetPlayerLife {
        turn: 2,
        player: PlayerId(0),
        life: 0,
    }];
    let defeat_report =
        run_pod_turn_loop_with_events(&act0, 10, &defeat_events).expect("defeat simulation");
    assert!(!defeat_report.reached_turn_limit);
    assert_eq!(defeat_report.final_active_players, 1);
    assert!(
        defeat_report
            .fired_cue_hooks
            .contains(&"hss-00-defeat".to_owned())
    );
    assert!(
        !defeat_report
            .fired_cue_hooks
            .contains(&"hss-00-victory".to_owned())
    );
}

#[test]
fn chapter_indexed_spoiler_firewall_and_early_volume_prefixes() {
    assert_eq!(SPOILER_BOOK_5A_GATE, 5);
    assert!(!is_dialogue_gate_unlocked_pure(4, u16::MAX, 5, 0));
    assert!(is_dialogue_gate_unlocked_pure(5, 0, 5, 0));
    assert!(!is_book_5a_restricted_alias_allowed_pure(4));
    assert!(is_book_5a_restricted_alias_allowed_pure(5));

    for book in 0..SPOILER_BOOK_5A_GATE {
        assert_eq!(
            check_dialogue_line_allowed(book, 99, 0, 0, true),
            Err(StoryDuelBoundsError::SpoilerGateBlocked {
                reader_book: book,
                reader_chapter: 99,
            })
        );
    }
    assert_eq!(check_dialogue_line_allowed(5, 0, 0, 0, true), Ok(()));

    let gated = concat!("ni", "hilux");
    let zw_obfuscated = format!("{}\u{200B}{}", "ni", "hilux");
    let base = find_encounter("hss-act-00-doomsday-beast").expect("act 0 present");

    for early_vol in ["book-01", "book-04b", "n1-1", "nc1"] {
        let mut leaking = base.clone();
        leaking.stage3d_volume_id = early_vol.to_owned();
        leaking.cue_hooks[0].caption_preview = format!("Spoiler {zw_obfuscated}");
        assert!(
            leaking.validate_spoiler_firewall().is_err(),
            "expected firewall rejection for early volume `{early_vol}`"
        );
    }

    let mut unlocked = base;
    unlocked.stage3d_volume_id = "book-05a".to_owned();
    unlocked.cue_hooks[0].volume_id = "book-05a".to_owned();
    unlocked.cue_hooks[0].caption_preview = format!("Unlocked {gated}");
    assert!(unlocked.validate_spoiler_firewall().is_ok());

    unlocked.cue_hooks[0].volume_id = "n4-1".to_owned();
    assert!(
        unlocked.validate_spoiler_firewall().is_err(),
        "cross-volume early hook must still fail firewall"
    );
}

#[test]
fn commercial_narrator_fallback_uuid_enforced_by_stage3d_validator() {
    for spec in story_catalog() {
        let ok_act = build_commercial_act_for_encounter(&spec, false);
        assert_eq!(ok_act.narrator_voice_id, COMMERCIAL_NARRATOR_UUID);
        assert!(
            validate_act(&ok_act).is_ok(),
            "expected Commercial act with canonical UUID to pass for {}",
            spec.encounter_id
        );

        let blocked_act = build_commercial_act_for_encounter(&spec, true);
        let errs = validate_act(&blocked_act).expect_err("cloned voice must fail Commercial");
        assert!(errs.iter().any(|err| matches!(
            err,
            Stage3dValidationError::CommercialVoiceLicenseViolation { voice_id, .. }
                if voice_id == COMMERCIAL_NARRATOR_UUID
        )));
    }
}

#[test]
fn zero_ms_cue_skip_parity_and_deterministic_digests() {
    let windows = [
        StageCueWindow {
            start_ms: 0,
            end_ms: 0,
        },
        StageCueWindow {
            start_ms: 0,
            end_ms: 0,
        },
        StageCueWindow {
            start_ms: 250,
            end_ms: 250,
        },
    ];
    for w in windows {
        assert_eq!(validate_cue_window_pure(w), Ok(0));
    }
    assert_eq!(
        validate_cue_pair_monotonic_pure(windows[0], windows[1]),
        Ok(0)
    );
    assert!(validate_cue_timeline_slice(&windows).is_ok());

    let act1 = find_encounter("jarilo-act-01-cocolia").expect("act 1 present");
    let run_a = run_pod_turn_loop(&act1, 8).expect("run a");
    let run_b = run_pod_turn_loop(&act1, 8).expect("run b");
    assert_eq!(run_a, run_b);

    let explicit_phase = [PodScriptEvent::BossPhaseShift { turn: 4, phase: 2 }];
    let run_explicit =
        run_pod_turn_loop_with_events(&act1, 8, &explicit_phase).expect("explicit phase run");
    assert_eq!(run_explicit.total_turns, run_a.total_turns);
    assert_eq!(
        run_explicit.total_priority_passes,
        run_a.total_priority_passes
    );
    assert_eq!(run_explicit.fired_cue_hooks, run_a.fired_cue_hooks);
    assert_eq!(
        run_explicit.final_active_players,
        run_a.final_active_players
    );
    assert_eq!(run_explicit.reached_turn_limit, run_a.reached_turn_limit);

    let report_json_a = serde_json::to_string(&run_a).expect("serialize report a");
    let report_json_b = serde_json::to_string(&run_b).expect("serialize report b");
    assert_eq!(report_json_a, report_json_b);
    assert!(report_json_a.is_ascii());
    let decoded: PodSimulationReport =
        serde_json::from_str(&report_json_a).expect("round-trip report");
    assert_eq!(decoded, run_a);

    let cp_a = save_encounter_checkpoint(1, 0, 1, 1, 4, 20, 1).expect("cp a");
    let cp_b = save_encounter_checkpoint(1, 0, 1, 1, 4, 20, 1).expect("cp b");
    let cp_c = save_encounter_checkpoint(1, 0, 1, 2, 4, 20, 1).expect("cp c");
    assert_eq!(
        compute_checkpoint_seal(&cp_a),
        compute_checkpoint_seal(&cp_b)
    );
    assert_ne!(
        compute_checkpoint_seal(&cp_a),
        compute_checkpoint_seal(&cp_c)
    );

    let catalog_json = serde_json::to_vec(&story_catalog()).expect("serialize catalog");
    assert!(catalog_json.is_ascii());
    assert!(
        !String::from_utf8(catalog_json)
            .expect("ascii utf8")
            .to_ascii_lowercase()
            .contains(concat!("ni", "hilux"))
    );
}

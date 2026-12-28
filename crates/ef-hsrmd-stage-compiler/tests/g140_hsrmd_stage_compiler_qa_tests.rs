#![forbid(unsafe_code)]

use ef_hsrmd_stage_compiler::{
    EARLY_FIREWALL_MAX_BOOK_ORDINAL, HsrmdCompileOptions, HsrmdCompilerError,
    HsrmdStageCompilerReport, MAX_DIALOGUE_LINE_BYTES, MAX_MAIN_BOOK_ACTS, MAX_SCENES_PER_ACT,
    MIN_ACT_COUNT, NOVELLA_EXACT_ACTS, STAGE_BOUNDS_KANI_HARNESS_COUNT, StageCueBoundsError,
    StageCueCursor, StageGranularity, clamp_act_count_pure, classify_volume_book_ordinal,
    compile_hsrmd_to_stage, contains_restricted_alias, effective_dialogue_max_bytes_pure,
    is_cue_strictly_after_pure, is_early_spoiler_firewalled_volume, lighting_preset_for_mood,
    parse_hsrmd, run_hsrmd_stage_compiler_showcase, run_hsrmd_stage_compiler_showcase_json,
    showcase_hsrmd_script, validate_act_count_pure, validate_cue_order_step_pure,
    validate_dialogue_line,
};

#[test]
fn act_scene_cue_order_and_dialogue_line_bounds_fail_closed() {
    assert_eq!(STAGE_BOUNDS_KANI_HARNESS_COUNT, 2);
    const {
        assert!(MIN_ACT_COUNT == 1);
        assert!(NOVELLA_EXACT_ACTS == 1);
        assert!(MAX_MAIN_BOOK_ACTS == 5);
        assert!(MAX_SCENES_PER_ACT >= 1);
    }

    assert_eq!(clamp_act_count_pure(0, StageGranularity::MainBook), 1);
    assert_eq!(
        clamp_act_count_pure(9, StageGranularity::MainBook),
        MAX_MAIN_BOOK_ACTS
    );
    assert_eq!(
        clamp_act_count_pure(5, StageGranularity::Novella),
        NOVELLA_EXACT_ACTS
    );
    assert_eq!(
        validate_act_count_pure(2, StageGranularity::Novella),
        Err(StageCueBoundsError::InvalidActCount {
            count: 2,
            granularity: StageGranularity::Novella,
        })
    );
    assert_eq!(
        validate_act_count_pure(MAX_MAIN_BOOK_ACTS, StageGranularity::MainBook),
        Ok(MAX_MAIN_BOOK_ACTS)
    );

    let c0 = StageCueCursor {
        act: 1,
        scene: 0,
        line: 5,
    };
    let c1 = StageCueCursor {
        act: 1,
        scene: 0,
        line: 6,
    };
    let c_back = StageCueCursor {
        act: 1,
        scene: 0,
        line: 4,
    };
    assert!(is_cue_strictly_after_pure(c0, c1));
    assert!(!is_cue_strictly_after_pure(c1, c0));
    assert!(!is_cue_strictly_after_pure(c0, c0));
    assert_eq!(
        validate_cue_order_step_pure(c0, c1, StageGranularity::MainBook),
        Ok(c1)
    );
    assert_eq!(
        validate_cue_order_step_pure(c0, c_back, StageGranularity::MainBook),
        Err(StageCueBoundsError::NonMonotonicCueOrder {
            prev_act: 1,
            prev_scene: 0,
            prev_line: 5,
            next_act: 1,
            next_scene: 0,
            next_line: 4,
        })
    );
    assert!(matches!(
        validate_cue_order_step_pure(
            c0,
            StageCueCursor {
                act: 1,
                scene: MAX_SCENES_PER_ACT + 1,
                line: 0,
            },
            StageGranularity::MainBook,
        ),
        Err(StageCueBoundsError::InvalidSceneIndex { .. })
    ));

    assert_eq!(
        effective_dialogue_max_bytes_pure(0),
        MAX_DIALOGUE_LINE_BYTES
    );
    assert_eq!(
        effective_dialogue_max_bytes_pure(MAX_DIALOGUE_LINE_BYTES + 100),
        MAX_DIALOGUE_LINE_BYTES
    );
    assert_eq!(
        validate_dialogue_line("   \t ", 128),
        Err(StageCueBoundsError::EmptyDialogueLine)
    );
    assert_eq!(validate_dialogue_line("Follow the rail.", 128), Ok(16));
    let oversized = "a".repeat(MAX_DIALOGUE_LINE_BYTES + 1);
    assert_eq!(
        validate_dialogue_line(&oversized, MAX_DIALOGUE_LINE_BYTES),
        Err(StageCueBoundsError::DialogueLineTooLong {
            len: MAX_DIALOGUE_LINE_BYTES + 1,
            max: MAX_DIALOGUE_LINE_BYTES,
        })
    );
}

#[test]
fn malformed_hsrmd_and_early_volume_spoiler_leaks_fail_closed() {
    assert!(matches!(
        parse_hsrmd("   \n\t "),
        Err(HsrmdCompilerError::EmptyDocument)
    ));
    assert!(matches!(
        parse_hsrmd("---\nvolume_id: book-01\nact_number: 1\n"),
        Err(HsrmdCompilerError::InvalidFrontmatter { .. })
    ));

    let bad_mood = "\
---
volume_id: book-01
act_number: 1
title: Bad Mood
---
<!-- @dir: speaker=stelle mood=nonexistent pace=normal intensity=1 -->
Test.
";
    assert!(matches!(
        parse_hsrmd(bad_mood),
        Err(HsrmdCompilerError::InvalidMood { .. })
    ));

    let bad_intensity = "\
---
volume_id: book-01
act_number: 1
title: Bad Intensity
---
<!-- @dir: speaker=stelle mood=neutral pace=normal intensity=9 -->
Test.
";
    assert!(matches!(
        parse_hsrmd(bad_intensity),
        Err(HsrmdCompilerError::InvalidIntensity { .. })
    ));

    let bad_tag = "\
---
volume_id: book-01
act_number: 1
title: Bad Tag
---
<!-- @dir: speaker=stelle mood=neutral pace=normal intensity=1 nv_prefix=not_a_real_tag -->
Test.
";
    assert!(matches!(
        parse_hsrmd(bad_tag),
        Err(HsrmdCompilerError::InvalidOmniVoiceTag { .. })
    ));

    assert_eq!(classify_volume_book_ordinal("book-01"), Ok(1));
    assert_eq!(
        is_early_spoiler_firewalled_volume("book-01"),
        Ok(1 <= EARLY_FIREWALL_MAX_BOOK_ORDINAL)
    );
    assert_eq!(is_early_spoiler_firewalled_volume("book-05a"), Ok(false));

    let restricted_token = ["ni", "hilux"].concat();
    assert!(contains_restricted_alias(&restricted_token, &[]));
    assert!(!contains_restricted_alias("Clean stage line.", &[]));

    let leaked_script = format!(
        "---\nvolume_id: book-01\nact_number: 1\ntitle: Leak Check\n---\n<!-- @dir: speaker=narrator mood=neutral pace=normal intensity=0 -->\nWhispered {restricted_token} in the hall.\n"
    );
    assert!(compile_hsrmd_to_stage(&leaked_script, &HsrmdCompileOptions::default()).is_err());
}

#[test]
fn stage_compilation_determinism_skip_instant_and_showcase_roundtrip() {
    let script = showcase_hsrmd_script();
    let opts = HsrmdCompileOptions::default();
    let stage_a = compile_hsrmd_to_stage(script, &opts).expect("compile showcase a");
    let stage_b = compile_hsrmd_to_stage(script, &opts).expect("compile showcase b");
    assert_eq!(stage_a.act_id, stage_b.act_id);
    assert_eq!(stage_a.spoiler_report, stage_b.spoiler_report);
    assert!(stage_a.spoiler_report.passed);
    assert_eq!(stage_a.spoiler_report.violations, 0);
    assert_eq!(stage_a.lighting_presets, stage_b.lighting_presets);
    assert_eq!(
        stage_a.theater_timeline.frames.len(),
        stage_b.theater_timeline.frames.len()
    );
    assert!(!stage_a.theater_timeline.frames.is_empty());

    let json_a = serde_json::to_string(&stage_a).expect("serialize stage a");
    let json_b = serde_json::to_string(&stage_b).expect("serialize stage b");
    assert_eq!(json_a, json_b);

    let preset_calm = lighting_preset_for_mood("calm", false);
    let preset_boss = lighting_preset_for_mood("tense", true);
    assert_ne!(preset_calm, preset_boss);

    let report_a = run_hsrmd_stage_compiler_showcase();
    let report_b = run_hsrmd_stage_compiler_showcase();
    assert_eq!(report_a, report_b);
    assert!(report_a.spoiler_firewall_passed);
    assert!(report_a.early_leak_blocked_fail_closed);
    assert_eq!(report_a.skip_duration_ms, 0);
    assert_eq!(report_a.skip_blocking_ms, 0);
    assert!(report_a.turbo_duration_ms <= report_a.normal_duration_ms);
    assert!(report_a.frame_count > 0);
    assert!(report_a.direction_cues_parsed > 0);

    let report_json_a = run_hsrmd_stage_compiler_showcase_json().expect("showcase json a");
    let report_json_b = run_hsrmd_stage_compiler_showcase_json().expect("showcase json b");
    assert!(report_json_a.is_ascii());
    assert_eq!(report_json_a, report_json_b);
    let report_back: HsrmdStageCompilerReport =
        serde_json::from_str(&report_json_a).expect("deserialize report");
    assert_eq!(report_back, report_a);
}

use ef_hsrmd_stage_compiler::act_scene_cue_and_line_bounds::{
    MAX_DIALOGUE_LINE_BYTES, MAX_MAIN_BOOK_ACTS, NOVELLA_EXACT_ACTS,
    STAGE_BOUNDS_KANI_HARNESS_COUNT, StageCueBoundsError, StageCueCursor, StageGranularity,
    clamp_act_count_pure, validate_act_count_pure, validate_cue_order_step_pure,
    validate_dialogue_line,
};

#[test]
fn act_count_locks_main_books_to_5_and_novellas_to_1() {
    assert_eq!(STAGE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_act_count_pure(0, StageGranularity::MainBook), 1);
    assert_eq!(
        clamp_act_count_pure(99, StageGranularity::MainBook),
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
        validate_act_count_pure(5, StageGranularity::MainBook),
        Ok(5)
    );
}

#[test]
fn cue_order_monotonic_and_dialogue_line_validation() {
    let c0 = StageCueCursor {
        act: 1,
        scene: 0,
        line: 10,
    };
    let c_same = c0;
    assert_eq!(
        validate_cue_order_step_pure(c0, c_same, StageGranularity::MainBook),
        Err(StageCueBoundsError::NonMonotonicCueOrder {
            prev_act: 1,
            prev_scene: 0,
            prev_line: 10,
            next_act: 1,
            next_scene: 0,
            next_line: 10,
        })
    );

    let c1 = StageCueCursor {
        act: 1,
        scene: 1,
        line: 0,
    };
    assert_eq!(
        validate_cue_order_step_pure(c0, c1, StageGranularity::MainBook),
        Ok(c1)
    );

    assert_eq!(
        validate_dialogue_line("   ", 128),
        Err(StageCueBoundsError::EmptyDialogueLine)
    );
    assert_eq!(validate_dialogue_line("Witness the stars.", 128), Ok(18));
    let oversized = "x".repeat(MAX_DIALOGUE_LINE_BYTES + 1);
    assert_eq!(
        validate_dialogue_line(&oversized, 0),
        Err(StageCueBoundsError::DialogueLineTooLong {
            len: MAX_DIALOGUE_LINE_BYTES + 1,
            max: MAX_DIALOGUE_LINE_BYTES,
        })
    );
}

#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-hsrmd-stage-compiler` covering extended
//! invisible/bidi obfuscation stripping in the early-volume Spoiler Firewall
//! and strict act-count/cue-order bounds.

use ef_hsrmd_stage_compiler::{
    HsrmdCompileOptions, HsrmdCompilerError, StageCueCursor, StageGranularity,
    compile_hsrmd_to_stage, contains_restricted_alias, validate_act_count_pure,
    validate_cue_order_step_pure,
};

#[test]
fn spoiler_firewall_blocks_invisible_and_rlm_reversed_alias_leaks() {
    let base = concat!("nihi", "lux");
    let mongolian_split = format!("{}\u{180E}{}\u{2062}{}", "ni", "hi", "lux");
    let rlm_reversed: String = std::iter::once('\u{200F}')
        .chain(base.chars().rev())
        .collect();
    let alm_reversed: String = std::iter::once('\u{061C}')
        .chain(base.chars().rev())
        .collect();

    assert!(contains_restricted_alias(&mongolian_split, &[]));
    assert!(contains_restricted_alias(&rlm_reversed, &[]));
    assert!(contains_restricted_alias(&alm_reversed, &[]));

    let early_script = format!(
        "---\nvolume_id: book-01\nchapter_id: B01.P1.C01\nact_number: 1\nact_title: Opening\npov: stelle\nlocation: hss_master_control_zone\nnarrator_persona: aeon_aha\n---\n\n{mongolian_split} watches from above.\n"
    );
    let err = compile_hsrmd_to_stage(&early_script, &HsrmdCompileOptions::default())
        .expect_err("early volume must block obfuscated alias");
    assert!(matches!(
        err,
        HsrmdCompilerError::SpoilerFirewallViolation { .. }
    ));
}

#[test]
fn stage_granularity_and_cue_order_bounds_hold() {
    assert!(validate_act_count_pure(5, StageGranularity::MainBook).is_ok());
    assert!(validate_act_count_pure(6, StageGranularity::MainBook).is_err());
    assert!(validate_act_count_pure(1, StageGranularity::Novella).is_ok());
    assert!(validate_act_count_pure(2, StageGranularity::Novella).is_err());

    let prev = StageCueCursor {
        act: 1,
        scene: 1,
        line: 5,
    };
    let next = StageCueCursor {
        act: 1,
        scene: 1,
        line: 6,
    };
    assert!(validate_cue_order_step_pure(prev, next, StageGranularity::MainBook).is_ok());
    assert!(validate_cue_order_step_pure(next, prev, StageGranularity::MainBook).is_err());
}

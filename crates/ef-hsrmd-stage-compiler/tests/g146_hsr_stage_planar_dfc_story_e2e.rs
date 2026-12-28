//! G146.51 E2E tests for `ef-hsrmd-stage-compiler`.
//!
//! Covers Book 1-4B Spoiler Firewall blocking Mathematical Alphanumeric,
//! Circled Latin, leetspeak, combining, homoglyph, invisible, and bidi-reversed
//! alias obfuscations even without caller-supplied hashes, control-char
//! rejection in HSR-MD parsing, Commercial narrator fallback UUID, and stage
//! granularity/cue bounds.

#![forbid(unsafe_code)]

use ef_hsrmd_stage_compiler::{
    FRAME_NARRATOR_VOICE_ID, HsrmdCompileOptions, HsrmdCompilerError, StageCueCursor,
    StageGranularity, compile_hsrmd_to_stage, contains_restricted_alias, parse_hsrmd,
    validate_act_count_pure, validate_cue_order_step_pure, validate_dialogue_line,
};

#[test]
fn spoiler_firewall_blocks_math_circled_leetspeak_combining_and_bidi_aliases() {
    assert_eq!(
        FRAME_NARRATOR_VOICE_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let plain = concat!("ni", "hi", "lux");
    let reversed: String = plain.chars().rev().collect();
    let hostile_variants = [
        plain.to_owned(),
        "n1h!lux".to_owned(),
        "n\u{0301}i\u{200B}h\u{00AD}i\u{180E}l\u{2060}u\u{FEFF}x".to_owned(),
        format!("\u{202E}{reversed}\u{202C}"),
        "\u{1D40D}\u{1D422}\u{1D421}\u{1D422}\u{1D425}\u{1D42E}\u{1D431}".to_owned(),
        "\u{24DD}\u{24D8}\u{24D7}\u{24D8}\u{24DB}\u{24E4}\u{24E7}".to_owned(),
        format!("\u{043F}\u{0456}{}", &plain[2..]),
    ];

    for variant in &hostile_variants {
        assert!(
            contains_restricted_alias(variant, &[]),
            "firewall missed obfuscated alias variant"
        );
        let early_md = format!(
            "---\nvolume_id: book-02\nchapter_id: B02.P1.C01\nact_number: 1\nact_title: Snow\npov: stelle\nlocation: jarilo_boulder_town\n---\n\n{variant} smiles in the rafters.\n"
        );
        let err = compile_hsrmd_to_stage(&early_md, &HsrmdCompileOptions::default())
            .expect_err("early book must block obfuscated alias");
        assert!(matches!(
            err,
            HsrmdCompilerError::SpoilerFirewallViolation { .. }
        ));
    }

    // Book 5A permits post-reveal alias usage.
    let late_md = format!(
        "---\nvolume_id: book-05a\nchapter_id: B05A.P1.C01\nact_number: 1\nact_title: Reveal\npov: stelle\nlocation: astral_express\n---\n\n{plain} steps forward.\n"
    );
    assert!(compile_hsrmd_to_stage(&late_md, &HsrmdCompileOptions::default()).is_ok());
}

#[test]
fn parser_rejects_control_chars_and_enforces_act_cue_and_line_bounds() {
    for ctrl in ['\0', '\x07', '\x1b', '\x7f'] {
        let bad = format!(
            "---\nvolume_id: book-01\nchapter_id: B01.C01\nact_number: 1\nact_title: Bad{ctrl}\npov: stelle\nlocation: hss_bay\n---\n\nLine.\n"
        );
        assert!(matches!(
            parse_hsrmd(&bad),
            Err(HsrmdCompilerError::InvalidFrontmatter { .. })
        ));
    }

    assert!(validate_act_count_pure(5, StageGranularity::MainBook).is_ok());
    assert!(validate_act_count_pure(6, StageGranularity::MainBook).is_err());
    assert!(validate_act_count_pure(1, StageGranularity::Novella).is_ok());
    assert!(validate_act_count_pure(2, StageGranularity::Novella).is_err());

    let c0 = StageCueCursor {
        act: 1,
        scene: 0,
        line: 1,
    };
    let c1 = StageCueCursor {
        act: 1,
        scene: 0,
        line: 2,
    };
    assert!(validate_cue_order_step_pure(c0, c1, StageGranularity::MainBook).is_ok());
    assert!(validate_cue_order_step_pure(c1, c0, StageGranularity::MainBook).is_err());
    assert!(validate_dialogue_line("", 64).is_err());
    assert!(validate_dialogue_line("ok", 64).is_ok());
    assert!(validate_dialogue_line(&"a".repeat(65), 64).is_err());
}

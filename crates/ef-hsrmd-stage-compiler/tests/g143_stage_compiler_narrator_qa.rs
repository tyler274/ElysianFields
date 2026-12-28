//! G143.37 QA suite for `ef-hsrmd-stage-compiler`.
//!
//! Covers canonical frame narrator UUID lock (`00613a3b-6460-4b4c-81df-13b06418310e`),
//! Book 1-4B Spoiler Firewall blocking (including homoglyph and bidi variants),
//! Book 5A+ unlock, dialogue byte and act-count bounds, and deterministic
//! showcase verification.

#![forbid(unsafe_code)]

use ef_hsrmd_stage_compiler::{
    EARLY_FIREWALL_MAX_BOOK_ORDINAL, FRAME_NARRATOR_VOICE_ID, MAX_DIALOGUE_LINE_BYTES,
    MAX_MAIN_BOOK_ACTS, NOVELLA_EXACT_ACTS, StageGranularity, classify_volume_book_ordinal,
    contains_restricted_alias, is_early_spoiler_firewalled_volume,
    run_hsrmd_stage_compiler_showcase, validate_act_count_pure, validate_dialogue_line,
};

#[test]
fn narrator_uuid_lock_and_early_volume_spoiler_firewall_hold() {
    assert_eq!(
        FRAME_NARRATOR_VOICE_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(EARLY_FIREWALL_MAX_BOOK_ORDINAL, 4);

    assert_eq!(is_early_spoiler_firewalled_volume("book-01"), Ok(true));
    assert_eq!(is_early_spoiler_firewalled_volume("book-04b"), Ok(true));
    assert_eq!(is_early_spoiler_firewalled_volume("book-05a"), Ok(false));
    assert_eq!(is_early_spoiler_firewalled_volume("book-05b"), Ok(false));
    assert!(classify_volume_book_ordinal("unknown-vol-xyz").is_err());

    let plain = concat!("Nihi", "lux");
    assert!(contains_restricted_alias(plain, &[]));
    assert!(contains_restricted_alias(
        &format!("N\u{200B}i\u{00AD}h\u{202E}i{}", "lux"),
        &[]
    ));
    assert!(contains_restricted_alias(concat!("N1h1", "lux"), &[]));
    assert!(!contains_restricted_alias("Aeon Aha", &[]));
}

#[test]
fn stage_compiler_act_bounds_dialogue_bytes_and_showcase_determinism() {
    assert!(validate_act_count_pure(MAX_MAIN_BOOK_ACTS, StageGranularity::MainBook).is_ok());
    assert!(validate_act_count_pure(MAX_MAIN_BOOK_ACTS + 1, StageGranularity::MainBook).is_err());
    assert!(validate_act_count_pure(NOVELLA_EXACT_ACTS, StageGranularity::Novella).is_ok());
    assert!(validate_act_count_pure(5, StageGranularity::Novella).is_err());

    let ok_line = "a".repeat(MAX_DIALOGUE_LINE_BYTES);
    let too_long = "a".repeat(MAX_DIALOGUE_LINE_BYTES + 1);
    assert!(validate_dialogue_line(&ok_line, MAX_DIALOGUE_LINE_BYTES).is_ok());
    assert!(validate_dialogue_line(&too_long, MAX_DIALOGUE_LINE_BYTES).is_err());

    let show_a = run_hsrmd_stage_compiler_showcase();
    let show_b = run_hsrmd_stage_compiler_showcase();
    assert_eq!(show_a.normal_digest, show_b.normal_digest);
    assert!(show_a.spoiler_firewall_passed);
    assert!(show_a.commercial_gate_passed);
}

#![forbid(unsafe_code)]

use ef_mtg_tutorial::{
    DirectorError, GuidanceDirector, GuidanceLevel, HighlightTarget, MAX_DIRECTOR_SNAPSHOT_BYTES,
    TutorialPrompt,
};

#[test]
fn gentle_recovery_strips_extended_invisible_format_and_bidi_chars() {
    let base = TutorialPrompt {
        step_id: "step_1".to_owned(),
        headline: "Play a land".to_owned(),
        plain_language_explanation: "Click a land.".to_owned(),
        why_this_matters: "Lands make mana.".to_owned(),
        cr_reference: "CR 305.2".to_owned(),
        highlight_target: HighlightTarget::PassPriorityButton,
        voice_cue_id: None,
        allow_safe_rewind: false,
        suggested_action_label: "Play Land".to_owned(),
    };

    let hostile = "Stel\u{00AD}\u{061C}\u{180E}\u{2060}\u{2061}\u{2062}\u{2063}\u{2064}\u{2065}\u{202E}\u{FEFF}\x07le\nMove";
    let recovered = base.for_gentle_recovery(hostile, "not\u{180E}\u{2064}legal", "Try again.");
    assert!(recovered.allow_safe_rewind);
    assert!(recovered.plain_language_explanation.contains("Stelle Move"));
    assert!(recovered.plain_language_explanation.contains("notlegal"));
    for bad in [
        '\u{00AD}', '\u{061C}', '\u{180E}', '\u{2060}', '\u{2061}', '\u{2062}', '\u{2063}',
        '\u{2064}', '\u{2065}', '\u{202E}', '\u{FEFF}', '\x07',
    ] {
        assert!(!recovered.plain_language_explanation.contains(bad));
    }
}

#[test]
fn director_snapshot_rejects_oversized_json_and_preserves_level() {
    let oversized = " ".repeat(MAX_DIRECTOR_SNAPSHOT_BYTES + 1);
    assert!(matches!(
        GuidanceDirector::from_snapshot_json(&oversized),
        Err(DirectorError::SnapshotTooLarge { .. })
    ));

    let director = GuidanceDirector::new(GuidanceLevel::HandHeld);
    let json = director.to_snapshot_json().expect("serialize");
    let restored = GuidanceDirector::from_snapshot_json(&json).expect("restore");
    assert_eq!(restored.guidance_level(), GuidanceLevel::HandHeld);
}

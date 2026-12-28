#![forbid(unsafe_code)]

use ef_asset_prompt_forge::{
    COMMERCIAL_NARRATOR_FALLBACK_UUID, ReplacementPackError, build_commercial_replacement_pack,
    verify_commercial_replacement_pack,
};

#[test]
fn prompt_forge_outputs_pure_ascii_spoiler_free_prompts_and_narrator_uuid() {
    assert_eq!(
        COMMERCIAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let pack = build_commercial_replacement_pack();
    verify_commercial_replacement_pack(&pack).expect("canonical pack must verify");
    assert!(!pack.entries.is_empty());
    for entry in &pack.entries {
        assert!(entry.title.is_ascii());
        assert!(entry.prompt_text.is_ascii());
    }

    let mut bad_bidi = pack.clone();
    bad_bidi.entries[0].prompt_text = "Astral\u{202e}corridor".to_owned();
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_bidi),
        Err(ReplacementPackError::InvalidAscii { .. })
    ));

    let mut bad_spoiler = pack;
    bad_spoiler.entries[0].prompt_text = format!("Echo of {}", concat!("ni", "hi", "lux"));
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_spoiler),
        Err(ReplacementPackError::CleanRoomViolation { .. }
            | ReplacementPackError::SpoilerViolation { .. })
    ));
}

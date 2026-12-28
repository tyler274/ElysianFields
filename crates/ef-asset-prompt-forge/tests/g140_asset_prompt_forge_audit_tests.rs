#![forbid(unsafe_code)]
//! Regression tests for the G140 audit of `ef-asset-prompt-forge`.

use ef_asset_prompt_forge::{
    AssetDomain, AssetOriginState, COMMERCIAL_NARRATOR_FALLBACK_UUID, DomainPromptSpec,
    GeneratorError, MAX_REPLACEMENT_PROMPT_CHARS, ReplacementBrief, ReplacementPackError,
    StyleFusionEngine, StyleWeights, VoiceDesignPromptSpec, build_commercial_replacement_pack,
    generate_prompt_pack, lint_text_clean_room, verify_commercial_replacement_pack,
};

fn sample_voice_brief(asset_id: &str, clone_allowed: bool) -> ReplacementBrief {
    ReplacementBrief {
        asset_id: asset_id.to_owned(),
        title: "Original Archivist".to_owned(),
        archetype_tag: "scholar".to_owned(),
        domain: AssetDomain::VoiceDesignProfile,
        initial_state: AssetOriginState::GeneratedCandidate,
        temporary_source_ref: None,
        style_weights: StyleWeights::balanced_pentad(),
        spec: DomainPromptSpec::VoiceDesignProfile(VoiceDesignPromptSpec {
            character_archetype: "archivist".to_owned(),
            perceived_age_range: "adult".to_owned(),
            timbre_keywords: vec!["measured".to_owned()],
            cadence_wpm: 140,
            accent_texture: "neutral".to_owned(),
            omnivoice_design_prompt: "Calm measured narrator voice with warm baritone resonance."
                .to_owned(),
            commercial_narrator_fallback_uuid: COMMERCIAL_NARRATOR_FALLBACK_UUID.to_owned(),
            non_commercial_clone_allowed: clone_allowed,
        }),
        extra_positive_clauses: Vec::new(),
        extra_negative_clauses: Vec::new(),
    }
}

#[test]
fn generate_prompt_pack_rejects_path_traversal_and_clone_allowed() {
    let engine = StyleFusionEngine::default();
    let traversal = sample_voice_brief("../escape", false);
    assert!(matches!(
        generate_prompt_pack(&traversal, &engine),
        Err(GeneratorError::InvalidSpec { .. })
    ));

    let clone_ok = sample_voice_brief("valid-voice-id", true);
    assert!(matches!(
        generate_prompt_pack(&clone_ok, &engine),
        Err(GeneratorError::InvalidSpec { .. })
    ));

    let clean = sample_voice_brief("valid-voice-id", false);
    assert!(generate_prompt_pack(&clean, &engine).is_ok());
}

#[test]
fn lint_text_clean_room_blocks_obfuscated_spoilers() {
    let cyrillic = concat!("n", "\u{0456}", "h", "\u{0456}", "l", "u", "\u{0445}");
    let zero_width = concat!("n", "i", "\u{200B}", "h", "i", "l", "u", "x");
    let leetspeak = concat!("N", "1", "h", "1", "l", "u", "x");

    for attempt in [cyrillic, zero_width, leetspeak] {
        let hits = lint_text_clean_room("prompt", &format!("Portrait of {attempt}"));
        assert!(
            !hits.is_empty(),
            "obfuscated spoiler must fail clean-room lint"
        );
    }
}

#[test]
fn commercial_pack_verify_enforces_hard_max_prompt_chars_ceiling() {
    let mut pack = build_commercial_replacement_pack();
    pack.max_prompt_chars = usize::MAX;
    pack.entries[0].prompt_text = "a".repeat(MAX_REPLACEMENT_PROMPT_CHARS + 1);
    assert!(matches!(
        verify_commercial_replacement_pack(&pack),
        Err(ReplacementPackError::InvalidPromptLength {
            max: MAX_REPLACEMENT_PROMPT_CHARS,
            ..
        })
    ));
}

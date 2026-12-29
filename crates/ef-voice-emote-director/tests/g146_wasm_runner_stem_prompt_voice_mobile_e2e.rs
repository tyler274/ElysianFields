#![forbid(unsafe_code)]

use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, DistributionProfile, DynamicNarrationContext, FALLBACK_VOICE_ID,
    PersonaDirectiveMirror, VoiceEventKind, is_valid_omnivoice_tag, route_dynamic_narration,
};

#[test]
fn voice_emote_director_validates_tags_and_routes_commercial_fallback() {
    assert_eq!(FALLBACK_VOICE_ID, "00613a3b-6460-4b4c-81df-13b06418310e");
    assert!(!is_valid_omnivoice_tag("[pause:999999999999999s]"));
    assert!(!is_valid_omnivoice_tag("[sigh\u{202e}]"));

    let ctx = DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: None,
        token_count: 1,
        commander_tax: 0,
        pvpve_betrayal: false,
        distribution_profile: DistributionProfile::Commercial,
        persona_directive: Some(PersonaDirectiveMirror {
            speaker_id: "stelle".to_owned(),
            banter_line: concat!("ni\u{200b}hi", "\u{0301}lux").to_owned(),
            emotion_tag: "deadpan".to_owned(),
            omnivoice_cue: "[pause:500ms]".to_owned(),
            qwen_tts_style: "dry".to_owned(),
            stem_intensity_hint: u16::MAX,
            used_fallback: false,
        }),
        seed: 7,
    };
    let routed = route_dynamic_narration(&ctx);
    assert!(routed.fallback_applied);
    assert_eq!(routed.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(routed.voice_id, FALLBACK_VOICE_ID);
    assert!(is_valid_omnivoice_tag(&routed.omnivoice_tag));
}

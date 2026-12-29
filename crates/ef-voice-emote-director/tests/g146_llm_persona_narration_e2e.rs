#![forbid(unsafe_code)]
//! G146 offline loopback contract, spoiler firewall, Commercial narrator fallback,
//! and OmniVoice cue bounds E2E tests for `ef-voice-emote-director`.

use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, BanterRequestContext, BanterTriggerEvent,
    COMMERCIAL_NARRATOR_FALLBACK_UUID, ChatChoice, ChatMessage, ChatRole, DistributionProfile,
    DynamicNarrationContext, FALLBACK_VOICE_ID, LocalLlmBackend, LocalLlmChatRequest,
    LocalLlmChatResponse, LocalLlmError, PersonaDirectiveMirror, PersonaId, SpoilerFilterMode,
    VoiceEventKind, contains_spoiler_leak, generate_banter_cue, is_loopback_endpoint_url,
    is_valid_omnivoice_tag, route_dynamic_narration,
};

struct MockLoopbackLlm {
    content: String,
    latency_ms: u64,
}

impl LocalLlmBackend for MockLoopbackLlm {
    fn backend_name(&self) -> &'static str {
        "g146_mock_loopback"
    }

    fn complete_chat(
        &self,
        request: &LocalLlmChatRequest,
        _ctx: &BanterRequestContext,
    ) -> Result<LocalLlmChatResponse, LocalLlmError> {
        Ok(LocalLlmChatResponse {
            id: "g146-1".to_owned(),
            object: "chat.completion".to_owned(),
            model: request.model.clone(),
            choices: vec![ChatChoice {
                index: 0,
                message: ChatMessage {
                    role: ChatRole::Assistant,
                    content: self.content.clone(),
                },
                finish_reason: Some("stop".to_owned()),
            }],
            usage: None,
            latency_ms: self.latency_ms,
        })
    }
}

fn sample_ctx(profile: DistributionProfile, chapter: u16) -> BanterRequestContext {
    let mut ctx = BanterRequestContext::new(
        PersonaId::AhaFrameNarrator,
        BanterTriggerEvent::CommanderCombat {
            attacker: "Stelle".to_owned(),
            target: "Aventurine".to_owned(),
            damage: 10,
            commander_damage: 10,
            lethal: false,
        },
        chapter,
        profile,
        99,
    );
    ctx.endpoint_url = Some("http://127.0.0.1:8080/v1/chat/completions".to_owned());
    ctx
}

#[test]
fn g146_loopback_endpoint_rejects_control_non_ascii_and_authority_space() {
    assert!(is_loopback_endpoint_url(
        "http://127.0.0.1:8080/v1/chat/completions"
    ));
    assert!(is_loopback_endpoint_url("  http://localhost:8080/v1  "));
    for bad in [
        "http://127.0.0.1:8080/v1\r\n",
        "\u{0085}http://127.0.0.1:8080/v1",
        "http://127.0.0.1:8080/v1\0",
        "http://127.0.0.1 :8080/v1",
        "http://127.0.0.1\t/v1",
        "https://remote.invalid/v1",
    ] {
        assert!(!is_loopback_endpoint_url(bad), "must reject {bad:?}");
    }
}

#[test]
fn g146_spoiler_firewall_and_commercial_narrator_uuid_gate_end_to_end() {
    let token = concat!("ni", "hilux");
    assert_eq!(COMMERCIAL_NARRATOR_FALLBACK_UUID, FALLBACK_VOICE_ID);
    assert_eq!(
        PersonaId::from_speaker_id("aeon_aha"),
        Some(PersonaId::AhaFrameNarrator)
    );
    assert_eq!(
        PersonaId::from_speaker_id(&format!("aeon_aha_{token}")),
        None
    );

    let leaked_payload = format!(
        r#"{{"speaker_id":"aeon_aha_{token}","dialogue_line":"The cosmos whispers {token}!","emotion_tag":"wry","omnivoice_tag":"[heh]","audio_duck_db":-8,"music_intensity_delta":300}}"#
    );
    let backend = MockLoopbackLlm {
        content: leaked_payload,
        latency_ms: 50,
    };

    let rejected = generate_banter_cue(
        &backend,
        &sample_ctx(DistributionProfile::Commercial, 120),
        SpoilerFilterMode::RejectAndFallback,
    );
    assert!(rejected.spoiler_redacted);
    assert!(rejected.used_offline_fallback);
    assert_eq!(rejected.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(rejected.voice_id, COMMERCIAL_NARRATOR_FALLBACK_UUID);
    assert!(!contains_spoiler_leak(&rejected.dialogue_line));
    assert!(!contains_spoiler_leak(&rejected.speaker_id));

    let redacted = generate_banter_cue(
        &backend,
        &sample_ctx(DistributionProfile::Commercial, 120),
        SpoilerFilterMode::RedactInPlace,
    );
    assert!(redacted.spoiler_redacted);
    assert_eq!(redacted.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(redacted.voice_id, COMMERCIAL_NARRATOR_FALLBACK_UUID);
    assert!(!contains_spoiler_leak(&redacted.dialogue_line));
    assert!(!contains_spoiler_leak(&redacted.speaker_id));

    // Verify obfuscated control/bidi/leetspeak spoiler inside dynamic narrator routing.
    let obf = format!("n\u{200B}1\u{202E}h{}l\u{00AD}ux", "i");
    let ctx = DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: None,
        token_count: 10,
        commander_tax: 2,
        pvpve_betrayal: false,
        distribution_profile: DistributionProfile::Commercial,
        persona_directive: Some(PersonaDirectiveMirror {
            speaker_id: "herta".to_owned(),
            banter_line: format!("Remember {obf}."),
            emotion_tag: "smug".to_owned(),
            omnivoice_cue: "[pause:0.3s]".to_owned(),
            qwen_tts_style: "brisk".to_owned(),
            stem_intensity_hint: 5_000,
            used_fallback: false,
        }),
        seed: 1,
    };
    let routed = route_dynamic_narration(&ctx);
    assert!(routed.fallback_applied);
    assert_eq!(routed.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(routed.voice_id, FALLBACK_VOICE_ID);
    assert!(!contains_spoiler_leak(&routed.line));
}

#[test]
fn g146_omnivoice_pause_validation_and_dynamic_narrator_cue_sanitization() {
    for good in [
        "[pause:250ms]",
        "[pause:10000ms]",
        "[pause:0.5s]",
        "[pause:10.0s]",
    ] {
        assert!(is_valid_omnivoice_tag(good), "expected ok: {good}");
    }
    for bad in [
        "[pause:+500ms]",
        "[pause:0ms]",
        "[pause:10001ms]",
        "[pause:999999999999999999s]",
        "[pause:10.1s]",
        "[]",
    ] {
        assert!(!is_valid_omnivoice_tag(bad), "expected reject: {bad}");
    }

    let bad_cue_ctx = DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: None,
        token_count: 1,
        commander_tax: 0,
        pvpve_betrayal: false,
        distribution_profile: DistributionProfile::Commercial,
        persona_directive: Some(PersonaDirectiveMirror {
            speaker_id: "stelle".to_owned(),
            banter_line: "Okay, sure.".to_owned(),
            emotion_tag: "deadpan".to_owned(),
            omnivoice_cue: "[pause:9999999999999s]".to_owned(),
            qwen_tts_style: "dry".to_owned(),
            stem_intensity_hint: 4_000,
            used_fallback: false,
        }),
        seed: 2,
    };
    let routed = route_dynamic_narration(&bad_cue_ctx);
    assert!(routed.fallback_applied);
    assert_eq!(routed.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(routed.voice_id, FALLBACK_VOICE_ID);
    assert!(is_valid_omnivoice_tag(&routed.omnivoice_tag));
}

//! G147.9 offline audit and E2E tests for `ef-live-ai-director` server-side LLM
//! loopback endpoint validation and deterministic fail-closed fallback.

#![forbid(unsafe_code)]

use ef_live_ai_director::llm_persona::{
    HsrPersonaId, LlmBackendError, LocalLlmBackend, LocalLlmConfig, PersonaGameEvent,
    PersonaTurnPrompt, is_loopback_endpoint, request_persona_directive,
    request_persona_directive_with_deadline,
};

struct StubBackend {
    response: Result<String, LlmBackendError>,
}

impl LocalLlmBackend for StubBackend {
    fn generate_raw_json(
        &self,
        _config: &LocalLlmConfig,
        _prompt_json: &str,
    ) -> Result<String, LlmBackendError> {
        self.response.clone()
    }
}

fn sample_prompt() -> PersonaTurnPrompt {
    PersonaTurnPrompt {
        character: HsrPersonaId::Herta,
        board_summary: "Seat 0 ahead by 2 cards with 3 untapped lands.".to_owned(),
        recent_event: PersonaGameEvent::StandardTurn,
        outs_bps: 1_500,
        commander_tax: 0,
        token_count: 2,
        turn_number: 3,
        seed: 42,
    }
}

#[test]
fn loopback_endpoint_rejects_port_zero_leading_zero_and_non_loopback() {
    assert!(is_loopback_endpoint("http://127.0.0.1:11434/api/generate"));
    assert!(is_loopback_endpoint("http://localhost:8080/v1"));
    assert!(is_loopback_endpoint("http://[::1]:11434"));

    for bad in [
        "",
        "http://127.0.0.1:0/api/generate",
        "http://localhost:00080/v1",
        "http://127.0.0.1:99999/v1",
        "http://127.0.0.1:abc/v1",
        "http://example.com:8080/v1",
        "http://127.0.0.1@evil.com:8080/v1",
        "http://127.0.0.1:8080\r\n/v1",
    ] {
        assert!(!is_loopback_endpoint(bad), "expected rejection for {bad:?}");
    }
}

#[test]
fn llm_persona_fails_closed_to_deterministic_offline_fallback() {
    let prompt = sample_prompt();
    let cfg = LocalLlmConfig::enabled_localhost("qwen2.5-7b-instruct-q4_k_m", 42);
    let disabled = LocalLlmConfig::default();

    let baseline = request_persona_directive(
        &StubBackend {
            response: Err(LlmBackendError::Disabled),
        },
        &disabled,
        &prompt,
    );
    assert!(baseline.used_fallback);

    // Timeout deadline exceeded before calling backend.
    let timed_out = request_persona_directive_with_deadline(
        &StubBackend {
            response: Ok("{}".to_owned()),
        },
        &cfg,
        &prompt,
        cfg.timeout_ms + 1,
    );
    assert!(timed_out.used_fallback);
    assert_eq!(timed_out.banter_line, baseline.banter_line);

    // Malformed JSON, non-ASCII, and restricted spoiler token all fall back cleanly.
    let spoiler = concat!("ni", "hilux");
    for bad_resp in [
        "{not-json".to_owned(),
        format!(r#"{{"banter_line":"{spoiler}","emotion_tag":"calm","omnivoice_cue":"[sigh]","qwen_tts_style":"flat","tactical_bias":"balanced","stem_intensity_hint":5000}}"#),
        r#"{"banter_line":"caf\u00e9","emotion_tag":"calm","omnivoice_cue":"[sigh]","qwen_tts_style":"flat","tactical_bias":"balanced","stem_intensity_hint":5000}"#.to_owned(),
    ] {
        let out = request_persona_directive(
            &StubBackend {
                response: Ok(bad_resp),
            },
            &cfg,
            &prompt,
        );
        assert!(out.used_fallback);
        assert_eq!(out.banter_line, baseline.banter_line);
    }
}

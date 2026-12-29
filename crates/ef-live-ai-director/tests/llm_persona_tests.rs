//! Integration tests for the offline-first Local LLM HSR character persona adapter.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_live_ai_director::{
    DEFAULT_LOCALHOST_ENDPOINT, DeterministicPersonaFallback, HsrPersonaId, LlmBackendError,
    LocalLlmBackend, LocalLlmConfig, PERSONA_BPS_SCALE, PersonaDirective, PersonaGameEvent,
    PersonaTurnPrompt, PersonaValidationError, TacticalBias, build_deterministic_directive,
    contains_spoiler_leak, is_loopback_endpoint, is_printable_ascii,
    parse_and_validate_directive_json, request_persona_directive,
};

struct MockBackend {
    calls: AtomicUsize,
    response: Result<String, LlmBackendError>,
}

impl MockBackend {
    fn ok(json: impl Into<String>) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            response: Ok(json.into()),
        }
    }

    fn err(error: LlmBackendError) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            response: Err(error),
        }
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl LocalLlmBackend for MockBackend {
    fn generate_raw_json(
        &self,
        _config: &LocalLlmConfig,
        _prompt_json: &str,
    ) -> Result<String, LlmBackendError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.response.clone()
    }
}

fn sample_prompt(character: HsrPersonaId, event: PersonaGameEvent) -> PersonaTurnPrompt {
    PersonaTurnPrompt {
        character,
        turn_number: 7,
        board_summary: "Two blockers up, three cards in hand, five open mana.".to_owned(),
        outs_bps: 1_500,
        recent_event: event,
        commander_tax: 2,
        token_count: 4,
        seed: 42,
    }
}

fn valid_mock_json(banter_line: &str) -> String {
    format!(
        r#"{{
            "banter_line": "{banter_line}",
            "emotion_tag": "smug",
            "omnivoice_cue": "[chuckle]",
            "qwen_tts_style": "silky_playful_high_stakes",
            "tactical_bias": "high_variance_outs",
            "stem_intensity_hint": 8400
        }}"#
    )
}

#[test]
fn default_config_is_disabled_and_valid() {
    let config = LocalLlmConfig::default();
    assert!(!config.enabled);
    assert!(config.endpoint_url.is_none());
    config.validate().expect("default config must be valid");
    assert!(is_loopback_endpoint(DEFAULT_LOCALHOST_ENDPOINT));
    assert!(is_loopback_endpoint("http://localhost:8080/v1/chat"));
    assert!(is_loopback_endpoint("http://[::1]:11434/api/generate"));
    assert!(!is_loopback_endpoint("https://example.com/api"));
}

#[test]
fn config_validation_rejects_remote_endpoints_and_bad_bounds() {
    let remote = LocalLlmConfig {
        endpoint_url: Some("https://remote.invalid/v1/generate".to_owned()),
        ..LocalLlmConfig::default()
    };
    assert!(remote.validate().is_err());

    let zero_tokens = LocalLlmConfig {
        max_tokens: 0,
        ..LocalLlmConfig::default()
    };
    assert!(zero_tokens.validate().is_err());

    let zero_timeout = LocalLlmConfig {
        timeout_ms: 0,
        ..LocalLlmConfig::default()
    };
    assert!(zero_timeout.validate().is_err());

    let bad_temp = LocalLlmConfig {
        temperature_bps: PERSONA_BPS_SCALE + 1,
        ..LocalLlmConfig::default()
    };
    assert!(bad_temp.validate().is_err());
}

#[test]
fn disabled_config_skips_backend_and_uses_fallback() {
    let backend = MockBackend::ok(valid_mock_json("Never called."));
    let config = LocalLlmConfig::default();
    let prompt = sample_prompt(HsrPersonaId::Stelle, PersonaGameEvent::StandardTurn);

    let directive = request_persona_directive(&backend, &config, &prompt);
    assert_eq!(backend.call_count(), 0);
    assert!(directive.used_fallback);
    assert_eq!(directive.tactical_bias, TacticalBias::DeadpanOpportunist);
}

#[test]
fn valid_mock_llm_json_is_accepted_without_fallback() {
    let backend = MockBackend::ok(valid_mock_json("All in on a four percent out. Watch this."));
    let config = LocalLlmConfig::enabled_localhost("qwen2.5-7b-instruct-q4_k_m", 9);
    let prompt = sample_prompt(HsrPersonaId::Aventurine, PersonaGameEvent::LuckyTopdeck);

    let directive = request_persona_directive(&backend, &config, &prompt);
    assert_eq!(backend.call_count(), 1);
    assert!(!directive.used_fallback);
    assert_eq!(
        directive.banter_line,
        "All in on a four percent out. Watch this."
    );
    assert_eq!(directive.omnivoice_cue, "[chuckle]");
    assert_eq!(directive.tactical_bias, TacticalBias::HighVarianceOuts);
    assert_eq!(directive.stem_intensity_hint, 8_400);
    assert!(is_printable_ascii(&directive.banter_line));
}

#[test]
fn timeout_unavailable_and_malformed_responses_fall_back_cleanly() {
    let config = LocalLlmConfig::enabled_localhost("local-model", 7);
    let prompt = sample_prompt(HsrPersonaId::Herta, PersonaGameEvent::CommanderRecast);

    let timeout_backend = MockBackend::err(LlmBackendError::Timeout {
        elapsed_ms: 2_000,
        limit_ms: 1_500,
    });
    let from_timeout = request_persona_directive(&timeout_backend, &config, &prompt);
    assert!(from_timeout.used_fallback);
    assert_eq!(
        from_timeout.tactical_bias,
        TacticalBias::CardAdvantageArrogance
    );

    let offline_backend = MockBackend::err(LlmBackendError::Unavailable {
        reason: "no daemon".to_owned(),
    });
    let from_offline = request_persona_directive(&offline_backend, &config, &prompt);
    assert!(from_offline.used_fallback);

    let bad_json = MockBackend::ok("{not valid json");
    let from_bad_json = request_persona_directive(&bad_json, &config, &prompt);
    assert!(from_bad_json.used_fallback);

    let unknown_field = MockBackend::ok(
        r#"{
            "banter_line": "Extra field rejected.",
            "emotion_tag": "smug",
            "omnivoice_cue": "[chuckle]",
            "qwen_tts_style": "brisk",
            "tactical_bias": "card_advantage_arrogance",
            "stem_intensity_hint": 6000,
            "unexpected": true
        }"#,
    );
    let from_unknown = request_persona_directive(&unknown_field, &config, &prompt);
    assert!(from_unknown.used_fallback);
    assert!(
        parse_and_validate_directive_json(
            r#"{
            "banter_line": "Bad intensity.",
            "emotion_tag": "smug",
            "omnivoice_cue": "[chuckle]",
            "qwen_tts_style": "brisk",
            "tactical_bias": "card_advantage_arrogance",
            "stem_intensity_hint": 10001
        }"#
        )
        .is_err()
    );
    assert!(
        parse_and_validate_directive_json(
            r#"{
            "banter_line": "Bad cue.",
            "emotion_tag": "smug",
            "omnivoice_cue": "chuckle",
            "qwen_tts_style": "brisk",
            "tactical_bias": "card_advantage_arrogance",
            "stem_intensity_hint": 6000
        }"#
        )
        .is_err()
    );
}

#[test]
fn spoiler_firewall_and_non_ascii_fail_closed_to_fallback() {
    let spoiler_word = ["Nihi", "lux"].concat();
    let spoiler_upper = spoiler_word.to_ascii_uppercase();
    assert!(contains_spoiler_leak(&spoiler_word));
    assert!(contains_spoiler_leak(&spoiler_upper));
    assert!(!contains_spoiler_leak("Aeon Aha laughs at the board."));

    let spoiler_json = valid_mock_json(&format!("Wait until {spoiler_word} sees this."));
    assert!(matches!(
        parse_and_validate_directive_json(&spoiler_json),
        Err(PersonaValidationError::SpoilerLeak { .. })
    ));

    let non_ascii_json = valid_mock_json("Pure luck \u{2014} zero skill.");
    assert!(matches!(
        parse_and_validate_directive_json(&non_ascii_json),
        Err(PersonaValidationError::NonAscii { .. })
    ));

    let config = LocalLlmConfig::enabled_localhost("local-model", 13);
    let prompt = sample_prompt(HsrPersonaId::DanHeng, PersonaGameEvent::PvpveBetrayal);

    let spoiler_backend = MockBackend::ok(spoiler_json);
    let recovered = request_persona_directive(&spoiler_backend, &config, &prompt);
    assert!(recovered.used_fallback);
    assert!(!contains_spoiler_leak(&recovered.banter_line));
    assert!(is_printable_ascii(&recovered.banter_line));

    let non_ascii_backend = MockBackend::ok(non_ascii_json);
    let recovered_ascii = request_persona_directive(&non_ascii_backend, &config, &prompt);
    assert!(recovered_ascii.used_fallback);
    assert!(is_printable_ascii(&recovered_ascii.banter_line));
}

#[test]
fn all_ten_hsr_personas_are_distinct_pure_ascii_and_spoiler_safe() {
    let mut standard_lines = BTreeSet::new();
    let mut biases = BTreeSet::new();

    for character in HsrPersonaId::ALL {
        for event in PersonaGameEvent::ALL {
            let mut prompt = sample_prompt(character, event);
            if matches!(event, PersonaGameEvent::LuckyTopdeck) {
                prompt.outs_bps = 450;
            }
            if matches!(event, PersonaGameEvent::TokenSwarm100k) {
                prompt.token_count = 100_000;
            }
            let directive = build_deterministic_directive(&prompt);
            directive
                .validate()
                .expect("deterministic persona directive must validate");
            assert!(directive.used_fallback);
            assert!(is_printable_ascii(&directive.banter_line));
            assert!(is_printable_ascii(&directive.emotion_tag));
            assert!(is_printable_ascii(&directive.omnivoice_cue));
            assert!(is_printable_ascii(&directive.qwen_tts_style));
            assert!(!contains_spoiler_leak(&directive.banter_line));
            assert!(directive.stem_intensity_hint <= PERSONA_BPS_SCALE);
            assert_eq!(directive.tactical_bias, character.default_tactical_bias());

            if matches!(event, PersonaGameEvent::StandardTurn) {
                standard_lines.insert(directive.banter_line);
                biases.insert(directive.tactical_bias);
            }
        }
    }

    assert_eq!(standard_lines.len(), 10);
    assert_eq!(biases.len(), 10);

    // DeterministicPersonaFallback backend round-trip produces valid strict JSON.
    let prompt = sample_prompt(HsrPersonaId::Kafka, PersonaGameEvent::PvpveBetrayal);
    let prompt_json = serde_json::to_string(&prompt).expect("prompt serializes");
    let raw = DeterministicPersonaFallback
        .generate_raw_json(&LocalLlmConfig::default(), &prompt_json)
        .expect("fallback backend never fails");
    let parsed: PersonaDirective = parse_and_validate_directive_json(&raw).expect("valid JSON");
    assert_eq!(parsed.tactical_bias, TacticalBias::VelvetDeception);
}

#[test]
fn standard_turn_promotes_lucky_topdeck_and_100k_token_swarm() {
    let mut lucky_prompt = sample_prompt(HsrPersonaId::Aventurine, PersonaGameEvent::StandardTurn);
    lucky_prompt.outs_bps = 400;
    let lucky = build_deterministic_directive(&lucky_prompt);
    assert!(lucky.banter_line.contains("five percent"));

    let mut swarm_prompt = sample_prompt(HsrPersonaId::Herta, PersonaGameEvent::StandardTurn);
    swarm_prompt.token_count = 100_000;
    let swarm = build_deterministic_directive(&swarm_prompt);
    assert!(swarm.banter_line.contains("hundred thousand"));
}

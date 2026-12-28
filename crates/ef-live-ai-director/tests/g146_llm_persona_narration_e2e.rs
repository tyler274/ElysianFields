#![forbid(unsafe_code)]
//! G146 offline loopback contract, spoiler firewall, Commercial narrator fallback,
//! OmniVoice cue bounds, and payload budget E2E tests for `ef-live-ai-director`.

use ef_live_ai_director::llm_persona::MAX_PERSONA_DIRECTIVE_JSON_BYTES;
use ef_live_ai_director::{
    BanterBudgetConfig, BanterBudgetError, BanterBudgetGuard, BanterEmitRequest,
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DirectorDistributionMode, DirectorThreatInput,
    DirectorWeatherKind, HsrPersonaId, LlmBackendError, LocalLlmBackend, LocalLlmConfig,
    MAX_BANTER_LINE_BYTES, MAX_TIMEOUT_MS, PersonaGameEvent, PersonaTurnPrompt,
    PersonaValidationError, build_director_reaction_cue, contains_spoiler_leak,
    is_loopback_endpoint, is_valid_persona_omnivoice_cue, parse_and_validate_directive_json,
    request_persona_directive, request_persona_directive_with_deadline,
};

struct LoopbackMockBackend {
    raw_json: String,
    seen_timeout_ms: std::sync::atomic::AtomicU64,
}

impl LoopbackMockBackend {
    fn new(raw_json: impl Into<String>) -> Self {
        Self {
            raw_json: raw_json.into(),
            seen_timeout_ms: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

impl LocalLlmBackend for LoopbackMockBackend {
    fn generate_raw_json(
        &self,
        config: &LocalLlmConfig,
        _prompt_json: &str,
    ) -> Result<String, LlmBackendError> {
        self.seen_timeout_ms
            .store(config.timeout_ms, std::sync::atomic::Ordering::SeqCst);
        Ok(self.raw_json.clone())
    }
}

fn base_prompt() -> PersonaTurnPrompt {
    PersonaTurnPrompt {
        character: HsrPersonaId::Aventurine,
        turn_number: 5,
        board_summary: "Two blockers ready, four open mana.".to_owned(),
        outs_bps: 700,
        recent_event: PersonaGameEvent::LuckyTopdeck,
        commander_tax: 2,
        token_count: 10,
        seed: 7,
    }
}

#[test]
fn g146_loopback_endpoint_rejects_control_and_non_ascii_before_trim() {
    assert!(is_loopback_endpoint("http://127.0.0.1:11434/api/generate"));
    assert!(is_loopback_endpoint("http://localhost:8080/v1/chat"));
    assert!(is_loopback_endpoint("https://[::1]:8443/chat"));
    for bad in [
        "http://127.0.0.1:11434/api/generate\r\n",
        "\u{0085}http://127.0.0.1:11434/api/generate",
        "http://127.0.0.1:11434/api/generate\0",
        "http://127.0.0.1:11434/api/generate\u{202E}",
        "https://example.invalid/api",
    ] {
        assert!(!is_loopback_endpoint(bad), "must reject {bad:?}");
    }
}

#[test]
fn g146_spoiler_firewall_blocks_obfuscated_persona_outputs_and_routes_commercial() {
    let token = concat!("ni", "hilux");
    let obfuscations = [
        format!("aeon_aha_{token}"),
        concat!("n", "1", "h", "1", "l", "u", "x").to_owned(),
        concat!("n.i.h.i", "-", "l_u_x").to_owned(),
        format!("n\u{200B}i\u{202E}h{}lux", "i"),
        format!("N\u{0085}I\u{00AD}H{}LUX", "I"),
        format!("aeon_aha ({token})"),
    ];
    for sample in &obfuscations {
        assert!(
            contains_spoiler_leak(sample),
            "spoiler firewall missed {sample:?}"
        );
    }

    let leaked_json = format!(
        r#"{{"banter_line":"Behold aeon_aha_{token}!","emotion_tag":"smug","omnivoice_cue":"[chuckle]","qwen_tts_style":"silky","tactical_bias":"high_variance_outs","stem_intensity_hint":7500}}"#
    );
    let backend = LoopbackMockBackend::new(leaked_json);
    let cfg = LocalLlmConfig {
        timeout_ms: MAX_TIMEOUT_MS + 5_000,
        ..LocalLlmConfig::enabled_localhost("qwen2.5-7b-instruct-q4_k_m", 7)
    };
    let directive = request_persona_directive(&backend, &cfg, &base_prompt());
    assert!(directive.used_fallback);
    assert!(!contains_spoiler_leak(&directive.banter_line));
    assert_eq!(
        backend
            .seen_timeout_ms
            .load(std::sync::atomic::Ordering::SeqCst),
        MAX_TIMEOUT_MS
    );

    let deadline_fallback =
        request_persona_directive_with_deadline(&backend, &cfg, &base_prompt(), MAX_TIMEOUT_MS + 1);
    assert!(deadline_fallback.used_fallback);

    let threat = DirectorThreatInput {
        decklists_visible: false,
        public_board_score: 12,
        public_open_mana: 4,
        public_commander_casts: 1,
        hidden_hand_threat_bps: 999,
        private_decklist_threat_bps: 999,
    };
    let cue = build_director_reaction_cue(
        HsrPersonaId::Herta,
        DirectorWeatherKind::LightningStorm,
        1_000,
        343,
        120,
        threat,
        DirectorDistributionMode::Commercial,
        true,
        4,
        Some(&format!("aeon_aha_{token} approaches")),
    );
    assert_eq!(cue.voice_uuid, DIRECTOR_COMMERCIAL_FALLBACK_UUID);
    assert!(cue.commercial_fallback_used);
    assert!(cue.line_redacted);
    assert!(!contains_spoiler_leak(&cue.line));
    assert!(cue.reaction_ts_ms >= 2_000);
}

#[test]
fn g146_omnivoice_pause_caps_and_json_budget_enforce_bounds() {
    for good in [
        "[chuckle]",
        "[sigh]",
        "[pause:0.4s]",
        "[pause:10.0s]",
        "[pause:250ms]",
        "[pause:10000ms]",
        "[tone:wry]",
    ] {
        assert!(is_valid_persona_omnivoice_cue(good), "expected ok: {good}");
    }
    for bad in [
        "[pause:0ms]",
        "[pause:+500ms]",
        "[pause:10001ms]",
        "[pause:0.0s]",
        "[pause:10.1s]",
        "[pause:999999999999999999999999s]",
        "[pause:abc]",
        "[]",
    ] {
        assert!(
            !is_valid_persona_omnivoice_cue(bad),
            "expected reject: {bad}"
        );
    }

    let huge = "a".repeat(MAX_PERSONA_DIRECTIVE_JSON_BYTES + 1);
    assert!(matches!(
        parse_and_validate_directive_json(&huge),
        Err(PersonaValidationError::MalformedJson { .. })
    ));

    let mut guard = BanterBudgetGuard::new(BanterBudgetConfig {
        cooldown_ticks: 5,
        max_emits_per_pod: 2,
    });
    let oversized = BanterEmitRequest {
        current_tick: 10,
        spoiler_book_index: 2,
        distribution_mode: DirectorDistributionMode::Commercial,
        voice_uuid: "local-clone-herta".to_owned(),
        voice_non_commercial_only: true,
        raw_line: "x".repeat(MAX_BANTER_LINE_BYTES + 1),
    };
    assert!(matches!(
        guard.try_emit(&oversized),
        Err(BanterBudgetError::InvalidLineLength { .. })
    ));

    let ok_req = BanterEmitRequest {
        raw_line: "Hold priority.".to_owned(),
        ..oversized
    };
    let decision = guard.try_emit(&ok_req).expect("first emit ok");
    assert_eq!(
        decision.active_voice_uuid,
        DIRECTOR_COMMERCIAL_FALLBACK_UUID
    );
    assert!(decision.voice_fallback_used);
}

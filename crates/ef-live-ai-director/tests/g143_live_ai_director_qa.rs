//! G143.47 QA suite for `ef-live-ai-director`.
//!
//! Covers loopback endpoint userinfo/query/backslash/port hardening, persona
//! deadline clamping, obfuscated Book 1-4B spoiler firewall detection, and
//! NaN/bounds validation on `AiProfile`.

#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicUsize, Ordering};

use ef_live_ai_director::{
    AiDirectorError, DIRECTOR_SPOILER_BOOK_5A_INDEX, DifficultyTier, HsrPersonaId, LlmBackendError,
    LocalLlmBackend, LocalLlmConfig, MAX_TIMEOUT_MS, PersonaGameEvent, PersonaTurnPrompt,
    check_persona_deadline_ms, director_line_has_spoiler, effective_persona_timeout_ms,
    is_loopback_endpoint, request_persona_directive_with_deadline,
};

struct CountingBackend {
    calls: AtomicUsize,
}

impl LocalLlmBackend for CountingBackend {
    fn generate_raw_json(
        &self,
        config: &LocalLlmConfig,
        _prompt_json: &str,
    ) -> Result<String, LlmBackendError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert!(config.timeout_ms <= MAX_TIMEOUT_MS);
        Err(LlmBackendError::Unavailable {
            reason: "offline".to_owned(),
        })
    }
}

#[test]
fn loopback_endpoint_rejects_userinfo_query_backslash_and_bad_ports() {
    for good in [
        "http://127.0.0.1:11434/api/generate",
        "http://localhost:8080/v1/chat",
        "https://localhost/api",
        "http://[::1]:11434/api/generate",
        "http://[::1]/api",
    ] {
        assert!(is_loopback_endpoint(good), "expected loopback ok: {good}");
    }

    for bad in [
        "http://127.0.0.1:11434@evil.example/api",
        "http://localhost:80@evil.example/api",
        "http://[::1]:11434@evil.example/api",
        r"http://127.0.0.1\evil.example/api",
        "http://127.0.0.1?host=evil",
        "http://127.0.0.1#frag",
        "http://[::1]extra/api",
        "http://localhost:99999/api",
        "http://localhost:abc/api",
        "http://localhost:/api",
        "http://localhost:80:90/api",
        "http://[::1/api",
        "http://127.0.0.1:11434\n/api",
    ] {
        assert!(!is_loopback_endpoint(bad), "expected reject: {bad:?}");
        let cfg = LocalLlmConfig {
            endpoint_url: Some(bad.to_owned()),
            ..LocalLlmConfig::default()
        };
        assert!(cfg.validate().is_err(), "config accepted {bad:?}");
    }
}

#[test]
fn deadline_enforcement_and_obfuscated_spoiler_firewall_hold() {
    assert_eq!(effective_persona_timeout_ms(0), 0);
    assert_eq!(effective_persona_timeout_ms(500), 500);
    assert_eq!(effective_persona_timeout_ms(u64::MAX), MAX_TIMEOUT_MS);

    assert!(check_persona_deadline_ms(0, 0).is_err());
    assert!(check_persona_deadline_ms(100, 100).is_ok());
    assert!(check_persona_deadline_ms(101, 100).is_err());

    let backend = CountingBackend {
        calls: AtomicUsize::new(0),
    };
    let mut cfg = LocalLlmConfig::enabled_localhost("local-model", 7);
    cfg.timeout_ms = u64::MAX;
    let prompt = PersonaTurnPrompt {
        character: HsrPersonaId::Herta,
        turn_number: 3,
        board_summary: "Quiet board.".to_owned(),
        outs_bps: 500,
        recent_event: PersonaGameEvent::StandardTurn,
        commander_tax: 0,
        token_count: 1,
        seed: 7,
    };

    let expired =
        request_persona_directive_with_deadline(&backend, &cfg, &prompt, MAX_TIMEOUT_MS + 1);
    assert!(expired.used_fallback);
    assert_eq!(backend.calls.load(Ordering::SeqCst), 0);

    let clamped = request_persona_directive_with_deadline(&backend, &cfg, &prompt, MAX_TIMEOUT_MS);
    assert!(clamped.used_fallback);
    assert_eq!(backend.calls.load(Ordering::SeqCst), 1);

    let obf = format!("N\u{200B}i\u{00AD}h\u{202E}i{}", "lux");
    assert!(director_line_has_spoiler(&obf, 0));
    assert!(director_line_has_spoiler(
        &obf,
        DIRECTOR_SPOILER_BOOK_5A_INDEX - 1
    ));
    assert!(!director_line_has_spoiler(
        &obf,
        DIRECTOR_SPOILER_BOOK_5A_INDEX
    ));
    assert!(!director_line_has_spoiler("Aeon Aha", 0));
}

#[test]
fn ai_profile_rejects_nan_infinity_and_zero_budgets() {
    let base = DifficultyTier::Standard.default_profile(42);
    assert!(base.validate().is_ok());

    let mut nan_weight = base.clone();
    nan_weight.weights.lethality = f64::NAN;
    assert!(matches!(
        nan_weight.validate(),
        Err(AiDirectorError::InvalidProfile { .. })
    ));

    let mut neg_weight = base.clone();
    neg_weight.weights.card_advantage = -0.1;
    assert!(matches!(
        neg_weight.validate(),
        Err(AiDirectorError::InvalidProfile { .. })
    ));

    let mut inf_explore = base.clone();
    inf_explore.ucb1_exploration = f64::INFINITY;
    assert!(matches!(
        inf_explore.validate(),
        Err(AiDirectorError::InvalidProfile { .. })
    ));

    let mut bad_blunder = base.clone();
    bad_blunder.blunder_budget = 1.5;
    assert!(matches!(
        bad_blunder.validate(),
        Err(AiDirectorError::InvalidProfile { .. })
    ));

    let mut bad_pol = base.clone();
    bad_pol.political_sensitivity = f64::NAN;
    assert!(matches!(
        bad_pol.validate(),
        Err(AiDirectorError::InvalidProfile { .. })
    ));

    let mut zero_depth = base;
    zero_depth.search_depth = 0;
    assert!(matches!(
        zero_depth.validate(),
        Err(AiDirectorError::ZeroSearchBudget { .. })
    ));
}

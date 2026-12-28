#![forbid(unsafe_code)]
//! G144.80 QA suite for `ef-live-ai-director`.
//!
//! Covers confusable/punctuated/invisible-char spoiler firewall enforcement in
//! `llm_persona::contains_spoiler_leak`, banter pod/cooldown/length caps, and
//! deterministic odds-cache bounds and eviction.

use ef_live_ai_director::{
    BanterBudgetConfig, BanterBudgetError, BanterBudgetGuard, BanterEmitRequest,
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DirectorDistributionMode, HsrPersonaId, LazyOddsCache,
    LazyOddsCacheKey, LocalLlmConfig, MAX_BANTER_LINE_BYTES, MAX_ODDS_BPS, MAX_ODDS_CACHE_ENTRIES,
    PersonaGameEvent, PersonaTurnPrompt, PersonaValidationError, contains_spoiler_leak,
    parse_and_validate_directive_json,
};

#[test]
fn persona_spoiler_firewall_blocks_confusable_and_punctuated_variants() {
    let raw = concat!("ni", "hi", "lux");
    let leet = concat!("n1h!", "lux");
    let dotted = concat!("n.i.h.i.", "l.u.x");
    let bidi = format!("N\u{200B}i\u{00AD}h\u{202E}i{}", "lux");

    for variant in [raw, leet, dotted, bidi.as_str()] {
        assert!(
            contains_spoiler_leak(variant),
            "expected spoiler block for {variant:?}"
        );
    }
    assert!(!contains_spoiler_leak("Aeon Aha watches the board."));

    let json = format!(
        r#"{{
            "banter_line": "Wait for {leet} to arrive.",
            "emotion_tag": "smug",
            "omnivoice_cue": "[chuckle]",
            "qwen_tts_style": "brisk",
            "tactical_bias": "card_advantage_arrogance",
            "stem_intensity_hint": 5000
        }}"#
    );
    assert!(matches!(
        parse_and_validate_directive_json(&json),
        Err(PersonaValidationError::SpoilerLeak { .. })
    ));

    let prompt = PersonaTurnPrompt {
        character: HsrPersonaId::Herta,
        turn_number: 1,
        board_summary: format!("Mentioning {dotted} early."),
        outs_bps: 100,
        recent_event: PersonaGameEvent::StandardTurn,
        commander_tax: 0,
        token_count: 0,
        seed: 1,
    };
    assert!(matches!(
        prompt.validate(),
        Err(PersonaValidationError::SpoilerLeak {
            field: "board_summary"
        })
    ));

    // Default config stays disabled with no endpoint URL.
    let cfg = LocalLlmConfig::default();
    assert!(!cfg.enabled);
    assert!(cfg.endpoint_url.is_none());
}

#[test]
fn banter_budget_and_lazy_odds_cache_enforce_caps_and_fallback() {
    let mut guard = BanterBudgetGuard::new(BanterBudgetConfig {
        cooldown_ticks: 5,
        max_emits_per_pod: 2,
    });
    let base_req = BanterEmitRequest {
        current_tick: 10,
        spoiler_book_index: 2,
        distribution_mode: DirectorDistributionMode::Commercial,
        voice_uuid: "local-clone-herta".to_owned(),
        voice_non_commercial_only: true,
        raw_line: "Hold open mana.".to_owned(),
    };
    let ok = guard.try_emit(&base_req).expect("first emit");
    assert_eq!(ok.active_voice_uuid, DIRECTOR_COMMERCIAL_FALLBACK_UUID);
    assert!(ok.voice_fallback_used);
    assert_eq!(ok.emits_used, 1);

    let early = BanterEmitRequest {
        current_tick: 12,
        ..base_req.clone()
    };
    assert!(matches!(
        guard.try_emit(&early),
        Err(BanterBudgetError::CooldownActive { .. })
    ));

    let back = BanterEmitRequest {
        current_tick: 9,
        ..base_req.clone()
    };
    assert!(matches!(
        guard.try_emit(&back),
        Err(BanterBudgetError::NonMonotonicTick { .. })
    ));

    let too_long = BanterEmitRequest {
        current_tick: 20,
        raw_line: "x".repeat(MAX_BANTER_LINE_BYTES + 1),
        ..base_req.clone()
    };
    assert!(matches!(
        guard.try_emit(&too_long),
        Err(BanterBudgetError::InvalidLineLength { .. })
    ));

    let second = BanterEmitRequest {
        current_tick: 20,
        ..base_req.clone()
    };
    assert!(guard.try_emit(&second).is_ok());
    let third = BanterEmitRequest {
        current_tick: 30,
        ..base_req
    };
    assert!(matches!(
        guard.try_emit(&third),
        Err(BanterBudgetError::PodCapReached {
            emits_used: 2,
            max_emits: 2
        })
    ));

    // Cache clamps upper bound cleanly and keeps bps in 0..=10_000.
    let mut cache = LazyOddsCache::new(usize::MAX);
    assert_eq!(cache.max_entries(), MAX_ODDS_CACHE_ENTRIES);
    let entry = cache.get_or_compute(
        LazyOddsCacheKey {
            library_digest: 42,
            hand_size: 7,
            draw_count: 1,
        },
        99,
        33,
    );
    assert!(entry.at_least_one_bps <= MAX_ODDS_BPS);
    assert_eq!(entry.at_least_one_bps + entry.miss_all_bps, MAX_ODDS_BPS);
    assert_eq!(cache.invalidate_for_library(42), 1);
    assert!(cache.is_empty());
}

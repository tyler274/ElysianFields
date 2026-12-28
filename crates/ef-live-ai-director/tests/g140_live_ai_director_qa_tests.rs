#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_live_ai_director::{
    BanterBudgetConfig, BanterBudgetError, BanterBudgetGuard, BanterEmitRequest,
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DIRECTOR_MAX_THREAT_BPS, DIRECTOR_SPOILER_BOOK_5A_INDEX,
    DIRECTOR_SPOILER_MARKER, DeterministicPersonaFallback, DirectorDistributionMode,
    DirectorThreatInput, DirectorWeatherKind, HsrPersonaId, LUCKY_TOPDECK_THRESHOLD_BPS,
    LazyOddsCache, LazyOddsCacheKey, LlmBackendError, LocalLlmBackend, LocalLlmConfig,
    MAX_BANTER_LINE_BYTES, MAX_ODDS_BPS, MAX_ODDS_CACHE_ENTRIES, PERSONA_BPS_SCALE,
    PersonaDirective, PersonaGameEvent, PersonaTurnPrompt, PersonaValidationError,
    TOKEN_SWARM_THRESHOLD, build_deterministic_directive, build_director_reaction_cue,
    director_line_has_spoiler, director_thunder_propagation_ms,
    director_thunder_reaction_timestamp_ms, hypergeom_hit_bps_pure, is_loopback_endpoint,
    is_printable_ascii, is_valid_persona_omnivoice_cue, parse_and_validate_directive_json,
    request_persona_directive, run_live_ai_director_showcase, score_public_threat_bps,
};

const EXPECTED_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn gated_token_runtime() -> String {
    let bytes = [0x6e_u8, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    String::from_utf8(bytes.to_vec()).expect("valid ascii bytes")
}

fn sample_prompt(character: HsrPersonaId) -> PersonaTurnPrompt {
    PersonaTurnPrompt {
        character,
        turn_number: 6,
        board_summary: "Two blockers up, four mana open.".to_owned(),
        outs_bps: 1_200,
        recent_event: PersonaGameEvent::StandardTurn,
        commander_tax: 0,
        token_count: 3,
        seed: 77,
    }
}

struct CountingBackend {
    calls: AtomicUsize,
    outcome: std::result::Result<String, LlmBackendError>,
}

impl LocalLlmBackend for CountingBackend {
    fn generate_raw_json(
        &self,
        _config: &LocalLlmConfig,
        _prompt_json: &str,
    ) -> std::result::Result<String, LlmBackendError> {
        let _ = self.calls.fetch_add(1, Ordering::Relaxed);
        self.outcome.clone()
    }
}

#[test]
fn prompt_config_and_latency_budget_bounds() {
    let default_cfg = LocalLlmConfig::default();
    assert!(!default_cfg.enabled);
    assert!(default_cfg.endpoint_url.is_none());
    assert!(default_cfg.validate().is_ok());

    assert!(is_loopback_endpoint("http://127.0.0.1:8080/v1"));
    assert!(is_loopback_endpoint("http://localhost:11434/api/generate"));
    assert!(is_loopback_endpoint("https://[::1]:8443/chat"));
    assert!(!is_loopback_endpoint("https://example.invalid/v1"));
    assert!(!is_loopback_endpoint("http://192.168.1.1:8080/v1"));
    assert!(!is_loopback_endpoint("ftp://127.0.0.1:21/file"));

    let bad_configs = [
        LocalLlmConfig {
            model_id: "   ".to_owned(),
            ..default_cfg.clone()
        },
        LocalLlmConfig {
            model_id: "qwen-\u{2728}".to_owned(),
            ..default_cfg.clone()
        },
        LocalLlmConfig {
            max_tokens: 0,
            ..default_cfg.clone()
        },
        LocalLlmConfig {
            timeout_ms: 0,
            ..default_cfg.clone()
        },
        LocalLlmConfig {
            temperature_bps: PERSONA_BPS_SCALE + 1,
            ..default_cfg.clone()
        },
        LocalLlmConfig {
            endpoint_url: Some("https://example.invalid/chat".to_owned()),
            ..default_cfg.clone()
        },
    ];
    for cfg in bad_configs {
        assert!(cfg.validate().is_err(), "expected invalid config: {cfg:?}");
    }

    // Prompt and directive validation bounds.
    let mut blank_prompt = sample_prompt(HsrPersonaId::Stelle);
    blank_prompt.board_summary = "   ".to_owned();
    assert_eq!(
        blank_prompt.validate(),
        Err(PersonaValidationError::EmptyField {
            field: "board_summary"
        })
    );

    let token = gated_token_runtime();
    let mut spoiler_prompt = sample_prompt(HsrPersonaId::Kafka);
    spoiler_prompt.board_summary = format!("Saw {token} in the archive.");
    assert_eq!(
        spoiler_prompt.validate(),
        Err(PersonaValidationError::SpoilerLeak {
            field: "board_summary"
        })
    );

    assert!(is_valid_persona_omnivoice_cue("[chuckle]"));
    assert!(is_valid_persona_omnivoice_cue("[tone:wry]"));
    assert!(!is_valid_persona_omnivoice_cue("chuckle"));
    assert!(!is_valid_persona_omnivoice_cue("[ ]"));
    assert!(!is_valid_persona_omnivoice_cue("[bad cue]"));

    let mut bad_dir = build_deterministic_directive(&sample_prompt(HsrPersonaId::Herta));
    bad_dir.stem_intensity_hint = PERSONA_BPS_SCALE + 1;
    assert!(matches!(
        bad_dir.validate(),
        Err(PersonaValidationError::InvalidStemIntensity { .. })
    ));

    // BanterBudgetGuard enforces cooldown, monotonic tick, line length, and pod cap.
    let mut guard = BanterBudgetGuard::new(BanterBudgetConfig {
        cooldown_ticks: 5,
        max_emits_per_pod: 2,
    });
    let base_req = BanterEmitRequest {
        current_tick: 10,
        spoiler_book_index: 1,
        distribution_mode: DirectorDistributionMode::Commercial,
        voice_uuid: "clone-stelle".to_owned(),
        voice_non_commercial_only: true,
        raw_line: "Clean swing.".to_owned(),
    };
    let ok1 = guard.try_emit(&base_req).expect("first emit allowed");
    assert_eq!(ok1.emits_used, 1);

    let mut non_mono = base_req.clone();
    non_mono.current_tick = 9;
    assert!(matches!(
        guard.try_emit(&non_mono),
        Err(BanterBudgetError::NonMonotonicTick { .. })
    ));

    let mut early = base_req.clone();
    early.current_tick = 14;
    assert!(matches!(
        guard.try_emit(&early),
        Err(BanterBudgetError::CooldownActive { .. })
    ));

    let mut empty_line = base_req.clone();
    empty_line.current_tick = 15;
    empty_line.raw_line = String::new();
    assert!(matches!(
        guard.try_emit(&empty_line),
        Err(BanterBudgetError::InvalidLineLength { len: 0 })
    ));

    let mut long_line = base_req.clone();
    long_line.current_tick = 15;
    long_line.raw_line = "x".repeat(MAX_BANTER_LINE_BYTES + 1);
    assert!(matches!(
        guard.try_emit(&long_line),
        Err(BanterBudgetError::InvalidLineLength { .. })
    ));

    let mut second = base_req.clone();
    second.current_tick = 15;
    let ok2 = guard.try_emit(&second).expect("second emit allowed");
    assert_eq!(ok2.emits_used, 2);

    let mut third = base_req;
    third.current_tick = 30;
    assert!(matches!(
        guard.try_emit(&third),
        Err(BanterBudgetError::PodCapReached {
            emits_used: 2,
            max_emits: 2,
        })
    ));
}

#[test]
fn persona_routing_and_event_promotion() {
    let mut slugs = BTreeSet::new();
    for persona in HsrPersonaId::ALL {
        assert!(slugs.insert(persona.slug()));
        assert!(is_printable_ascii(persona.display_name()));
        assert!(is_printable_ascii(persona.default_qwen_tts_style()));
        assert!(persona.base_stem_intensity_bps() <= PERSONA_BPS_SCALE);
    }

    // Event promotion boundaries.
    assert_eq!(
        PersonaGameEvent::StandardTurn.resolve_effective(0, TOKEN_SWARM_THRESHOLD - 1),
        PersonaGameEvent::StandardTurn
    );
    assert_eq!(
        PersonaGameEvent::StandardTurn.resolve_effective(LUCKY_TOPDECK_THRESHOLD_BPS, 0),
        PersonaGameEvent::StandardTurn
    );
    assert_eq!(
        PersonaGameEvent::StandardTurn.resolve_effective(LUCKY_TOPDECK_THRESHOLD_BPS - 1, 0),
        PersonaGameEvent::LuckyTopdeck
    );
    assert_eq!(
        PersonaGameEvent::StandardTurn.resolve_effective(1, TOKEN_SWARM_THRESHOLD),
        PersonaGameEvent::TokenSwarm100k
    );
    assert_eq!(
        PersonaGameEvent::PvpveBetrayal.resolve_effective(100, TOKEN_SWARM_THRESHOLD),
        PersonaGameEvent::PvpveBetrayal
    );

    // Every persona x event deterministic directive validates cleanly.
    for persona in HsrPersonaId::ALL {
        for event in PersonaGameEvent::ALL {
            let mut prompt = sample_prompt(persona);
            prompt.recent_event = event;
            let dir = build_deterministic_directive(&prompt);
            assert!(dir.used_fallback);
            assert!(dir.validate().is_ok());
            assert!(dir.stem_intensity_hint <= PERSONA_BPS_SCALE);
        }
    }

    // LazyOddsCache clamping, eviction, invalidation, and exact hypergeometric endpoints.
    assert_eq!(LazyOddsCache::new(0).max_entries(), 1);
    assert_eq!(
        LazyOddsCache::new(usize::MAX).max_entries(),
        MAX_ODDS_CACHE_ENTRIES
    );

    let mut cache = LazyOddsCache::new(2);
    let k1 = LazyOddsCacheKey {
        library_digest: 1,
        hand_size: 7,
        draw_count: 1,
    };
    let k2 = LazyOddsCacheKey {
        library_digest: 1,
        hand_size: 6,
        draw_count: 2,
    };
    let k3 = LazyOddsCacheKey {
        library_digest: 2,
        hand_size: 5,
        draw_count: 1,
    };
    let e1 = cache.get_or_compute(k1, 60, 4);
    let e1_hit = cache.get_or_compute(k1, 60, 4);
    assert_eq!(e1, e1_hit);
    assert_eq!(e1.at_least_one_bps + e1.miss_all_bps, MAX_ODDS_BPS);
    assert_eq!(cache.hits(), 1);
    assert_eq!(cache.misses(), 1);

    let _ = cache.get_or_compute(k2, 60, 4);
    let _ = cache.get_or_compute(k3, 60, 4);
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.evictions(), 1);
    assert_eq!(cache.invalidate_for_library(1), 1);
    assert_eq!(cache.invalidate_all(), 1);
    assert!(cache.is_empty());

    assert_eq!(hypergeom_hit_bps_pure(0, 4, 1), 0);
    assert_eq!(hypergeom_hit_bps_pure(60, 0, 1), 0);
    assert_eq!(hypergeom_hit_bps_pure(60, 4, 0), 0);
    assert_eq!(hypergeom_hit_bps_pure(10, 5, 6), MAX_ODDS_BPS);
}

#[test]
fn commercial_narrator_fallback_uuid_and_spoiler_privacy() {
    assert_eq!(DIRECTOR_COMMERCIAL_FALLBACK_UUID, EXPECTED_FALLBACK_UUID);

    // Public-zone threat scoring strictly ignores hidden inputs when decklists are closed.
    let base_threat = DirectorThreatInput {
        decklists_visible: false,
        public_board_score: 20,
        public_open_mana: 4,
        public_commander_casts: 2,
        hidden_hand_threat_bps: 0,
        private_decklist_threat_bps: 0,
    };
    let hidden_loaded = DirectorThreatInput {
        hidden_hand_threat_bps: 10_000,
        private_decklist_threat_bps: 10_000,
        ..base_threat
    };
    assert_eq!(
        score_public_threat_bps(base_threat),
        score_public_threat_bps(hidden_loaded)
    );
    let open_loaded = DirectorThreatInput {
        decklists_visible: true,
        ..hidden_loaded
    };
    assert!(score_public_threat_bps(open_loaded) > score_public_threat_bps(base_threat));
    assert!(score_public_threat_bps(open_loaded) <= DIRECTOR_MAX_THREAT_BPS);

    // build_director_reaction_cue always routes Commercial mode to the fallback UUID.
    let token = gated_token_runtime();
    let leak_line = format!("Watcher {token} arrives.");
    assert!(director_line_has_spoiler(
        &leak_line,
        DIRECTOR_SPOILER_BOOK_5A_INDEX - 1
    ));
    assert!(!director_line_has_spoiler(
        &leak_line,
        DIRECTOR_SPOILER_BOOK_5A_INDEX
    ));

    for is_clone in [false, true] {
        let cue = build_director_reaction_cue(
            HsrPersonaId::Aventurine,
            DirectorWeatherKind::LightningStorm,
            1_000,
            686,
            180,
            hidden_loaded,
            DirectorDistributionMode::Commercial,
            is_clone,
            DIRECTOR_SPOILER_BOOK_5A_INDEX - 1,
            Some(&leak_line),
        );
        assert!(cue.commercial_fallback_used);
        assert_eq!(cue.voice_uuid, EXPECTED_FALLBACK_UUID);
        assert!(cue.line_redacted);
        assert!(cue.line.contains(DIRECTOR_SPOILER_MARKER));
        assert!(cue.line.is_ascii());
    }

    // BanterBudgetGuard checks both Commercial mode and voice_non_commercial_only flag.
    let mut guard = BanterBudgetGuard::new(BanterBudgetConfig::default());
    let cloned = guard
        .try_emit(&BanterEmitRequest {
            current_tick: 10,
            spoiler_book_index: DIRECTOR_SPOILER_BOOK_5A_INDEX - 1,
            distribution_mode: DirectorDistributionMode::Commercial,
            voice_uuid: "wiki-clone-uuid".to_owned(),
            voice_non_commercial_only: true,
            raw_line: leak_line,
        })
        .expect("cloned line allowed with fallback");
    assert!(cloned.voice_fallback_used);
    assert_eq!(cloned.active_voice_uuid, EXPECTED_FALLBACK_UUID);
    assert!(cloned.spoiler_scrubbed);

    let cleared = guard
        .try_emit(&BanterEmitRequest {
            current_tick: 25,
            spoiler_book_index: DIRECTOR_SPOILER_BOOK_5A_INDEX - 1,
            distribution_mode: DirectorDistributionMode::Commercial,
            voice_uuid: "cleared-studio-uuid".to_owned(),
            voice_non_commercial_only: false,
            raw_line: "Safe line.".to_owned(),
        })
        .expect("cleared commercial line preserved");
    assert!(!cleared.voice_fallback_used);
    assert_eq!(cleared.active_voice_uuid, "cleared-studio-uuid");
}

#[test]
fn offline_fallback_when_local_llm_absent_or_failing() {
    let prompt = sample_prompt(HsrPersonaId::Firefly);
    let expected = build_deterministic_directive(&prompt);

    // Disabled default config never invokes the backend.
    let disabled_backend = CountingBackend {
        calls: AtomicUsize::new(0),
        outcome: Ok("{}".to_owned()),
    };
    let out_disabled =
        request_persona_directive(&disabled_backend, &LocalLlmConfig::default(), &prompt);
    assert_eq!(out_disabled, expected);
    assert_eq!(disabled_backend.calls.load(Ordering::Relaxed), 0);

    // Invalid endpoint config never invokes the backend.
    let invalid_cfg = LocalLlmConfig {
        enabled: true,
        endpoint_url: Some("https://remote.invalid/v1".to_owned()),
        ..LocalLlmConfig::default()
    };
    let out_bad_cfg = request_persona_directive(&disabled_backend, &invalid_cfg, &prompt);
    assert_eq!(out_bad_cfg, expected);
    assert_eq!(disabled_backend.calls.load(Ordering::Relaxed), 0);

    // Invalid prompt (spoiler) never invokes the backend.
    let enabled_cfg = LocalLlmConfig::enabled_localhost("qwen2.5-7b-instruct-q4_k_m", 77);
    let token = gated_token_runtime();
    let mut bad_prompt = prompt.clone();
    bad_prompt.board_summary = format!("Hint: {token}");
    let out_bad_prompt = request_persona_directive(&disabled_backend, &enabled_cfg, &bad_prompt);
    assert!(out_bad_prompt.used_fallback);
    assert_eq!(disabled_backend.calls.load(Ordering::Relaxed), 0);

    // Backend timeout/unavailable/malformed/non-ASCII/spoiler all fail closed to fallback.
    let failures: Vec<std::result::Result<String, LlmBackendError>> = vec![
        Err(LlmBackendError::Timeout {
            elapsed_ms: 2_000,
            limit_ms: 1_500,
        }),
        Err(LlmBackendError::Unavailable {
            reason: "ollama absent".to_owned(),
        }),
        Ok("{not json".to_owned()),
        Ok(format!(
            r#"{{"banter_line":"Bad {token}","emotion_tag":"calm","omnivoice_cue":"[calm]","qwen_tts_style":"dry","tactical_bias":"all_in_resolve","stem_intensity_hint":5000}}"#
        )),
        Ok(
            r#"{"banter_line":"Sparkle \u2728","emotion_tag":"calm","omnivoice_cue":"[calm]","qwen_tts_style":"dry","tactical_bias":"all_in_resolve","stem_intensity_hint":5000}"#
                .to_owned(),
        ),
    ];
    for outcome in failures {
        let backend = CountingBackend {
            calls: AtomicUsize::new(0),
            outcome,
        };
        let out = request_persona_directive(&backend, &enabled_cfg, &prompt);
        assert_eq!(backend.calls.load(Ordering::Relaxed), 1);
        assert_eq!(out, expected);
    }

    // Valid backend response returns used_fallback = false verbatim.
    let valid_json = r#"{"banter_line":"Ready to blaze forward.","emotion_tag":"determined","omnivoice_cue":"[sharp_inhale]","qwen_tts_style":"earnest_bright_determined","tactical_bias":"all_in_resolve","stem_intensity_hint":7200}"#;
    let parsed: PersonaDirective =
        parse_and_validate_directive_json(valid_json).expect("valid directive json");
    assert_eq!(parsed.banter_line, "Ready to blaze forward.");
    let ok_backend = CountingBackend {
        calls: AtomicUsize::new(0),
        outcome: Ok(valid_json.to_owned()),
    };
    let live = request_persona_directive(&ok_backend, &enabled_cfg, &prompt);
    assert!(!live.used_fallback);
    assert_eq!(live.banter_line, "Ready to blaze forward.");

    // Built-in DeterministicPersonaFallback runs cleanly offline.
    let fb = request_persona_directive(&DeterministicPersonaFallback, &enabled_cfg, &prompt);
    assert!(!fb.used_fallback);
    assert_eq!(fb.banter_line, expected.banter_line);
}

#[test]
fn deterministic_digests_and_showcase_report() {
    let threat = DirectorThreatInput {
        decklists_visible: false,
        public_board_score: 12,
        public_open_mana: 3,
        public_commander_casts: 1,
        hidden_hand_threat_bps: 4_000,
        private_decklist_threat_bps: 4_000,
    };
    let c1 = build_director_reaction_cue(
        HsrPersonaId::DanHeng,
        DirectorWeatherKind::ThunderSquall,
        5_000,
        1_029,
        200,
        threat,
        DirectorDistributionMode::Commercial,
        true,
        2,
        None,
    );
    let c2 = build_director_reaction_cue(
        HsrPersonaId::DanHeng,
        DirectorWeatherKind::ThunderSquall,
        5_000,
        1_029,
        200,
        threat,
        DirectorDistributionMode::Commercial,
        true,
        2,
        None,
    );
    let c_clear = build_director_reaction_cue(
        HsrPersonaId::DanHeng,
        DirectorWeatherKind::Clear,
        5_000,
        1_029,
        200,
        threat,
        DirectorDistributionMode::Commercial,
        true,
        2,
        None,
    );
    assert_eq!(c1.digest_u64, c2.digest_u64);
    assert_eq!(c1.digest_hex, c2.digest_hex);
    assert_eq!(c1.digest_hex.len(), 16);
    assert_ne!(c1.digest_u64, c_clear.digest_u64);

    let prop = u64::from(director_thunder_propagation_ms(1_029));
    assert!(c1.reaction_ts_ms >= 5_000 + prop);
    assert_eq!(
        director_thunder_reaction_timestamp_ms(u64::MAX, 1_029, 200),
        u64::MAX
    );

    let s1 = run_live_ai_director_showcase();
    let s2 = run_live_ai_director_showcase();
    assert_eq!(s1.report_digest, s2.report_digest);
    assert!(s1.all_checks_passed);
    assert_eq!(s1.tiers_evaluated, 5);
    for entry in &s1.tier_entries {
        assert!(entry.nodes_expanded <= entry.max_nodes_budget);
    }
}

#[test]
fn persona_directive_enforces_bounded_timeout_ceiling_and_deadline_guard() {
    use std::cell::Cell;

    use ef_live_ai_director::{
        MAX_TIMEOUT_MS, check_persona_deadline_ms, effective_persona_timeout_ms,
        request_persona_directive_with_deadline,
    };

    assert_eq!(effective_persona_timeout_ms(0), 0);
    assert_eq!(effective_persona_timeout_ms(1_500), 1_500);
    assert_eq!(effective_persona_timeout_ms(u64::MAX), MAX_TIMEOUT_MS);

    assert!(check_persona_deadline_ms(1_500, 1_500).is_ok());
    assert_eq!(
        check_persona_deadline_ms(1_501, 1_500),
        Err(LlmBackendError::Timeout {
            elapsed_ms: 1_501,
            limit_ms: 1_500,
        })
    );
    assert_eq!(
        check_persona_deadline_ms(0, 0),
        Err(LlmBackendError::Timeout {
            elapsed_ms: 0,
            limit_ms: 0,
        })
    );

    struct TimeoutRecordingBackend {
        calls: Cell<usize>,
        observed_timeout_ms: Cell<u64>,
    }

    impl LocalLlmBackend for TimeoutRecordingBackend {
        fn generate_raw_json(
            &self,
            config: &LocalLlmConfig,
            prompt_json: &str,
        ) -> std::result::Result<String, LlmBackendError> {
            self.calls.set(self.calls.get() + 1);
            self.observed_timeout_ms.set(config.timeout_ms);
            DeterministicPersonaFallback.generate_raw_json(config, prompt_json)
        }
    }

    let prompt = sample_prompt(HsrPersonaId::Stelle);
    let mut cfg = LocalLlmConfig::enabled_localhost("qwen-local", 99);
    cfg.timeout_ms = u64::MAX;

    let backend = TimeoutRecordingBackend {
        calls: Cell::new(0),
        observed_timeout_ms: Cell::new(0),
    };

    // Exceeded deadline fails closed immediately without invoking the backend.
    let expired =
        request_persona_directive_with_deadline(&backend, &cfg, &prompt, MAX_TIMEOUT_MS + 1);
    assert!(expired.used_fallback);
    assert_eq!(backend.calls.get(), 0);

    // Within deadline, backend receives timeout_ms clamped to MAX_TIMEOUT_MS.
    let within = request_persona_directive(&backend, &cfg, &prompt);
    assert!(!within.used_fallback);
    assert_eq!(backend.calls.get(), 1);
    assert_eq!(backend.observed_timeout_ms.get(), MAX_TIMEOUT_MS);
}

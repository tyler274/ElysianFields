//! Integration tests for the local LLM character banter engine, OpenAI-compatible wire
//! JSON structs, 8 voice-card personas, dynamic audio/weather cues, Spoiler Firewall,
//! strict latency fallback, and commercial narrator UUID gating.

use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, BANTER_SCHEMA_VERSION, BPS_SCALE, BanterRequestContext,
    BanterTriggerEvent, COMMERCIAL_NARRATOR_FALLBACK_UUID, ChatChoice, ChatMessage, ChatRole,
    DistributionProfile, LocalLlmBackend, LocalLlmChatRequest, LocalLlmChatResponse, LocalLlmError,
    MAX_AUDIO_DUCK_DB, MAX_MUSIC_INTENSITY_DELTA_BPS, MIN_AUDIO_DUCK_DB,
    MIN_MUSIC_INTENSITY_DELTA_BPS, OfflinePersonaFallbackBackend, PersonaId, SpoilerFilterMode,
    WeatherCondition, apply_music_intensity_delta, canonical_voice_card_personas,
    clamp_audio_duck_db, clamp_music_intensity_delta, detect_chapter_spoilers, generate_banter_cue,
    is_loopback_endpoint_url, is_printable_ascii, is_within_latency_budget,
    redact_chapter_spoilers, resolve_voice_binding,
};

struct StubBackend {
    content: String,
    latency_ms: u64,
}

impl LocalLlmBackend for StubBackend {
    fn backend_name(&self) -> &'static str {
        "stub_local_llm"
    }

    fn complete_chat(
        &self,
        request: &LocalLlmChatRequest,
        _ctx: &BanterRequestContext,
    ) -> Result<LocalLlmChatResponse, LocalLlmError> {
        Ok(LocalLlmChatResponse {
            id: "stub-1".to_owned(),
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

struct FailingBackend;

impl LocalLlmBackend for FailingBackend {
    fn backend_name(&self) -> &'static str {
        "failing_local_llm"
    }

    fn complete_chat(
        &self,
        _request: &LocalLlmChatRequest,
        _ctx: &BanterRequestContext,
    ) -> Result<LocalLlmChatResponse, LocalLlmError> {
        Err(LocalLlmError::Timeout {
            elapsed_ms: 2_500,
            budget_ms: 1_500,
        })
    }
}

fn combat_trigger(lethal: bool) -> BanterTriggerEvent {
    BanterTriggerEvent::CommanderCombat {
        attacker: "Stelle".to_owned(),
        target: "Aventurine".to_owned(),
        damage: 21,
        commander_damage: 21,
        lethal,
    }
}

#[test]
fn eight_voice_card_personas_are_registered_and_ascii_clean() {
    let cards = canonical_voice_card_personas();
    assert_eq!(cards.len(), 8);
    let expected = [
        "stelle",
        "kafka",
        "firefly",
        "march_7th",
        "dan_heng",
        "herta",
        "aventurine",
        AHA_NARRATOR_SPEAKER_ID,
    ];
    for (card, exp_id) in cards.iter().zip(expected.iter()) {
        assert_eq!(card.speaker_id, *exp_id);
        assert_eq!(
            PersonaId::from_speaker_id(card.speaker_id),
            Some(card.persona)
        );
        assert_eq!(card.fallback_voice_id, COMMERCIAL_NARRATOR_FALLBACK_UUID);
        assert!(is_printable_ascii(card.display_name));
        assert!(is_printable_ascii(card.cadence_notes));
        assert!(is_printable_ascii(card.design_prompt));
        assert!(card.base_duck_db >= MIN_AUDIO_DUCK_DB && card.base_duck_db <= MAX_AUDIO_DUCK_DB);
        assert!(
            card.base_music_intensity_delta_bps >= MIN_MUSIC_INTENSITY_DELTA_BPS
                && card.base_music_intensity_delta_bps <= MAX_MUSIC_INTENSITY_DELTA_BPS
        );
        if card.persona == PersonaId::AhaFrameNarrator {
            assert!(card.commercial_safe);
        } else {
            assert!(!card.commercial_safe);
        }
    }
}

#[test]
fn openai_wire_request_and_response_roundtrip_cleanly() {
    let ctx = BanterRequestContext::new(
        PersonaId::Aventurine,
        BanterTriggerEvent::AnteWager {
            deal_id: "pot-7".to_owned(),
            stake_count: 3,
            enforced_by_npc: true,
            settled: false,
        },
        50,
        DistributionProfile::NonCommercial,
        42,
    );
    let req = LocalLlmChatRequest::build_banter_request(&ctx);
    assert!(req.validate().is_ok());
    assert!(!req.stream);
    let req_json = req.to_json().expect("serialize request");
    let decoded_req = LocalLlmChatRequest::from_json(&req_json).expect("deserialize request");
    assert_eq!(decoded_req.model, req.model);
    assert_eq!(decoded_req.messages.len(), 2);

    let backend = OfflinePersonaFallbackBackend;
    let resp = backend.complete_chat(&req, &ctx).expect("offline response");
    let resp_json = resp.to_json().expect("serialize response");
    let decoded_resp = LocalLlmChatResponse::from_json(&resp_json).expect("deserialize response");
    assert_eq!(decoded_resp.first_content(), resp.first_content());
    assert_eq!(decoded_resp.latency_ms, 0);
}

#[test]
fn offline_backend_covers_all_eight_personas_and_four_triggers() {
    let backend = OfflinePersonaFallbackBackend;
    let triggers = [
        combat_trigger(true),
        BanterTriggerEvent::CommanderTax {
            commander_name: "Kafka".to_owned(),
            tax_paid: 6,
            cast_count: 4,
        },
        BanterTriggerEvent::AnteWager {
            deal_id: "treaty-1".to_owned(),
            stake_count: 2,
            enforced_by_npc: false,
            settled: true,
        },
        BanterTriggerEvent::WeatherThunder {
            condition: WeatherCondition::Thunderstorm,
            rain_intensity_bps: 8_500,
            thunder_strike: true,
            flash_delay_ms: 420,
        },
    ];

    for persona in PersonaId::all() {
        for trigger in &triggers {
            let ctx = BanterRequestContext::new(
                persona,
                trigger.clone(),
                100,
                DistributionProfile::NonCommercial,
                7,
            );
            let out = generate_banter_cue(&backend, &ctx, SpoilerFilterMode::RejectAndFallback);
            assert_eq!(out.schema_version, BANTER_SCHEMA_VERSION);
            assert_eq!(out.speaker_id, persona.speaker_id());
            assert!(!out.used_offline_fallback);
            assert!(!out.spoiler_redacted);
            assert!(is_printable_ascii(&out.dialogue_line));
            assert!(is_printable_ascii(&out.emotion_tag));
            assert!(
                out.audio_duck_db >= MIN_AUDIO_DUCK_DB && out.audio_duck_db <= MAX_AUDIO_DUCK_DB
            );
            assert!(
                out.music_intensity_delta >= MIN_MUSIC_INTENSITY_DELTA_BPS
                    && out.music_intensity_delta <= MAX_MUSIC_INTENSITY_DELTA_BPS
            );
            assert_eq!(out.fallback_voice_id, COMMERCIAL_NARRATOR_FALLBACK_UUID);
            if matches!(trigger, BanterTriggerEvent::WeatherThunder { .. }) {
                assert_eq!(
                    out.weather_thunder_reaction.as_deref(),
                    Some("duck_for_thunder_roll")
                );
            }
            let directed =
                out.to_directed_audio_cue(trigger.voice_event_kind(), trigger.priority(), 6_000);
            assert!(directed.stem_intensity_bps <= BPS_SCALE);
        }
    }
}

#[test]
fn spoiler_firewall_rejects_and_redacts_restricted_frame_name_and_lore_leaks() {
    let restricted = concat!("ni", "hilux");
    let leak_json = format!(
        r#"{{"dialogue_line":"Aeon {restricted} laughs above the table.","emotion_tag":"wry","omnivoice_tag":"[laugh]","audio_duck_db":-8,"music_intensity_delta":900}}"#
    );
    let stub = StubBackend {
        content: leak_json,
        latency_ms: 40,
    };

    // Chapter 100 (Books 1-4B): RejectAndFallback blocks completely.
    let ctx_early = BanterRequestContext::new(
        PersonaId::AhaFrameNarrator,
        combat_trigger(false),
        100,
        DistributionProfile::Commercial,
        3,
    );
    let rejected = generate_banter_cue(&stub, &ctx_early, SpoilerFilterMode::RejectAndFallback);
    assert!(rejected.spoiler_redacted);
    assert!(rejected.used_offline_fallback);
    assert!(rejected.fallback_applied);
    assert!(detect_chapter_spoilers(&rejected.dialogue_line, 100).is_empty());
    assert!(
        rejected
            .rejection_reason
            .as_deref()
            .is_some_and(|r| r.contains("frame_true_name_v4"))
    );

    // RedactInPlace replaces restricted token safely.
    let redacted = generate_banter_cue(&stub, &ctx_early, SpoilerFilterMode::RedactInPlace);
    assert!(redacted.spoiler_redacted);
    assert!(!redacted.used_offline_fallback);
    assert!(redacted.dialogue_line.contains("[REDACTED]"));
    assert!(detect_chapter_spoilers(&redacted.dialogue_line, 100).is_empty());

    // Obfuscated leak detection works before chapter 500.
    let obfuscated = concat!("N-i", ".", "h_i ", "l u x");
    assert!(!detect_chapter_spoilers(obfuscated, 499).is_empty());
    assert!(detect_chapter_spoilers(obfuscated, 500).is_empty());

    // Out-of-chapter lore leak is blocked at chapter 50, allowed at chapter 150.
    let lore_scan = redact_chapter_spoilers("Watch out for Phantylia at the harbor.", 50);
    assert!(lore_scan.has_leak());
    assert!(lore_scan.clean_text.contains("[REDACTED]"));
    assert!(detect_chapter_spoilers("Watch out for Phantylia at the harbor.", 150).is_empty());
}

#[test]
fn latency_overrun_and_backend_error_fail_closed_to_offline_fallback() {
    let slow_stub = StubBackend {
        content: r#"{"dialogue_line":"Too slow to air.","emotion_tag":"deadpan","audio_duck_db":-6,"music_intensity_delta":200}"#.to_owned(),
        latency_ms: 1_501,
    };
    let mut ctx = BanterRequestContext::new(
        PersonaId::Stelle,
        combat_trigger(false),
        40,
        DistributionProfile::NonCommercial,
        11,
    );
    ctx.max_latency_ms = 1_500;
    let out = generate_banter_cue(&slow_stub, &ctx, SpoilerFilterMode::RejectAndFallback);
    assert!(out.used_offline_fallback);
    assert!(out.fallback_applied);
    assert_eq!(out.latency_ms, 1_501);
    assert!(
        out.rejection_reason
            .as_deref()
            .is_some_and(|r| r.contains("latency_exceeded"))
    );

    let err_out = generate_banter_cue(&FailingBackend, &ctx, SpoilerFilterMode::RejectAndFallback);
    assert!(err_out.used_offline_fallback);
    assert!(err_out.fallback_applied);
    assert!(
        err_out
            .rejection_reason
            .as_deref()
            .is_some_and(|r| r.contains("backend_error"))
    );
}

#[test]
fn commercial_profile_fails_closed_to_narrator_uuid_and_clamps_audio_direction() {
    let extreme_stub = StubBackend {
        content: r#"{"speaker_id":"kafka","dialogue_line":"Play carefully.","emotion_tag":"velvet","omnivoice_tag":"[whisper]","audio_duck_db":-99,"music_intensity_delta":20000,"weather_thunder_reaction":"pause_for_thunder"}"#.to_owned(),
        latency_ms: 25,
    };
    let ctx = BanterRequestContext::new(
        PersonaId::Kafka,
        BanterTriggerEvent::WeatherThunder {
            condition: WeatherCondition::HeavyRain,
            rain_intensity_bps: 7_000,
            thunder_strike: false,
            flash_delay_ms: 0,
        },
        40,
        DistributionProfile::Commercial,
        9,
    );
    let out = generate_banter_cue(&extreme_stub, &ctx, SpoilerFilterMode::RejectAndFallback);
    assert_eq!(out.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(out.voice_id, COMMERCIAL_NARRATOR_FALLBACK_UUID);
    assert_eq!(out.fallback_voice_id, COMMERCIAL_NARRATOR_FALLBACK_UUID);
    assert!(!out.non_commercial_only());
    assert!(out.fallback_applied);
    assert_eq!(out.audio_duck_db, MIN_AUDIO_DUCK_DB);
    assert_eq!(out.music_intensity_delta, MAX_MUSIC_INTENSITY_DELTA_BPS);
    assert!(out.dialogue_line.starts_with("As Kafka says:"));

    // Non-loopback endpoint placeholder fails closed without dialing.
    let mut bad_ep = ctx;
    bad_ep.endpoint_url = Some("https://example.invalid/v1/chat/completions".to_owned());
    let ep_out = generate_banter_cue(
        &OfflinePersonaFallbackBackend,
        &bad_ep,
        SpoilerFilterMode::RejectAndFallback,
    );
    assert!(ep_out.used_offline_fallback);
    assert!(is_loopback_endpoint_url(
        "http://127.0.0.1:8080/v1/chat/completions"
    ));
    assert!(!is_loopback_endpoint_url(
        "https://example.invalid/v1/chat/completions"
    ));
}

#[test]
fn pure_integer_helpers_enforce_bounds_and_licensing_invariants() {
    assert_eq!(clamp_audio_duck_db(-100), MIN_AUDIO_DUCK_DB);
    assert_eq!(clamp_audio_duck_db(12), MAX_AUDIO_DUCK_DB);
    assert_eq!(
        clamp_music_intensity_delta(-30_000),
        MIN_MUSIC_INTENSITY_DELTA_BPS
    );
    assert_eq!(
        clamp_music_intensity_delta(30_000),
        MAX_MUSIC_INTENSITY_DELTA_BPS
    );
    assert_eq!(apply_music_intensity_delta(9_000, 5_000), BPS_SCALE);
    assert_eq!(apply_music_intensity_delta(500, -5_000), 0);
    assert!(!is_within_latency_budget(0, 0));
    assert!(!is_within_latency_budget(101, 100));
    assert!(is_within_latency_budget(100, 100));

    for persona in PersonaId::all() {
        let (speaker, nc, _) = resolve_voice_binding(persona, DistributionProfile::Commercial);
        assert_eq!(speaker, AHA_NARRATOR_SPEAKER_ID);
        assert!(!nc);
    }
}

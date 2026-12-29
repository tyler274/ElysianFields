#![forbid(unsafe_code)]

use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, BOOK_5A_SPOILER_GATE_CHAPTER, BPS_SCALE, BanterRequestContext,
    BanterTriggerEvent, COMMANDER_TAX_SPIKE_THRESHOLD, COMMERCIAL_NARRATOR_FALLBACK_UUID,
    DecklistVisibilityMode, DecklistVisibilityRevealEvent, DistributionProfile,
    DynamicNarrationContext, EMOTE_WINDOW_MS, EmoteRateDecision, EmoteRateLimiter,
    EmoteSuppressionReason, FALLBACK_VOICE_ID, GemIntaglioTier, LOCAL_LLM_CUE_SCHEMA_VERSION,
    MAX_EMOTE_COOLDOWN_MS, MAX_EMOTES_PER_WINDOW, MAX_VOICE_SEATS, MIN_EMOTE_COOLDOWN_MS,
    MIRACLE_TOPDECK_OUTS_BPS, NarrationTriggerReason, OfflinePersonaFallbackBackend,
    PersonaDirectiveMirror, PersonaId, SPOILER_REDACTION_TOKEN, SpoilerFilterMode,
    SuppressionReason, TOKEN_EXPLOSION_THRESHOLD, TableEventCueInput, VoiceDirectorConfig,
    VoiceDirectorError, VoiceEmoteDirector, VoiceEventKind, WeatherCondition,
    build_weather_commercial_cue_bundle, can_emit_emote_pure, canonical_voice_cues,
    clamp_emote_cooldown_ms, contains_gated_alias, contains_spoiler_leak, generate_banter_cue,
    is_commercial_route_verified, is_printable_ascii, resolve_commercial_voice_route,
    resolve_local_llm_cue_or_fallback, resolve_voice_binding, route_dynamic_narration,
    route_table_event_cue, schedule_lapidary_fanfare_cue, schedule_weather_banter_cue,
    scrub_spoiler_pure_ascii, showcase_voice_emote_director, validate_config,
};

const EXPECTED_FALLBACK_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

fn gated_token_runtime() -> String {
    let bytes = [0x6e_u8, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    String::from_utf8(bytes.to_vec()).expect("valid ascii bytes")
}

fn base_dynamic_ctx(profile: DistributionProfile) -> DynamicNarrationContext {
    DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: None,
        token_count: 1,
        commander_tax: 0,
        pvpve_betrayal: false,
        distribution_profile: profile,
        persona_directive: None,
        seed: 42,
    }
}

fn directive(speaker_id: &str, line: &str) -> PersonaDirectiveMirror {
    PersonaDirectiveMirror {
        speaker_id: speaker_id.to_owned(),
        banter_line: line.to_owned(),
        emotion_tag: "dry".to_owned(),
        omnivoice_cue: "[heh]".to_owned(),
        qwen_tts_style: "concise_deadpan".to_owned(),
        stem_intensity_hint: 5_000,
        used_fallback: false,
    }
}

fn open_reveal_event() -> TableEventCueInput {
    TableEventCueInput::DecklistVisibilityReveal(DecklistVisibilityRevealEvent {
        visibility: DecklistVisibilityMode::Open,
        player_seat: "Seat 2".to_owned(),
        card_name: Some("Trailblaze Compass".to_owned()),
        surprise_power_bps: 1_500,
    })
}

#[test]
fn narrator_persona_routing_and_priority_hierarchy() {
    for (idx, persona) in PersonaId::all().into_iter().enumerate() {
        assert_eq!(PersonaId::from_index(idx as u8), persona);
        assert_eq!(PersonaId::from_index((idx + 8) as u8), persona);
        assert_eq!(
            PersonaId::from_speaker_id(persona.speaker_id()),
            Some(persona)
        );
    }

    assert_eq!(
        PersonaId::from_speaker_id("aha"),
        Some(PersonaId::AhaFrameNarrator)
    );
    assert_eq!(
        PersonaId::from_speaker_id("aeon_aha"),
        Some(PersonaId::AhaFrameNarrator)
    );
    assert_eq!(
        PersonaId::from_speaker_id("aha_frame_narrator"),
        Some(PersonaId::AhaFrameNarrator)
    );
    assert_eq!(
        PersonaId::from_speaker_id("march7th"),
        Some(PersonaId::March7th)
    );
    assert_eq!(
        PersonaId::from_speaker_id("danheng"),
        Some(PersonaId::DanHeng)
    );
    assert_eq!(PersonaId::from_speaker_id("unknown_unit"), None);

    // Exact boundary thresholds and priority order in route_dynamic_narration.
    let mut ctx = base_dynamic_ctx(DistributionProfile::Commercial);
    ctx.token_count = TOKEN_EXPLOSION_THRESHOLD - 1;
    ctx.topdeck_out_bps = Some(MIRACLE_TOPDECK_OUTS_BPS);
    ctx.commander_tax = COMMANDER_TAX_SPIKE_THRESHOLD - 1;
    assert_eq!(
        route_dynamic_narration(&ctx).trigger_reason,
        NarrationTriggerReason::StandardNarrator
    );

    // Commander tax spike beats persona overlay and standard narrator.
    ctx.persona_directive = Some(directive("stelle", "Fine, I guess."));
    ctx.commander_tax = COMMANDER_TAX_SPIKE_THRESHOLD;
    assert_eq!(
        route_dynamic_narration(&ctx).trigger_reason,
        NarrationTriggerReason::CommanderTaxSpike
    );

    // Topdeck miracle (< 800 bps) beats commander tax spike; 0 bps uses special wording.
    ctx.topdeck_out_bps = Some(0);
    let zero_out = route_dynamic_narration(&ctx);
    assert_eq!(
        zero_out.trigger_reason,
        NarrationTriggerReason::TopdeckMiracleUnder8Pct
    );
    assert!(zero_out.line.contains("Less than one percent"));

    ctx.topdeck_out_bps = Some(MIRACLE_TOPDECK_OUTS_BPS - 1);
    assert_eq!(
        route_dynamic_narration(&ctx).trigger_reason,
        NarrationTriggerReason::TopdeckMiracleUnder8Pct
    );

    // 100k tokens beats topdeck miracle.
    ctx.token_count = TOKEN_EXPLOSION_THRESHOLD;
    assert_eq!(
        route_dynamic_narration(&ctx).trigger_reason,
        NarrationTriggerReason::TokenExplosion100k
    );

    // PvPvE betrayal beats everything.
    ctx.pvpve_betrayal = true;
    assert_eq!(
        route_dynamic_narration(&ctx).trigger_reason,
        NarrationTriggerReason::PvpveBetrayal
    );

    // Verify speaker_id == "aha_narrator" (including whitespace) under Commercial
    // keeps fallback_applied=false and leaves the line unwrapped in both
    // route_dynamic_narration and resolve_local_llm_cue_or_fallback.
    for raw_aha_id in [AHA_NARRATOR_SPEAKER_ID, " aha_narrator "] {
        let mut aha_ctx = base_dynamic_ctx(DistributionProfile::Commercial);
        aha_ctx.persona_directive = Some(directive(raw_aha_id, "Watch closely."));
        let dyn_aha = route_dynamic_narration(&aha_ctx);
        assert_eq!(dyn_aha.speaker_id, AHA_NARRATOR_SPEAKER_ID);
        assert_eq!(dyn_aha.voice_id, FALLBACK_VOICE_ID);
        assert_eq!(dyn_aha.fallback_voice_id, FALLBACK_VOICE_ID);
        assert!(!dyn_aha.non_commercial_only);
        assert!(!dyn_aha.fallback_applied);
        assert_eq!(dyn_aha.line, "Watch closely.");
        assert!(!dyn_aha.cue_id.ends_with(".commercial_fallback"));
        assert_eq!(
            dyn_aha.trigger_reason,
            NarrationTriggerReason::PersonaOverlay
        );
    }

    let raw_aha_json = format!(
        r#"{{"schema_version":"{LOCAL_LLM_CUE_SCHEMA_VERSION}","speaker_id":"{AHA_NARRATOR_SPEAKER_ID}","line":"Watch closely.","omnivoice_tag":"[heh]","qwen_tts_style":"wry","stem_intensity_bps":4000}}"#
    );
    let llm_aha = resolve_local_llm_cue_or_fallback(
        &raw_aha_json,
        &open_reveal_event(),
        DistributionProfile::Commercial,
        None,
        1,
    );
    assert!(!llm_aha.cue.fallback_applied);
    assert_eq!(llm_aha.cue.line, "Watch closely.");
}

#[test]
fn emote_rate_limiter_cooldown_window_and_mute_bounds() {
    assert_eq!(clamp_emote_cooldown_ms(0), MIN_EMOTE_COOLDOWN_MS);
    assert_eq!(
        clamp_emote_cooldown_ms(MIN_EMOTE_COOLDOWN_MS - 1),
        MIN_EMOTE_COOLDOWN_MS
    );
    assert_eq!(
        clamp_emote_cooldown_ms(MIN_EMOTE_COOLDOWN_MS),
        MIN_EMOTE_COOLDOWN_MS
    );
    assert_eq!(clamp_emote_cooldown_ms(4_000), 4_000);
    assert_eq!(
        clamp_emote_cooldown_ms(MAX_EMOTE_COOLDOWN_MS),
        MAX_EMOTE_COOLDOWN_MS
    );
    assert_eq!(
        clamp_emote_cooldown_ms(MAX_EMOTE_COOLDOWN_MS + 1),
        MAX_EMOTE_COOLDOWN_MS
    );
    assert_eq!(clamp_emote_cooldown_ms(u64::MAX), MAX_EMOTE_COOLDOWN_MS);

    // Pure gate precedence: global mute > sender mute > cooldown > window cap.
    assert_eq!(
        can_emit_emote_pure(true, true, true, 0, 1_000, MAX_EMOTES_PER_WINDOW),
        Err(EmoteSuppressionReason::GlobalMuteActive)
    );
    assert_eq!(
        can_emit_emote_pure(false, true, true, 0, 1_000, MAX_EMOTES_PER_WINDOW),
        Err(EmoteSuppressionReason::SenderMuted)
    );
    assert_eq!(
        can_emit_emote_pure(false, false, true, 999, 1_000, MAX_EMOTES_PER_WINDOW),
        Err(EmoteSuppressionReason::OnCooldown)
    );
    assert_eq!(
        can_emit_emote_pure(false, false, true, 1_000, 1_000, MAX_EMOTES_PER_WINDOW),
        Err(EmoteSuppressionReason::RateWindowExceeded)
    );
    assert_eq!(
        can_emit_emote_pure(false, false, true, 1_000, 1_000, MAX_EMOTES_PER_WINDOW - 1),
        Ok(())
    );

    // Per-seat isolation, out-of-bounds checks, backward clock safety, and u64::MAX saturation.
    let mut limiter = EmoteRateLimiter::new(500);
    assert_eq!(limiter.cooldown_ms, MIN_EMOTE_COOLDOWN_MS);

    for seat in 0..MAX_VOICE_SEATS {
        let decision = limiter.try_emit_emote(
            seat as u8,
            10_000,
            PersonaId::Stelle,
            true,
            DistributionProfile::Commercial,
        );
        assert!(matches!(
            decision,
            EmoteRateDecision::Allowed {
                window_count: 1,
                next_allowed_ms: 11_000,
                ..
            }
        ));
    }

    assert_eq!(
        limiter.try_emit_emote(
            MAX_VOICE_SEATS as u8,
            10_000,
            PersonaId::Stelle,
            true,
            DistributionProfile::Commercial,
        ),
        EmoteRateDecision::Suppressed {
            seat: MAX_VOICE_SEATS as u8,
            reason: EmoteSuppressionReason::SeatOutOfBounds,
        }
    );
    assert!(limiter.is_seat_muted(u8::MAX));

    // Backward timestamp must fail closed on cooldown rather than bypassing it.
    assert_eq!(
        limiter.try_emit_emote(
            0,
            5_000,
            PersonaId::Stelle,
            true,
            DistributionProfile::Commercial,
        ),
        EmoteRateDecision::Suppressed {
            seat: 0,
            reason: EmoteSuppressionReason::OnCooldown,
        }
    );

    // Mute toggle on and back off.
    limiter.set_seat_muted(1, true);
    assert!(limiter.is_seat_muted(1));
    assert_eq!(
        limiter.try_emit_emote(
            1,
            20_000,
            PersonaId::Stelle,
            true,
            DistributionProfile::Commercial,
        ),
        EmoteRateDecision::Suppressed {
            seat: 1,
            reason: EmoteSuppressionReason::SenderMuted,
        }
    );
    limiter.set_seat_muted(1, false);
    assert!(!limiter.is_seat_muted(1));

    // u64::MAX saturates next_allowed_ms cleanly and rolls window forward.
    let sat = limiter.try_emit_emote(
        1,
        u64::MAX,
        PersonaId::AhaFrameNarrator,
        false,
        DistributionProfile::Commercial,
    );
    assert!(matches!(
        sat,
        EmoteRateDecision::Allowed {
            next_allowed_ms: u64::MAX,
            window_count: 1,
            ..
        }
    ));
    assert!(EMOTE_WINDOW_MS > MAX_EMOTES_PER_WINDOW as u64);

    // VoiceEmoteDirector preemption, suppression, NoEligibleCue, and clock recovery.
    let mut director = VoiceEmoteDirector::new(VoiceDirectorConfig::default())
        .expect("default voice director config must be valid");
    let first = director.dispatch_event(VoiceEventKind::MulliganKeep, 0);
    assert!(first.played);
    assert!(director.duck_state().duck_active);

    let same_prio = director.dispatch_event(VoiceEventKind::EmoteTriggered, 100);
    assert!(!same_prio.played);
    assert_eq!(
        same_prio.suppression,
        Some(SuppressionReason::ActiveCuePriority)
    );

    let preempt = director.dispatch_event(VoiceEventKind::CommanderCast, 200);
    assert!(preempt.played);
    assert!(preempt.preempted_cue_id.is_some());

    let missing_spk = director.dispatch_from_speaker(VoiceEventKind::BoardWipe, "nobody", 5_000);
    assert!(!missing_spk.played);
    assert_eq!(
        missing_spk.suppression,
        Some(SuppressionReason::NoEligibleCue)
    );

    // Monotonic tick past active cue + duck release restores unity gain.
    let recovered = director.tick(30_000);
    assert!(!recovered.duck_active);
    assert_eq!(recovered.target_gain_bps, BPS_SCALE);
    assert!(director.active_cue().is_none());
}

#[test]
fn commercial_narrator_fallback_uuid_enforced_across_all_paths() {
    assert_eq!(FALLBACK_VOICE_ID, EXPECTED_FALLBACK_UUID);
    assert_eq!(COMMERCIAL_NARRATOR_FALLBACK_UUID, EXPECTED_FALLBACK_UUID);

    // Every canonical cue resolved under Commercial is safe and preserves fallback UUID.
    let raw_catalog = canonical_voice_cues();
    for raw in &raw_catalog {
        let resolved = raw.resolve_for_profile(DistributionProfile::Commercial);
        assert!(resolved.commercial_safe);
        assert_eq!(resolved.fallback_voice_id, EXPECTED_FALLBACK_UUID);
        if raw.commercial_safe {
            assert!(!resolved.fallback_applied);
            assert_eq!(resolved.speaker_id, raw.speaker_id);
            assert_eq!(resolved.original_speaker_id, None);
        } else {
            assert!(resolved.fallback_applied);
            assert_eq!(resolved.speaker_id, AHA_NARRATOR_SPEAKER_ID);
            assert_eq!(
                resolved.original_speaker_id.as_deref(),
                Some(raw.speaker_id.as_str())
            );
        }
    }

    // resolve_commercial_voice_route and resolve_voice_binding across all 8 personas.
    for persona in PersonaId::all() {
        for is_clone in [false, true] {
            let route =
                resolve_commercial_voice_route(persona, is_clone, DistributionProfile::Commercial);
            assert!(is_commercial_route_verified(route));
            assert_eq!(route.voice_uuid, EXPECTED_FALLBACK_UUID);
            assert!(!route.non_commercial_only_emitted);
            if is_clone || !persona.voice_card().commercial_safe {
                assert!(route.used_fallback);
                assert_eq!(route.speaker_id, AHA_NARRATOR_SPEAKER_ID);
            } else {
                assert!(!route.used_fallback);
                assert_eq!(route.speaker_id, persona.speaker_id());
            }
        }

        let (speaker_com, non_comm_com, rerouted_com) =
            resolve_voice_binding(persona, DistributionProfile::Commercial);
        assert!(!non_comm_com);
        if persona == PersonaId::AhaFrameNarrator {
            assert_eq!(speaker_com, AHA_NARRATOR_SPEAKER_ID);
            assert!(!rerouted_com);
        } else {
            assert_eq!(speaker_com, AHA_NARRATOR_SPEAKER_ID);
            assert!(rerouted_com);
        }

        let (speaker_nc, non_comm_nc, rerouted_nc) =
            resolve_voice_binding(persona, DistributionProfile::NonCommercial);
        assert_eq!(speaker_nc, persona.speaker_id());
        assert!(!rerouted_nc);
        assert_eq!(non_comm_nc, persona != PersonaId::AhaFrameNarrator);
    }

    // generate_banter_cue offline fallback + non-loopback fail-closed gate.
    let mut ctx = BanterRequestContext::new(
        PersonaId::Kafka,
        BanterTriggerEvent::WeatherThunder {
            condition: WeatherCondition::Thunderstorm,
            rain_intensity_bps: 8_500,
            thunder_strike: true,
            flash_delay_ms: 420,
        },
        100,
        DistributionProfile::Commercial,
        99,
    );
    let offline_out = generate_banter_cue(
        &OfflinePersonaFallbackBackend,
        &ctx,
        SpoilerFilterMode::RejectAndFallback,
    );
    assert_eq!(offline_out.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(offline_out.voice_id, EXPECTED_FALLBACK_UUID);
    assert_eq!(offline_out.fallback_voice_id, EXPECTED_FALLBACK_UUID);
    assert!(offline_out.fallback_applied);

    ctx.endpoint_url = Some("https://example.invalid/v1/chat/completions".to_owned());
    let blocked_endpoint = generate_banter_cue(
        &OfflinePersonaFallbackBackend,
        &ctx,
        SpoilerFilterMode::RejectAndFallback,
    );
    assert!(blocked_endpoint.used_offline_fallback);
    assert!(blocked_endpoint.fallback_applied);
    assert_eq!(blocked_endpoint.voice_id, EXPECTED_FALLBACK_UUID);
    assert!(
        blocked_endpoint
            .rejection_reason
            .as_deref()
            .is_some_and(|r| r.contains("invalid_endpoint"))
    );

    // Weather and Lapidary cue helpers preserve canonical UUID under Commercial.
    let wx = schedule_weather_banter_cue(
        "qa-wx-1",
        WeatherCondition::Thunderstorm,
        686,
        180,
        PersonaId::Firefly,
        true,
        DistributionProfile::Commercial,
        50,
        None,
    );
    assert_eq!(wx.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(wx.voice_uuid, EXPECTED_FALLBACK_UUID);
    assert!(wx.used_commercial_fallback);
    assert!(!wx.non_commercial_only_emitted);

    let lap = schedule_lapidary_fanfare_cue(
        "qa-lap-1",
        GemIntaglioTier::EssexCrystalMasterwork,
        PersonaId::Aventurine,
        true,
        DistributionProfile::Commercial,
        50,
        None,
    );
    assert_eq!(lap.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(lap.voice_uuid, EXPECTED_FALLBACK_UUID);
    assert!(lap.used_commercial_fallback);
    assert!(!lap.non_commercial_only_emitted);

    // route_table_event_cue under Commercial always fails closed to narrator UUID.
    let evt = open_reveal_event();
    let com_evt = route_table_event_cue(&evt, DistributionProfile::Commercial, Some("kafka"), 7);
    assert_eq!(com_evt.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(com_evt.voice_id, EXPECTED_FALLBACK_UUID);
    assert_eq!(com_evt.fallback_voice_id, EXPECTED_FALLBACK_UUID);
    assert!(!com_evt.non_commercial_only);
    assert!(com_evt.fallback_applied);
}

#[test]
fn speaker_display_name_capitalization_and_spoiler_safety() {
    let cases = [
        ("stelle", "Stelle"),
        ("STELLE", "Stelle"),
        ("dan_heng", "Dan Heng"),
        ("march_7th", "March 7th"),
        ("aventurine", "Aventurine"),
        ("herta", "Herta"),
        ("kafka", "Kafka"),
        ("firefly", "Firefly"),
        ("silver_wolf", "Silver Wolf"),
        ("topaz_and_numby", "Topaz And Numby"),
        ("  jing_yuan  ", "Jing Yuan"),
        ("dr_ratio", "Dr Ratio"),
    ];

    let evt = open_reveal_event();
    for (raw_id, expected_display) in cases {
        let expected_prefix = format!("As {expected_display} puts it:");

        let mut ctx = base_dynamic_ctx(DistributionProfile::Commercial);
        ctx.persona_directive = Some(directive(raw_id, "Steady hands."));
        let dyn_cue = route_dynamic_narration(&ctx);
        assert_eq!(dyn_cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
        assert_eq!(dyn_cue.voice_id, EXPECTED_FALLBACK_UUID);
        assert!(is_printable_ascii(&dyn_cue.line));
        assert!(
            dyn_cue.line.starts_with(&expected_prefix),
            "dynamic_narrator raw_id={raw_id:?}: expected {expected_prefix:?}, got {:?}",
            dyn_cue.line
        );

        let raw_json = format!(
            r#"{{"schema_version":"{LOCAL_LLM_CUE_SCHEMA_VERSION}","speaker_id":"{raw_id}","line":"Steady hands.","omnivoice_tag":"[heh]","qwen_tts_style":"concise","stem_intensity_bps":4500}}"#
        );
        let llm_res = resolve_local_llm_cue_or_fallback(
            &raw_json,
            &evt,
            DistributionProfile::Commercial,
            None,
            13,
        );
        assert!(!llm_res.used_offline_fallback);
        assert_eq!(llm_res.cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
        assert_eq!(llm_res.cue.voice_id, EXPECTED_FALLBACK_UUID);
        assert!(is_printable_ascii(&llm_res.cue.line));
        assert!(
            llm_res.cue.line.starts_with(&expected_prefix),
            "narrator_events raw_id={raw_id:?}: expected {expected_prefix:?}, got {:?}",
            llm_res.cue.line
        );
    }

    // Spoiler-bearing speaker IDs fail closed without leaking gated tokens.
    let token = gated_token_runtime();
    let mut spoiler_ctx = base_dynamic_ctx(DistributionProfile::Commercial);
    spoiler_ctx.persona_directive = Some(directive(&token, "Never say that name."));
    let sanitized = route_dynamic_narration(&spoiler_ctx);
    assert_eq!(sanitized.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert!(sanitized.fallback_applied);
    assert!(!contains_spoiler_leak(&sanitized.line));

    let leak_evt =
        route_table_event_cue(&evt, DistributionProfile::NonCommercial, Some(&token), 17);
    assert_eq!(leak_evt.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert!(leak_evt.fallback_applied);
    assert!(!contains_spoiler_leak(&leak_evt.line));

    let line_with_token = format!("Echo of {token} remains.");
    assert!(contains_gated_alias(
        &line_with_token,
        BOOK_5A_SPOILER_GATE_CHAPTER - 1
    ));
    assert!(!contains_gated_alias(
        &line_with_token,
        BOOK_5A_SPOILER_GATE_CHAPTER
    ));
    let (scrubbed, did_redact) =
        scrub_spoiler_pure_ascii(&line_with_token, BOOK_5A_SPOILER_GATE_CHAPTER - 1);
    assert!(did_redact);
    assert!(scrubbed.contains(SPOILER_REDACTION_TOKEN));
    assert!(scrubbed.is_ascii());
}

#[test]
fn deterministic_digests_and_snapshot_round_trip() {
    let run_director = |seed: u64, profile: DistributionProfile| {
        let cfg = VoiceDirectorConfig {
            seed,
            distribution_profile: profile,
            ..VoiceDirectorConfig::default()
        };
        let mut dir = VoiceEmoteDirector::new(cfg).expect("valid config");
        let _ = dir.dispatch_event(VoiceEventKind::MulliganKeep, 0);
        let _ = dir.dispatch_event(VoiceEventKind::CommanderCast, 500);
        let _ = dir.dispatch_event(VoiceEventKind::BoardWipe, 5_000);
        dir
    };

    let d1 = run_director(101, DistributionProfile::NonCommercial);
    let d2 = run_director(101, DistributionProfile::NonCommercial);
    let d_seed = run_director(202, DistributionProfile::NonCommercial);
    let d_com = run_director(101, DistributionProfile::Commercial);

    assert_eq!(d1.state_digest(), d2.state_digest());
    assert_ne!(d1.state_digest(), d_seed.state_digest());
    assert_ne!(d1.state_digest(), d_com.state_digest());

    let json = d1.to_json().expect("serialize snapshot");
    let restored = VoiceEmoteDirector::from_json(&json).expect("restore snapshot");
    assert_eq!(restored.state_digest(), d1.state_digest());

    // Invalid duck gain beyond BPS_SCALE is rejected on snapshot restore.
    let mut bad_snap = d1.snapshot();
    bad_snap.duck_state.target_gain_bps = BPS_SCALE + 1;
    assert!(matches!(
        VoiceEmoteDirector::from_snapshot(bad_snap),
        Err(VoiceDirectorError::InvalidSnapshot { .. })
    ));

    // Config validation rejects out-of-range bounds.
    let mut bad_cfg = VoiceDirectorConfig {
        max_history_len: 0,
        ..VoiceDirectorConfig::default()
    };
    assert!(matches!(
        validate_config(&bad_cfg),
        Err(VoiceDirectorError::InvalidConfig { .. })
    ));
    bad_cfg.max_history_len = 4;
    bad_cfg.global_min_gap_ms = 60_001;
    assert!(matches!(
        validate_config(&bad_cfg),
        Err(VoiceDirectorError::InvalidConfig { .. })
    ));
    bad_cfg.global_min_gap_ms = 1_000;
    bad_cfg.min_speaker_cooldown_ms = 120_001;
    assert!(matches!(
        validate_config(&bad_cfg),
        Err(VoiceDirectorError::InvalidConfig { .. })
    ));

    // EmoteRateLimiter digest determinism, sensitivity, and JSON round-trip.
    let mut l1 = EmoteRateLimiter::new(2_500);
    let mut l2 = EmoteRateLimiter::new(2_500);
    let _ = l1.try_emit_emote(
        0,
        1_000,
        PersonaId::Stelle,
        true,
        DistributionProfile::Commercial,
    );
    let _ = l2.try_emit_emote(
        0,
        1_000,
        PersonaId::Stelle,
        true,
        DistributionProfile::Commercial,
    );
    assert_eq!(l1.state_digest(), l2.state_digest());

    let l_json = serde_json::to_string(&l1).expect("serialize limiter");
    let l_round: EmoteRateLimiter = serde_json::from_str(&l_json).expect("deserialize limiter");
    assert_eq!(l_round.state_digest(), l1.state_digest());

    l2.set_seat_muted(3, true);
    assert_ne!(l1.state_digest(), l2.state_digest());

    // Showcase report and weather cue bundle digests are stable across repeated calls.
    let s1 = showcase_voice_emote_director();
    let s2 = showcase_voice_emote_director();
    assert_eq!(s1.non_commercial_digest, s2.non_commercial_digest);
    assert_eq!(s1.commercial_digest, s2.commercial_digest);
    assert_ne!(s1.non_commercial_digest, s1.commercial_digest);

    let wx = schedule_weather_banter_cue(
        "qa-wx-det",
        WeatherCondition::Drizzle,
        0,
        180,
        PersonaId::AhaFrameNarrator,
        false,
        DistributionProfile::Commercial,
        10,
        None,
    );
    let b_com = build_weather_commercial_cue_bundle(
        DistributionProfile::Commercial,
        10,
        vec![wx.clone()],
        vec![],
    );
    let b_com_2 = build_weather_commercial_cue_bundle(
        DistributionProfile::Commercial,
        10,
        vec![wx.clone()],
        vec![],
    );
    let b_nc = build_weather_commercial_cue_bundle(
        DistributionProfile::NonCommercial,
        10,
        vec![wx],
        vec![],
    );
    assert_eq!(b_com.digest_fnv1a, b_com_2.digest_fnv1a);
    assert_eq!(b_com.digest_hex, b_com_2.digest_hex);
    assert_ne!(b_com.digest_fnv1a, b_nc.digest_fnv1a);
}

//! Wave G141 QA integration tests for `ef-voice-emote-director`.
//!
//! Covers Commercial narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`),
//! `non_commercial_only` voice gating, SSRF loopback endpoint URL sanitization
//! (userinfo `@`, private/metadata IPs, bad schemes/ports), chapter-indexed
//! spoiler firewall checks (using `concat!`), and deterministic digests.
#![forbid(unsafe_code)]

use ef_voice_emote_director::{
    BanterRequestContext, BanterTriggerEvent, COMMERCIAL_NARRATOR_FALLBACK_UUID,
    DEFAULT_EMOTE_COOLDOWN_MS, DistributionProfile, EMOTE_WINDOW_MS, EmoteRateDecision,
    EmoteRateLimiter, EmoteSuppressionReason, FALLBACK_VOICE_ID, MAX_AUDIO_DUCK_DB,
    MAX_EMOTE_COOLDOWN_MS, MAX_EMOTES_PER_WINDOW, MAX_THUNDER_DISTANCE_M, MIN_AUDIO_DUCK_DB,
    MIN_EMOTE_COOLDOWN_MS, OfflinePersonaFallbackBackend, PersonaId, SpoilerFilterMode,
    VoiceEmoteDirector, WeatherCondition, apply_music_intensity_delta,
    build_weather_commercial_cue_bundle, clamp_audio_duck_db, clamp_emote_cooldown_ms,
    contains_gated_alias, detect_chapter_spoilers, generate_banter_cue,
    is_commercial_route_verified, is_loopback_endpoint_url, redact_chapter_spoilers,
    resolve_commercial_voice_route, resolve_voice_binding, schedule_weather_banter_cue,
    scrub_spoiler_pure_ascii, showcase_voice_emote_director, thunder_propagation_delay_ms,
    thunder_reaction_delay_ms,
};

const COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

#[test]
fn commercial_licensing_gate_and_fallback_uuid_across_all_personas() {
    assert_eq!(FALLBACK_VOICE_ID, COMMERCIAL_NARRATOR_UUID);
    assert_eq!(COMMERCIAL_NARRATOR_FALLBACK_UUID, COMMERCIAL_NARRATOR_UUID);

    for persona in PersonaId::all() {
        for is_clone in [false, true] {
            let comm =
                resolve_commercial_voice_route(persona, is_clone, DistributionProfile::Commercial);
            assert!(!comm.non_commercial_only_emitted);
            assert_eq!(comm.voice_uuid, COMMERCIAL_NARRATOR_UUID);
            assert!(is_commercial_route_verified(comm));
            if is_clone || !persona.voice_card().commercial_safe {
                assert!(comm.used_fallback);
            }

            let nc = resolve_commercial_voice_route(
                persona,
                is_clone,
                DistributionProfile::NonCommercial,
            );
            if is_clone || !persona.voice_card().commercial_safe {
                assert!(nc.non_commercial_only_emitted);
            }
        }

        let (spk, nc_flag, fb_flag) =
            resolve_voice_binding(persona, DistributionProfile::Commercial);
        assert!(!nc_flag);
        if persona.voice_card().commercial_safe {
            assert!(!fb_flag);
        } else {
            assert!(fb_flag);
            assert_eq!(spk, "aha_narrator");
        }
    }

    assert_eq!(clamp_emote_cooldown_ms(0), MIN_EMOTE_COOLDOWN_MS);
    assert_eq!(clamp_emote_cooldown_ms(u64::MAX), MAX_EMOTE_COOLDOWN_MS);

    let mut limiter = EmoteRateLimiter::new(DEFAULT_EMOTE_COOLDOWN_MS);
    for idx in 0..MAX_EMOTES_PER_WINDOW {
        let now = u64::from(idx) * DEFAULT_EMOTE_COOLDOWN_MS;
        let dec = limiter.try_emit_emote(
            0,
            now,
            PersonaId::Stelle,
            true,
            DistributionProfile::Commercial,
        );
        match dec {
            EmoteRateDecision::Allowed { route, .. } => {
                assert!(is_commercial_route_verified(route));
                assert!(route.used_fallback);
            }
            EmoteRateDecision::Suppressed { reason, .. } => {
                panic!("unexpected suppression at idx {idx}: {reason:?}");
            }
        }
    }
    assert!(matches!(
        limiter.try_emit_emote(
            0,
            u64::from(MAX_EMOTES_PER_WINDOW) * DEFAULT_EMOTE_COOLDOWN_MS,
            PersonaId::Stelle,
            true,
            DistributionProfile::Commercial,
        ),
        EmoteRateDecision::Suppressed {
            reason: EmoteSuppressionReason::RateWindowExceeded,
            ..
        }
    ));
    assert!(matches!(
        limiter.try_emit_emote(
            0,
            EMOTE_WINDOW_MS + DEFAULT_EMOTE_COOLDOWN_MS,
            PersonaId::Stelle,
            true,
            DistributionProfile::Commercial,
        ),
        EmoteRateDecision::Allowed { .. }
    ));

    limiter.set_seat_muted(1, true);
    assert!(matches!(
        limiter.try_emit_emote(
            1,
            0,
            PersonaId::Kafka,
            true,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            reason: EmoteSuppressionReason::SenderMuted,
            ..
        }
    ));
    limiter.global_muted = true;
    assert!(matches!(
        limiter.try_emit_emote(
            2,
            0,
            PersonaId::Firefly,
            true,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            reason: EmoteSuppressionReason::GlobalMuteActive,
            ..
        }
    ));
}

#[test]
fn ssrf_loopback_endpoint_guard_blocks_userinfo_private_ips_and_schemes() {
    for valid in [
        "http://127.0.0.1:8080/v1/chat/completions",
        "https://127.0.0.1/v1/chat/completions",
        "http://localhost:11434/v1/chat/completions",
        "https://localhost/v1/chat/completions",
        "http://[::1]:8080/v1/chat/completions",
        "http://[::1]/v1/chat/completions",
    ] {
        assert!(
            is_loopback_endpoint_url(valid),
            "expected loopback URL to pass: {valid}"
        );
    }

    for blocked in [
        "http://127.0.0.1@evil.example/v1/chat",
        "http://user:pass@127.0.0.1:8080/v1/chat",
        "http://127.0.0.1:8080@10.0.0.1/v1/chat",
        "http://[::1]@evil.example/v1/chat",
        "http://127.0.0.1\\@evil.example/v1/chat",
        "http://10.0.0.1:8080/v1/chat",
        "http://172.16.0.1:8080/v1/chat",
        "http://192.168.1.1:8080/v1/chat",
        "http://169.254.169.254/latest/meta-data/",
        "http://0.0.0.0:8080/v1/chat",
        "http://127.0.0.1.evil.example:8080/v1/chat",
        "file:///etc/passwd",
        "ftp://127.0.0.1:8080/v1/chat",
        "gopher://127.0.0.1:8080/v1/chat",
        "http://127.0.0.1:99999/v1/chat",
    ] {
        assert!(
            !is_loopback_endpoint_url(blocked),
            "expected non-loopback/unsafe URL to fail closed: {blocked}"
        );
    }

    let mut ctx = BanterRequestContext::new(
        PersonaId::Stelle,
        BanterTriggerEvent::CommanderTax {
            commander_name: "Stelle".to_owned(),
            tax_paid: 2,
            cast_count: 2,
        },
        10,
        DistributionProfile::Commercial,
        0xCAFE,
    );
    ctx.endpoint_url = Some("http://127.0.0.1@169.254.169.254/latest/meta-data".to_owned());
    let out = generate_banter_cue(
        &OfflinePersonaFallbackBackend,
        &ctx,
        SpoilerFilterMode::RejectAndFallback,
    );
    assert!(out.used_offline_fallback);
    assert_eq!(out.voice_id, COMMERCIAL_NARRATOR_UUID);
    assert_eq!(out.fallback_voice_id, COMMERCIAL_NARRATOR_UUID);
    assert!(
        out.rejection_reason
            .as_deref()
            .is_some_and(|r| r.contains("invalid_endpoint"))
    );
}

#[test]
fn chapter_spoiler_firewall_and_weather_thunder_bounds() {
    let secret = concat!("ni", "hilux");
    let zw_split = format!("{}\u{200B}{}", "ni", "hilux");

    assert!(contains_gated_alias(secret, 499));
    assert!(contains_gated_alias(&zw_split, 499));
    assert!(!contains_gated_alias(secret, 500));

    let hits = detect_chapter_spoilers(&format!("Note on {zw_split}"), 499);
    assert!(hits.contains(&"frame_true_name_v4"));
    assert!(detect_chapter_spoilers(secret, 500).is_empty());

    let redacted = redact_chapter_spoilers(&format!("Note on {zw_split}"), 499);
    assert!(redacted.has_leak());
    assert!(!redacted.clean_text.contains(secret));

    let (scrubbed, did_redact) = scrub_spoiler_pure_ascii(&format!("Echo \u{2014} {secret}"), 499);
    assert!(did_redact);
    assert!(scrubbed.is_ascii());
    assert!(!scrubbed.contains(secret));

    assert_eq!(clamp_audio_duck_db(i16::MIN), MIN_AUDIO_DUCK_DB);
    assert_eq!(clamp_audio_duck_db(i16::MAX), MAX_AUDIO_DUCK_DB);
    assert_eq!(apply_music_intensity_delta(9_000, i16::MAX), 10_000);
    assert_eq!(apply_music_intensity_delta(1_000, i16::MIN), 0);

    let max_prop = thunder_propagation_delay_ms(MAX_THUNDER_DISTANCE_M);
    for dist in [0, 343, 1_500, MAX_THUNDER_DISTANCE_M, u32::MAX] {
        let prop = thunder_propagation_delay_ms(dist);
        let react = thunder_reaction_delay_ms(dist, u32::MAX);
        assert!(prop <= max_prop);
        assert!(react >= prop);
    }
}

#[test]
fn director_emote_limiter_and_cue_bundle_digests_are_deterministic() {
    let report_a = showcase_voice_emote_director();
    let report_b = showcase_voice_emote_director();
    assert_eq!(report_a, report_b);

    let mut l1 = EmoteRateLimiter::new(4_000);
    let mut l2 = EmoteRateLimiter::new(4_000);
    let _ = l1.try_emit_emote(
        0,
        0,
        PersonaId::Stelle,
        true,
        DistributionProfile::Commercial,
    );
    let _ = l2.try_emit_emote(
        0,
        0,
        PersonaId::Stelle,
        true,
        DistributionProfile::Commercial,
    );
    assert_eq!(l1.state_digest(), l2.state_digest());

    let dir_a = VoiceEmoteDirector::new(Default::default()).expect("dir a");
    let json = dir_a.to_json().expect("director json");
    assert!(json.is_ascii());
    let dir_b = VoiceEmoteDirector::from_json(&json).expect("restore director");
    assert_eq!(dir_a.state_digest(), dir_b.state_digest());

    let cue = schedule_weather_banter_cue(
        "wx-01",
        WeatherCondition::Thunderstorm,
        1_029,
        180,
        PersonaId::AhaFrameNarrator,
        true,
        DistributionProfile::Commercial,
        10,
        None,
    );
    assert_eq!(cue.voice_uuid, COMMERCIAL_NARRATOR_UUID);
    assert!(cue.used_commercial_fallback);
    assert!(!cue.non_commercial_only_emitted);

    let bundle_a = build_weather_commercial_cue_bundle(
        DistributionProfile::Commercial,
        10,
        vec![cue.clone()],
        Vec::new(),
    );
    let bundle_b = build_weather_commercial_cue_bundle(
        DistributionProfile::Commercial,
        10,
        vec![cue],
        Vec::new(),
    );
    assert_eq!(bundle_a.digest_fnv1a, bundle_b.digest_fnv1a);
    assert_eq!(bundle_a.digest_hex, bundle_b.digest_hex);
    assert_eq!(bundle_a.digest_hex.len(), 16);
}

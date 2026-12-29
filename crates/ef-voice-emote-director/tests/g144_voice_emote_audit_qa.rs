#![forbid(unsafe_code)]

use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, DistributionProfile, DynamicNarrationContext, FALLBACK_VOICE_ID,
    MAX_THUNDER_DISTANCE_M, PersonaDirectiveMirror, PersonaId, VoiceEventKind,
    contains_gated_alias, contains_spoiler_leak, detect_chapter_spoilers,
    is_commercial_route_verified, is_loopback_endpoint_url, is_printable_ascii,
    is_valid_omnivoice_tag, redact_chapter_spoilers, resolve_commercial_voice_route,
    resolve_voice_binding, route_dynamic_narration, scrub_spoiler_pure_ascii,
    thunder_propagation_delay_ms, thunder_reaction_delay_ms,
};

const CLEARED_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

#[test]
fn omnivoice_pause_decimal_rejects_fractional_u32_overflow() {
    assert!(is_valid_omnivoice_tag("[pause:0.25s]"));
    assert!(is_valid_omnivoice_tag("[pause:10.0s]"));
    assert!(is_valid_omnivoice_tag("[pause:10.000000000000s]"));
    assert!(is_valid_omnivoice_tag("[pause:0.0000000000001s]"));
    assert!(is_valid_omnivoice_tag("[pause:0.9999999999999s]"));
    assert!(!is_valid_omnivoice_tag("[pause:0.0s]"));
    assert!(!is_valid_omnivoice_tag("[pause:0.000000000000s]"));
    assert!(!is_valid_omnivoice_tag("[pause:10.9999999999999s]"));
    assert!(!is_valid_omnivoice_tag("[pause:10.000000000001s]"));
    assert!(!is_valid_omnivoice_tag("[pause:11s]"));
}

#[test]
fn commercial_profile_always_enforces_cleared_narrator_uuid() {
    assert_eq!(FALLBACK_VOICE_ID, CLEARED_UUID);
    for persona in PersonaId::all() {
        for cloned in [false, true] {
            let route =
                resolve_commercial_voice_route(persona, cloned, DistributionProfile::Commercial);
            assert!(is_commercial_route_verified(route));
            assert_eq!(route.voice_uuid, CLEARED_UUID);
            assert!(!route.non_commercial_only_emitted);
            if cloned || !persona.voice_card().commercial_safe {
                assert!(route.used_fallback);
                assert_eq!(route.speaker_id, AHA_NARRATOR_SPEAKER_ID);
            }
        }
        let (speaker, non_comm, _fallback) =
            resolve_voice_binding(persona, DistributionProfile::Commercial);
        assert!(!non_comm);
        if !persona.voice_card().commercial_safe {
            assert_eq!(speaker, AHA_NARRATOR_SPEAKER_ID);
        }
    }

    let ctx = DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: None,
        token_count: 1,
        commander_tax: 0,
        pvpve_betrayal: false,
        distribution_profile: DistributionProfile::Commercial,
        persona_directive: Some(PersonaDirectiveMirror {
            speaker_id: "stelle".to_owned(),
            banter_line: "Not even a scratch.".to_owned(),
            emotion_tag: "deadpan".to_owned(),
            omnivoice_cue: "[deadpan]".to_owned(),
            qwen_tts_style: "dry_deadpan".to_owned(),
            stem_intensity_hint: 5_000,
            used_fallback: false,
        }),
        seed: 7,
    };
    let cue = route_dynamic_narration(&ctx);
    assert_eq!(cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(cue.voice_id, CLEARED_UUID);
    assert_eq!(cue.fallback_voice_id, CLEARED_UUID);
    assert!(!cue.non_commercial_only);
    assert!(cue.fallback_applied);
}

#[test]
fn spoiler_firewall_and_ascii_sanitization_block_obfuscated_leaks() {
    let obfuscated = concat!(
        "n\u{180E}i",
        "\u{2060}h\u{00AD}i\u{061C}l\u{200B}u\u{FEFF}x"
    );
    assert!(contains_spoiler_leak(obfuscated));
    assert!(contains_gated_alias(obfuscated, 100));
    assert!(!contains_gated_alias(obfuscated, 500));
    assert!(!detect_chapter_spoilers(obfuscated, 100).is_empty());

    let (scrubbed, redacted) = scrub_spoiler_pure_ascii(obfuscated, 100);
    assert!(redacted);
    assert!(is_printable_ascii(&scrubbed));
    assert!(!contains_gated_alias(&scrubbed, 100));

    let scan = redact_chapter_spoilers(obfuscated, 100);
    assert!(scan.has_leak());
    assert!(!contains_spoiler_leak(&scan.clean_text));

    let dirty_ctx = DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: None,
        token_count: 1,
        commander_tax: 0,
        pvpve_betrayal: false,
        distribution_profile: DistributionProfile::Commercial,
        persona_directive: Some(PersonaDirectiveMirror {
            speaker_id: "stelle".to_owned(),
            banter_line: obfuscated.to_owned(),
            emotion_tag: "deadpan".to_owned(),
            omnivoice_cue: "[deadpan]".to_owned(),
            qwen_tts_style: "dry".to_owned(),
            stem_intensity_hint: 3_000,
            used_fallback: false,
        }),
        seed: 9,
    };
    let sanitized = route_dynamic_narration(&dirty_ctx);
    assert!(sanitized.fallback_applied);
    assert!(is_printable_ascii(&sanitized.line));
    assert!(!contains_spoiler_leak(&sanitized.line));
}

#[test]
fn loopback_guard_and_thunder_propagation_bounds_hold() {
    assert!(is_loopback_endpoint_url(
        "http://127.0.0.1:8080/v1/chat/completions"
    ));
    assert!(is_loopback_endpoint_url(
        "http://[::1]:8080/v1/chat/completions"
    ));
    assert!(is_loopback_endpoint_url("http://localhost:8080"));
    assert!(!is_loopback_endpoint_url(
        "http://127.0.0.1:8080@evil.example/"
    ));
    assert!(!is_loopback_endpoint_url(
        "http://127.0.0.1:8080\\@evil.example/"
    ));
    assert!(!is_loopback_endpoint_url("https://example.com/v1"));
    assert!(!is_loopback_endpoint_url("ftp://127.0.0.1:8080"));

    let max_prop = thunder_propagation_delay_ms(MAX_THUNDER_DISTANCE_M);
    assert_eq!(thunder_propagation_delay_ms(u32::MAX), max_prop);
    assert!(thunder_reaction_delay_ms(u32::MAX, u32::MAX) >= max_prop);
}

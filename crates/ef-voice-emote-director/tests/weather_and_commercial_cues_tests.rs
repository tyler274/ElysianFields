//! Integration tests for weather-reactive banter cues, speed-of-sound thunder sync,
//! Lapidary Intaglio reveal fanfares, commercial voice fallback, and Book 5A Spoiler Firewall.

use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, BOOK_5A_SPOILER_GATE_CHAPTER, COMMERCIAL_NARRATOR_FALLBACK_UUID,
    CuePriority, DistributionProfile, GemIntaglioTier, MAX_THUNDER_DISTANCE_M, PersonaId,
    SPOILER_REDACTION_TOKEN, WeatherCondition, build_weather_commercial_cue_bundle,
    contains_gated_alias, resolve_commercial_voice_route, schedule_lapidary_fanfare_cue,
    schedule_weather_banter_cue, scrub_spoiler_pure_ascii, thunder_propagation_delay_ms,
    thunder_reaction_delay_ms,
};

#[test]
fn thunder_delay_matches_speed_of_sound_and_reaction_lags_after_arrival() {
    assert_eq!(thunder_propagation_delay_ms(0), 0);
    assert_eq!(thunder_propagation_delay_ms(343), 1_000);
    assert_eq!(thunder_propagation_delay_ms(3_430), 10_000);
    assert_eq!(
        thunder_propagation_delay_ms(50_000),
        thunder_propagation_delay_ms(MAX_THUNDER_DISTANCE_M)
    );

    let prop = thunder_propagation_delay_ms(1_715);
    let react = thunder_reaction_delay_ms(1_715, 250);
    assert_eq!(prop, 5_000);
    assert_eq!(react, 5_250);
    assert!(react >= prop);

    let cue = schedule_weather_banter_cue(
        "wx-thunder-01",
        WeatherCondition::Thunderstorm,
        1_715,
        250,
        PersonaId::Stelle,
        true,
        DistributionProfile::Commercial,
        120,
        None,
    );
    assert_eq!(cue.propagation_delay_ms, 5_000);
    assert_eq!(cue.scheduled_delay_ms, 5_250);
    assert_eq!(cue.priority, CuePriority::Dramatic);
    assert_eq!(cue.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(cue.voice_uuid, COMMERCIAL_NARRATOR_FALLBACK_UUID);
    assert!(cue.used_commercial_fallback);
    assert!(!cue.non_commercial_only_emitted);
}

#[test]
fn commercial_profile_never_emits_non_commercial_cloned_voices() {
    for persona in PersonaId::all() {
        let route_clone =
            resolve_commercial_voice_route(persona, true, DistributionProfile::Commercial);
        assert!(!route_clone.non_commercial_only_emitted);
        assert!(route_clone.used_fallback);
        assert_eq!(route_clone.speaker_id, AHA_NARRATOR_SPEAKER_ID);
        assert_eq!(route_clone.voice_uuid, COMMERCIAL_NARRATOR_FALLBACK_UUID);

        let route_non_comm =
            resolve_commercial_voice_route(persona, true, DistributionProfile::NonCommercial);
        assert!(route_non_comm.non_commercial_only_emitted);
        assert!(!route_non_comm.used_fallback);
    }
}

#[test]
fn spoiler_firewall_scrubs_gated_alias_before_book_5a_and_keeps_ascii() {
    let leaked = concat!("Aeon ", "Nihi", "lux watches -- ", "\u{2014} hush!");
    assert!(contains_gated_alias(leaked, 1));
    assert!(contains_gated_alias(
        leaked,
        BOOK_5A_SPOILER_GATE_CHAPTER - 1
    ));
    assert!(!contains_gated_alias(leaked, BOOK_5A_SPOILER_GATE_CHAPTER));

    let (scrubbed, redacted) = scrub_spoiler_pure_ascii(leaked, 250);
    assert!(redacted);
    assert!(scrubbed.is_ascii());
    assert!(scrubbed.contains(SPOILER_REDACTION_TOKEN));
    assert!(!contains_gated_alias(&scrubbed, 1));

    let (allowed, redacted_late) = scrub_spoiler_pure_ascii(leaked, BOOK_5A_SPOILER_GATE_CHAPTER);
    assert!(!redacted_late);
    assert!(allowed.is_ascii());
}

#[test]
fn spoiler_firewall_catches_cyrillic_fullwidth_and_zero_width_obfuscations() {
    use ef_voice_emote_director::{detect_chapter_spoilers, redact_chapter_spoilers};

    let cases = [
        // Cyrillic small letter byelorussian-ukrainian i (U+0456)
        concat!("n\u{0456}hi", "lux"),
        // Fullwidth latin small letter n (U+FF4E)
        concat!("\u{FF4E}ihi", "lux"),
        // Zero-width spaces interleaved (U+200B)
        concat!(
            "n\u{200B}i\u{200B}h\u{200B}i",
            "\u{200B}l\u{200B}u\u{200B}x"
        ),
        // Combining acute accent (U+0301) + punctuation
        concat!("n.i\u{0301}-h.i.", "l.u.x"),
    ];

    for payload in cases {
        assert!(contains_gated_alias(payload, 1));
        assert!(!contains_gated_alias(payload, BOOK_5A_SPOILER_GATE_CHAPTER));

        let (scrubbed, did_redact) = scrub_spoiler_pure_ascii(payload, 1);
        assert!(did_redact);
        assert!(scrubbed.is_ascii());
        assert_eq!(scrubbed, SPOILER_REDACTION_TOKEN);

        let hits = detect_chapter_spoilers(payload, 1);
        assert!(hits.contains(&"frame_true_name_v4"));
        let scan = redact_chapter_spoilers(payload, 1);
        assert!(scan.has_leak());
        assert_eq!(scan.clean_text, "[REDACTED]");
    }
}

#[test]
fn lapidary_fanfares_and_bundle_digest_are_deterministic() {
    let wx = schedule_weather_banter_cue(
        "wx-clear",
        WeatherCondition::Clear,
        0,
        180,
        PersonaId::AhaFrameNarrator,
        false,
        DistributionProfile::Commercial,
        10,
        None,
    );
    let rev = schedule_lapidary_fanfare_cue(
        "lap-rev-01",
        GemIntaglioTier::ReverseCharacterIntaglio,
        PersonaId::Kafka,
        true,
        DistributionProfile::Commercial,
        10,
        Some(concat!("Carved for ", "ni", "hilux!")),
    );
    assert_eq!(rev.priority, CuePriority::Dramatic);
    assert_eq!(rev.fanfare_delay_ms, 220);
    assert!(rev.spoiler_redacted);
    assert!(rev.callout.contains(SPOILER_REDACTION_TOKEN));
    assert!(rev.used_commercial_fallback);
    assert!(!rev.non_commercial_only_emitted);

    let essex = schedule_lapidary_fanfare_cue(
        "lap-essex-01",
        GemIntaglioTier::EssexCrystalMasterwork,
        PersonaId::AhaFrameNarrator,
        false,
        DistributionProfile::Commercial,
        10,
        None,
    );
    assert_eq!(essex.priority, CuePriority::Critical);
    assert_eq!(essex.fanfare_delay_ms, 360);

    let b1 = build_weather_commercial_cue_bundle(
        DistributionProfile::Commercial,
        10,
        vec![wx.clone()],
        vec![rev.clone(), essex.clone()],
    );
    let b2 = build_weather_commercial_cue_bundle(
        DistributionProfile::Commercial,
        10,
        vec![wx],
        vec![rev, essex],
    );
    assert_eq!(b1.digest_fnv1a, b2.digest_fnv1a);
    assert_eq!(b1.digest_hex, b2.digest_hex);
    assert_eq!(b1.digest_hex.len(), 16);
}

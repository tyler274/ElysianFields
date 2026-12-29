#![forbid(unsafe_code)]

use ef_voice_emote_director::{
    COMMERCIAL_NARRATOR_FALLBACK_UUID, DistributionProfile, EMOTE_WINDOW_MS, EmoteRateDecision,
    EmoteRateLimiter, EmoteSuppressionReason, MAX_EMOTE_COOLDOWN_MS, MAX_EMOTES_PER_WINDOW,
    MIN_EMOTE_COOLDOWN_MS, PersonaId, clamp_emote_cooldown_ms, is_commercial_route_verified,
    is_printable_ascii, scrub_spoiler_pure_ascii, showcase_voice_emote_director,
    showcase_voice_emote_director_json, thunder_propagation_delay_ms,
};

#[test]
fn g143_emote_cooldown_mute_window_and_commercial_fallback() {
    assert_eq!(clamp_emote_cooldown_ms(0), MIN_EMOTE_COOLDOWN_MS);
    assert_eq!(clamp_emote_cooldown_ms(u64::MAX), MAX_EMOTE_COOLDOWN_MS);

    let mut limiter = EmoteRateLimiter::new(2_000);
    // Seat out of bounds fails closed.
    assert!(matches!(
        limiter.try_emit_emote(
            4,
            0,
            PersonaId::AhaFrameNarrator,
            true,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            reason: EmoteSuppressionReason::SeatOutOfBounds,
            ..
        }
    ));

    // Commercial route always maps cloned voices to canonical fallback UUID.
    let d1 = limiter.try_emit_emote(
        0,
        0,
        PersonaId::AhaFrameNarrator,
        true,
        DistributionProfile::Commercial,
    );
    match d1 {
        EmoteRateDecision::Allowed { route, .. } => {
            assert!(is_commercial_route_verified(route));
            assert_eq!(route.voice_uuid, COMMERCIAL_NARRATOR_FALLBACK_UUID);
        }
        EmoteRateDecision::Suppressed { .. } => panic!("first emit should be allowed"),
    }

    // Immediate retry within cooldown is suppressed.
    assert!(matches!(
        limiter.try_emit_emote(
            0,
            500,
            PersonaId::AhaFrameNarrator,
            true,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            reason: EmoteSuppressionReason::OnCooldown,
            ..
        }
    ));

    // Fill remaining sliding window budget, then verify RateWindowExceeded.
    let mut t = 2_000u64;
    for _ in 1..MAX_EMOTES_PER_WINDOW {
        assert!(matches!(
            limiter.try_emit_emote(
                0,
                t,
                PersonaId::AhaFrameNarrator,
                true,
                DistributionProfile::Commercial
            ),
            EmoteRateDecision::Allowed { .. }
        ));
        t += 2_000;
    }
    assert!(matches!(
        limiter.try_emit_emote(
            0,
            t,
            PersonaId::AhaFrameNarrator,
            true,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            reason: EmoteSuppressionReason::RateWindowExceeded,
            ..
        }
    ));

    // Sliding window rollover re-enables emission.
    assert!(matches!(
        limiter.try_emit_emote(
            0,
            EMOTE_WINDOW_MS + 1_000,
            PersonaId::AhaFrameNarrator,
            true,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Allowed { .. }
    ));

    // Seat mute and global mute override cooldown/window checks.
    limiter.set_seat_muted(1, true);
    assert!(limiter.is_seat_muted(1));
    assert!(matches!(
        limiter.try_emit_emote(
            1,
            EMOTE_WINDOW_MS + 5_000,
            PersonaId::AhaFrameNarrator,
            false,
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
            EMOTE_WINDOW_MS + 5_000,
            PersonaId::AhaFrameNarrator,
            false,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            reason: EmoteSuppressionReason::GlobalMuteActive,
            ..
        }
    ));
}

#[test]
fn g143_spoiler_scrub_thunder_delay_and_showcase_determinism() {
    let gated = concat!("Nihi", "lux");
    let (scrubbed, hit) = scrub_spoiler_pure_ascii(&format!("Whisper from {gated}"), 1);
    assert!(hit);
    assert!(is_printable_ascii(&scrubbed));
    assert!(!scrubbed.to_ascii_lowercase().contains(gated));

    assert_eq!(thunder_propagation_delay_ms(0), 0);
    assert!(thunder_propagation_delay_ms(u32::MAX) > 0);

    let s1 = showcase_voice_emote_director();
    let s2 = showcase_voice_emote_director();
    assert_eq!(s1, s2);
    let json = showcase_voice_emote_director_json();
    assert!(json.is_ascii());
    assert!(!json.is_empty());
}

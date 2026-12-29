use ef_voice_emote_director::{
    COMMERCIAL_NARRATOR_FALLBACK_UUID, DEFAULT_EMOTE_COOLDOWN_MS, DistributionProfile,
    EMOTE_WINDOW_MS, EmoteRateDecision, EmoteRateLimiter, EmoteSuppressionReason,
    MAX_EMOTE_COOLDOWN_MS, MIN_EMOTE_COOLDOWN_MS, PersonaId, clamp_emote_cooldown_ms,
    is_commercial_route_verified,
};

#[test]
fn cooldown_clamping_and_rate_window_prevent_spam() {
    assert_eq!(clamp_emote_cooldown_ms(0), MIN_EMOTE_COOLDOWN_MS);
    assert_eq!(clamp_emote_cooldown_ms(u64::MAX), MAX_EMOTE_COOLDOWN_MS);

    let mut limiter = EmoteRateLimiter::new(DEFAULT_EMOTE_COOLDOWN_MS);
    let r1 = limiter.try_emit_emote(
        0,
        1_000,
        PersonaId::AhaFrameNarrator,
        false,
        DistributionProfile::Commercial,
    );
    assert!(matches!(
        r1,
        EmoteRateDecision::Allowed {
            window_count: 1,
            next_allowed_ms: 5_000,
            ..
        }
    ));

    // Inside cooldown -> suppressed.
    let too_soon = limiter.try_emit_emote(
        0,
        3_500,
        PersonaId::AhaFrameNarrator,
        false,
        DistributionProfile::Commercial,
    );
    assert_eq!(
        too_soon,
        EmoteRateDecision::Suppressed {
            seat: 0,
            reason: EmoteSuppressionReason::OnCooldown,
        }
    );

    // Emit 2nd and 3rd inside the 15s window.
    assert!(matches!(
        limiter.try_emit_emote(
            0,
            5_000,
            PersonaId::AhaFrameNarrator,
            false,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Allowed {
            window_count: 2,
            ..
        }
    ));
    assert!(matches!(
        limiter.try_emit_emote(
            0,
            9_000,
            PersonaId::AhaFrameNarrator,
            false,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Allowed {
            window_count: 3,
            ..
        }
    ));

    // 4th inside same window -> RateWindowExceeded even after cooldown elapsed.
    assert_eq!(
        limiter.try_emit_emote(
            0,
            13_000,
            PersonaId::AhaFrameNarrator,
            false,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            seat: 0,
            reason: EmoteSuppressionReason::RateWindowExceeded,
        }
    );

    // Once window rolls forward -> allowed again.
    assert!(matches!(
        limiter.try_emit_emote(
            0,
            1_000 + EMOTE_WINDOW_MS,
            PersonaId::AhaFrameNarrator,
            false,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Allowed {
            window_count: 1,
            ..
        }
    ));
}

#[test]
fn mute_overrides_and_seat_bounds_fail_closed() {
    let mut limiter = EmoteRateLimiter::default();
    limiter.set_seat_muted(1, true);
    assert!(limiter.is_seat_muted(1));
    assert_eq!(
        limiter.try_emit_emote(
            1,
            10_000,
            PersonaId::AhaFrameNarrator,
            false,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            seat: 1,
            reason: EmoteSuppressionReason::SenderMuted,
        }
    );

    limiter.global_muted = true;
    assert_eq!(
        limiter.try_emit_emote(
            0,
            10_000,
            PersonaId::AhaFrameNarrator,
            false,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            seat: 0,
            reason: EmoteSuppressionReason::GlobalMuteActive,
        }
    );

    assert_eq!(
        limiter.try_emit_emote(
            9,
            10_000,
            PersonaId::AhaFrameNarrator,
            false,
            DistributionProfile::Commercial
        ),
        EmoteRateDecision::Suppressed {
            seat: 9,
            reason: EmoteSuppressionReason::SeatOutOfBounds,
        }
    );
}

#[test]
fn commercial_profile_always_preserves_canonical_narrator_fallback() {
    let mut limiter = EmoteRateLimiter::default();
    let d1 = limiter.try_emit_emote(
        2,
        1_000,
        PersonaId::AhaFrameNarrator,
        true,
        DistributionProfile::Commercial,
    );
    match d1 {
        EmoteRateDecision::Allowed { route, .. } => {
            assert!(route.used_fallback);
            assert!(is_commercial_route_verified(route));
            assert_eq!(route.voice_uuid, COMMERCIAL_NARRATOR_FALLBACK_UUID);
        }
        other => panic!("expected allowed commercial fallback route, got {other:?}"),
    }
    assert_ne!(limiter.state_digest(), 0);
}

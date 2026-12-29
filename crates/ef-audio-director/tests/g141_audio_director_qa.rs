#![forbid(unsafe_code)]
//! Wave G141.54 QA suite for `ef-audio-director`.
//!
//! Covers:
//! - 7-stem adaptive soundscape gain bounds and monotonic crossfade convergence
//! - Thunder delay bounds (`300..=380 m/s`, ceiling clamp, `u64::MAX` timestamp saturation)
//! - Non-finite `db_to_linear` clamping (`NaN`, `+Inf`, `-Inf`, overflow)
//! - Commercial narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`) & spoiler gate
//! - Deterministic `step_audio_director_showcase` output

use ef_audio_director::{
    AUDIO_SPOILER_REDACTED_LABEL, AudioBus, CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile,
    MAX_GAIN_BPS, MAX_SOUND_SPEED_M_S, MAX_THUNDER_DISTANCE_M, MIN_SOUND_SPEED_M_S, MixerState,
    SOUNDSCAPE_STEM_COUNT, SoundscapeGameState, SpatialOutputMode, ThunderCueError,
    VoiceSourceKind, all_stem_gains_in_bounds, audio_cue_contains_spoiler,
    checked_thunder_delay_ms, db_to_linear, enforce_commercial_voice_uuid, hot_swap_spatial_mode,
    is_canonical_narrator_fallback, is_valid_uuid_8_4_4_4_12, resolve_soundscape_narrator_uuid,
    schedule_thunder_cue, scrub_audio_cue_label, step_audio_director_showcase, step_stem_gains_bps,
    target_stem_gains_bps, thunder_delay_ms_with_speed,
};

fn gated_token() -> String {
    concat!("nih", "ilux").to_owned()
}

#[test]
fn adaptive_stems_ducking_and_non_finite_db_math_stay_bounded() {
    for state in SoundscapeGameState::ALL {
        let tgt = target_stem_gains_bps(state);
        assert!(all_stem_gains_in_bounds(tgt));
    }

    let mut cur = [u16::MAX; SOUNDSCAPE_STEM_COUNT];
    let target = target_stem_gains_bps(SoundscapeGameState::CombatClimax);
    for _ in 0..20 {
        cur = step_stem_gains_bps(cur, target, 1_000);
        assert!(all_stem_gains_in_bounds(cur));
    }
    assert_eq!(cur, target);
    assert!(!all_stem_gains_in_bounds(
        [MAX_GAIN_BPS + 1; SOUNDSCAPE_STEM_COUNT]
    ));

    // Non-finite and overflowing dB inputs clamp cleanly to 0.0.
    assert_eq!(db_to_linear(f32::NAN), 0.0);
    assert_eq!(db_to_linear(f32::INFINITY), 0.0);
    assert_eq!(db_to_linear(f32::NEG_INFINITY), 0.0);
    assert_eq!(db_to_linear(10_000.0), 0.0);
    assert!((db_to_linear(0.0) - 1.0).abs() < 1e-6);

    // Voice/mythic cue ducking reduces music gain and fully recovers.
    let mut mixer = MixerState::new();
    mixer.trigger_cue(AudioBus::Voice, "vo.test", 400);
    mixer.step_ms(100);
    assert!(mixer.effective_music_gain_db() < 0.0);
    mixer.step_ms(2_000);
    assert_eq!(mixer.effective_music_gain_db(), 0.0);

    // Thunder scheduler bounds and u64::MAX timestamp saturation.
    assert_eq!(
        thunder_delay_ms_with_speed(100, MIN_SOUND_SPEED_M_S - 1),
        Err(ThunderCueError::SpeedOutOfBounds {
            speed_m_s: MIN_SOUND_SPEED_M_S - 1
        })
    );
    assert_eq!(
        thunder_delay_ms_with_speed(100, MAX_SOUND_SPEED_M_S + 1),
        Err(ThunderCueError::SpeedOutOfBounds {
            speed_m_s: MAX_SOUND_SPEED_M_S + 1
        })
    );
    assert_eq!(
        thunder_delay_ms_with_speed(MAX_THUNDER_DISTANCE_M + 1, 343),
        Err(ThunderCueError::DistanceExceedsCeiling {
            distance_m: MAX_THUNDER_DISTANCE_M + 1
        })
    );
    let cue = schedule_thunder_cue(u64::MAX, 343, 343).expect("valid cue");
    assert_eq!(cue.delay_ms, 1_000);
    assert_eq!(cue.trigger_time_ms, u64::MAX);
    assert!(checked_thunder_delay_ms(MAX_THUNDER_DISTANCE_M + 1).clamped_to_ceiling);

    // Zero-restart spatial hot-swap parity.
    let swap = hot_swap_spatial_mode(
        SpatialOutputMode::HeadphonesBinauralHrtf,
        SpatialOutputMode::StereoSpeakers,
    );
    assert_eq!(swap.restarts_required, 0);
    assert!(swap.parity_ok);
}

#[test]
fn commercial_narrator_fallback_spoiler_gate_and_showcase_hold() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(is_canonical_narrator_fallback(
        CANONICAL_NARRATOR_FALLBACK_ID
    ));
    assert!(is_valid_uuid_8_4_4_4_12(CANONICAL_NARRATOR_FALLBACK_ID));
    assert!(!is_valid_uuid_8_4_4_4_12("not-a-uuid"));

    // Commercial mode replaces restricted, cloned, empty, and malformed UUIDs.
    for (uuid, kind, restricted) in [
        (
            "11111111-2222-3333-4444-555555555555",
            VoiceSourceKind::WikiClonedVoice,
            true,
        ),
        ("bad", VoiceSourceKind::OmniVoiceDesignPrompt, false),
        ("", VoiceSourceKind::OmniVoiceDesignPrompt, false),
        (
            "11111111-2222-3333-4444-555555555555",
            VoiceSourceKind::OmniVoiceDesignPrompt,
            true,
        ),
    ] {
        let res =
            enforce_commercial_voice_uuid(uuid, kind, restricted, DistributionProfile::Commercial);
        assert!(res.replaced_with_fallback);
        assert!(res.commercial_cleared);
        assert_eq!(res.active_voice_uuid, CANONICAL_NARRATOR_FALLBACK_ID);
    }

    let direct = resolve_soundscape_narrator_uuid(
        "11111111-2222-3333-4444-555555555555",
        VoiceSourceKind::OmniVoiceDesignPrompt,
        false,
        DistributionProfile::Commercial,
    );
    assert!(!direct.replaced_with_fallback);
    assert!(direct.commercial_cleared);

    // Book 1-4B spoiler gate scrubs gated v4.x tokens cleanly.
    let forbidden = gated_token();
    assert!(audio_cue_contains_spoiler(&forbidden, 0));
    assert!(!audio_cue_contains_spoiler(&forbidden, 5));
    assert_eq!(
        scrub_audio_cue_label(&format!("vo.{forbidden}.intro"), 2),
        (AUDIO_SPOILER_REDACTED_LABEL.to_owned(), true)
    );

    let rep_a = step_audio_director_showcase();
    let rep_b = step_audio_director_showcase();
    assert_eq!(rep_a, rep_b);
    assert!(rep_a.ducked_music_gain_db < 0.0);
    assert_eq!(rep_a.recovered_music_gain_db, 0.0);
}

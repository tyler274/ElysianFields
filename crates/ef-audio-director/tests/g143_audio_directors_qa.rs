//! G143.24 QA suite for `ef-audio-director`:
//! - Speed-of-sound thunder delay clamping (`343 m/s` + `300..=380 m/s` bounds)
//! - Commercial narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e` fallback preservation
//! - 7-stem adaptive crossfade matrix & weather stem gain/ducking monotonicity
//! - Deterministic `step_audio_director_showcase()` timeline and Book 1-4B spoiler scrubbing

#![forbid(unsafe_code)]

use ef_audio_director::{
    AUDIO_SPOILER_BOOK_5A_INDEX, AUDIO_SPOILER_REDACTED_LABEL, CANONICAL_NARRATOR_FALLBACK_ID,
    DistributionProfile, MAX_DUCK_DEPTH_BPS, MAX_GAIN_BPS, MAX_SOUND_SPEED_M_S,
    MAX_THUNDER_DISTANCE_M, MIN_SOUND_SPEED_M_S, SOUNDSCAPE_STEM_COUNT, SPEED_OF_SOUND_M_PER_S,
    SoundscapeGameState, SpatialOutputMode, ThunderCueError, ThunderDuckEnvelope, VoiceSourceKind,
    WeatherStemMixBps, all_stem_gains_in_bounds, checked_thunder_delay_ms, clamp_gain_bps,
    compute_thunder_duck_bps, crossfade_weather_mix, enforce_commercial_voice_uuid,
    hot_swap_spatial_mode, is_canonical_narrator_fallback, is_valid_uuid_8_4_4_4_12,
    resolve_soundscape_narrator_uuid, schedule_thunder_cue, scrub_audio_cue_label,
    step_audio_director_showcase, step_stem_gains_bps, target_stem_gains_bps, thunder_delay_ms,
    thunder_delay_ms_with_speed,
};

fn restricted_term() -> String {
    concat!("ni", "hi", "lux").to_owned()
}

#[test]
fn thunder_delay_clamps_distance_and_rejects_invalid_speed_of_sound() {
    assert_eq!(SPEED_OF_SOUND_M_PER_S, 343);
    assert_eq!(thunder_delay_ms(0), 0);
    assert_eq!(thunder_delay_ms(343), 1_000);
    assert_eq!(thunder_delay_ms(686), 2_000);
    assert_eq!(
        thunder_delay_ms(u32::MAX),
        thunder_delay_ms(MAX_THUNDER_DISTANCE_M)
    );

    let clamped = checked_thunder_delay_ms(MAX_THUNDER_DISTANCE_M + 500);
    assert!(clamped.clamped_to_ceiling);
    assert_eq!(clamped.delay_ms, thunder_delay_ms(MAX_THUNDER_DISTANCE_M));

    assert_eq!(
        thunder_delay_ms_with_speed(343, MIN_SOUND_SPEED_M_S - 1),
        Err(ThunderCueError::SpeedOutOfBounds {
            speed_m_s: MIN_SOUND_SPEED_M_S - 1,
        })
    );
    assert_eq!(
        thunder_delay_ms_with_speed(343, MAX_SOUND_SPEED_M_S + 1),
        Err(ThunderCueError::SpeedOutOfBounds {
            speed_m_s: MAX_SOUND_SPEED_M_S + 1,
        })
    );
    assert_eq!(
        thunder_delay_ms_with_speed(MAX_THUNDER_DISTANCE_M + 1, 343),
        Err(ThunderCueError::DistanceExceedsCeiling {
            distance_m: MAX_THUNDER_DISTANCE_M + 1,
        })
    );

    let cue = schedule_thunder_cue(u64::MAX - 10, 343, 343).expect("valid thunder cue");
    assert_eq!(cue.delay_ms, 1_000);
    assert_eq!(cue.trigger_time_ms, u64::MAX);
}

#[test]
fn commercial_narrator_uuid_gate_and_spoiler_scrubbing_hold() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(is_canonical_narrator_fallback(
        CANONICAL_NARRATOR_FALLBACK_ID
    ));
    assert!(is_valid_uuid_8_4_4_4_12(CANONICAL_NARRATOR_FALLBACK_ID));

    for bad_uuid in ["", "not-a-uuid", "00613a3b-6460-4b4c-81df-13b06418310g"] {
        let res = enforce_commercial_voice_uuid(
            bad_uuid,
            VoiceSourceKind::OmniVoiceDesignPrompt,
            false,
            DistributionProfile::Commercial,
        );
        assert!(res.replaced_with_fallback);
        assert!(res.commercial_cleared);
        assert_eq!(res.active_voice_uuid, CANONICAL_NARRATOR_FALLBACK_ID);
    }

    let wiki_clone = resolve_soundscape_narrator_uuid(
        "11111111-2222-3333-4444-555555555555",
        VoiceSourceKind::WikiClonedVoice,
        false,
        DistributionProfile::Commercial,
    );
    assert!(wiki_clone.replaced_with_fallback);
    assert_eq!(wiki_clone.active_voice_uuid, CANONICAL_NARRATOR_FALLBACK_ID);

    let non_comm = resolve_soundscape_narrator_uuid(
        "11111111-2222-3333-4444-555555555555",
        VoiceSourceKind::WikiClonedVoice,
        true,
        DistributionProfile::NonCommercial,
    );
    assert!(!non_comm.replaced_with_fallback);
    assert!(!non_comm.commercial_cleared);

    // Book 1-4B scrubs gated token; Book 5A+ allows it.
    let (early, early_hit) = scrub_audio_cue_label(&restricted_term(), 4);
    assert!(early_hit);
    assert_eq!(early, AUDIO_SPOILER_REDACTED_LABEL);
    let (late, late_hit) = scrub_audio_cue_label(&restricted_term(), AUDIO_SPOILER_BOOK_5A_INDEX);
    assert!(!late_hit);
    assert_eq!(late, restricted_term());
}

#[test]
fn stem_crossfade_ducking_hotswap_and_showcase_are_bounded_and_deterministic() {
    assert_eq!(clamp_gain_bps(u16::MAX), MAX_GAIN_BPS);
    for state in SoundscapeGameState::ALL {
        let target = target_stem_gains_bps(state);
        assert!(all_stem_gains_in_bounds(target));
    }

    let cur = [u16::MAX; SOUNDSCAPE_STEM_COUNT];
    let target = target_stem_gains_bps(SoundscapeGameState::CombatClimax);
    let stepped = step_stem_gains_bps(cur, target, 1_500);
    assert!(all_stem_gains_in_bounds(stepped));

    let mix_next = crossfade_weather_mix(
        WeatherStemMixBps {
            rain_bps: 15_000,
            wind_bps: 2_000,
            fog_bps: 0,
            thunder_bps: 5_000,
        },
        WeatherStemMixBps {
            rain_bps: 4_000,
            wind_bps: 8_000,
            fog_bps: 3_000,
            thunder_bps: 1_000,
        },
        2_000,
    );
    assert!(mix_next.all_in_bounds());
    assert_eq!(mix_next.rain_bps, 8_000);
    assert_eq!(mix_next.wind_bps, 4_000);
    assert_eq!(mix_next.fog_bps, 2_000);
    assert_eq!(mix_next.thunder_bps, 3_000);

    let env = ThunderDuckEnvelope {
        depth_bps: u16::MAX,
        ..ThunderDuckEnvelope::default()
    };
    assert_eq!(compute_thunder_duck_bps(500, 343, env), 0);
    assert!(compute_thunder_duck_bps(1_150, 343, env) <= MAX_DUCK_DEPTH_BPS);

    let swap = hot_swap_spatial_mode(
        SpatialOutputMode::HeadphonesBinauralHrtf,
        SpatialOutputMode::StereoSpeakers,
    );
    assert_eq!(swap.restarts_required, 0);
    assert!(swap.parity_ok);

    let report_a = step_audio_director_showcase();
    let report_b = step_audio_director_showcase();
    assert_eq!(report_a, report_b);
    assert!(!report_a.commercial_blocked_report.passed);
    assert!(report_a.commercial_resolved_report.passed);
    assert!(report_a.non_commercial_report.passed);
    assert!(report_a.ducked_music_gain_db <= -5.9);
    assert_eq!(report_a.recovered_music_gain_db, 0.0);
}

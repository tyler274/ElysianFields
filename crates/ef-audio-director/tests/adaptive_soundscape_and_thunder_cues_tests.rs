use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, MAX_GAIN_BPS, MAX_SOUND_SPEED_M_S,
    MAX_THUNDER_DISTANCE_M, MIN_SOUND_SPEED_M_S, SoundscapeGameState, ThunderCueError,
    VoiceSourceKind, all_stem_gains_in_bounds, is_canonical_narrator_fallback,
    resolve_soundscape_narrator_uuid, schedule_thunder_cue, step_stem_gains_bps,
    target_stem_gains_bps, thunder_delay_ms_with_speed,
};

#[test]
fn seven_stem_crossfade_matrix_converges_smoothly_and_stays_in_bounds() {
    for state in SoundscapeGameState::ALL {
        let tgt = target_stem_gains_bps(state);
        assert!(all_stem_gains_in_bounds(tgt));
    }

    let mut cur = target_stem_gains_bps(SoundscapeGameState::TabletopCalm);
    let tgt = target_stem_gains_bps(SoundscapeGameState::CombatClimax);
    for _ in 0..20 {
        let next = step_stem_gains_bps(cur, tgt, 500);
        assert!(all_stem_gains_in_bounds(next));
        for idx in 0..cur.len() {
            let delta = next[idx].abs_diff(cur[idx]);
            assert!(delta <= 500);
            assert!(next[idx] <= MAX_GAIN_BPS);
        }
        cur = next;
    }
    assert_eq!(cur, tgt);
}

#[test]
fn thunder_delay_scheduler_validates_bounds_and_computes_exact_integer_ms() {
    assert_eq!(
        thunder_delay_ms_with_speed(0, 343),
        Ok(0),
        "zero distance has zero delay"
    );
    assert_eq!(thunder_delay_ms_with_speed(1_000, 343), Ok(2_915));
    assert_eq!(thunder_delay_ms_with_speed(343, 343), Ok(1_000));
    assert_eq!(
        thunder_delay_ms_with_speed(1_000, 0),
        Err(ThunderCueError::SpeedOutOfBounds { speed_m_s: 0 })
    );
    assert_eq!(
        thunder_delay_ms_with_speed(1_000, MIN_SOUND_SPEED_M_S - 1),
        Err(ThunderCueError::SpeedOutOfBounds {
            speed_m_s: MIN_SOUND_SPEED_M_S - 1
        })
    );
    assert_eq!(
        thunder_delay_ms_with_speed(1_000, MAX_SOUND_SPEED_M_S + 1),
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

    let ev = schedule_thunder_cue(12_000, 686, 343).expect("valid schedule");
    assert_eq!(ev.delay_ms, 2_000);
    assert_eq!(ev.trigger_time_ms, 14_000);

    let sat = schedule_thunder_cue(u64::MAX - 500, 686, 343).expect("saturating schedule");
    assert_eq!(sat.trigger_time_ms, u64::MAX);
}

#[test]
fn commercial_narrator_fallback_guard_fails_closed() {
    let blocked_clone = resolve_soundscape_narrator_uuid(
        "11111111-2222-3333-4444-555555555555",
        VoiceSourceKind::WikiClonedVoice,
        true,
        DistributionProfile::Commercial,
    );
    assert!(blocked_clone.replaced_with_fallback);
    assert!(is_canonical_narrator_fallback(
        &blocked_clone.active_voice_uuid
    ));

    let blocked_bad_uuid = resolve_soundscape_narrator_uuid(
        "not-a-uuid",
        VoiceSourceKind::OmniVoiceDesignPrompt,
        false,
        DistributionProfile::Commercial,
    );
    assert!(blocked_bad_uuid.replaced_with_fallback);
    assert_eq!(
        blocked_bad_uuid.active_voice_uuid,
        CANONICAL_NARRATOR_FALLBACK_ID
    );

    let ok_commercial = resolve_soundscape_narrator_uuid(
        "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
        VoiceSourceKind::OmniVoiceDesignPrompt,
        false,
        DistributionProfile::Commercial,
    );
    assert!(!ok_commercial.replaced_with_fallback);
    assert!(ok_commercial.commercial_cleared);
}

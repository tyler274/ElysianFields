//! E2E audit tests for `ef-audio-director`: `343 m/s` thunder propagation delay,
//! bounds checks, and strict `Commercial` narrator fallback UUID enforcement.

#![forbid(unsafe_code)]

use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, MAX_SOUND_SPEED_M_S,
    MAX_THUNDER_DISTANCE_M, MIN_SOUND_SPEED_M_S, ThunderCueError, VoiceSourceKind,
    checked_thunder_delay_ms, enforce_commercial_voice_uuid, is_valid_uuid_8_4_4_4_12,
    thunder_delay_ms_with_speed,
};

#[test]
fn thunder_delay_343_mps_and_speed_distance_bounds_hold() {
    assert_eq!(checked_thunder_delay_ms(0).delay_ms, 0);
    assert_eq!(checked_thunder_delay_ms(343).delay_ms, 1_000);
    assert_eq!(checked_thunder_delay_ms(1_715).delay_ms, 5_000);

    let clamped = checked_thunder_delay_ms(MAX_THUNDER_DISTANCE_M.saturating_add(5_000));
    assert!(clamped.clamped_to_ceiling);
    assert_eq!(
        clamped.delay_ms,
        checked_thunder_delay_ms(MAX_THUNDER_DISTANCE_M).delay_ms
    );

    assert_eq!(thunder_delay_ms_with_speed(686, 343), Ok(2_000));
    assert_eq!(
        thunder_delay_ms_with_speed(100, 0),
        Err(ThunderCueError::SpeedOutOfBounds { speed_m_s: 0 })
    );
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
}

#[test]
fn commercial_narrator_fallback_uuid_enforced_fail_closed() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert!(is_valid_uuid_8_4_4_4_12(CANONICAL_NARRATOR_FALLBACK_ID));
    assert!(!is_valid_uuid_8_4_4_4_12("not-a-uuid"));

    // Cloned wiki voice MUST fall back to canonical narrator UUID under Commercial profile.
    let cloned = enforce_commercial_voice_uuid(
        "11111111-2222-3333-4444-555555555555",
        VoiceSourceKind::WikiClonedVoice,
        true,
        DistributionProfile::Commercial,
    );
    assert_eq!(cloned.active_voice_uuid, CANONICAL_NARRATOR_FALLBACK_ID);
    assert!(cloned.replaced_with_fallback);
    assert!(cloned.commercial_cleared);

    // Malformed UUID under Commercial profile MUST also fall back.
    let bad_uuid = enforce_commercial_voice_uuid(
        "bad-id",
        VoiceSourceKind::OmniVoiceDesignPrompt,
        false,
        DistributionProfile::Commercial,
    );
    assert_eq!(bad_uuid.active_voice_uuid, CANONICAL_NARRATOR_FALLBACK_ID);
    assert!(bad_uuid.replaced_with_fallback);

    // NonCommercial preserves valid cloned voice UUID.
    let non_comm = enforce_commercial_voice_uuid(
        "11111111-2222-3333-4444-555555555555",
        VoiceSourceKind::WikiClonedVoice,
        true,
        DistributionProfile::NonCommercial,
    );
    assert_eq!(
        non_comm.active_voice_uuid,
        "11111111-2222-3333-4444-555555555555"
    );
    assert!(!non_comm.replaced_with_fallback);
}

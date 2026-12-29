//! G143.32 QA suite for `ef-card-summon-3d-fx`.
//!
//! Covers pure-integer summon timeline duration/progress clamping,
//! reduced-motion flash envelope safety ceilings, emitter reservation
//! conservation, and deterministic showcase reports.

#![forbid(unsafe_code)]

use ef_card_summon_3d_fx::{
    FxMode, MAX_FX_EMITTER_CAP, MAX_SUMMON_DURATION_MS, MIN_FX_EMITTER_CAP, MIN_SUMMON_DURATION_MS,
    REDUCED_MOTION_MAX_FLASH_HZ, REDUCED_MOTION_MAX_FLASH_PERMILLE, STANDARD_MAX_FLASH_HZ,
    STANDARD_MAX_FLASH_PERMILLE, SummonTimelineBoundsState, SummonTimelinePhase,
    advance_summon_timeline_pure, clamp_emitter_cap_pure, clamp_flash_envelope_pure,
    clamp_summon_duration_ms_pure, phase_for_progress_pure, release_emitters_bounded_pure,
    reserve_emitters_bounded_pure, select_clamped_mode_for_emitter_budget_pure,
    showcase_card_summon_3d_fx, timeline_progress_permille_pure,
};

#[test]
fn summon_timeline_duration_progress_and_flash_envelope_clamp_safely() {
    assert_eq!(clamp_summon_duration_ms_pure(0), MIN_SUMMON_DURATION_MS);
    assert_eq!(
        clamp_summon_duration_ms_pure(u32::MAX),
        MAX_SUMMON_DURATION_MS
    );

    assert_eq!(timeline_progress_permille_pure(0, 0), 0);
    assert_eq!(timeline_progress_permille_pure(0, 1_000), 0);
    assert_eq!(timeline_progress_permille_pure(500, 1_000), 500);
    assert_eq!(timeline_progress_permille_pure(u32::MAX, 1_000), 1_000);

    // Phase progression is monotonic from Intro -> Complete.
    let mut state = SummonTimelineBoundsState::new_clamped(1_000);
    assert_eq!(state.phase, SummonTimelinePhase::Intro);
    let mut prev_rank = state.phase.rank();
    for step in [250_u32, 250, 250, 250, 500] {
        state = advance_summon_timeline_pure(state, step);
        assert!(state.phase.rank() >= prev_rank);
        prev_rank = state.phase.rank();
    }
    assert!(state.is_complete());
    assert_eq!(state.phase, SummonTimelinePhase::Complete);
    assert_eq!(
        phase_for_progress_pure(1_000, 1_000),
        SummonTimelinePhase::Complete
    );

    // Flash envelope caps strictly under both standard and reduced-motion modes.
    let std_env = clamp_flash_envelope_pure(u16::MAX, u16::MAX, false);
    assert_eq!(std_env.intensity_permille, STANDARD_MAX_FLASH_PERMILLE);
    assert_eq!(std_env.pulse_rate_hz, STANDARD_MAX_FLASH_HZ);

    let red_env = clamp_flash_envelope_pure(u16::MAX, u16::MAX, true);
    assert_eq!(
        red_env.intensity_permille,
        REDUCED_MOTION_MAX_FLASH_PERMILLE
    );
    assert_eq!(red_env.pulse_rate_hz, REDUCED_MOTION_MAX_FLASH_HZ);
}

#[test]
fn emitter_budget_reservation_conserves_counts_and_showcase_is_deterministic() {
    assert_eq!(clamp_emitter_cap_pure(0), MIN_FX_EMITTER_CAP);
    assert_eq!(clamp_emitter_cap_pure(u16::MAX), MAX_FX_EMITTER_CAP);

    let out = reserve_emitters_bounded_pure(200, 256, 100);
    assert_eq!(out.active_after, 256);
    assert_eq!(out.granted, 56);
    assert_eq!(out.rejected, 44);
    assert_eq!(out.granted + out.rejected, 100);

    assert_eq!(release_emitters_bounded_pure(10, 50), 0);
    assert_eq!(release_emitters_bounded_pure(100, 40), 60);

    assert_ne!(
        select_clamped_mode_for_emitter_budget_pure(FxMode::FullCinematic, 256, 256),
        FxMode::FullCinematic
    );

    let show_a = showcase_card_summon_3d_fx();
    let show_b = showcase_card_summon_3d_fx();
    assert_eq!(show_a.final_digest_fnv1a64, show_b.final_digest_fnv1a64);
}

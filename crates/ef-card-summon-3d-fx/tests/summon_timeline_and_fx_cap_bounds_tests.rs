use ef_card_summon_3d_fx::{
    DEFAULT_FX_EMITTER_CAP, FxMode, MAX_FX_EMITTER_CAP, MAX_SUMMON_DURATION_MS, MIN_FX_EMITTER_CAP,
    MIN_SUMMON_DURATION_MS, REDUCED_MOTION_MAX_FLASH_HZ, REDUCED_MOTION_MAX_FLASH_PERMILLE,
    STANDARD_MAX_FLASH_HZ, STANDARD_MAX_FLASH_PERMILLE, SummonTimelineBoundsState,
    SummonTimelinePhase, advance_summon_timeline_pure, clamp_emitter_cap_pure,
    clamp_flash_envelope_pure, clamp_summon_duration_ms_pure, release_emitters_bounded_pure,
    reserve_emitters_bounded_pure, select_clamped_mode_for_emitter_budget_pure,
    timeline_progress_permille_pure,
};

#[test]
fn timeline_duration_clamp_and_monotonic_phase_progression() {
    assert_eq!(clamp_summon_duration_ms_pure(0), MIN_SUMMON_DURATION_MS);
    assert_eq!(
        clamp_summon_duration_ms_pure(50_000),
        MAX_SUMMON_DURATION_MS
    );

    let mut state = SummonTimelineBoundsState::new_clamped(1_000);
    assert_eq!(state.elapsed_ms, 0);
    assert_eq!(state.phase, SummonTimelinePhase::Intro);
    assert_eq!(timeline_progress_permille_pure(0, 1_000), 0);

    let mut prev_elapsed = state.elapsed_ms;
    let mut prev_rank = state.phase.rank();
    for step in [200_u32, 300, 300, 500, u32::MAX] {
        state = advance_summon_timeline_pure(state, step);
        assert!(state.elapsed_ms >= prev_elapsed);
        assert!(state.elapsed_ms <= state.duration_ms);
        assert!(state.phase.rank() >= prev_rank);
        prev_elapsed = state.elapsed_ms;
        prev_rank = state.phase.rank();
    }

    assert!(state.is_complete());
    assert_eq!(state.elapsed_ms, 1_000);
    assert_eq!(state.phase, SummonTimelinePhase::Complete);
    assert_eq!(timeline_progress_permille_pure(1_000, 1_000), 1_000);
}

#[test]
fn emitter_cap_clamping_conservation_and_mode_demotion() {
    assert_eq!(clamp_emitter_cap_pure(0), MIN_FX_EMITTER_CAP);
    assert_eq!(clamp_emitter_cap_pure(9_999), MAX_FX_EMITTER_CAP);

    let first = reserve_emitters_bounded_pure(200, DEFAULT_FX_EMITTER_CAP, 40);
    assert_eq!(first.cap, DEFAULT_FX_EMITTER_CAP);
    assert_eq!(first.active_after, 240);
    assert_eq!(first.granted, 40);
    assert_eq!(first.rejected, 0);
    assert_eq!(first.granted + first.rejected, 40);

    let overflow = reserve_emitters_bounded_pure(first.active_after, DEFAULT_FX_EMITTER_CAP, 50);
    assert_eq!(overflow.active_after, DEFAULT_FX_EMITTER_CAP);
    assert_eq!(overflow.granted, 16);
    assert_eq!(overflow.rejected, 34);
    assert_eq!(overflow.granted + overflow.rejected, 50);

    assert_eq!(release_emitters_bounded_pure(overflow.active_after, 500), 0);

    assert_eq!(
        select_clamped_mode_for_emitter_budget_pure(
            FxMode::FullCinematic,
            100,
            DEFAULT_FX_EMITTER_CAP
        ),
        FxMode::FullCinematic
    );
    assert_eq!(
        select_clamped_mode_for_emitter_budget_pure(
            FxMode::FullCinematic,
            200,
            DEFAULT_FX_EMITTER_CAP
        ),
        FxMode::StandardHologram
    );
    assert_eq!(
        select_clamped_mode_for_emitter_budget_pure(
            FxMode::FullCinematic,
            230,
            DEFAULT_FX_EMITTER_CAP
        ),
        FxMode::MicroFlash
    );
    assert_eq!(
        select_clamped_mode_for_emitter_budget_pure(
            FxMode::FullCinematic,
            255,
            DEFAULT_FX_EMITTER_CAP
        ),
        FxMode::BatchedBanner
    );
}

#[test]
fn reduced_motion_flash_ceiling_strictly_caps_intensity_and_hz() {
    let std_env = clamp_flash_envelope_pure(2_000, 60, false);
    assert_eq!(std_env.intensity_permille, STANDARD_MAX_FLASH_PERMILLE);
    assert_eq!(std_env.pulse_rate_hz, STANDARD_MAX_FLASH_HZ);

    let rm_env = clamp_flash_envelope_pure(2_000, 60, true);
    assert_eq!(rm_env.intensity_permille, REDUCED_MOTION_MAX_FLASH_PERMILLE);
    assert_eq!(rm_env.pulse_rate_hz, REDUCED_MOTION_MAX_FLASH_HZ);
    assert!(rm_env.intensity_permille <= std_env.intensity_permille);
    assert!(rm_env.pulse_rate_hz <= std_env.pulse_rate_hz);

    let gentle = clamp_flash_envelope_pure(120, 1, true);
    assert_eq!(gentle.intensity_permille, 120);
    assert_eq!(gentle.pulse_rate_hz, 1);
}

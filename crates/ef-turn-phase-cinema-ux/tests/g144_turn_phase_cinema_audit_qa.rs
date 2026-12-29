#![forbid(unsafe_code)]

use ef_turn_phase_cinema_ux::{
    ArenaStopStep, KineticTransitionStyle, MAX_EXTRA_TURN_QUEUE, MAX_STANDARD_TRANSITION_MS,
    MtgTurnStep12, PhaseRailStep, REDUCED_MOTION_TRANSITION_MS, SkipPhaseFlags,
    TransitionMotionPrefs, TurnPhaseCinemaState, advance_turn_step_pure,
    compute_kinetic_transition, effective_transition_duration_ms_pure, enqueue_extra_turn_pure,
    new_turn_fsm_state,
};

#[test]
fn reduced_motion_and_skip_flags_snap_all_transitions_to_0ms() {
    assert_eq!(REDUCED_MOTION_TRANSITION_MS, 0);
    assert_eq!(effective_transition_duration_ms_pure(0, true), 0);
    assert_eq!(effective_transition_duration_ms_pure(500, true), 0);
    assert_eq!(effective_transition_duration_ms_pure(u32::MAX, true), 0);
    assert_eq!(
        effective_transition_duration_ms_pure(u32::MAX, false),
        MAX_STANDARD_TRANSITION_MS
    );

    let prefs_list = [
        TransitionMotionPrefs {
            reduced_motion: true,
            skip_transitions_0ms: false,
        },
        TransitionMotionPrefs {
            reduced_motion: false,
            skip_transitions_0ms: true,
        },
        TransitionMotionPrefs {
            reduced_motion: true,
            skip_transitions_0ms: true,
        },
    ];
    for style in [
        KineticTransitionStyle::PersonaSlashDiagonal,
        KineticTransitionStyle::MetaphorParchmentWipe,
        KineticTransitionStyle::ZzzComicSnap,
    ] {
        for step in [
            ArenaStopStep::BeginCombat,
            ArenaStopStep::DeclareAttackers,
            ArenaStopStep::CombatDamage,
        ] {
            for prefs in prefs_list {
                let spec = compute_kinetic_transition(style, step, prefs);
                assert!(spec.instant_skip);
                assert_eq!(spec.duration_ms, 0);
                assert_eq!(spec.slash_angle_cdeg, 0);
                assert_eq!(spec.displacement_bps, 0);
                assert_eq!(spec.wipe_opacity_bps, 0);
                assert_eq!(spec.flash_peak_bps, 0);
            }
        }
    }
}

#[test]
fn turn_fsm_never_skips_cleanup_and_handles_extra_turn_cap() {
    let all_bits = SkipPhaseFlags { mask: u16::MAX };
    assert!(!all_bits.is_skipped(MtgTurnStep12::Cleanup));

    let state = new_turn_fsm_state(4, 0).expect("valid 4-seat pod");
    let (after_skip, spec) = advance_turn_step_pure(state, all_bits, 400, true);
    assert_eq!(after_skip.step, MtgTurnStep12::Cleanup);
    assert_eq!(spec.animation_duration_ms, 0);

    let mut queued = new_turn_fsm_state(4, 0).expect("valid 4-seat pod");
    for i in 0..MAX_EXTRA_TURN_QUEUE {
        queued = enqueue_extra_turn_pure(queued, (i % 4) as u8).expect("within cap");
    }
    assert!(enqueue_extra_turn_pure(queued, 1).is_err());

    let mut tampered = new_turn_fsm_state(2, 0).expect("valid 2-seat pod");
    tampered.step = MtgTurnStep12::Cleanup;
    tampered.extra_turn_len = MAX_EXTRA_TURN_QUEUE + 5;
    tampered.extra_turn_stack[MAX_EXTRA_TURN_QUEUE - 1] = 250;
    let (wrapped, wrap_spec) = advance_turn_step_pure(tampered, SkipPhaseFlags::NONE, 9_999, false);
    assert!(wrap_spec.wrapped_to_new_turn);
    assert!(wrap_spec.took_extra_turn);
    assert_eq!(wrapped.active_seat, 0);
    assert_eq!(wrapped.extra_turn_len, MAX_EXTRA_TURN_QUEUE - 1);
    assert_eq!(wrap_spec.animation_duration_ms, MAX_STANDARD_TRANSITION_MS);
}

#[test]
fn cinema_state_reduced_motion_and_tampered_seat_never_overflow() {
    let mut state = TurnPhaseCinemaState::new(1, 0, 0, PhaseRailStep::Main1, true);
    assert!(state.reduced_motion);
    let _report = state.advance_clock_ms(16);
    state.set_reduced_motion(true);
    let _report2 = state.advance_clock_ms(0);
    assert!(state.reduced_motion);

    let mut tampered_seat = new_turn_fsm_state(3, 0).expect("valid 3-seat pod");
    tampered_seat.step = MtgTurnStep12::Cleanup;
    tampered_seat.active_seat = u8::MAX;
    let (next, wrap_spec) = advance_turn_step_pure(tampered_seat, SkipPhaseFlags::NONE, 200, false);
    assert!(wrap_spec.wrapped_to_new_turn);
    assert!(next.active_seat < next.seat_count);
}

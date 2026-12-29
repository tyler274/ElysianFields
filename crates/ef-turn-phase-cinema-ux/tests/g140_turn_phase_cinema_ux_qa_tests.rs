#![forbid(unsafe_code)]
//! Integration QA tests for `ef-turn-phase-cinema-ux`.

use ef_turn_phase_cinema_ux::{
    ArenaStopStep, AutoPassMode, BannerKind, BannerQueue, BannerVisualState,
    KineticTransitionStyle, MAX_EXTRA_TURN_QUEUE, MAX_STANDARD_TRANSITION_MS, MTG_TURN_STEP_COUNT,
    MtgTurnStep12, PhaseRailState, PhaseRailStep, PhaseStopMask, REDUCED_MOTION_TRANSITION_MS,
    SkipPhaseFlags, StepEvaluationContext, StepResolution, StepStopCause, StopPinScope, StopReason,
    TransitionMotionPrefs, TurnPhaseCinemaShowcase, TurnTransitionClockError,
    advance_turn_step_pure, compute_kinetic_transition, effective_transition_duration_ms_pure,
    enqueue_extra_turn_pure, evaluate_step_stop, new_turn_fsm_state, plan_fast_forward_timeline,
    showcase_turn_phase_cinema_ux, showcase_turn_phase_cinema_ux_json, turn_transition_digest,
};

#[test]
fn mtg_turn_phase_order_skip_flags_and_extra_turn_lifo() {
    assert_eq!(MtgTurnStep12::ALL.len(), MTG_TURN_STEP_COUNT);
    for (idx, &step) in MtgTurnStep12::ALL.iter().enumerate() {
        assert_eq!(step.index(), idx);
        assert_eq!(MtgTurnStep12::from_index(idx), Some(step));
        assert_eq!(
            step.gives_priority_by_default(),
            !matches!(step, MtgTurnStep12::Untap | MtgTurnStep12::Cleanup)
        );
        let _ = step.to_phase_rail_step();
    }
    assert_eq!(MtgTurnStep12::from_index(MTG_TURN_STEP_COUNT), None);
    assert_eq!(
        MtgTurnStep12::ALL.iter().filter(|s| s.is_combat()).count(),
        5
    );

    // Invalid FSM configs fail closed.
    assert_eq!(
        new_turn_fsm_state(0, 0),
        Err(TurnTransitionClockError::InvalidSeatCount { seat_count: 0 })
    );
    assert_eq!(
        new_turn_fsm_state(9, 0),
        Err(TurnTransitionClockError::InvalidSeatCount { seat_count: 9 })
    );
    assert_eq!(
        new_turn_fsm_state(4, 4),
        Err(TurnTransitionClockError::InvalidSeat {
            seat: 4,
            seat_count: 4,
        })
    );

    // Full 12-step walk wraps to turn 2, next seat.
    let mut state = new_turn_fsm_state(4, 0).expect("valid fsm");
    for expected in MtgTurnStep12::ALL.iter().skip(1) {
        let (next, spec) = advance_turn_step_pure(state, SkipPhaseFlags::NONE, 250, false);
        assert_eq!(next.step, *expected);
        assert!(!spec.wrapped_to_new_turn);
        assert!(!spec.took_extra_turn);
        state = next;
    }
    let (wrapped, wrap_spec) = advance_turn_step_pure(state, SkipPhaseFlags::NONE, 250, false);
    assert_eq!(wrapped.step, MtgTurnStep12::Untap);
    assert_eq!(wrapped.turn_number, 2);
    assert_eq!(wrapped.active_seat, 1);
    assert!(wrap_spec.wrapped_to_new_turn);
    assert!(!wrap_spec.took_extra_turn);

    // Cleanup is never skipped even when all skip bits are set.
    let all_bits = SkipPhaseFlags { mask: u16::MAX };
    assert!(!all_bits.is_skipped(MtgTurnStep12::Cleanup));
    let skip_combat_draw = SkipPhaseFlags {
        mask: SkipPhaseFlags::SKIP_UPKEEP | SkipPhaseFlags::SKIP_DRAW | SkipPhaseFlags::SKIP_COMBAT,
    };
    let s0 = new_turn_fsm_state(4, 0).expect("valid fsm");
    let (s_main1, spec_m1) = advance_turn_step_pure(s0, skip_combat_draw, 200, false);
    assert_eq!(s_main1.step, MtgTurnStep12::Main1);
    assert_eq!(spec_m1.skipped_count, 2);
    let (s_main2, spec_m2) = advance_turn_step_pure(s_main1, skip_combat_draw, 200, false);
    assert_eq!(s_main2.step, MtgTurnStep12::Main2);
    assert_eq!(spec_m2.skipped_count, 5);

    // Extra turns obey LIFO ordering (CR 500.7) and enforce MAX_EXTRA_TURN_QUEUE.
    let mut et_state = new_turn_fsm_state(4, 0).expect("valid fsm");
    et_state.step = MtgTurnStep12::Cleanup;
    assert_eq!(
        enqueue_extra_turn_pure(et_state, 4),
        Err(TurnTransitionClockError::InvalidSeat {
            seat: 4,
            seat_count: 4,
        })
    );
    for i in 0..MAX_EXTRA_TURN_QUEUE {
        et_state = enqueue_extra_turn_pure(et_state, (i % 4) as u8).expect("push extra turn");
    }
    assert_eq!(
        enqueue_extra_turn_pure(et_state, 0),
        Err(TurnTransitionClockError::ExtraTurnQueueFull {
            cap: MAX_EXTRA_TURN_QUEUE,
        })
    );
    let (popped, pop_spec) = advance_turn_step_pure(et_state, SkipPhaseFlags::NONE, 150, false);
    assert!(pop_spec.took_extra_turn);
    assert_eq!(popped.active_seat, ((MAX_EXTRA_TURN_QUEUE - 1) % 4) as u8);
    assert_eq!(popped.extra_turn_len, MAX_EXTRA_TURN_QUEUE - 1);

    // Transition digest determinism and sensitivity.
    let d1 = turn_transition_digest(&popped, &pop_spec);
    let d2 = turn_transition_digest(&popped, &pop_spec);
    assert_eq!(d1, d2);
    assert_ne!(d1, turn_transition_digest(&s_main2, &spec_m2));
}

#[test]
fn auto_pass_skip_semantics_phase_stops_and_interrupts() {
    let mut rail = PhaseRailState::new(1, 0, 0, PhaseRailStep::Untap);

    // Default own-turn stops start at Main1.
    let own_stop = rail.next_meaningful_stop(0).expect("own default stop");
    assert_eq!(own_stop.step, PhaseRailStep::Main1);
    assert_eq!(own_stop.reason, StopReason::DefaultPhaseStop);

    // Default opponent-turn stops skip Main1 and land on DeclareBlockers.
    let opp_stop = rail.next_meaningful_stop(1).expect("opp default stop");
    assert_eq!(opp_stop.step, PhaseRailStep::DeclareBlockers);

    // PassUntilResponse (F2) skips default stops and hits pinned stop.
    rail.set_auto_pass(0, AutoPassMode::PassUntilResponse);
    rail.set_stop_pin(0, PhaseRailStep::EndStep, StopPinScope::OwnTurn, true);
    let pinned = rail.next_meaningful_stop(0).expect("pinned stop");
    assert_eq!(pinned.step, PhaseRailStep::EndStep);
    assert_eq!(pinned.reason, StopReason::PinnedStop);

    // Pending stack interrupts PassUntilResponse immediately, but PassTurn (F6) still returns None.
    rail.set_pending_stack_or_trigger(true);
    let intr = rail.next_meaningful_stop(0).expect("stack interrupt");
    assert_eq!(intr.reason, StopReason::PendingStackOrTrigger);
    assert_eq!(intr.steps_ahead, 0);
    rail.set_auto_pass(0, AutoPassMode::PassTurn);
    assert_eq!(rail.next_meaningful_stop(0), None);

    // Cleanup wrap clears PassTurn, force_cleanup_stop, and pending stack.
    rail.set_force_cleanup_stop(true);
    while rail.active_step != PhaseRailStep::Cleanup {
        let _ = rail.advance_step(1);
    }
    let wrapped = rail.advance_step(1);
    assert_eq!(wrapped, PhaseRailStep::Untap);
    assert_eq!(rail.turn_number, 2);
    assert_eq!(rail.active_seat, 1);
    assert_eq!(rail.auto_pass_mode(0), AutoPassMode::None);
    assert!(!rail.force_cleanup_stop);
    assert!(!rail.has_pending_stack_or_trigger);

    // evaluate_step_stop precedence: HoldFullControl > StackInterrupt > ManualStopPin > HasLegalActions > Skip.
    let step = ArenaStopStep::Draw;
    let bit = PhaseStopMask::from_steps(&[step]);
    let full = StepEvaluationContext {
        stop_mask: bit,
        legal_action_mask: bit,
        stack_interrupt_mask: bit,
        hold_full_control: true,
    };
    assert_eq!(
        evaluate_step_stop(step, full),
        StepResolution::HaltForPriority {
            cause: StepStopCause::HoldFullControl
        }
    );
    assert_eq!(
        evaluate_step_stop(
            step,
            StepEvaluationContext {
                hold_full_control: false,
                ..full
            }
        ),
        StepResolution::HaltForPriority {
            cause: StepStopCause::StackInterrupt
        }
    );
    assert_eq!(
        evaluate_step_stop(
            step,
            StepEvaluationContext {
                hold_full_control: false,
                stack_interrupt_mask: PhaseStopMask::EMPTY,
                ..full
            }
        ),
        StepResolution::HaltForPriority {
            cause: StepStopCause::ManualStopPin
        }
    );
    assert_eq!(
        evaluate_step_stop(
            step,
            StepEvaluationContext {
                hold_full_control: false,
                stack_interrupt_mask: PhaseStopMask::EMPTY,
                stop_mask: PhaseStopMask::EMPTY,
                ..full
            }
        ),
        StepResolution::HaltForPriority {
            cause: StepStopCause::HasLegalActions
        }
    );
    assert_eq!(
        evaluate_step_stop(step, StepEvaluationContext::default()),
        StepResolution::FastForwardSkip
    );

    // Fast-forward timeline determinism.
    let ctx = StepEvaluationContext {
        stop_mask: PhaseStopMask::from_steps(&[ArenaStopStep::DeclareAttackers]),
        ..StepEvaluationContext::default()
    };
    let tl_a = plan_fast_forward_timeline(
        ArenaStopStep::Upkeep,
        ctx,
        KineticTransitionStyle::PersonaSlashDiagonal,
        TransitionMotionPrefs::default(),
    );
    let tl_b = plan_fast_forward_timeline(
        ArenaStopStep::Upkeep,
        ctx,
        KineticTransitionStyle::PersonaSlashDiagonal,
        TransitionMotionPrefs::default(),
    );
    assert_eq!(tl_a, tl_b);
    assert_eq!(tl_a.halted_at, Some(ArenaStopStep::DeclareAttackers));
    assert_eq!(tl_a.digest_hex.len(), 16);
}

#[test]
fn animation_duration_clamping_reduced_motion_and_showcase_digest() {
    assert_eq!(
        effective_transition_duration_ms_pure(u32::MAX, false),
        MAX_STANDARD_TRANSITION_MS
    );
    assert_eq!(
        effective_transition_duration_ms_pure(u32::MAX, true),
        REDUCED_MOTION_TRANSITION_MS
    );
    assert_eq!(effective_transition_duration_ms_pure(0, false), 0);

    for style in [
        KineticTransitionStyle::PersonaSlashDiagonal,
        KineticTransitionStyle::MetaphorParchmentWipe,
        KineticTransitionStyle::ZzzComicSnap,
    ] {
        let normal_main = compute_kinetic_transition(
            style,
            ArenaStopStep::Main1,
            TransitionMotionPrefs::default(),
        );
        let normal_combat = compute_kinetic_transition(
            style,
            ArenaStopStep::DeclareAttackers,
            TransitionMotionPrefs::default(),
        );
        assert_eq!(normal_combat.duration_ms, normal_main.duration_ms + 30);
        assert!(!normal_main.instant_skip);

        for prefs in [
            TransitionMotionPrefs {
                reduced_motion: true,
                skip_transitions_0ms: false,
            },
            TransitionMotionPrefs {
                reduced_motion: false,
                skip_transitions_0ms: true,
            },
        ] {
            let instant = compute_kinetic_transition(style, ArenaStopStep::CombatDamage, prefs);
            assert_eq!(instant.duration_ms, 0);
            assert_eq!(instant.slash_angle_cdeg, 0);
            assert_eq!(instant.displacement_bps, 0);
            assert_eq!(instant.wipe_opacity_bps, 0);
            assert_eq!(instant.flash_peak_bps, 0);
            assert!(instant.instant_skip);
        }
    }

    // BannerQueue respects reduced_motion immediately and bounds history to MAX_BANNER_HISTORY.
    let mut bq = BannerQueue::new(true);
    for t in 1..=40 {
        let _ = bq.enqueue(BannerKind::YourTurn { turn_number: t });
    }
    assert!(bq.active_banner().is_none());
    assert_eq!(bq.pending_count(), 0);
    assert!(bq.history.len() <= 32);
    assert!(
        bq.history
            .iter()
            .all(|b| b.state == BannerVisualState::Skipped && b.instant_skipped)
    );

    // Showcase determinism and pure-ASCII JSON round-trip.
    let sc_a = showcase_turn_phase_cinema_ux();
    let sc_b = showcase_turn_phase_cinema_ux();
    assert_eq!(sc_a, sc_b);
    assert_eq!(sc_a.digest_hex.len(), 16);
    assert_eq!(sc_a.phase_step_count, 11);

    let json_a = showcase_turn_phase_cinema_ux_json();
    let json_b = showcase_turn_phase_cinema_ux_json();
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);
    let decoded: TurnPhaseCinemaShowcase = serde_json::from_str(&json_a).expect("roundtrip");
    assert_eq!(decoded, sc_a);
}

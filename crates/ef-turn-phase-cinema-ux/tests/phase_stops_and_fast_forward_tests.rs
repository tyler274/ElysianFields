//! Integration tests for Arena 10-step phase-rail stops, smart auto-pass fast-forward
//! timelines, and P5/Metaphor/ZZZ kinetic transition accessibility overrides.

use ef_turn_phase_cinema_ux::{
    ArenaPhaseStopSet, ArenaStopStep, KineticTransitionStyle, PhaseStopMask, StepEvaluationContext,
    StepStopCause, TransitionMotionPrefs, compute_kinetic_transition, plan_fast_forward_timeline,
};

#[test]
fn stop_set_covers_all_ten_steps_including_end_combat() {
    assert_eq!(ArenaStopStep::ALL.len(), 10);
    let mut set = ArenaPhaseStopSet::arena_default();
    assert!(set.own_turn.contains(ArenaStopStep::Main1));
    assert!(set.opponent_turn.contains(ArenaStopStep::EndStep));
    assert!(!set.own_turn.contains(ArenaStopStep::EndCombat));
    assert!(set.own_turn.toggle(ArenaStopStep::EndCombat));
    assert!(set.own_turn.contains(ArenaStopStep::EndCombat));
    assert!(ArenaStopStep::EndCombat.to_phase_rail_step().is_none());
    assert!(ArenaStopStep::Main1.to_phase_rail_step().is_some());
}

#[test]
fn fast_forward_skips_empty_steps_and_halts_on_stop_legal_or_interrupt() {
    let ctx = StepEvaluationContext {
        stop_mask: PhaseStopMask::from_steps(&[ArenaStopStep::EndStep]),
        legal_action_mask: PhaseStopMask::EMPTY,
        stack_interrupt_mask: PhaseStopMask::EMPTY,
        hold_full_control: false,
    };
    let timeline = plan_fast_forward_timeline(
        ArenaStopStep::Upkeep,
        ctx,
        KineticTransitionStyle::PersonaSlashDiagonal,
        TransitionMotionPrefs::default(),
    );
    assert_eq!(timeline.skipped_steps.len(), 9);
    assert_eq!(timeline.halted_at, Some(ArenaStopStep::EndStep));
    assert_eq!(timeline.halt_cause, Some(StepStopCause::ManualStopPin));
    assert_eq!(timeline.digest_hex.len(), 16);
    assert!(timeline.total_transition_ms > 0);

    // Legal action halts earlier than manual stop.
    let legal_ctx = StepEvaluationContext {
        legal_action_mask: PhaseStopMask::from_steps(&[ArenaStopStep::DeclareBlockers]),
        ..ctx
    };
    let t_legal = plan_fast_forward_timeline(
        ArenaStopStep::Upkeep,
        legal_ctx,
        KineticTransitionStyle::MetaphorParchmentWipe,
        TransitionMotionPrefs::default(),
    );
    assert_eq!(t_legal.halted_at, Some(ArenaStopStep::DeclareBlockers));
    assert_eq!(t_legal.halt_cause, Some(StepStopCause::HasLegalActions));

    // Stack interrupt overrides everything except Hold Full Control.
    let int_ctx = StepEvaluationContext {
        stack_interrupt_mask: PhaseStopMask::from_steps(&[ArenaStopStep::Draw]),
        ..legal_ctx
    };
    let t_int = plan_fast_forward_timeline(
        ArenaStopStep::Upkeep,
        int_ctx,
        KineticTransitionStyle::ZzzComicSnap,
        TransitionMotionPrefs::default(),
    );
    assert_eq!(t_int.halted_at, Some(ArenaStopStep::Draw));
    assert_eq!(t_int.halt_cause, Some(StepStopCause::StackInterrupt));

    // Determinism check.
    let repeat = plan_fast_forward_timeline(
        ArenaStopStep::Upkeep,
        int_ctx,
        KineticTransitionStyle::ZzzComicSnap,
        TransitionMotionPrefs::default(),
    );
    assert_eq!(t_int.digest_hex, repeat.digest_hex);
}

#[test]
fn reduced_motion_and_0ms_skip_collapse_all_transition_styles_to_zero() {
    let styles = [
        KineticTransitionStyle::PersonaSlashDiagonal,
        KineticTransitionStyle::MetaphorParchmentWipe,
        KineticTransitionStyle::ZzzComicSnap,
    ];
    for style in styles {
        let normal = compute_kinetic_transition(
            style,
            ArenaStopStep::DeclareAttackers,
            TransitionMotionPrefs::default(),
        );
        assert!(!normal.instant_skip);
        assert!(normal.duration_ms > 0);
        assert!(normal.displacement_bps > 0);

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
            let zeroed = compute_kinetic_transition(style, ArenaStopStep::DeclareAttackers, prefs);
            assert!(zeroed.instant_skip);
            assert_eq!(zeroed.duration_ms, 0);
            assert_eq!(zeroed.displacement_bps, 0);
            assert_eq!(zeroed.slash_angle_cdeg, 0);
            assert_eq!(zeroed.wipe_opacity_bps, 0);
            assert_eq!(zeroed.flash_peak_bps, 0);
        }
    }
}

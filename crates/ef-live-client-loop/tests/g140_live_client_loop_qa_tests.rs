//! QA integration tests for `ef-live-client-loop` covering fixed-timestep
//! clamping, bounded input queue invariants, pause/disconnect/reconnect gating,
//! and deterministic replay digest stability.
#![forbid(unsafe_code)]

use ef_live_client_loop::{
    ActiveSessionKind, ClientError, ClientEvent, ClientLoopBoundsError, ClientScreen,
    ClientSessionState, DEFAULT_FRAME_DELTA_TICKS, DEFAULT_INPUT_QUEUE_CAP, FIXED_STEP_TICKS,
    FixedTimestepState, InputQueueRingState, LiveClientDriver, MAX_ACCUMULATOR_TICKS,
    MAX_FIXED_STEP_TICKS, MAX_INPUT_QUEUE_CAP, MAX_STEPS_PER_FRAME, MIN_FIXED_STEP_TICKS,
    MIN_INPUT_QUEUE_CAP, PlayableSessionConfig, clamp_u32, clamp_u64, clamp_usize,
    run_live_client_loop_with_config,
};

#[test]
fn fixed_timestep_clamping_accumulates_remainders_and_rolls_back_on_exhaustion() {
    assert_eq!(clamp_u32(0, 10, 20), 10);
    assert_eq!(clamp_u32(15, 10, 20), 15);
    assert_eq!(clamp_u32(99, 10, 20), 20);
    assert_eq!(clamp_u64(5, 10, 20), 10);
    assert_eq!(clamp_u64(15, 10, 20), 15);
    assert_eq!(clamp_u64(25, 10, 20), 20);
    assert_eq!(clamp_usize(0, 2, 8), 2);
    assert_eq!(clamp_usize(5, 2, 8), 5);
    assert_eq!(clamp_usize(99, 2, 8), 8);

    assert_eq!(
        FixedTimestepState::new(0).fixed_step_ticks,
        MIN_FIXED_STEP_TICKS
    );
    assert_eq!(
        FixedTimestepState::new(u32::MAX).fixed_step_ticks,
        MAX_FIXED_STEP_TICKS
    );

    let mut state = FixedTimestepState::default();
    assert_eq!(state.fixed_step_ticks, FIXED_STEP_TICKS);

    let f1 = state.advance_frame(10).expect("sub-step frame 1");
    assert_eq!(f1.steps_executed, 0);
    assert_eq!(f1.accumulator_ticks, 10);
    assert_eq!(f1.dropped_delta_ticks, 0);

    let f2 = state.advance_frame(10).expect("sub-step frame 2");
    assert_eq!(f2.steps_executed, 1);
    assert_eq!(f2.accumulator_ticks, 4);
    assert_eq!(f2.tick_sequence, 1);

    let f3 = state.advance_frame(12).expect("exact drain frame 3");
    assert_eq!(f3.steps_executed, 1);
    assert_eq!(f3.accumulator_ticks, 0);
    assert_eq!(f3.tick_sequence, 2);

    // Repeated spiral-of-death spikes saturate dropped_delta_ticks cleanly.
    let spike1 = state.advance_frame(u64::MAX).expect("spike 1 clamps");
    assert_eq!(spike1.clamped_total_ticks, MAX_ACCUMULATOR_TICKS);
    assert!(spike1.steps_executed <= MAX_STEPS_PER_FRAME);
    let dropped_after_1 = state.dropped_delta_ticks;
    let spike2 = state.advance_frame(u64::MAX).expect("spike 2 saturates");
    assert_eq!(spike2.clamped_total_ticks, MAX_ACCUMULATOR_TICKS);
    assert_eq!(
        state.dropped_delta_ticks,
        dropped_after_1.saturating_add(spike2.dropped_delta_ticks)
    );
    assert_eq!(state.dropped_delta_ticks, u64::MAX);

    // Tick sequence exhaustion must leave state untouched.
    let mut near_max = FixedTimestepState::new(FIXED_STEP_TICKS);
    near_max.tick_sequence = u64::MAX;
    let before = near_max;
    assert_eq!(
        near_max.advance_frame(u64::from(FIXED_STEP_TICKS)),
        Err(ClientLoopBoundsError::TickSequenceExhausted {
            current: u64::MAX,
            delta: 1,
        })
    );
    assert_eq!(near_max, before);

    // Conservation law across varied fixed step sizes.
    for step in [1_u32, 16, 100, MAX_FIXED_STEP_TICKS] {
        let mut s = FixedTimestepState::new(step);
        for delta in [0_u64, 1, 15, 16, 50, 500] {
            let out = s.advance_frame(delta).expect("conservation step");
            assert!(out.steps_executed <= MAX_STEPS_PER_FRAME);
            assert!(out.clamped_total_ticks <= MAX_ACCUMULATOR_TICKS);
            assert_eq!(
                u64::from(out.steps_executed) * u64::from(step) + out.accumulator_ticks,
                out.clamped_total_ticks
            );
        }
    }
}

#[test]
fn input_queue_ring_handles_unit_capacity_and_multi_wrap_overwrites() {
    let clamped_min = InputQueueRingState::with_clamped_capacity(0);
    assert_eq!(clamped_min.capacity(), MIN_INPUT_QUEUE_CAP);
    let clamped_max = InputQueueRingState::with_clamped_capacity(usize::MAX);
    assert_eq!(clamped_max.capacity(), MAX_INPUT_QUEUE_CAP);

    let mut unit = InputQueueRingState::new(1).expect("unit capacity");
    assert_eq!(unit.push_back(), Ok(0));
    let full_snapshot = unit;
    assert_eq!(
        unit.push_back(),
        Err(ClientLoopBoundsError::InputQueueFull {
            len: 1,
            capacity: 1,
        })
    );
    assert_eq!(unit, full_snapshot);
    assert_eq!(unit.push_overwrite_oldest(), 0);
    assert_eq!(unit.head(), 0);
    assert_eq!(unit.len(), 1);
    assert_eq!(unit.dropped_events(), 1);
    assert_eq!(unit.pop_front(), Ok(0));
    let empty_snapshot = unit;
    assert_eq!(
        unit.pop_front(),
        Err(ClientLoopBoundsError::InputQueueEmpty)
    );
    assert_eq!(unit, empty_snapshot);

    // Multi-wrap stress at default capacity: fill, overwrite 100 events, drain FIFO.
    let mut ring = InputQueueRingState::new(DEFAULT_INPUT_QUEUE_CAP).expect("default cap");
    for i in 0..DEFAULT_INPUT_QUEUE_CAP {
        assert_eq!(ring.push_back(), Ok(i));
    }
    let overwrites = 100_usize;
    for i in 0..overwrites {
        let slot = ring.push_overwrite_oldest();
        assert_eq!(slot, i % DEFAULT_INPUT_QUEUE_CAP);
    }
    assert_eq!(ring.len(), DEFAULT_INPUT_QUEUE_CAP);
    assert_eq!(ring.dropped_events(), overwrites as u64);
    assert_eq!(ring.head(), overwrites % DEFAULT_INPUT_QUEUE_CAP);

    let mut drained = Vec::with_capacity(DEFAULT_INPUT_QUEUE_CAP);
    while let Ok(slot) = ring.pop_front() {
        drained.push(slot);
    }
    assert_eq!(drained.len(), DEFAULT_INPUT_QUEUE_CAP);
    for (offset, slot) in drained.iter().enumerate() {
        assert_eq!(*slot, (overwrites + offset) % DEFAULT_INPUT_QUEUE_CAP);
    }
    assert!(ring.is_empty());
}

#[test]
fn reconnect_preserves_pause_and_rejects_mutating_events_without_digest_drift() {
    let mut state = ClientSessionState::new(0x5151_2026);
    state
        .apply(ClientEvent::StartSession {
            kind: ActiveSessionKind::StoryCampaign,
            target_screen: ClientScreen::MatchTable,
        })
        .expect("start match session");
    state.apply(ClientEvent::Pause).expect("pause session");
    state
        .apply(ClientEvent::Disconnect {
            reason: "transport_timeout".to_owned(),
        })
        .expect("disconnect while paused");

    // Digest must reflect exact disconnect reason.
    let mut alt_reason = ClientSessionState::new(0x5151_2026);
    alt_reason
        .apply(ClientEvent::StartSession {
            kind: ActiveSessionKind::StoryCampaign,
            target_screen: ClientScreen::MatchTable,
        })
        .expect("start alt");
    alt_reason.apply(ClientEvent::Pause).expect("pause alt");
    alt_reason
        .apply(ClientEvent::Disconnect {
            reason: "packet_loss".to_owned(),
        })
        .expect("disconnect alt");
    assert_ne!(state.digest(), alt_reason.digest());

    // Every disallowed event while disconnected must fail closed without mutation.
    let frozen = state.clone();
    let blocked_events = [
        ClientEvent::NavigateTo {
            screen: ClientScreen::Deckbuilder,
        },
        ClientEvent::StartSession {
            kind: ActiveSessionKind::MetaProgress,
            target_screen: ClientScreen::MetaProgress,
        },
        ClientEvent::ResumeSession,
        ClientEvent::PopBack,
        ClientEvent::StepFrame {
            delta_ticks: DEFAULT_FRAME_DELTA_TICKS,
        },
        ClientEvent::Disconnect {
            reason: "duplicate".to_owned(),
        },
    ];
    for ev in blocked_events {
        assert!(state.apply(ev).is_err());
        assert_eq!(state, frozen);
    }

    // Reconnect clears disconnect flag only; stacked pause must still block stepping.
    state.apply(ClientEvent::Reconnect).expect("reconnect");
    assert!(!state.is_disconnected());
    assert!(state.is_paused());
    assert_eq!(state.disconnect_reason(), None);
    let paused_digest = state.digest();
    assert_eq!(
        state.apply(ClientEvent::StepFrame {
            delta_ticks: DEFAULT_FRAME_DELTA_TICKS,
        }),
        Err(ClientError::StepWhilePaused { frame_index: 0 })
    );
    assert_eq!(state.digest(), paused_digest);

    state
        .apply(ClientEvent::ResumeFromPause)
        .expect("resume from pause");
    state
        .apply(ClientEvent::StepFrame {
            delta_ticks: DEFAULT_FRAME_DELTA_TICKS,
        })
        .expect("step after reconnect and resume");
    assert_eq!(state.frame_index(), 1);
    assert_eq!(state.total_ticks(), u64::from(DEFAULT_FRAME_DELTA_TICKS));

    // ExitToTitle resets stacked state cleanly.
    state.apply(ClientEvent::Pause).expect("pause again");
    state
        .apply(ClientEvent::Disconnect {
            reason: "reset_test".to_owned(),
        })
        .expect("disconnect again");
    state
        .apply(ClientEvent::ExitToTitle)
        .expect("exit clears all flags");
    assert_eq!(state.current_screen(), ClientScreen::Title);
    assert_eq!(state.active_session(), ActiveSessionKind::None);
    assert!(state.history().is_empty());
    assert!(!state.is_paused());
    assert!(!state.is_disconnected());
    assert_eq!(state.disconnect_reason(), None);
}

#[test]
fn replay_digest_is_deterministic_and_sensitive_to_config_and_step_splitting() {
    let run_script = |seed: u64, steps: &[u32]| {
        let mut s = ClientSessionState::new(seed);
        s.apply(ClientEvent::StartSession {
            kind: ActiveSessionKind::RoguelikeRun,
            target_screen: ClientScreen::RoguelikeRun,
        })
        .expect("start run");
        let t_before = s.transition_count();
        let mut digests = Vec::with_capacity(steps.len());
        for &dt in steps {
            s.apply(ClientEvent::StepFrame { delta_ticks: dt })
                .expect("step");
            digests.push(s.digest());
        }
        assert_eq!(s.transition_count(), t_before);
        (s.digest(), digests)
    };

    let (d_a, seq_a) = run_script(777, &[16, 16]);
    let (d_b, seq_b) = run_script(777, &[16, 16]);
    assert_eq!(d_a, d_b);
    assert_eq!(seq_a, seq_b);

    // Same total ticks split differently yields distinct frame index and digest.
    let (d_single, _) = run_script(777, &[32]);
    assert_ne!(d_a, d_single);

    // Driver digest binds player_name and guidance_enabled, and JSON round-trips.
    let base_cfg = PlayableSessionConfig {
        seed: 2026_1227,
        player_name: "Stelle".to_owned(),
        guidance_enabled: true,
    };
    let name_cfg = PlayableSessionConfig {
        player_name: "Dan Heng".to_owned(),
        ..base_cfg.clone()
    };
    let guide_cfg = PlayableSessionConfig {
        guidance_enabled: false,
        ..base_cfg.clone()
    };
    let r_base = run_live_client_loop_with_config(base_cfg.clone()).expect("base run");
    let r_name = run_live_client_loop_with_config(name_cfg).expect("name run");
    let r_guide = run_live_client_loop_with_config(guide_cfg).expect("guide run");
    assert_ne!(r_base.final_digest, r_name.final_digest);
    assert_ne!(r_base.final_digest, r_guide.final_digest);

    let mut driver = LiveClientDriver::new(base_cfg);
    driver.run_deckbuilder_smoke().expect("deckbuilder smoke");
    driver.run_story_campaign_smoke().expect("story smoke");
    let json = driver.to_json().expect("driver json");
    let restored: LiveClientDriver = serde_json::from_str(&json).expect("driver restore");
    assert_eq!(driver.final_digest(), restored.final_digest());
    assert_eq!(driver.screens_visited(), restored.screens_visited());
}

#[test]
fn driver_wires_bounded_timestep_and_input_queue_ring_atomically() {
    let mut driver = LiveClientDriver::new(PlayableSessionConfig::default());
    driver.set_input_queue_capacity(2);
    assert_eq!(driver.input_ring().capacity(), 2);
    assert_eq!(driver.timestep().tick_sequence, 0);

    // Sub-step delta accumulates without executing a frame; completing the step executes 1 frame.
    let (partial, r_partial) = driver.step_frame_bounded(10).expect("partial accumulate");
    assert_eq!(partial.steps_executed, 0);
    assert_eq!(partial.accumulator_ticks, 10);
    assert!(r_partial.is_empty());
    assert_eq!(driver.state().frame_index(), 0);

    let (complete, r_complete) = driver.step_frame_bounded(6).expect("complete step");
    assert_eq!(complete.steps_executed, 1);
    assert_eq!(complete.accumulator_ticks, 0);
    assert_eq!(r_complete.len(), 1);
    assert_eq!(driver.timestep().tick_sequence, 1);
    assert_eq!(driver.state().frame_index(), 1);

    // Spiral-of-death spike clamps to MAX_ACCUMULATOR_TICKS and conserves ticks.
    let (spike, r_spike) = driver.step_frame_bounded(u64::MAX).expect("clamped spike");
    assert_eq!(spike.clamped_total_ticks, MAX_ACCUMULATOR_TICKS);
    assert_eq!(r_spike.len(), spike.steps_executed as usize);
    assert_eq!(
        u64::from(spike.steps_executed) * u64::from(driver.timestep().fixed_step_ticks)
            + spike.accumulator_ticks,
        spike.clamped_total_ticks
    );
    assert!(driver.timestep().dropped_delta_ticks > 0);

    // Paused driver rejects step_frame_bounded without mutating timestep accumulator.
    let pre_pause_ts = *driver.timestep();
    driver.dispatch(ClientEvent::Pause).expect("pause");
    assert_eq!(
        driver.step_frame_bounded(16),
        Err(ClientError::StepWhilePaused {
            frame_index: driver.state().frame_index(),
        })
    );
    assert_eq!(*driver.timestep(), pre_pause_ts);
    driver
        .dispatch(ClientEvent::ResumeFromPause)
        .expect("resume");

    // Input queue ring enforces capacity, preserves state on failed dispatch, and drains cleanly.
    let (s0, _) = driver
        .enqueue_bounded_input(ClientEvent::NavigateTo {
            screen: ClientScreen::Deckbuilder,
        })
        .expect("enqueue 0");
    assert_eq!(s0, 0);
    assert!(
        driver
            .enqueue_bounded_input(ClientEvent::NavigateTo {
                screen: ClientScreen::MatchTable,
            })
            .is_err()
    );
    assert_eq!(driver.input_ring().len(), 1);
    let (s1, _) = driver
        .enqueue_bounded_input(ClientEvent::NavigateTo {
            screen: ClientScreen::MetaProgress,
        })
        .expect("enqueue 1");
    assert_eq!(s1, 1);
    assert!(driver.input_ring().is_full());
    assert!(driver.enqueue_bounded_input(ClientEvent::PopBack).is_err());
    assert_eq!(driver.pop_bounded_input().expect("pop 0"), 0);
    assert_eq!(driver.pop_bounded_input().expect("pop 1"), 1);
    assert!(driver.pop_bounded_input().is_err());

    // Round-trip preserves timestep and input_ring; legacy JSON without them defaults cleanly.
    let json = driver.to_json().expect("serialize");
    let restored: LiveClientDriver = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(restored.timestep(), driver.timestep());
    assert_eq!(restored.input_ring(), driver.input_ring());

    let mut value: serde_json::Value = serde_json::from_str(&json).expect("json value");
    let obj = value.as_object_mut().expect("object");
    let _ = obj.remove("timestep");
    let _ = obj.remove("input_ring");
    let legacy: LiveClientDriver = serde_json::from_value(value).expect("legacy restore");
    assert_eq!(*legacy.timestep(), FixedTimestepState::default());
    assert_eq!(*legacy.input_ring(), InputQueueRingState::default());
}

//! Regression tests for `ef-live-client-loop` audit hardening:
//! deserialization bounds on `InputQueueRingState`, clamped `fixed_step_ticks`
//! in `LiveClientDriver::step_frame_bounded`, transient cleanup on
//! disconnect/exit, and bounded printable-ASCII diagnostic sanitization.
#![forbid(unsafe_code)]

use ef_live_client_loop::{
    ClientError, ClientEvent, ClientScreen, ClientSessionState, InputQueueRingState,
    LiveClientDriver, MAX_DIAG_BYTES, MAX_FIXED_STEP_TICKS, MAX_INPUT_QUEUE_CAP,
    MIN_FIXED_STEP_TICKS, PlayableSessionConfig,
};

#[test]
fn input_queue_ring_deserialization_rejects_zero_cap_and_corrupt_bounds() {
    let invalid_payloads = [
        r#"{"head":0,"len":0,"capacity":0,"dropped_events":0}"#,
        &format!(
            r#"{{"head":0,"len":0,"capacity":{},"dropped_events":0}}"#,
            MAX_INPUT_QUEUE_CAP + 1
        ),
        r#"{"head":4,"len":0,"capacity":4,"dropped_events":0}"#,
        r#"{"head":0,"len":5,"capacity":4,"dropped_events":0}"#,
    ];

    for payload in invalid_payloads {
        assert!(
            serde_json::from_str::<InputQueueRingState>(payload).is_err(),
            "expected invalid ring payload to fail deserialization: {payload}"
        );
    }

    let valid = r#"{"head":2,"len":3,"capacity":4,"dropped_events":7}"#;
    let ring: InputQueueRingState =
        serde_json::from_str(valid).expect("valid ring payload should deserialize");
    assert_eq!(ring.head(), 2);
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.capacity(), 4);
    assert_eq!(ring.dropped_events(), 7);
    assert_eq!(ring.tail_index(), 1);
}

#[test]
fn driver_step_frame_bounded_clamps_corrupted_step_size_without_desync() {
    let base = LiveClientDriver::new(PlayableSessionConfig::default());
    let base_json = base.to_json().expect("serialize base driver");

    // Corrupted fixed_step_ticks == 0 must clamp to MIN_FIXED_STEP_TICKS instead of failing
    // with ZeroFrameDelta after mutating timestep.
    let mut zero_val: serde_json::Value =
        serde_json::from_str(&base_json).expect("parse base driver json");
    zero_val["timestep"]["fixed_step_ticks"] = serde_json::json!(0);
    let mut zero_driver: LiveClientDriver =
        serde_json::from_value(zero_val).expect("deserialize zero step driver");

    let (outcome, reports) = zero_driver
        .step_frame_bounded(5)
        .expect("zero step driver should clamp cleanly");
    assert_eq!(
        zero_driver.timestep().fixed_step_ticks,
        MIN_FIXED_STEP_TICKS
    );
    assert_eq!(outcome.steps_executed, 5);
    assert_eq!(reports.len(), 5);
    assert_eq!(zero_driver.state().frame_index(), 5);
    assert_eq!(zero_driver.state().total_ticks(), 5);
    assert_eq!(zero_driver.timestep().tick_sequence, 5);

    // Corrupted fixed_step_ticks > MAX_FIXED_STEP_TICKS must normalize to MAX_FIXED_STEP_TICKS.
    let mut huge_val: serde_json::Value =
        serde_json::from_str(&base_json).expect("parse base driver json");
    huge_val["timestep"]["fixed_step_ticks"] = serde_json::json!(u32::MAX);
    let mut huge_driver: LiveClientDriver =
        serde_json::from_value(huge_val).expect("deserialize huge step driver");

    let (huge_out, huge_reports) = huge_driver
        .step_frame_bounded(50)
        .expect("huge step driver should clamp cleanly");
    assert_eq!(
        huge_driver.timestep().fixed_step_ticks,
        MAX_FIXED_STEP_TICKS
    );
    assert_eq!(huge_out.steps_executed, 0);
    assert!(huge_reports.is_empty());
    assert_eq!(huge_out.accumulator_ticks, 50);
    assert_eq!(huge_driver.state().frame_index(), 0);
}

#[test]
fn driver_disconnect_and_exit_to_title_clear_stale_accumulator_and_input_ring() {
    let mut driver = LiveClientDriver::new(PlayableSessionConfig::default());
    driver.set_input_queue_capacity(4);

    let (partial, _) = driver.step_frame_bounded(10).expect("partial accumulate");
    assert_eq!(partial.steps_executed, 0);
    assert_eq!(driver.timestep().accumulator_ticks, 10);

    let _ = driver
        .enqueue_bounded_input(ClientEvent::NavigateTo {
            screen: ClientScreen::Deckbuilder,
        })
        .expect("enqueue deckbuilder");
    assert_eq!(driver.input_ring().len(), 1);

    driver
        .dispatch(ClientEvent::Disconnect {
            reason: "link_reset".to_owned(),
        })
        .expect("disconnect clears transient buffers");
    assert_eq!(driver.timestep().accumulator_ticks, 0);
    assert!(driver.input_ring().is_empty());
    assert_eq!(driver.input_ring().capacity(), 4);

    // Rejected duplicate disconnect must fail closed without altering state.
    let frozen = driver.clone();
    assert_eq!(
        driver.dispatch(ClientEvent::Disconnect {
            reason: "duplicate".to_owned(),
        }),
        Err(ClientError::AlreadyDisconnected)
    );
    assert_eq!(driver, frozen);

    driver.dispatch(ClientEvent::Reconnect).expect("reconnect");
    let _ = driver.step_frame_bounded(9).expect("partial before exit");
    let _ = driver
        .enqueue_bounded_input(ClientEvent::NavigateTo {
            screen: ClientScreen::MetaProgress,
        })
        .expect("enqueue meta");
    assert_eq!(driver.timestep().accumulator_ticks, 9);
    assert_eq!(driver.input_ring().len(), 1);

    driver
        .dispatch(ClientEvent::ExitToTitle)
        .expect("exit clears transient buffers");
    assert_eq!(driver.timestep().accumulator_ticks, 0);
    assert!(driver.input_ring().is_empty());
    assert_eq!(driver.input_ring().capacity(), 4);
    assert_eq!(driver.state().current_screen(), ClientScreen::Title);
}

#[test]
fn disconnect_reason_is_sanitized_to_bounded_printable_ascii() {
    let mut state = ClientSessionState::new(99);
    let mut raw = String::from("drop\n\x1b[31m");
    raw.push('\u{00E9}');
    raw.push_str(&"x".repeat(MAX_DIAG_BYTES + 40));

    state
        .apply(ClientEvent::Disconnect { reason: raw })
        .expect("disconnect succeeds");

    let reason = state
        .disconnect_reason()
        .expect("disconnect reason recorded");
    assert_eq!(reason.len(), MAX_DIAG_BYTES);
    assert!(reason.is_ascii());
    assert!(reason.bytes().all(|b| (0x20..=0x7E).contains(&b)));
    assert!(reason.starts_with("drop??[31m?xxx"));
    assert_ne!(state.digest(), 0);
}

#![forbid(unsafe_code)]

use bevy::a11y::AccessibilityNode;
use bevy::prelude::{NextState, State, Text, With};
use elysian_bevy_probe::{
    BEVY_PROBE_BOUNDS_KANI_HARNESS_COUNT, BevyProbeBoundsError, DEFAULT_FRAME_DELTA_US,
    DEFAULT_PROBE_TICK_CAP, MAX_CUMULATIVE_RUNTIME_US, MAX_FRAME_DELTA_US, MAX_PROBE_TICKS,
    MIN_FRAME_DELTA_US, ProbeState, ProbeTickClockState, TranscriptModel, TranscriptViewNode,
    build_headless_probe_app, checked_accumulate_runtime_us_pure, clamp_frame_delta_us_pure,
    clamp_probe_tick_cap_pure, is_valid_probe_route, validate_frame_delta_us_pure,
    validate_probe_tick_count_pure,
};
use elysian_smoke::{BuildTarget, WEB_SUBPATH};

#[test]
fn probe_route_validation_and_headless_plugin_scheduling() {
    assert!(is_valid_probe_route(&format!("{WEB_SUBPATH}/probe")));
    assert!(is_valid_probe_route(WEB_SUBPATH));
    assert!(!is_valid_probe_route("/"));
    assert!(!is_valid_probe_route("/other/probe"));

    let mut app = build_headless_probe_app(BuildTarget::BrowserWasm);
    app.update();

    assert_eq!(
        *app.world().resource::<State<ProbeState>>().get(),
        ProbeState::Booting
    );
    assert_eq!(
        app.world().resource::<TranscriptModel>().mount_route(),
        WEB_SUBPATH
    );
    assert_eq!(
        app.world().resource::<TranscriptModel>().target(),
        BuildTarget::BrowserWasm
    );
    assert_eq!(
        app.world().resource::<TranscriptModel>().chunks_received(),
        0
    );

    // State transitions propagate deterministically across Update ticks.
    app.world_mut()
        .resource_mut::<TranscriptModel>()
        .push_chunk("part-1 ");
    app.world_mut()
        .resource_mut::<NextState<ProbeState>>()
        .set(ProbeState::Streaming);
    app.update();
    assert_eq!(
        *app.world().resource::<State<ProbeState>>().get(),
        ProbeState::Streaming
    );

    app.world_mut()
        .resource_mut::<TranscriptModel>()
        .push_chunk("part-2");
    app.world_mut()
        .resource_mut::<NextState<ProbeState>>()
        .set(ProbeState::Settled);
    app.update();
    assert_eq!(
        *app.world().resource::<State<ProbeState>>().get(),
        ProbeState::Settled
    );

    let mut q = app
        .world_mut()
        .query_filtered::<(&Text, &AccessibilityNode), With<TranscriptViewNode>>();
    let (text, a11y) = q.single(app.world()).expect("single transcript node");
    assert_eq!(text.0, "part-1 part-2");
    assert_eq!(a11y.0.value(), Some("part-1 part-2"));
    assert_eq!(a11y.0.role(), accesskit::Role::Document);
    assert_eq!(
        app.world().resource::<TranscriptModel>().chunks_received(),
        2
    );
}

#[test]
fn deterministic_output_across_repeated_headless_runs() {
    let run_once = |target: BuildTarget| {
        let mut app = build_headless_probe_app(target);
        app.update();
        for chunk in ["Alpha:", " Beta:", " Gamma"] {
            app.world_mut()
                .resource_mut::<TranscriptModel>()
                .push_chunk(chunk);
            app.update();
        }
        let mut q = app
            .world_mut()
            .query_filtered::<(&Text, &AccessibilityNode), With<TranscriptViewNode>>();
        let (text, a11y) = q.single(app.world()).expect("transcript node");
        (
            text.0.clone(),
            a11y.0.value().map(ToOwned::to_owned),
            app.world().resource::<TranscriptModel>().chunks_received(),
        )
    };

    let a = run_once(BuildTarget::NativeLinux);
    let b = run_once(BuildTarget::NativeLinux);
    assert_eq!(a, b);
    assert_eq!(a.0, "Alpha: Beta: Gamma");
    assert_eq!(a.1.as_deref(), Some("Alpha: Beta: Gamma"));
    assert_eq!(a.2, 3);
}

#[test]
fn tick_clock_and_delta_bounds_fail_closed() {
    assert_eq!(BEVY_PROBE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_probe_tick_cap_pure(0), 1);
    assert_eq!(
        clamp_probe_tick_cap_pure(DEFAULT_PROBE_TICK_CAP),
        DEFAULT_PROBE_TICK_CAP
    );
    assert_eq!(clamp_probe_tick_cap_pure(u32::MAX), MAX_PROBE_TICKS);
    assert_eq!(
        validate_probe_tick_count_pure(0, 10),
        Err(BevyProbeBoundsError::ZeroProbeTicks)
    );
    assert_eq!(
        validate_probe_tick_count_pure(11, 10),
        Err(BevyProbeBoundsError::ProbeTickCapExceeded { ticks: 11, cap: 10 })
    );

    assert_eq!(clamp_frame_delta_us_pure(0), MIN_FRAME_DELTA_US);
    assert_eq!(
        clamp_frame_delta_us_pure(DEFAULT_FRAME_DELTA_US),
        DEFAULT_FRAME_DELTA_US
    );
    assert_eq!(clamp_frame_delta_us_pure(u32::MAX), MAX_FRAME_DELTA_US);
    assert_eq!(
        validate_frame_delta_us_pure(0),
        Err(BevyProbeBoundsError::FrameDeltaOutOfBounds { delta_us: 0 })
    );
    assert_eq!(
        validate_frame_delta_us_pure(MAX_FRAME_DELTA_US + 1),
        Err(BevyProbeBoundsError::FrameDeltaOutOfBounds {
            delta_us: MAX_FRAME_DELTA_US + 1,
        })
    );
    assert_eq!(
        checked_accumulate_runtime_us_pure(u64::MAX, 1, MAX_CUMULATIVE_RUNTIME_US),
        Err(BevyProbeBoundsError::RuntimeOverflow)
    );

    // Zero raw delta clamps to MIN_FRAME_DELTA_US (1 us) inside step_tick_pure.
    let mut clock = ProbeTickClockState::new(2, 2);
    clock = clock.step_tick_pure(0).expect("clamped 1 us tick 1");
    assert_eq!(clock.elapsed_us, 1);
    clock = clock.step_tick_pure(0).expect("clamped 1 us tick 2");
    assert_eq!(clock.elapsed_us, 2);
    assert_eq!(
        clock.step_tick_pure(1),
        Err(BevyProbeBoundsError::ProbeTickCapExceeded { ticks: 2, cap: 2 })
    );
}

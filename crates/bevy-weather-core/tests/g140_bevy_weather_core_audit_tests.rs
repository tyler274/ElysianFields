#![forbid(unsafe_code)]
//! Regression tests for `bevy-weather-core` state-sanitization audit findings.

use bevy_weather_core::{
    LightningMotionMode, LightningPhase, LightningSystemState, WeatherDirector, WeatherPreset,
};

#[test]
fn lightning_step_recovers_from_non_finite_and_unbounded_trigger_accumulator() {
    for hostile in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0] {
        let mut system = LightningSystemState::new(LightningMotionMode::Normal, 17);
        system.trigger_accumulator = hostile;
        let (_sample, _event) = system.step(0.1, 1.0);
        assert!(
            system.trigger_accumulator.is_finite()
                && (0.0..=2.0).contains(&system.trigger_accumulator),
            "hostile={hostile} left trigger_accumulator={}",
            system.trigger_accumulator
        );
    }

    // NaN accumulator must not permanently wedge strike scheduling.
    let mut system = LightningSystemState::new(LightningMotionMode::Normal, 17);
    system.trigger_accumulator = f32::NAN;
    let mut saw_strike = false;
    for _ in 0..20 {
        let (_sample, event) = system.step(0.1, 2.0);
        if event.is_some() {
            saw_strike = true;
            break;
        }
    }
    assert!(saw_strike, "NaN trigger_accumulator wedged scheduler");

    // Accumulator stays bounded while waiting on cooldown.
    let mut waiting = LightningSystemState::new(LightningMotionMode::ReducedMotion, 23);
    waiting.cooldown_remaining_s = 10.0;
    for _ in 0..19 {
        let (_sample, event) = waiting.step(0.5, 5.0);
        assert!(event.is_none());
        assert!(waiting.cooldown_remaining_s > 0.0);
        assert!(waiting.trigger_accumulator <= 2.0);
    }
}

#[test]
fn lightning_step_clears_non_finite_or_negative_active_bolt_age() {
    for bad_age in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.25] {
        let mut system = LightningSystemState::new(LightningMotionMode::Normal, 31);
        system.active_bolt_age_s = Some(bad_age);
        system.last_flash.normalized_intensity = f32::NAN;
        let (sample, _event) = system.step(0.05, 0.0);
        assert_eq!(
            system.active_bolt_age_s, None,
            "bad_age={bad_age} must clear active_bolt_age_s"
        );
        assert_eq!(sample.phase, LightningPhase::Idle);
        assert!(sample.normalized_intensity.is_finite());
        assert!(sample.flash_lux.is_finite());
    }
}

#[test]
fn lightning_step_sanitizes_non_finite_listener_position() {
    let mut system = LightningSystemState::new(LightningMotionMode::Normal, 53);
    system.listener_pos = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    system.trigger_accumulator = 1.0;
    system.cooldown_remaining_s = 0.0;
    let (_sample, event) = system.step(0.05, 1.0);
    let thunder = event.expect("strike should fire once accumulator >= 1.0");
    assert!(thunder.distance_m.is_finite());
    assert!(thunder.delay_s.is_finite());
    assert!(thunder.pan.is_finite() && (-1.0..=1.0).contains(&thunder.pan));
    for seg in &system.active_bolt.segments {
        assert!(seg.start.iter().all(|v| v.is_finite()));
        assert!(seg.end.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn weather_director_step_resets_non_finite_or_negative_elapsed_time() {
    for bad_elapsed in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -12.5] {
        let mut director = WeatherDirector::new(WeatherPreset::Clear);
        director.elapsed_s = bad_elapsed;
        director.step(0.25);
        assert!(
            (director.elapsed_s - 0.25).abs() < 1.0e-9,
            "bad_elapsed={bad_elapsed} produced elapsed_s={}",
            director.elapsed_s
        );
        assert!(director.current.is_finite_and_valid());
    }
}

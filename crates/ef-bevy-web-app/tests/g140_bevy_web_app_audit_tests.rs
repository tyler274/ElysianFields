#![forbid(unsafe_code)]
//! Regression tests for `ef-bevy-web-app` audit findings.

use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::math::Vec2;
use ef_bevy_web_app::mobile::bevy_touch_to_shell_event;
use ef_bevy_web_app::{BevyWebAppConfig, MobileTouchActionQueue, ShellAction};
use ef_mobile_touch_shell::TouchEvent;

#[test]
fn browser_canvas_selector_rejects_empty_and_injected_ids() {
    for bad_selector in [
        "bevy-canvas",
        "#",
        "#bevy canvas",
        "#canvas<script>",
        "#id;drop",
        "#\u{00e9}",
    ] {
        let mut cfg = BevyWebAppConfig::browser_wasm_solo();
        cfg.canvas_selector = bad_selector.to_owned();
        assert!(
            cfg.validate().is_err(),
            "selector `{bad_selector}` should be rejected"
        );
    }

    for good_selector in ["#bevy-canvas", "#game_root_01", "#AppCanvas"] {
        let mut cfg = BevyWebAppConfig::browser_wasm_solo();
        cfg.canvas_selector = good_selector.to_owned();
        assert!(
            cfg.validate().is_ok(),
            "selector `{good_selector}` should be accepted"
        );
    }
}

#[test]
fn default_touch_action_queue_still_caps_at_least_one_entry() {
    let mut queue = MobileTouchActionQueue::default();
    queue.push(ShellAction::ActionHubPressed);
    queue.push(ShellAction::ActionHubPressed);
    queue.push(ShellAction::ActionHubPressed);
    assert_eq!(queue.len(), 1);
}

#[test]
fn bevy_touch_to_shell_event_sanitizes_non_finite_and_extreme_coords() {
    let hostile = TouchInput {
        phase: TouchPhase::Started,
        position: Vec2::new(f32::NAN, f32::INFINITY),
        window: bevy::ecs::entity::Entity::PLACEHOLDER,
        force: None,
        id: 7,
    };
    match bevy_touch_to_shell_event(&hostile, 100) {
        TouchEvent::Down { x_px, y_px, .. } => {
            assert_eq!((x_px, y_px), (0, 0));
        }
        other => panic!("expected Down event, got {other:?}"),
    }

    let huge = TouchInput {
        phase: TouchPhase::Moved,
        position: Vec2::new(1.0e9, -1.0e9),
        window: bevy::ecs::entity::Entity::PLACEHOLDER,
        force: None,
        id: 8,
    };
    match bevy_touch_to_shell_event(&huge, 200) {
        TouchEvent::Move { x_px, y_px, .. } => {
            assert_eq!((x_px, y_px), (100_000, -100_000));
        }
        other => panic!("expected Move event, got {other:?}"),
    }
}

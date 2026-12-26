//! Deterministic end-to-end showcase demonstrating all gestures,
//! left/right-handed Phase Ring mirroring, responsive breakpoints, and
//! thermal frame-pacer hysteresis recovery.

use serde::{Deserialize, Serialize};

use crate::frame_pacer::{FramePacerMode, PacerTransition, PowerInput};
use crate::gesture::{TouchEvent, ZoomLayer};
use crate::layout::{LayoutBreakpoint, ViewportMetrics};
use crate::phase_ring::{Handedness, PhaseRingHit};
use crate::shell::{MobileTouchShell, ShellAction};

/// Structured report produced by [`showcase_mobile_touch_shell`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileTouchShellShowcase {
    pub breakpoints_verified: Vec<LayoutBreakpoint>,
    pub recognized_actions: Vec<ShellAction>,
    pub right_handed_hit: Option<PhaseRingHit>,
    pub left_handed_hit: Option<PhaseRingHit>,
    pub thermal_transitions: Vec<PacerTransition>,
    pub final_battlefield_zoom_bps: u32,
    pub final_stack_zoom_bps: u32,
    pub final_pacer_mode: FramePacerMode,
    pub json_round_trip_ok: bool,
    pub state_digest: String,
}

/// Runs a deterministic scripted mobile touch session exercising every subsystem.
#[must_use]
pub fn showcase_mobile_touch_shell() -> MobileTouchShellShowcase {
    let mut shell = MobileTouchShell::new(
        ViewportMetrics::phone_portrait_default(),
        Handedness::RightHanded,
        FramePacerMode::Performance120,
    )
    .unwrap_or_else(|e| unreachable!("default showcase shell config must be valid: {e}"));

    let mut breakpoints_verified = vec![shell.layout.breakpoint];
    let mut recognized_actions = Vec::new();

    // 1. TapInspect on a battlefield permanent.
    let _ = shell.process_touch(TouchEvent::Down {
        pointer_id: 1,
        x_px: 320,
        y_px: 900,
        timestamp_ms: 100,
        target_id: "card-trailblazer".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    if let Some(a) = shell.process_touch(TouchEvent::Up {
        pointer_id: 1,
        x_px: 322,
        y_px: 902,
        timestamp_ms: 170,
    }) {
        recognized_actions.push(a);
    }

    // 2. DoubleTapTapLand on a land card.
    for (down_ms, up_ms) in [(1_000, 1_050), (1_180, 1_220)] {
        let _ = shell.process_touch(TouchEvent::Down {
            pointer_id: 1,
            x_px: 520,
            y_px: 1_200,
            timestamp_ms: down_ms,
            target_id: "land-island-1".to_owned(),
            layer: ZoomLayer::Battlefield,
        });
        if let Some(a) = shell.process_touch(TouchEvent::Up {
            pointer_id: 1,
            x_px: 521,
            y_px: 1_201,
            timestamp_ms: up_ms,
        }) {
            recognized_actions.push(a);
        }
    }

    // 3. LongPressZoom on a stack spell.
    let _ = shell.process_touch(TouchEvent::Down {
        pointer_id: 1,
        x_px: 200,
        y_px: 620,
        timestamp_ms: 2_000,
        target_id: "spell-counter".to_owned(),
        layer: ZoomLayer::Stack,
    });
    if let Some(a) = shell.process_touch(TouchEvent::Tick { now_ms: 2_500 }) {
        recognized_actions.push(a);
    }
    let _ = shell.process_touch(TouchEvent::Up {
        pointer_id: 1,
        x_px: 200,
        y_px: 620,
        timestamp_ms: 2_700,
    });

    // 4. SwipeUpCast from the hand tray.
    let _ = shell.process_touch(TouchEvent::Down {
        pointer_id: 1,
        x_px: 580,
        y_px: 2_100,
        timestamp_ms: 3_000,
        target_id: "hand-lightning".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    let _ = shell.process_touch(TouchEvent::Move {
        pointer_id: 1,
        x_px: 585,
        y_px: 1_850,
        timestamp_ms: 3_120,
    });
    if let Some(a) = shell.process_touch(TouchEvent::Up {
        pointer_id: 1,
        x_px: 590,
        y_px: 1_780,
        timestamp_ms: 3_160,
    }) {
        recognized_actions.push(a);
    }

    // 5. TwoFingerPinchZoom on the stack layer.
    let _ = shell.process_touch(TouchEvent::Down {
        pointer_id: 1,
        x_px: 150,
        y_px: 600,
        timestamp_ms: 4_000,
        target_id: "stack-zone".to_owned(),
        layer: ZoomLayer::Stack,
    });
    let _ = shell.process_touch(TouchEvent::Down {
        pointer_id: 2,
        x_px: 250,
        y_px: 600,
        timestamp_ms: 4_020,
        target_id: "stack-zone".to_owned(),
        layer: ZoomLayer::Stack,
    });
    if let Some(a) = shell.process_touch(TouchEvent::Move {
        pointer_id: 2,
        x_px: 330,
        y_px: 600,
        timestamp_ms: 4_100,
    }) {
        recognized_actions.push(a);
    }
    let _ = shell.process_touch(TouchEvent::Up {
        pointer_id: 2,
        x_px: 330,
        y_px: 600,
        timestamp_ms: 4_150,
    });

    // 6. Phase Ring hit-test right-handed then mirrored left-handed.
    let rh_zone = shell.phase_ring.zones[2];
    let right_handed_hit = shell
        .phase_ring
        .hit_test(rh_zone.center_x_px, rh_zone.center_y_px);
    let _ = shell.set_handedness(Handedness::LeftHanded);
    let lh_zone = shell.phase_ring.zones[2];
    let left_handed_hit = shell
        .phase_ring
        .hit_test(lh_zone.center_x_px, lh_zone.center_y_px);

    // 7. Walk through all remaining responsive breakpoints.
    for vp in [
        ViewportMetrics::phone_landscape_default(),
        ViewportMetrics::tablet_default(),
        ViewportMetrics::foldable_unfolded_default(),
    ] {
        let _ = shell.resize_viewport(vp);
        breakpoints_verified.push(shell.layout.breakpoint);
    }

    // 8. Thermal spike downgrade and dwell-gated stepwise recovery.
    let mut thermal_transitions = Vec::new();
    let samples = [
        PowerInput {
            battery_pct: 85,
            charging: false,
            low_power_os_flag: false,
            temperature_deci_c: 410,
            device_max_refresh_hz: 120,
            now_ms: 10_000,
        },
        PowerInput {
            battery_pct: 84,
            charging: false,
            low_power_os_flag: false,
            temperature_deci_c: 460,
            device_max_refresh_hz: 120,
            now_ms: 11_000,
        },
        PowerInput {
            battery_pct: 84,
            charging: false,
            low_power_os_flag: false,
            temperature_deci_c: 350,
            device_max_refresh_hz: 120,
            now_ms: 12_000,
        },
        PowerInput {
            battery_pct: 84,
            charging: false,
            low_power_os_flag: false,
            temperature_deci_c: 350,
            device_max_refresh_hz: 120,
            now_ms: 17_500,
        },
        PowerInput {
            battery_pct: 84,
            charging: false,
            low_power_os_flag: false,
            temperature_deci_c: 350,
            device_max_refresh_hz: 120,
            now_ms: 23_000,
        },
    ];
    for sample in samples {
        if let Ok(Some(tx)) = shell.update_power(sample) {
            thermal_transitions.push(tx);
        }
    }

    let state_digest = shell.state_digest();
    let json_round_trip_ok = shell
        .to_json()
        .and_then(|j| MobileTouchShell::from_json(&j))
        .is_ok_and(|restored| restored == shell && restored.state_digest() == state_digest);

    MobileTouchShellShowcase {
        breakpoints_verified,
        recognized_actions,
        right_handed_hit,
        left_handed_hit,
        thermal_transitions,
        final_battlefield_zoom_bps: shell.gesture_fsm.zoom.battlefield_bps,
        final_stack_zoom_bps: shell.gesture_fsm.zoom.stack_bps,
        final_pacer_mode: shell.frame_pacer.current_mode,
        json_round_trip_ok,
        state_digest,
    }
}

/// Returns [`showcase_mobile_touch_shell`] formatted as deterministic pretty JSON.
#[must_use]
pub fn showcase_mobile_touch_shell_json() -> String {
    serde_json::to_string_pretty(&showcase_mobile_touch_shell()).unwrap_or_default()
}

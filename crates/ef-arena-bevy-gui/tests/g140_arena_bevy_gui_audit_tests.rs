#![forbid(unsafe_code)]

use bevy_kinetic_ui::{CameraShot, KineticThemeStyle};
use ef_arena_bevy_gui::{
    AutoPassSeatSnapshot, G126_MAX_SEAT_SNAPSHOTS, G126LiveSettingsAutopassState,
    MAX_PENDING_SFX_EVENTS, MenuStageCameraState, MenuStageScreen, UpdateG126LiveSettingsCommand,
    camera_shot_to_world_pose, compute_stage_rig,
};

#[test]
fn camera_shot_to_world_pose_sanitizes_nan_and_infinity() {
    let bad_shot = CameraShot {
        orbit_yaw_deg: f32::NAN,
        pitch_deg: f32::NAN,
        roll_deg: 0.0,
        fov_deg: 42.0,
        focus_distance: f32::INFINITY,
        subject_screen_offset_x: f32::NEG_INFINITY,
    };
    let (pos, target) = camera_shot_to_world_pose(bad_shot);
    assert!(pos.iter().all(|v| v.is_finite()));
    assert!(target.iter().all(|v| v.is_finite()));
    assert_eq!(target, [0.0, 1.0, 0.0]);
    assert!((pos[2] - 0.25).abs() < 1e-4);
}

#[test]
fn compute_stage_rig_caps_extreme_and_negative_elapsed_time() {
    let huge = compute_stage_rig(
        MenuStageScreen::Lapidary,
        KineticThemeStyle::StickerOrbit,
        false,
        f32::MAX,
    );
    assert!(huge.is_valid());

    let negative = compute_stage_rig(
        MenuStageScreen::Home,
        KineticThemeStyle::PunkCutout,
        false,
        -42.0,
    );
    let zero = compute_stage_rig(
        MenuStageScreen::Home,
        KineticThemeStyle::PunkCutout,
        false,
        0.0,
    );
    assert_eq!(negative, zero);
}

#[test]
fn stage_camera_state_recovers_corrupt_elapsed_and_bounds_pending_sfx() {
    let mut state = MenuStageCameraState::new(KineticThemeStyle::StickerOrbit, false);
    state.elapsed_secs = f32::NAN;
    let frame = state.step_frame(KineticThemeStyle::StickerOrbit, false, 1.0 / 60.0);
    assert!(frame.is_finite());
    assert!(state.elapsed_secs.is_finite());
    assert!(state.elapsed_secs > 0.0);

    for step in 0..(MAX_PENDING_SFX_EVENTS + 40) {
        let next = if step % 2 == 0 {
            MenuStageScreen::Decks
        } else {
            MenuStageScreen::Home
        };
        let _ = state.request_screen(next);
    }
    let drained = state.drain_sfx();
    assert!(drained.len() <= MAX_PENDING_SFX_EVENTS);
}

#[test]
fn g126_seat_snapshots_are_capped_in_commands_and_deserialized_state() {
    let mut state = G126LiveSettingsAutopassState::default();
    let oversized: Vec<AutoPassSeatSnapshot> = (0..(G126_MAX_SEAT_SNAPSHOTS + 25))
        .map(|i| AutoPassSeatSnapshot {
            seat_id: (i % 4) as u8,
            is_priority_holder: i == 0,
            legal_action_count: 0,
            has_stack_interrupt: false,
        })
        .collect();
    state.apply_command(&UpdateG126LiveSettingsCommand {
        seat_snapshots: Some(oversized.clone()),
        ..UpdateG126LiveSettingsCommand::default()
    });
    assert_eq!(state.seat_snapshots.len(), G126_MAX_SEAT_SNAPSHOTS);
    assert_eq!(state.seat_decisions.len(), G126_MAX_SEAT_SNAPSHOTS);

    // Tampered deserialized state exceeding the cap is truncated on evaluation.
    state.seat_snapshots = oversized;
    state.evaluate_all_seats();
    let _ = state.recompute_digest();
    assert_eq!(state.seat_snapshots.len(), G126_MAX_SEAT_SNAPSHOTS);
    assert_eq!(state.seat_decisions.len(), G126_MAX_SEAT_SNAPSHOTS);
}

#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::asset::Assets;
use bevy::camera::Camera3d;
use bevy::pbr::StandardMaterial;
use ef_arena_board_presets::{
    ArenaBoardCameraRig, ArenaTokenStackNode, ArenaZoneAnchor, BoardPresetMaterialPalette,
    BoardPresetsBevyPlugin, BoardPresetsState, CameraPreset, RotateBoardViewerEvent,
    SetBoardPresetEvent,
};

#[test]
fn plugin_spawns_camera_rig_and_zone_anchors_headless() {
    let mut app = App::new();
    app.add_plugins(BoardPresetsBevyPlugin);
    app.update();

    let rig_count = app
        .world_mut()
        .query::<(&Camera3d, &ArenaBoardCameraRig)>()
        .iter(app.world())
        .count();
    assert_eq!(rig_count, 1);

    let zone_count = app
        .world_mut()
        .query::<&ArenaZoneAnchor>()
        .iter(app.world())
        .count();
    let expected_zones: usize = app
        .world()
        .resource::<BoardPresetsState>()
        .active_plan
        .seat_layouts
        .iter()
        .map(|s| s.zones.len())
        .sum();
    assert_eq!(zone_count, expected_zones);
}

#[test]
fn preset_switch_and_viewer_rotation_update_rig_and_pbr_palette() {
    let mut app = App::new();
    app.init_resource::<Assets<StandardMaterial>>();
    app.add_plugins(BoardPresetsBevyPlugin);
    app.update();

    let initial_mat = app
        .world()
        .resource::<BoardPresetMaterialPalette>()
        .battlefield_mat
        .clone();
    assert!(initial_mat.is_some());

    app.world_mut().write_message(SetBoardPresetEvent {
        preset: CameraPreset::Commander2x2,
        seat_count: 4,
    });
    app.world_mut()
        .write_message(RotateBoardViewerEvent { viewer_seat: 2 });
    app.update();

    let state = app.world().resource::<BoardPresetsState>();
    assert_eq!(state.active_plan.preset, CameraPreset::Commander2x2);
    assert_eq!(state.active_plan.seat_count, 4);
    assert_eq!(state.active_plan.viewer_seat, 2);
    assert!(state.last_error.is_none());
    assert!(state.sync_count >= 1);

    let palette = app.world().resource::<BoardPresetMaterialPalette>();
    assert_eq!(palette.active_preset, Some(CameraPreset::Commander2x2));
    assert!(palette.land_mat.is_some());
    assert!(palette.token_mat.is_some());

    let rig = app
        .world_mut()
        .query::<&ArenaBoardCameraRig>()
        .single(app.world())
        .expect("single camera rig");
    assert_eq!(rig.preset, CameraPreset::Commander2x2);
    assert_eq!(rig.viewer_seat, 2);

    // Invalid rotation fails closed without panicking.
    app.world_mut()
        .write_message(RotateBoardViewerEvent { viewer_seat: 9 });
    app.update();
    assert!(
        app.world()
            .resource::<BoardPresetsState>()
            .last_error
            .is_some()
    );

    let tokens = app
        .world_mut()
        .query::<&ArenaTokenStackNode>()
        .iter(app.world())
        .count();
    assert_eq!(tokens, 0);
}

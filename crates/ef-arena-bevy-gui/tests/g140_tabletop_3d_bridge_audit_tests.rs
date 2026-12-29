#![forbid(unsafe_code)]

const BRIDGE_SRC: &str = include_str!("../src/tabletop_3d_bridge.rs");

#[test]
fn tabletop_3d_bridge_is_pure_ascii_and_clean_room_safe() {
    assert!(
        BRIDGE_SRC.is_ascii(),
        "tabletop_3d_bridge.rs must remain 100% pure ASCII"
    );
    assert!(!BRIDGE_SRC.contains("unsafe "));
    assert!(!BRIDGE_SRC.contains('\u{2014}'));
    let gated = std::str::from_utf8(&[0x6e, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78]).expect("utf8");
    assert!(!BRIDGE_SRC.to_ascii_lowercase().contains(gated));
    let dab = std::str::from_utf8(&[0x44, 0x41, 0x42, 0x2d]).expect("utf8");
    assert!(!BRIDGE_SRC.contains(dab));
}

#[test]
fn tabletop_3d_bridge_enforces_camera_tonemap_nonfinite_and_b0004_contracts() {
    // Camera framing: adaptive 4-seat overview positioned above the board.
    assert!(BRIDGE_SRC.contains("rig.viewport_mode = TableViewportMode::CommanderAdaptiveSeats;"));
    assert!(BRIDGE_SRC.contains("rig.focus_target = CameraFocusTarget::Overview;"));
    assert!(BRIDGE_SRC.contains("rig.current_eye = [0.0, 9.8, 12.6];"));
    assert!(BRIDGE_SRC.contains("rig.target_eye = [0.0, 9.8, 12.6];"));
    assert!(BRIDGE_SRC.contains("rig.current_look_at = [0.0, 0.15, -0.35];"));
    assert!(BRIDGE_SRC.contains("rig.target_look_at = [0.0, 0.15, -0.35];"));

    // AcesFitted fallback avoids missing ktx2 LUT magenta output on Tabletop3dCamera.
    assert!(BRIDGE_SRC.contains("if tm != Some(&Tonemapping::AcesFitted)"));
    assert!(BRIDGE_SRC.contains("commands.entity(cam_entity).insert(Tonemapping::AcesFitted);"));

    // Non-finite delta time, slab position, and elevation guards are wired in sync.
    assert!(!BRIDGE_SRC.contains("time.delta_secs().clamp("));
    assert!(BRIDGE_SRC.contains("time_step.dt_secs = sanitize_dt_secs(time.delta_secs());"));
    assert!(BRIDGE_SRC.contains("let safe_pos = sanitize_slab_pos(slab.pos);"));
    assert!(BRIDGE_SRC.contains("let safe_elevation = sanitize_elevation(slab.elevation);"));
    assert!(BRIDGE_SRC.contains("Transform::from_xyz(safe_pos[0], safe_pos[1], safe_pos[2])"));

    // Stale entity despawn keeps Tabletop3dSyncIndex leak-free.
    assert!(BRIDGE_SRC.contains("sync_index.entities_by_object.remove(&key)"));
    assert!(BRIDGE_SRC.contains("commands.entity(entity).despawn();"));

    // B0004 hygiene: bridge never attaches Bevy UI Node/Text/Button children onto 3D roots.
    assert!(!BRIDGE_SRC.contains("with_children"));
    assert!(!BRIDGE_SRC.contains("ChildOf("));
}

#[cfg(feature = "native-window")]
#[test]
fn tabletop_3d_bridge_sync_inserts_aces_tonemap_and_finite_transforms() {
    use bevy::app::{App, Update};
    use bevy::core_pipeline::tonemapping::Tonemapping;
    use bevy::prelude::Transform;
    use ef_arena_bevy_gui::desktop_hub::DesktopModeHubResource;
    use ef_arena_bevy_gui::g76_ux::G76UxResource;
    use ef_arena_bevy_gui::plugin::{ArenaGuiLaunchConfig, ArenaGuiSessionResource};
    use ef_arena_bevy_gui::tabletop_3d_bridge::{
        Tabletop3dSyncIndex, sync_tabletop_3d_from_session,
    };
    use ef_bevy_renderer::pbr_bridge::{
        Table3dTargetingArcQueue, Table3dZoneTowers, Tabletop3dCamera,
    };
    use ef_bevy_table_3d::{Card3dEntity, RuntimeTimeStep};

    let mut app = App::new();
    app.init_resource::<RuntimeTimeStep>()
        .insert_resource(ArenaGuiSessionResource::new(ArenaGuiLaunchConfig::default()))
        .init_resource::<DesktopModeHubResource>()
        .init_resource::<G76UxResource>()
        .init_resource::<Table3dZoneTowers>()
        .init_resource::<Table3dTargetingArcQueue>()
        .init_resource::<Tabletop3dSyncIndex>()
        .add_systems(Update, sync_tabletop_3d_from_session);

    let cam = app
        .world_mut()
        .spawn((Tabletop3dCamera, Tonemapping::TonyMcMapface))
        .id();

    app.update();

    assert_eq!(
        app.world().entity(cam).get::<Tonemapping>(),
        Some(&Tonemapping::AcesFitted)
    );

    let mut cards = app.world_mut().query::<(&Card3dEntity, &Transform)>();
    let mut count = 0usize;
    for (_card, tf) in cards.iter(app.world()) {
        assert!(tf.translation.is_finite());
        assert!(tf.scale.is_finite());
        assert!(tf.rotation.is_finite());
        count += 1;
    }
    assert!(count > 0, "expected showcase slabs to spawn");
}

#![forbid(unsafe_code)]

//! Audit regression tests for `kinetic_foreground`:
//! non-finite animation/progress self-healing, `snap_to_rest` NaN safety,
//! bounded `pending_sfx` queue, reduced-motion / 0 ms skip invariants,
//! watermark placement guards, and `B0004` UI hierarchy hygiene.

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::world::World;
use bevy::ui::{Node, Val};
use bevy_kinetic_ui::{KineticThemeStyle, MotionMode, UiSfxEvent, UiSfxKind};
use ef_arena_bevy_gui::kinetic_foreground::{
    KineticControlRole, KineticForegroundState, KineticPanelRole, KineticSlashPlate,
    KineticSpringControl, KineticWipeOverlayMarker, MAX_KINETIC_OFFSET_PX,
    MAX_KINETIC_ROTATION_DEG, MAX_KINETIC_SPRING_SCALE, MAX_PENDING_SFX, MIN_KINETIC_SPRING_SCALE,
    kinetic_ghost_placement, kinetic_sfx_to_audio_cue_spec, spawn_kinetic_callout_rail,
    spawn_kinetic_ghost_layer, spawn_kinetic_slash_plate, spawn_kinetic_starburst_strip,
    spawn_kinetic_theme_controls, spawn_kinetic_wipe_overlay,
};

#[test]
fn non_finite_foreground_state_self_heals_on_tick_and_renders_finite_ui() {
    let mut fg = KineticForegroundState::new(KineticThemeStyle::PunkCutout, false);
    fg.elapsed_secs = f32::NAN;
    fg.wipe_raw_progress = f32::INFINITY;
    fg.wipe_progress = f32::NAN;
    fg.slash_sweep_progress = f32::NEG_INFINITY;
    fg.wipe_angle_deg = f32::NAN;

    fg.tick(f32::NAN);
    assert!(fg.is_finite());
    assert_eq!(fg.elapsed_secs, 0.0);
    assert_eq!(fg.wipe_raw_progress, 1.0);
    assert_eq!(fg.wipe_progress, 1.0);
    assert_eq!(fg.slash_sweep_progress, 1.0);
    assert_eq!(fg.wipe_angle_deg, 0.0);

    // Also verify spawn helpers produce strictly finite widths even with raw NaN fields.
    fg.wipe_progress = f32::NAN;
    fg.slash_sweep_progress = f32::NAN;
    let mut world = World::new();
    let root = world.spawn(Node::default()).id();
    world.commands().entity(root).with_children(|parent| {
        spawn_kinetic_wipe_overlay(parent, &fg);
        spawn_kinetic_slash_plate(parent, KineticPanelRole::MainMenuShell, &fg, true);
    });
    world.flush();

    let mut wipe_q = world.query::<(&KineticWipeOverlayMarker, &Node)>();
    for (_, node) in wipe_q.iter(&world) {
        if let Val::Percent(w) = node.width {
            assert!(w.is_finite() && (0.0..=100.0).contains(&w));
        }
    }
    let mut slash_q = world.query::<(&KineticSlashPlate, &Node)>();
    for (_, node) in slash_q.iter(&world) {
        if let Val::Percent(w) = node.width {
            assert!(w.is_finite() && (0.0..=100.0).contains(&w));
        }
    }
}

#[test]
fn spring_snap_to_rest_sanitizes_nan_targets_and_sfx_queue_caps() {
    let preset = KineticThemeStyle::StickerOrbit.preset();
    let mut ctrl =
        KineticSpringControl::for_preset(KineticControlRole::PrimaryCta, &preset, true, f32::NAN);
    assert_eq!(ctrl.pan, 0.0);

    ctrl.scale.target = f32::NAN;
    ctrl.offset_x.target = f32::INFINITY;
    ctrl.tilt_deg.target = f32::NEG_INFINITY;
    ctrl.snap_to_rest();

    assert!(ctrl.is_finite());
    assert_eq!(ctrl.scale.value, 1.0);
    assert_eq!(ctrl.offset_x.value, 0.0);
    assert_eq!(ctrl.tilt_deg.value, 0.0);

    let tf = ctrl.to_ui_transform(MotionMode::Standard);
    assert!(
        (MIN_KINETIC_SPRING_SCALE..=MAX_KINETIC_SPRING_SCALE).contains(&tf.scale.x)
            && tf.scale.x.is_finite()
    );
    if let Val::Px(ox) = tf.translation.x {
        assert!(ox.abs() <= MAX_KINETIC_OFFSET_PX && ox.is_finite());
    }
    assert!(tf.rotation.cos.is_finite() && tf.rotation.sin.is_finite());
    assert!(ctrl.tilt_deg.value.abs() <= MAX_KINETIC_ROTATION_DEG);

    // Non-finite SFX event pan/intensity sanitize cleanly.
    let spec = kinetic_sfx_to_audio_cue_spec(UiSfxEvent {
        kind: UiSfxKind::HoverTick,
        pan: f32::NAN,
        intensity: f32::INFINITY,
    });
    assert!(spec.pan.is_finite() && (-1.0..=1.0).contains(&spec.pan));
    assert!(spec.linear_gain.is_finite() && (0.0..=1.0).contains(&spec.linear_gain));

    // Pending SFX queue caps strictly at MAX_PENDING_SFX.
    let mut fg = KineticForegroundState::new(KineticThemeStyle::PunkCutout, false);
    for _ in 0..(MAX_PENDING_SFX + 25) {
        fg.trigger_hover_sfx(0.0);
    }
    assert_eq!(fg.sfx_counts.hover_tick, (MAX_PENDING_SFX + 25) as u64);
    assert_eq!(fg.drain_sfx().len(), MAX_PENDING_SFX);
}

#[test]
fn reduced_motion_skip_watermarks_and_ui_hierarchy_have_zero_b0004() {
    let mut fg = KineticForegroundState::new(KineticThemeStyle::PunkCutout, false);
    fg.trigger_confirm_sfx(0.0);
    assert!(fg.is_flash_active());
    fg.set_reduced_motion(true);
    assert!(!fg.is_flash_active());
    assert!(fg.is_wipe_settled());
    assert_eq!(fg.flash_frames_remaining, 0);

    let lobby_p = kinetic_ghost_placement(KineticPanelRole::LobbyShell);
    let deck_p = kinetic_ghost_placement(KineticPanelRole::DeckbuilderHeader);
    for p in [lobby_p, deck_p] {
        assert_eq!(p.left_px, None);
        assert_eq!(p.top_px, None);
        assert!(p.right_px.is_some_and(|r| r >= 16.0));
        assert!(p.bottom_px.is_some_and(|b| b >= 12.0));
        assert!(p.max_opacity <= 0.08);
    }

    let mut world = World::new();
    let root = world.spawn(Node::default()).id();
    world.commands().entity(root).with_children(|parent| {
        spawn_kinetic_theme_controls(parent, &fg);
        spawn_kinetic_starburst_strip(parent, &fg);
        spawn_kinetic_callout_rail(parent, &fg);
        spawn_kinetic_ghost_layer(parent, KineticPanelRole::LobbyShell, "POD LOBBY", &fg);
        spawn_kinetic_ghost_layer(
            parent,
            KineticPanelRole::DeckbuilderHeader,
            "DECKBUILDER",
            &fg,
        );
    });
    world.flush();

    let mut parent_q = world.query::<(Entity, &Children)>();
    for (entity, _) in parent_q.iter(&world) {
        assert!(
            world.entity(entity).contains::<Node>(),
            "entity {entity:?} has Children without Node (B0004 risk)"
        );
    }
}

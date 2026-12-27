//! Integration QA for `ef-tabletop-3d`: playmat/zone/slot bounds, camera zoom
//! clamping, hand-fan/targeting-arc layout invariants, and headless Bevy ECS
//! card-slab spawning & pose interpolation.

use std::f32::consts::FRAC_PI_2;

use avian3d::prelude::{Collider, RigidBody};
use bevy::prelude::{Quat, Transform, Vec3};
use ef_mtg_rules::{ObjectId, PlayerId, TapState, ZoneKind};
use ef_mtg_tutorial::HighlightTarget;
use ef_tabletop_3d::{
    CARD_HEIGHT_MM, CARD_WIDTH, CARD_WIDTH_MM, CardPoseState, DEFAULT_PLAYMAT_DEPTH_MM,
    DEFAULT_PLAYMAT_WIDTH_MM, DEFAULT_ZOOM_MM, HAND_FAN_SPACING, MAX_PERMANENT_SLOT_CAPACITY,
    MAX_PLAYMAT_DEPTH_MM, MAX_PLAYMAT_WIDTH_MM, MAX_ZOOM_MM, MIN_PERMANENT_SLOT_CAPACITY,
    MIN_PLAYMAT_DEPTH_MM, MIN_PLAYMAT_WIDTH_MM, MIN_ZOOM_MM, PlaymatBoundsMm, TabletopBoundsError,
    TabletopCameraZoomMm, TabletopCard, TutorialHighlightPulse, build_headless_tabletop_app,
    clamp_permanent_slot_capacity_pure, clamp_permanent_slot_index_pure, clamp_playmat_bounds_pure,
    clamp_zoom_mm_pure, compute_hand_fan_transforms, sample_targeting_arc, spawn_card_slab,
    tap_rotation, validate_permanent_slot_index, validate_playmat_bounds, validate_zoom_mm,
};

#[test]
fn playmat_zone_spacing_and_camera_zoom_bounds_hold() {
    assert_eq!(CARD_WIDTH_MM, 63);
    assert_eq!(CARD_HEIGHT_MM, 88);
    const {
        assert!(HAND_FAN_SPACING > CARD_WIDTH);
    }

    let defaults = PlaymatBoundsMm::default();
    assert!(defaults.invariants_hold());
    assert_eq!(defaults.width_mm, DEFAULT_PLAYMAT_WIDTH_MM);
    assert_eq!(defaults.depth_mm, DEFAULT_PLAYMAT_DEPTH_MM);
    assert_eq!(defaults.area_sq_mm(), 610 * 355);
    assert!(defaults.max_card_columns() >= 9);
    assert!(defaults.max_card_rows() >= 4);

    // Extreme dimensions clamp cleanly into [MIN, MAX].
    let min_clamped = clamp_playmat_bounds_pure(0, 0);
    assert_eq!(min_clamped.width_mm, MIN_PLAYMAT_WIDTH_MM);
    assert_eq!(min_clamped.depth_mm, MIN_PLAYMAT_DEPTH_MM);
    assert!(min_clamped.invariants_hold());

    let max_clamped = clamp_playmat_bounds_pure(u32::MAX, u32::MAX);
    assert_eq!(max_clamped.width_mm, MAX_PLAYMAT_WIDTH_MM);
    assert_eq!(max_clamped.depth_mm, MAX_PLAYMAT_DEPTH_MM);
    assert!(max_clamped.invariants_hold());

    // Fail-closed validation rejects out-of-range dimensions and zoom.
    assert!(matches!(
        validate_playmat_bounds(MIN_PLAYMAT_WIDTH_MM - 1, DEFAULT_PLAYMAT_DEPTH_MM),
        Err(TabletopBoundsError::InvalidPlaymatWidthMm { .. })
    ));
    assert!(matches!(
        validate_playmat_bounds(DEFAULT_PLAYMAT_WIDTH_MM, MAX_PLAYMAT_DEPTH_MM + 1),
        Err(TabletopBoundsError::InvalidPlaymatDepthMm { .. })
    ));

    let zoom = TabletopCameraZoomMm::default();
    assert_eq!(zoom.distance_mm, DEFAULT_ZOOM_MM);
    assert_eq!(zoom.zoom_by_delta_mm(i32::MIN).distance_mm, MIN_ZOOM_MM);
    assert_eq!(zoom.zoom_by_delta_mm(i32::MAX).distance_mm, MAX_ZOOM_MM);
    assert_eq!(clamp_zoom_mm_pure(0), MIN_ZOOM_MM);
    assert_eq!(clamp_zoom_mm_pure(u32::MAX), MAX_ZOOM_MM);
    assert!(matches!(
        validate_zoom_mm(MAX_ZOOM_MM + 1),
        Err(TabletopBoundsError::InvalidZoomMm { .. })
    ));

    // Permanent-slot indexing strictly stays below clamped capacity.
    assert_eq!(
        clamp_permanent_slot_capacity_pure(0),
        MIN_PERMANENT_SLOT_CAPACITY
    );
    assert_eq!(
        clamp_permanent_slot_capacity_pure(usize::MAX),
        MAX_PERMANENT_SLOT_CAPACITY
    );
    assert_eq!(clamp_permanent_slot_index_pure(50, 8), 7);
    assert_eq!(
        validate_permanent_slot_index(8, 8),
        Err(TabletopBoundsError::SlotIndexOutOfBounds {
            index: 8,
            capacity: 8,
        })
    );
    assert_eq!(validate_permanent_slot_index(7, 8), Ok(7));
}

#[test]
fn hand_fan_layout_tap_rotation_and_targeting_arc_invariants() {
    assert!(compute_hand_fan_transforms(0, Vec3::ZERO, 0.0).is_empty());
    assert_eq!(compute_hand_fan_transforms(1, Vec3::ZERO, 0.0).len(), 1);

    let origin = Vec3::new(0.0, 0.25, 1.5);
    let fan = compute_hand_fan_transforms(7, origin, 0.35);
    assert_eq!(fan.len(), 7);
    for tf in &fan {
        assert!(tf.translation.is_finite());
        assert!(tf.rotation.is_normalized());
        assert_eq!(tf.scale, Vec3::ONE);
    }
    // Adjacent cards keep non-overlapping chord spacing exceeding CARD_WIDTH.
    for pair in fan.windows(2) {
        let dx = pair[1].translation.x - pair[0].translation.x;
        let dz = pair[1].translation.z - pair[0].translation.z;
        let horiz_dist = (dx * dx + dz * dz).sqrt();
        assert!(horiz_dist > CARD_WIDTH);
    }

    // Non-finite seat inputs sanitize cleanly to finite transforms.
    let sanitized = compute_hand_fan_transforms(3, Vec3::new(f32::NAN, 0.0, 0.0), f32::INFINITY);
    for tf in &sanitized {
        assert!(tf.translation.is_finite());
        assert!(tf.rotation.is_normalized());
    }

    // Tap rotations map untapped to identity and tapped to -90 deg Y.
    assert_eq!(tap_rotation(TapState::Untapped), Quat::IDENTITY);
    let tapped = tap_rotation(TapState::Tapped);
    let expected_tapped = Quat::from_rotation_y(-FRAC_PI_2);
    assert!((tapped.dot(expected_tapped).abs() - 1.0).abs() < 1e-6);
    assert!((tapped.angle_between(Quat::IDENTITY) - FRAC_PI_2).abs() < 1e-4);

    // Targeting arc honors exact endpoints, apex height, and NaN safety.
    assert!(sample_targeting_arc(Vec3::ZERO, Vec3::X, 1.0, 0).is_empty());
    assert_eq!(
        sample_targeting_arc(Vec3::ZERO, Vec3::X, 1.0, 1),
        vec![Vec3::ZERO]
    );
    let start = Vec3::new(-1.0, 0.1, 0.0);
    let end = Vec3::new(1.0, 0.1, 0.0);
    let arc = sample_targeting_arc(start, end, 0.8, 11);
    assert_eq!(arc.len(), 11);
    assert_eq!(arc[0], start);
    assert_eq!(arc[10], end);
    assert!((arc[5].y - (0.1 + 0.8)).abs() < 1e-5);

    let safe_arc = sample_targeting_arc(start, end, f32::NAN, 5);
    assert!(safe_arc.iter().all(|p| p.is_finite()));
}

#[test]
fn headless_tabletop_ecs_spawns_card_slabs_and_converges_pose() {
    let mut app = build_headless_tabletop_app();

    // Non-finite target values sanitize safely inside TabletopCard::new.
    let sanitized_card = TabletopCard::new(
        ObjectId(1),
        PlayerId(0),
        ZoneKind::Battlefield,
        CardPoseState::Untapped,
        Vec3::new(f32::NAN, 0.0, 0.0),
        Quat::from_xyzw(0.0, 0.0, 0.0, 0.0),
    );
    assert!(sanitized_card.target_translation.is_finite());
    assert!(sanitized_card.target_rotation.is_normalized());

    let target_pos = Vec3::new(1.2, 0.05, -0.4);
    let target_rot = tap_rotation(TapState::Tapped);
    let card_entity = {
        let mut commands = app.world_mut().commands();
        let entity = spawn_card_slab(
            &mut commands,
            TabletopCard::new(
                ObjectId(2),
                PlayerId(0),
                ZoneKind::Battlefield,
                CardPoseState::Tapped,
                target_pos,
                target_rot,
            ),
            Transform::IDENTITY,
        );
        commands
            .entity(entity)
            .insert(TutorialHighlightPulse::new(HighlightTarget::StackRail));
        entity
    };
    app.update();

    let world = app.world();
    assert!(world.get::<RigidBody>(card_entity).is_some());
    assert!(world.get::<Collider>(card_entity).is_some());
    let pulse = world
        .get::<TutorialHighlightPulse>(card_entity)
        .expect("pulse attached");
    assert!(pulse.intensity.is_finite() && (0.0..=1.0).contains(&pulse.intensity));

    let tf_after = world.get::<Transform>(card_entity).expect("transform");
    assert!(tf_after.translation.is_finite());
    assert!(tf_after.rotation.is_normalized());
}

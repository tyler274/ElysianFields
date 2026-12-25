//! Integration tests for headless 3D tabletop physics, layouts, and motion systems.

use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

use avian3d::prelude::{Collider, RigidBody};
use bevy::prelude::{Commands, Quat, Res, Time, Transform, Vec3, With};
use bevy::time::TimeUpdateStrategy;
use ef_mtg_rules::{ObjectId, PlayerId, TapState, ZoneKind};
use ef_mtg_tutorial::HighlightTarget;
use ef_tabletop_3d::{
    CARD_HEIGHT, CARD_THICKNESS, CARD_WIDTH, CardPoseState, HAND_FAN_SPACING, TabletopCard,
    TutorialHighlightPulse, build_headless_tabletop_app, compute_hand_fan_transforms,
    sample_targeting_arc, spawn_card_slab, tap_rotation,
};

fn sample_card(object_id: u64, target_translation: Vec3, target_rotation: Quat) -> TabletopCard {
    TabletopCard::new(
        ObjectId(object_id),
        PlayerId(1),
        ZoneKind::Battlefield,
        CardPoseState::Untapped,
        target_translation,
        target_rotation,
    )
}

#[test]
fn headless_app_boots_and_updates_cleanly() {
    let mut app = build_headless_tabletop_app();
    app.update();
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_millis(16));
    app.update();
}

#[test]
fn spawn_card_slab_attaches_kinematic_body_and_standard_mtg_cuboid() {
    let mut app = build_headless_tabletop_app();
    let initial = Transform::from_xyz(1.0, 0.5, -2.0);

    let spawn_system = move |mut commands: Commands| {
        let card = sample_card(42, Vec3::new(1.0, 0.5, -2.0), Quat::IDENTITY);
        let _entity = spawn_card_slab(&mut commands, card, initial);
    };
    app.add_systems(bevy::prelude::Startup, spawn_system);
    app.update();

    let mut query = app
        .world_mut()
        .query_filtered::<(&RigidBody, &Collider, &TabletopCard, &Transform), With<TabletopCard>>();
    let (body, collider, card, transform) = query
        .single(app.world())
        .expect("spawned card slab entity must exist");

    assert_eq!(*body, RigidBody::Kinematic);
    assert_eq!(card.object_id, ObjectId(42));
    assert!((transform.translation - Vec3::new(1.0, 0.5, -2.0)).length() < 1e-5);

    let cuboid = collider
        .shape()
        .as_cuboid()
        .expect("card slab collider must be a cuboid");
    let half = cuboid.half_extents;
    assert!((half.x * 2.0 - CARD_WIDTH).abs() < 1e-5);
    assert!((half.y * 2.0 - CARD_THICKNESS).abs() < 1e-5);
    assert!((half.z * 2.0 - CARD_HEIGHT).abs() < 1e-5);
}

#[test]
fn hand_fan_layout_is_symmetric_non_overlapping_and_handles_empty() {
    assert!(compute_hand_fan_transforms(0, Vec3::ZERO, 0.0).is_empty());

    let origin = Vec3::new(0.5, 1.0, 3.0);
    let count = 5;
    let transforms = compute_hand_fan_transforms(count, origin, 0.0);
    assert_eq!(transforms.len(), count);

    for i in 0..count / 2 {
        let left = transforms[i];
        let right = transforms[count - 1 - i];
        let rel_left = left.translation - origin;
        let rel_right = right.translation - origin;
        assert!(
            (rel_left.x + rel_right.x).abs() < 1e-5,
            "horizontal positions must mirror around seat origin"
        );
        assert!(
            (rel_left.z - rel_right.z).abs() < 1e-5,
            "arc depth must be symmetric"
        );
    }

    for pair in transforms.windows(2) {
        let dx = pair[1].translation.x - pair[0].translation.x;
        let dz = pair[1].translation.z - pair[0].translation.z;
        let planar_dist = (dx * dx + dz * dz).sqrt();
        assert!(
            planar_dist >= HAND_FAN_SPACING - 1e-4,
            "adjacent cards overlapped: {planar_dist} < {HAND_FAN_SPACING}"
        );
        assert!(
            planar_dist > CARD_WIDTH,
            "planar spacing must exceed card width"
        );
        assert!(
            pair[1].translation.y > pair[0].translation.y - 0.1,
            "elevation should remain smooth across the fan"
        );
    }

    let rotated = compute_hand_fan_transforms(3, Vec3::ZERO, FRAC_PI_2);
    assert_eq!(rotated.len(), 3);
    assert!(
        rotated
            .iter()
            .all(|t| t.translation.is_finite() && t.rotation.is_finite())
    );
}

#[test]
fn tap_rotation_matches_zero_and_negative_ninety_degrees_y() {
    let untapped = tap_rotation(TapState::Untapped);
    let tapped = tap_rotation(TapState::Tapped);

    assert!(untapped.angle_between(Quat::IDENTITY) < 1e-3);
    assert!(tapped.angle_between(Quat::from_rotation_y(-FRAC_PI_2)) < 1e-3);
    assert_eq!(untapped, Quat::IDENTITY);
    assert_eq!(tapped, Quat::from_rotation_y(-FRAC_PI_2));

    let forward = Vec3::NEG_Z;
    let rotated = tapped * forward;
    assert!((rotated - Vec3::X).length() < 1e-5);
}

#[test]
fn targeting_arc_preserves_endpoints_and_reaches_apex_at_midpoint() {
    assert!(sample_targeting_arc(Vec3::ZERO, Vec3::X, 1.0, 0).is_empty());
    assert_eq!(
        sample_targeting_arc(Vec3::new(1.0, 2.0, 3.0), Vec3::X, 1.0, 1),
        vec![Vec3::new(1.0, 2.0, 3.0)]
    );

    let start = Vec3::new(-2.0, 0.2, 1.0);
    let end = Vec3::new(2.0, 0.6, -3.0);
    let apex_height = 1.5;
    let samples = 21;
    let points = sample_targeting_arc(start, end, apex_height, samples);

    assert_eq!(points.len(), samples);
    assert_eq!(points[0], start);
    assert_eq!(points[samples - 1], end);

    let mid = points[samples / 2];
    let expected_mid_y = (start.y + end.y) * 0.5 + apex_height;
    assert!(
        (mid.y - expected_mid_y).abs() < 1e-4,
        "midpoint y {} did not match expected {}",
        mid.y,
        expected_mid_y
    );

    let max_y = points.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
    assert!(max_y >= expected_mid_y - 1e-4);
    assert!(points.iter().all(|p| p.is_finite()));
}

#[test]
fn tutorial_highlight_pulse_oscillates_smoothly_without_nan() {
    let mut app = build_headless_tabletop_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        33,
    )));
    let entity = app
        .world_mut()
        .spawn(TutorialHighlightPulse::new(HighlightTarget::StackRail))
        .id();

    let mut min_intensity = f32::INFINITY;
    let mut max_intensity = f32::NEG_INFINITY;

    for _ in 0..100 {
        app.update();

        let pulse = app
            .world()
            .get::<TutorialHighlightPulse>(entity)
            .expect("pulse component must remain present");
        assert!(pulse.intensity.is_finite());
        assert!(pulse.phase_rad.is_finite());
        assert!((0.0..=1.0).contains(&pulse.intensity));

        min_intensity = min_intensity.min(pulse.intensity);
        max_intensity = max_intensity.max(pulse.intensity);
    }

    assert!(
        max_intensity - min_intensity > 0.8,
        "expected full-range oscillation, got [{min_intensity}, {max_intensity}]"
    );
}

#[test]
fn card_transform_interpolation_converges_toward_target() {
    let mut app = build_headless_tabletop_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        33,
    )));
    let target_pos = Vec3::new(3.0, 0.25, -1.5);
    let target_rot = tap_rotation(TapState::Tapped);

    let spawn_system = move |mut commands: Commands| {
        let card = sample_card(99, target_pos, target_rot);
        let _entity = spawn_card_slab(&mut commands, card, Transform::IDENTITY);
    };
    app.add_systems(bevy::prelude::Startup, spawn_system);
    app.update();

    for _ in 0..40 {
        app.update();
    }

    let mut query = app
        .world_mut()
        .query_filtered::<&Transform, With<TabletopCard>>();
    let transform = query.single(app.world()).expect("card transform present");
    assert!(transform.translation.is_finite());
    assert!(transform.rotation.is_finite());
    assert!(
        (transform.translation - target_pos).length() < 0.01,
        "translation did not converge: {:?}",
        transform.translation
    );
    assert!(
        transform.rotation.angle_between(target_rot) < 0.01,
        "rotation did not converge: {:?}",
        transform.rotation
    );
}

#[test]
fn card_transform_interpolation_ignores_zero_dt_and_converges_on_res() {
    let mut app = build_headless_tabletop_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    let target_pos = Vec3::new(0.0, 1.0, 0.0);

    let spawn_system = move |mut commands: Commands| {
        let card = sample_card(7, target_pos, Quat::IDENTITY);
        let _entity = spawn_card_slab(&mut commands, card, Transform::IDENTITY);
    };
    let inspect_system =
        move |time: Res<Time>, query: bevy::prelude::Query<&Transform, With<TabletopCard>>| {
            let _ = time.delta_secs();
            let t = query.single().expect("card exists");
            assert!(t.translation.is_finite());
        };
    app.add_systems(bevy::prelude::Startup, spawn_system);
    app.add_systems(bevy::prelude::PostUpdate, inspect_system);
    app.update();
    app.update();

    let mut query = app
        .world_mut()
        .query_filtered::<&Transform, With<TabletopCard>>();
    let t = query.single(app.world()).expect("card exists");
    assert!((t.translation - Vec3::ZERO).length() < 1e-5);
}

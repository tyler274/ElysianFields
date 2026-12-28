#![forbid(unsafe_code)]

use bevy::prelude::{Quat, Time, Transform, Vec3};
use ef_mtg_rules::{ObjectId, PlayerId, ZoneKind};
use ef_tabletop_3d::{
    CardPoseState, MAX_PERMANENT_SLOT_CAPACITY, MAX_ZOOM_MM, MIN_ZOOM_MM, TabletopCard,
    build_headless_tabletop_app, clamp_permanent_slot_index_pure, clamp_zoom_mm_pure,
    compute_hand_fan_transforms, sample_targeting_arc, validate_permanent_slot_index,
};

#[test]
fn targeting_arc_stays_finite_for_extreme_and_non_finite_endpoints() {
    let extreme = sample_targeting_arc(
        Vec3::new(f32::MAX, 0.0, 0.0),
        Vec3::new(-f32::MAX, 0.0, 0.0),
        f32::MAX,
        9,
    );
    assert_eq!(extreme.len(), 9);
    assert!(extreme.iter().all(|p| p.is_finite()));

    let nan_arc = sample_targeting_arc(
        Vec3::new(f32::NAN, 1.0, 0.0),
        Vec3::new(0.0, f32::INFINITY, 0.0),
        f32::NEG_INFINITY,
        5,
    );
    assert_eq!(nan_arc.len(), 5);
    assert!(nan_arc.iter().all(|p| p.is_finite()));
}

#[test]
fn interpolate_card_transforms_survives_extreme_translation_and_huge_quat() {
    let mut app = build_headless_tabletop_app();
    let entity = app
        .world_mut()
        .spawn((
            Transform {
                translation: Vec3::new(f32::MAX, 0.0, 0.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
            TabletopCard {
                object_id: ObjectId(1),
                owner: PlayerId(0),
                zone: ZoneKind::Battlefield,
                pose: CardPoseState::Untapped,
                target_translation: Vec3::new(-f32::MAX, 0.0, 0.0),
                target_rotation: Quat::from_xyzw(1e25, 0.0, 0.0, 1.0),
            },
        ))
        .id();

    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_millis(16));
    app.update();

    let tr = app.world().get::<Transform>(entity).expect("transform");
    assert!(tr.translation.is_finite());
    assert!(tr.rotation.is_finite());
    assert!((tr.rotation.length() - 1.0).abs() < 1e-4);
}

#[test]
fn hand_fan_and_slot_zoom_bounds_scale_cleanly_at_high_counts() {
    let fan = compute_hand_fan_transforms(128, Vec3::ZERO, 0.0);
    assert_eq!(fan.len(), 128);
    assert!(
        fan.iter()
            .all(|t| t.translation.is_finite() && t.rotation.is_finite())
    );

    assert_eq!(clamp_zoom_mm_pure(0), MIN_ZOOM_MM);
    assert_eq!(clamp_zoom_mm_pure(u32::MAX), MAX_ZOOM_MM);
    assert!(
        validate_permanent_slot_index(MAX_PERMANENT_SLOT_CAPACITY, MAX_PERMANENT_SLOT_CAPACITY)
            .is_err()
    );
    assert_eq!(
        clamp_permanent_slot_index_pure(usize::MAX, MAX_PERMANENT_SLOT_CAPACITY),
        MAX_PERMANENT_SLOT_CAPACITY - 1
    );
}

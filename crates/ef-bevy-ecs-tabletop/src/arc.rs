//! Pure Bevy `bevy_math` / `bevy_curve` cubic Bezier targeting arc sampling and ECS sync.

use std::collections::{BTreeMap, BTreeSet};

use bevy::curve::cubic_splines::{CubicBezier, CubicGenerator};
use bevy::ecs::entity::Entity;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, ResMut};
use bevy::math::Vec3;
use bevy::transform::components::Transform;

use crate::components::{TargetingArcEntity, finite_or_zero};

/// Default mid-span arc elevation above the chord midpoint (meters).
pub const DEFAULT_ARC_APEX: f32 = 0.25;
/// Default number of sampled vertices per targeting arc polyline.
pub const DEFAULT_ARC_SAMPLES: usize = 24;
/// Hard upper bound on sampled vertices per targeting arc polyline to prevent OOM.
pub const MAX_ARC_SAMPLES: usize = 256;

/// Sampled polyline payload for one [`TargetingArcEntity`], ready for `bevy_gizmos` rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetingArcSampleData {
    /// Arc entity owning this sampled polyline.
    pub arc_entity: Entity,
    /// Card entity originating the targeting arc.
    pub source_entity: Entity,
    /// Locked target entity, when present.
    pub target_entity: Option<Entity>,
    /// Ordered world-space vertices sampled from `start` (`t = 0`) to `end` (`t = 1`).
    pub points: Vec<Vec3>,
    /// RGBA hint passed through to gizmo/ribbon renderers.
    pub color_hint: [f32; 4],
}

/// Resource storing the latest sampled points for every active [`TargetingArcEntity`].
///
/// Keyed by source [`Entity`] to enforce zero duplicate arcs per originating card.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct TargetingArcSamples {
    /// Map from `source_entity` to its canonical sampled arc polyline.
    pub arcs: BTreeMap<Entity, TargetingArcSampleData>,
}

/// Computes the 4 cubic Bezier control points `[p0, p1, p2, p3]` spanning `start` to `end`.
///
/// Control handles `p1` and `p2` are placed at one-third and two-thirds along the chord,
/// elevated by `4/3 * apex_height` so the curve reaches `midpoint.y + apex_height` at `t = 0.5`.
#[must_use]
pub fn arc_control_points(start: Vec3, end: Vec3, apex_height: f32) -> [Vec3; 4] {
    let p0 = finite_or_zero(start);
    let p3 = finite_or_zero(end);
    let safe_apex = if apex_height.is_finite() {
        apex_height
    } else {
        0.0
    };
    let handle_lift = Vec3::Y * (safe_apex * (4.0 / 3.0));
    let p1 = finite_or_zero(p0.lerp(p3, 1.0 / 3.0) + handle_lift);
    let p2 = finite_or_zero(p0.lerp(p3, 2.0 / 3.0) + handle_lift);
    [p0, p1, p2, p3]
}

/// Samples a cubic Bezier targeting arc using Bevy's `CubicBezier` spline generator.
///
/// Guarantees exact `start` and `end` endpoints when `samples >= 2`, returns `[start]`
/// for `samples == 1`, and returns an empty vector for `samples == 0`.
#[must_use]
pub fn sample_cubic_bezier_arc(
    start: Vec3,
    end: Vec3,
    apex_height: f32,
    samples: usize,
) -> Vec<Vec3> {
    let capped_samples = samples.min(MAX_ARC_SAMPLES);
    if capped_samples == 0 {
        return Vec::new();
    }
    let p0 = finite_or_zero(start);
    if capped_samples == 1 {
        return vec![p0];
    }
    let p3 = finite_or_zero(end);
    let control = arc_control_points(p0, p3, apex_height);

    let Ok(curve) = CubicBezier::new([control]).to_curve() else {
        return vec![p0, p3];
    };

    let denom = (capped_samples - 1) as f32;
    (0..capped_samples)
        .map(|idx| {
            if idx == 0 {
                return p0;
            }
            if idx == capped_samples - 1 {
                return p3;
            }
            let t = idx as f32 / denom;
            finite_or_zero(curve.position(t))
        })
        .collect()
}

/// Synchronizes active [`TargetingArcEntity`] endpoints with live [`Transform`]s,
/// despawns any duplicate arcs sharing the same `source`, and rebuilds [`TargetingArcSamples`].
pub fn sync_targeting_arcs(
    mut commands: Commands,
    transforms: Query<&Transform>,
    mut arcs: Query<(Entity, &mut TargetingArcEntity)>,
    mut samples: ResMut<TargetingArcSamples>,
) {
    samples.arcs.clear();
    let mut seen_sources = BTreeSet::new();

    // Sort deterministically by entity bits so deduplication is repeatable.
    let mut arc_entities: Vec<Entity> = arcs.iter().map(|(entity, _)| entity).collect();
    arc_entities.sort_by_key(|entity| entity.to_bits());

    for arc_entity in arc_entities {
        let Ok((_, mut arc)) = arcs.get_mut(arc_entity) else {
            continue;
        };

        if !seen_sources.insert(arc.source) {
            commands.entity(arc_entity).despawn();
            continue;
        }

        if let Ok(source_tf) = transforms.get(arc.source) {
            arc.start = finite_or_zero(source_tf.translation);
        } else {
            arc.start = finite_or_zero(arc.start);
        }
        if let Some(target) = arc.target
            && let Ok(target_tf) = transforms.get(target)
        {
            arc.end = finite_or_zero(target_tf.translation);
        } else {
            arc.end = finite_or_zero(arc.end);
        }
        if !arc.apex_height.is_finite() {
            arc.apex_height = 0.0;
        }
        arc.sample_count = arc.sample_count.min(MAX_ARC_SAMPLES);

        let points = sample_cubic_bezier_arc(arc.start, arc.end, arc.apex_height, arc.sample_count);
        samples.arcs.insert(
            arc.source,
            TargetingArcSampleData {
                arc_entity,
                source_entity: arc.source,
                target_entity: arc.target,
                points,
                color_hint: arc.color_hint,
            },
        );
    }
}

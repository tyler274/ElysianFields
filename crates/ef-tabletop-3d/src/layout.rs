//! Deterministic 3D card layout math: hand fan arcs, tap rotations, and targeting curves.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::{Quat, Transform, Vec3};
use ef_mtg_rules::TapState;

use crate::constants::{HAND_FAN_ELEVATION, HAND_FAN_RADIUS, HAND_FAN_SPACING, HAND_FAN_Z_STEP};

/// Computes smooth, symmetric, non-overlapping transforms for a curved hand fan.
///
/// Adjacent cards maintain a chord spacing of [`HAND_FAN_SPACING`] (exceeding
/// [`crate::constants::CARD_WIDTH`]) in the seat's horizontal plane, curve gently along
/// the arc of radius [`HAND_FAN_RADIUS`], lift slightly by [`HAND_FAN_ELEVATION`], and
/// step vertically by [`HAND_FAN_Z_STEP`] for deterministic draw order.
#[must_use]
pub fn compute_hand_fan_transforms(
    count: usize,
    seat_origin: Vec3,
    seat_facing_yaw: f32,
) -> Vec<Transform> {
    if count == 0 {
        return Vec::new();
    }

    let safe_origin = if seat_origin.is_finite() {
        seat_origin
    } else {
        Vec3::ZERO
    };
    let safe_yaw = if seat_facing_yaw.is_finite() {
        seat_facing_yaw
    } else {
        0.0
    };

    let sin_half = (HAND_FAN_SPACING / (2.0 * HAND_FAN_RADIUS)).clamp(-1.0, 1.0);
    let angular_step = 2.0 * sin_half.asin();
    let seat_rotation = Quat::from_rotation_y(safe_yaw);
    let half_span = (count.saturating_sub(1) as f32) * 0.5;
    let max_angle = (half_span * angular_step).max(f32::EPSILON);

    (0..count)
        .map(|index| {
            let centered = index as f32 - half_span;
            let angle = centered * angular_step;
            let normalized_edge = if count == 1 {
                0.0
            } else {
                (angle.abs() / max_angle).clamp(0.0, 1.0)
            };

            let local_x = HAND_FAN_RADIUS * angle.sin();
            let local_z = HAND_FAN_RADIUS * (1.0 - angle.cos());
            let arch_y = HAND_FAN_ELEVATION * (1.0 - normalized_edge * normalized_edge);
            let order_y = (index as f32) * HAND_FAN_Z_STEP;

            let local_pos = Vec3::new(local_x, arch_y + order_y, local_z);
            let translation = safe_origin + seat_rotation * local_pos;
            let rotation = Quat::from_rotation_y(safe_yaw - angle);

            Transform {
                translation,
                rotation,
                scale: Vec3::ONE,
            }
        })
        .collect()
}

/// Returns the local orientation quaternion for an untapped (`0°`) or tapped (`-90°` Y-axis) card.
#[must_use]
pub fn tap_rotation(tap_state: TapState) -> Quat {
    match tap_state {
        TapState::Untapped => Quat::IDENTITY,
        TapState::Tapped => Quat::from_rotation_y(-FRAC_PI_2),
    }
}

/// Samples a quadratic Bezier targeting arc with exact `start` and `end` endpoints.
///
/// The control point is positioned above the chord midpoint so the curve reaches
/// `midpoint.y + apex_height` at `t = 0.5`.
#[must_use]
pub fn sample_targeting_arc(start: Vec3, end: Vec3, apex_height: f32, samples: usize) -> Vec<Vec3> {
    if samples == 0 {
        return Vec::new();
    }
    let safe_start = if start.is_finite() { start } else { Vec3::ZERO };
    if samples == 1 {
        return vec![safe_start];
    }
    let safe_end = if end.is_finite() { end } else { Vec3::ZERO };

    let safe_apex = if apex_height.is_finite() {
        apex_height
    } else {
        0.0
    };
    let midpoint = safe_start * 0.5 + safe_end * 0.5;
    let raw_control = midpoint + Vec3::Y * (2.0 * safe_apex);
    let control = if raw_control.is_finite() {
        raw_control
    } else if midpoint.is_finite() {
        midpoint
    } else {
        safe_start
    };
    let denom = (samples - 1) as f32;

    (0..samples)
        .map(|index| {
            if index == 0 {
                return safe_start;
            }
            if index == samples - 1 {
                return safe_end;
            }
            let t = index as f32 / denom;
            let inv = 1.0 - t;
            let point = safe_start * (inv * inv) + control * (2.0 * inv * t) + safe_end * (t * t);
            if point.is_finite() { point } else { safe_start }
        })
        .collect()
}

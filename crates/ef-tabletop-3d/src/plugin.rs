//! Headless Bevy 0.20.1 + Avian 0.8.0 plugin registration and motion systems.

use std::f32::consts::TAU;

use avian3d::PhysicsPlugins;
use bevy::MinimalPlugins;
use bevy::prelude::{App, Plugin, Query, Res, Time, Transform, TransformPlugin, Update};
use bevy::state::app::StatesPlugin;

use crate::components::{TabletopCard, TutorialHighlightPulse, normalize_or_identity};
use crate::constants::{
    CARD_INTERPOLATION_SPEED, MAX_INTERPOLATION_DT, TUTORIAL_PULSE_SPEED_RAD_PER_SEC,
};

/// Registers card transform smoothing and tutorial highlight oscillation systems.
#[derive(Debug, Default, Clone, Copy)]
pub struct Tabletop3dPlugin;

impl Plugin for Tabletop3dPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (interpolate_card_transforms, advance_tutorial_pulses),
        );
    }
}

/// Smoothly interpolates every [`TabletopCard`] entity's [`Transform`] toward its target pose.
///
/// Uses a clamped delta time and finite checks so extreme frame spikes or malformed inputs
/// cannot introduce `NaN` or `Inf` transforms.
pub fn interpolate_card_transforms(
    time: Res<Time>,
    mut query: Query<(&mut Transform, &TabletopCard)>,
) {
    let raw_dt = time.delta_secs();
    if !raw_dt.is_finite() || raw_dt <= 0.0 {
        return;
    }

    let dt = raw_dt.min(MAX_INTERPOLATION_DT);
    let alpha = (1.0 - (-CARD_INTERPOLATION_SPEED * dt).exp()).clamp(0.0, 1.0);

    for (mut transform, card) in &mut query {
        if card.target_translation.is_finite() {
            if transform.translation.is_finite() {
                let next = transform.translation * (1.0 - alpha) + card.target_translation * alpha;
                transform.translation = if next.is_finite() {
                    next
                } else {
                    card.target_translation
                };
            } else {
                transform.translation = card.target_translation;
            }
        }

        let target_len_sq = card.target_rotation.length_squared();
        if card.target_rotation.is_finite()
            && target_len_sq.is_finite()
            && target_len_sq > f32::EPSILON
        {
            let target_rot = card.target_rotation.normalize();
            let current_rot = normalize_or_identity(transform.rotation);
            let next_rot = current_rot.slerp(target_rot, alpha);
            transform.rotation = normalize_or_identity(next_rot);
        }
    }
}

/// Advances all [`TutorialHighlightPulse`] phases smoothly within `[0, 2π)` and `[0.0, 1.0]`.
pub fn advance_tutorial_pulses(time: Res<Time>, mut query: Query<&mut TutorialHighlightPulse>) {
    let raw_dt = time.delta_secs();
    if !raw_dt.is_finite() || raw_dt <= 0.0 {
        return;
    }

    let dt = raw_dt.min(MAX_INTERPOLATION_DT);
    let phase_step = TUTORIAL_PULSE_SPEED_RAD_PER_SEC * dt;

    for mut pulse in &mut query {
        let current_phase = if pulse.phase_rad.is_finite() {
            pulse.phase_rad
        } else {
            0.0
        };
        let next_phase = (current_phase + phase_step).rem_euclid(TAU);
        pulse.phase_rad = next_phase;
        pulse.intensity = (0.5 + 0.5 * next_phase.sin()).clamp(0.0, 1.0);
    }
}

/// Builds a headless Bevy 0.20.1 application with [`MinimalPlugins`], [`StatesPlugin`],
/// [`TransformPlugin`], Avian [`PhysicsPlugins`], and [`Tabletop3dPlugin`].
///
/// Calls `finish()` and `cleanup()` so Avian's deferred plugin resources (including
/// collider tree diagnostics) are initialized before the first `app.update()` tick.
pub fn build_headless_tabletop_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        TransformPlugin,
        PhysicsPlugins::default(),
        Tabletop3dPlugin,
    ));
    app.finish();
    app.cleanup();
    app
}

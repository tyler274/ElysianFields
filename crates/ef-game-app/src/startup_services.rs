#![forbid(unsafe_code)]
//! Live tabletop Bevy `0.20.1` startup services uniting `VisualFidelityCoordinatorPlugin`
//! (`ef-bevy-renderer`) with the `343.0 m/s` acoustic thunder delay state.
//!
//! Headless `MinimalPlugins`-compatible, zero `Cargo.toml` changes, strictly pure ASCII,
//! and guaranteed finite (zero `NaN`/`Inf`) across adversarial inputs.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Res, ResMut};
use bevy::prelude::MinimalPlugins;
use ef_bevy_renderer::{
    MAX_THUNDER_DISTANCE_M, SPEED_OF_SOUND_MPS, VisualFidelityCoordinatorPlugin,
    VisualFidelityFrameUniforms, update_visual_fidelity_uniforms_system,
};

/// Synchronized acoustic thunder-delay and spatial listener startup state driven by
/// [`VisualFidelityFrameUniforms`].
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct SpatialAudioStartupState {
    /// Physical speed of sound constant in meters per second (`343.0 m/s`).
    pub speed_of_sound_mps: f32,
    /// Clamped thunder strike distance in meters (`0.0..=MAX_THUNDER_DISTANCE_M`).
    pub thunder_distance_m: f32,
    /// Computed propagation delay `distance_m / 343.0 * 1000.0` in milliseconds.
    pub thunder_delay_ms: f32,
    /// Active listener world-space origin `[x, y, z]`.
    pub listener_pos: [f32; 3],
    /// Monotonic count of frame synchronization ticks executed.
    pub sync_ticks: u64,
    /// Deterministic FNV-1a 64-bit digest sealing the latest synchronized state.
    pub last_digest: u64,
}

impl Default for SpatialAudioStartupState {
    fn default() -> Self {
        let mut s = Self {
            speed_of_sound_mps: SPEED_OF_SOUND_MPS,
            thunder_distance_m: 0.0,
            thunder_delay_ms: 0.0,
            listener_pos: [0.0, 1.6, 4.0],
            sync_ticks: 0,
            last_digest: 0,
        };
        s.last_digest = compute_audio_state_digest(&s);
        s
    }
}

/// Computes bounded finite thunder propagation delay in milliseconds at `343.0 m/s`.
#[must_use]
pub fn compute_thunder_delay_ms_finite(distance_m: f32) -> f32 {
    if !distance_m.is_finite() || distance_m <= 0.0 {
        return 0.0;
    }
    let clamped = distance_m.clamp(0.0, MAX_THUNDER_DISTANCE_M);
    (clamped / SPEED_OF_SOUND_MPS) * 1_000.0
}

fn compute_audio_state_digest(s: &SpatialAudioStartupState) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let prime: u64 = 0x0100_0000_01b3;
    let mix = |state: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *state ^= u64::from(b);
            *state = state.wrapping_mul(prime);
        }
    };
    let norm = |v: f32| if v == 0.0 { 0.0_f32 } else { v }.to_bits().to_le_bytes();
    mix(&mut h, &norm(s.speed_of_sound_mps));
    mix(&mut h, &norm(s.thunder_distance_m));
    mix(&mut h, &norm(s.thunder_delay_ms));
    for c in s.listener_pos {
        mix(&mut h, &norm(c));
    }
    mix(&mut h, &s.sync_ticks.to_le_bytes());
    h
}

/// Bevy `Update` system keeping [`SpatialAudioStartupState`] synchronized with
/// [`VisualFidelityFrameUniforms`].
pub fn sync_spatial_audio_from_visual_fidelity_system(
    uniforms: Res<VisualFidelityFrameUniforms>,
    mut audio_state: ResMut<SpatialAudioStartupState>,
) {
    let delay_ms = if uniforms.weather.thunder_delay_ms.is_finite()
        && uniforms.weather.thunder_delay_ms >= 0.0
    {
        uniforms.weather.thunder_delay_ms
    } else {
        0.0
    };
    let distance_m = (delay_ms / 1_000.0 * SPEED_OF_SOUND_MPS).clamp(0.0, MAX_THUNDER_DISTANCE_M);
    audio_state.speed_of_sound_mps = SPEED_OF_SOUND_MPS;
    audio_state.thunder_delay_ms = delay_ms;
    audio_state.thunder_distance_m = distance_m;
    audio_state.sync_ticks = audio_state.sync_ticks.saturating_add(1);
    audio_state.last_digest = compute_audio_state_digest(&audio_state);
}

/// Idempotent Bevy `0.20.1` plugin wiring [`VisualFidelityCoordinatorPlugin`] and
/// [`SpatialAudioStartupState`] into live tabletop startup.
#[derive(Debug, Default, Clone, Copy)]
pub struct LiveTabletopServicesPlugin;

impl Plugin for LiveTabletopServicesPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<VisualFidelityCoordinatorPlugin>() {
            app.add_plugins(VisualFidelityCoordinatorPlugin);
        }
        if !app.world().contains_resource::<SpatialAudioStartupState>() {
            app.init_resource::<SpatialAudioStartupState>();
            app.add_systems(
                Update,
                sync_spatial_audio_from_visual_fidelity_system
                    .after(update_visual_fidelity_uniforms_system),
            );
        }
    }

    fn is_unique(&self) -> bool {
        false
    }
}

/// Idempotently attaches [`LiveTabletopServicesPlugin`] to an existing Bevy `App`
/// (safe for native windowed launches, visual QA tours, and headless tests).
pub fn attach_live_tabletop_services(app: &mut App) {
    if !app.is_plugin_added::<LiveTabletopServicesPlugin>() {
        app.add_plugins(LiveTabletopServicesPlugin);
    }
}

/// Builds a headless `MinimalPlugins` Bevy `App` with [`LiveTabletopServicesPlugin`] mounted.
pub fn build_live_tabletop_services_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, LiveTabletopServicesPlugin));
    app
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;
    use ef_arena_bevy_gui::{
        ArenaBevyGuiPlugin, ArenaGuiLaunchConfig, DesktopModeHubResource, format_glossary_hub_label,
    };

    use super::*;

    #[test]
    fn live_tabletop_services_mount_idempotently_with_arena_gui() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            ArenaBevyGuiPlugin::new(ArenaGuiLaunchConfig::default()),
        ));
        attach_live_tabletop_services(&mut app);
        attach_live_tabletop_services(&mut app);
        app.finish();
        app.cleanup();

        assert!(app.is_plugin_added::<VisualFidelityCoordinatorPlugin>());
        assert!(app.is_plugin_added::<LiveTabletopServicesPlugin>());
        assert!(app.world().contains_resource::<SpatialAudioStartupState>());
        assert!(
            app.world()
                .contains_resource::<VisualFidelityFrameUniforms>()
        );

        let before = app.world().resource::<SpatialAudioStartupState>().clone();
        assert_eq!(before.speed_of_sound_mps, SPEED_OF_SOUND_MPS);
        assert_eq!(before.sync_ticks, 0);

        app.world_mut()
            .resource_mut::<VisualFidelityFrameUniforms>()
            .weather
            .thunder_delay_ms = 2_000.0;
        app.update();

        let after = app.world().resource::<SpatialAudioStartupState>();
        assert!(after.sync_ticks >= 1);
        assert!(after.thunder_delay_ms.is_finite());
        assert!(after.thunder_distance_m.is_finite());
        assert!(after.thunder_distance_m >= 0.0);
        assert!(after.thunder_distance_m <= MAX_THUNDER_DISTANCE_M);

        let hub = app.world().resource::<DesktopModeHubResource>();
        let total = hub.explainer.entries().len();
        assert!(total >= 104);
        assert_eq!(
            format_glossary_hub_label(&hub.explainer),
            format!("Glossary ({total} Mechanics)")
        );
    }
}

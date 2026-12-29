//! Headless-safe Bevy `0.20.1` plugin wiring weather crossfade, procedural lightning,
//! speed-of-sound thunder messages, character wetness ODE, and atmosphere sync.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::MessageWriter;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::time::Time;

use crate::atmosphere::{AtmosphereSnapshot, AtmosphereSyncConfig, sync_atmosphere_system};
use crate::lightning::{LightningMotionMode, LightningSystemState, ThunderEvent};
use crate::state::{WeatherDirector, WeatherPreset};
use crate::wetness_ode::{CharacterWetnessState, WetnessOdeConfig};

/// Standalone clean-room Bevy `0.20.1` weather and wetness dynamics plugin.
///
/// Safe to insert alongside `MinimalPlugins` without requiring a window or GPU.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherCorePlugin {
    /// Initial settled weather preset.
    pub initial_preset: WeatherPreset,
    /// Accessibility mode governing lightning flash caps and strike cooldown.
    pub motion_mode: LightningMotionMode,
    /// Deterministic initial PRNG seed for lightning geometry and timing.
    pub lightning_seed: u64,
}

impl Default for WeatherCorePlugin {
    fn default() -> Self {
        Self {
            initial_preset: WeatherPreset::Clear,
            motion_mode: LightningMotionMode::Normal,
            lightning_seed: 0xA110_7E57_2026_0001,
        }
    }
}

impl WeatherCorePlugin {
    /// Creates a plugin starting settled at `preset`.
    #[must_use]
    pub fn new(preset: WeatherPreset) -> Self {
        Self {
            initial_preset: preset,
            ..Self::default()
        }
    }

    /// Sets the lightning accessibility mode.
    #[must_use]
    pub fn with_motion_mode(mut self, motion_mode: LightningMotionMode) -> Self {
        self.motion_mode = motion_mode;
        self
    }

    /// Sets the initial deterministic lightning seed.
    #[must_use]
    pub fn with_lightning_seed(mut self, seed: u64) -> Self {
        self.lightning_seed = seed;
        self
    }
}

impl Plugin for WeatherCorePlugin {
    fn build(&self, app: &mut App) {
        let director = WeatherDirector::new(self.initial_preset);
        let sync_cfg = AtmosphereSyncConfig::default();
        let initial_snapshot = AtmosphereSnapshot::from_weather(&director.current, 0.0, &sync_cfg);
        let lightning = LightningSystemState::new(self.motion_mode, self.lightning_seed);

        app.insert_resource(director)
            .insert_resource(sync_cfg)
            .insert_resource(initial_snapshot)
            .insert_resource(lightning)
            .init_resource::<WetnessOdeConfig>()
            .add_message::<ThunderEvent>()
            .add_systems(
                Update,
                (
                    tick_weather_director_system,
                    tick_lightning_system,
                    tick_character_wetness_system,
                    sync_atmosphere_system,
                )
                    .chain(),
            );
    }
}

/// Advances [`WeatherDirector`] exponential crossfading using `Time::delta_secs`.
pub fn tick_weather_director_system(time: Res<Time>, mut director: ResMut<WeatherDirector>) {
    director.step(time.delta_secs());
}

/// Advances [`LightningSystemState`] and emits delayed [`ThunderEvent`] messages on strikes.
pub fn tick_lightning_system(
    time: Res<Time>,
    director: Res<WeatherDirector>,
    mut lightning: ResMut<LightningSystemState>,
    mut thunder_writer: MessageWriter<ThunderEvent>,
) {
    let (_sample, thunder) = lightning.step(time.delta_secs(), director.current.lightning_rate_hz);
    if let Some(event) = thunder {
        let _ = thunder_writer.write(event);
    }
}

/// Integrates [`CharacterWetnessState`] for every character entity in the world.
pub fn tick_character_wetness_system(
    time: Res<Time>,
    director: Res<WeatherDirector>,
    cfg: Res<WetnessOdeConfig>,
    mut characters: Query<&mut CharacterWetnessState>,
) {
    let dt = time.delta_secs();
    let rain = director.current.rain_intensity;
    let drying = director.current.drying_rate;
    for mut wetness in &mut characters {
        wetness.step(dt, rain, drying, &cfg.params);
    }
}

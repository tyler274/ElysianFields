//! Clean-room ECS components for `ef-raytraced-audio-bevy`.

use bevy::ecs::component::Component;
use bevy_binaural_dsp::ListeningMode;
use bevy_raytraced_audio::{MaterialId, MaterialPreset, Vec3 as AcousticVec3};
use serde::{Deserialize, Serialize};

/// Marks the active spatial audio listener entity.
///
/// The first listener queried in the world drives room probing, direct-path raytracing,
/// weather coupling, thunder bearing calculation, and HUD compass indicators.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpatialListener {
    /// Headphone binaural HRTF vs loudspeaker constant-power stereo rendering mode.
    pub listening_mode: ListeningMode,
    /// Optional explicit world-space listener velocity in m/s for Doppler calculations.
    pub velocity: [f32; 3],
}

impl Default for SpatialListener {
    fn default() -> Self {
        Self {
            listening_mode: ListeningMode::HeadphonesBinaural,
            velocity: [0.0, 0.0, 0.0],
        }
    }
}

impl SpatialListener {
    /// Creates a listener configured for headphone binaural HRTF output.
    #[must_use]
    pub const fn headphones() -> Self {
        Self {
            listening_mode: ListeningMode::HeadphonesBinaural,
            velocity: [0.0, 0.0, 0.0],
        }
    }

    /// Creates a listener configured for loudspeaker stereo panning.
    #[must_use]
    pub const fn speakers() -> Self {
        Self {
            listening_mode: ListeningMode::SpeakersStereo,
            velocity: [0.0, 0.0, 0.0],
        }
    }

    /// Sets the listener velocity vector (m/s) for radial Doppler pitch shifts.
    #[must_use]
    pub const fn with_velocity(mut self, velocity: [f32; 3]) -> Self {
        self.velocity = velocity;
        self
    }

    /// Returns the listener velocity sanitized as an acoustic [`AcousticVec3`].
    #[must_use]
    pub fn acoustic_velocity(&self) -> AcousticVec3 {
        AcousticVec3::from_array(self.velocity).sanitize()
    }
}

/// Marks a sound emitter entity traced each tick by the acoustic raytracer.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialAudioEmitter {
    /// Stable logical emitter identifier mapped into [`AcousticFrameResult`].
    pub source_id: u64,
    /// Linear source gain multiplier before distance, occlusion, and air absorption.
    pub gain: f32,
    /// Marks outdoor weather emitters (rain, wind, storm ambience) coupled to room enclosure.
    pub is_outdoor_weather: bool,
    /// Optional explicit world-space velocity in m/s for Doppler calculations.
    pub velocity: Option<[f32; 3]>,
}

impl Default for SpatialAudioEmitter {
    fn default() -> Self {
        Self {
            source_id: 0,
            gain: 1.0,
            is_outdoor_weather: false,
            velocity: None,
        }
    }
}

impl SpatialAudioEmitter {
    /// Creates a stationary standard emitter with unit gain.
    #[must_use]
    pub const fn new(source_id: u64, gain: f32) -> Self {
        Self {
            source_id,
            gain,
            is_outdoor_weather: false,
            velocity: None,
        }
    }

    /// Marks this emitter as an outdoor weather bed coupled to `outdoor_factor`.
    #[must_use]
    pub const fn as_outdoor_weather(mut self) -> Self {
        self.is_outdoor_weather = true;
        self
    }

    /// Sets the emitter velocity vector (m/s) for radial Doppler calculations.
    #[must_use]
    pub const fn with_velocity(mut self, velocity: [f32; 3]) -> Self {
        self.velocity = Some(velocity);
        self
    }

    /// Returns sanitized emitter gain clamped to `[0.0, 4.0]`.
    #[must_use]
    pub fn sanitized_gain(&self) -> f32 {
        if self.gain.is_finite() {
            self.gain.clamp(0.0, 4.0)
        } else {
            0.0
        }
    }

    /// Returns sanitized emitter velocity as an acoustic [`AcousticVec3`].
    #[must_use]
    pub fn acoustic_velocity(&self) -> AcousticVec3 {
        AcousticVec3::from_array(self.velocity.unwrap_or([0.0, 0.0, 0.0])).sanitize()
    }
}

/// Parametric geometry shape synchronized into [`AcousticSceneResource`] by [`AcousticMeshTag`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AcousticMeshShape {
    /// Existing group already inserted directly into `AcousticSceneResource`; only
    /// `enabled` and translation delta are synchronized from this entity.
    ExternalGroup,
    /// Solid axis-aligned slab (wall, pillar, or dynamic door leaf) with `[w, h, d]` size.
    Slab { size: [f32; 3] },
    /// Enclosed axis-aligned box room with distinct wall, floor, and ceiling materials.
    BoxRoom {
        size: [f32; 3],
        wall_material: MaterialId,
        floor_material: MaterialId,
        ceiling_material: MaterialId,
    },
}

/// Maps a Bevy entity representing a dynamic wall, room, or door into the acoustic BVH.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcousticMeshTag {
    /// Logical BVH group ID toggled or translated when this entity changes.
    pub group_id: u32,
    /// Primary material assigned to slab geometry.
    pub material_id: MaterialId,
    /// Enables or disables this surface group inside ray occlusion and reflection queries.
    pub enabled: bool,
    /// Parametric shape definition (defaults to [`AcousticMeshShape::ExternalGroup`]).
    pub shape: AcousticMeshShape,
}

impl AcousticMeshTag {
    /// Tags an entity controlling a group already present inside `AcousticSceneResource`.
    #[must_use]
    pub const fn external(group_id: u32, material_id: MaterialId) -> Self {
        Self {
            group_id,
            material_id,
            enabled: true,
            shape: AcousticMeshShape::ExternalGroup,
        }
    }

    /// Tags an entity backed by a solid slab (wall, shutter, or dynamic door leaf).
    #[must_use]
    pub const fn slab(group_id: u32, size: [f32; 3], preset: MaterialPreset) -> Self {
        Self {
            group_id,
            material_id: preset.id(),
            enabled: true,
            shape: AcousticMeshShape::Slab { size },
        }
    }

    /// Tags an entity backed by a solid slab using an explicit [`MaterialId`].
    #[must_use]
    pub const fn slab_with_material(
        group_id: u32,
        size: [f32; 3],
        material_id: MaterialId,
    ) -> Self {
        Self {
            group_id,
            material_id,
            enabled: true,
            shape: AcousticMeshShape::Slab { size },
        }
    }

    /// Tags an entity backed by an enclosed rectangular room.
    #[must_use]
    pub const fn box_room(
        group_id: u32,
        size: [f32; 3],
        wall_material: MaterialId,
        floor_material: MaterialId,
        ceiling_material: MaterialId,
    ) -> Self {
        Self {
            group_id,
            material_id: wall_material,
            enabled: true,
            shape: AcousticMeshShape::BoxRoom {
                size,
                wall_material,
                floor_material,
                ceiling_material,
            },
        }
    }

    /// Sets whether this acoustic mesh group actively blocks and reflects rays.
    #[must_use]
    pub const fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

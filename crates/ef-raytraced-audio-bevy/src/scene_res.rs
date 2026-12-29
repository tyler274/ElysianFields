//! ECS resources wrapping `AcousticScene`, `AcousticRaytracer`, and plugin configuration.

use std::collections::BTreeMap;

use bevy::ecs::resource::Resource;
use bevy_binaural_dsp::SpatialDspParams;
use bevy_raytraced_audio::{
    AcousticBands, AcousticBvh, AcousticConfig, AcousticFrameResult, AcousticMesh,
    AcousticRaytracer, AcousticScene, AcousticSurfaceHit, AcousticTriangle, MaterialId,
    RoomAcoustics, Vec3 as AcousticVec3, build_box_room_materials, build_ground_plane,
    build_slab_wall,
};
use serde::{Deserialize, Serialize};

/// Configuration resource controlling tracing fidelity, weather coupling, and accessibility.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaytracedAudioConfig {
    /// Underlying pure-Rust raytracer configuration.
    pub acoustic: AcousticConfig,
    /// Lifetime in seconds for decaying Deaf/HoH wall-hit surface pulses.
    pub pulse_lifetime_s: f32,
    /// Minimum normalized intensity before a decaying pulse is pruned.
    pub pulse_min_intensity: f32,
    /// Maximum simultaneous wall-hit pulses stored in [`AcousticPulseBuffer`].
    pub max_pulses: usize,
    /// Maximum simultaneous directional indicators stored in [`HudCompassArc`].
    pub compass_max_indicators: usize,
    /// Threshold in `[0.0, 1.0]` above which an emitter is tagged as occluded on the compass.
    pub occlusion_tag_threshold: f32,
    /// When `true`, weather rain/wind emitters are automatically muffled using `outdoor_factor`.
    pub enable_weather_coupling: bool,
    /// When `true`, thunder strikes enqueue surface pulses and compass markers on crack arrival.
    pub enable_thunder_visual_markers: bool,
}

impl Default for RaytracedAudioConfig {
    fn default() -> Self {
        Self {
            acoustic: AcousticConfig::default(),
            pulse_lifetime_s: 1.5,
            pulse_min_intensity: 0.02,
            max_pulses: 64,
            compass_max_indicators: 12,
            occlusion_tag_threshold: 0.35,
            enable_weather_coupling: true,
            enable_thunder_visual_markers: true,
        }
    }
}

/// ECS resource owning the live dynamic [`AcousticScene`] BVH and group tracking state.
#[derive(Resource, Debug, Clone)]
pub struct AcousticSceneResource {
    /// Underlying ray-tracing scene containing the median-split BVH and material library.
    pub scene: AcousticScene,
    /// Pending triangles queued since the last BVH rebuild.
    pending_triangles: Vec<AcousticTriangle>,
    /// Per-group accumulated world translation applied via `translate_group`.
    pub group_origins: BTreeMap<u32, [f32; 3]>,
    /// Per-group last synchronized enabled state.
    pub group_enabled: BTreeMap<u32, bool>,
    /// Set whenever geometry is added or modified so the next sync refits/rebuilds cleanly.
    pub needs_rebuild: bool,
    /// Set whenever group transforms change so the next sync refits bounding boxes.
    pub needs_refit: bool,
}

impl Default for AcousticSceneResource {
    fn default() -> Self {
        Self {
            scene: AcousticScene::empty(),
            pending_triangles: Vec::new(),
            group_origins: BTreeMap::new(),
            group_enabled: BTreeMap::new(),
            needs_rebuild: false,
            needs_refit: false,
        }
    }
}

impl AcousticSceneResource {
    /// Wraps a pre-built [`AcousticScene`].
    #[must_use]
    pub fn from_scene(scene: AcousticScene) -> Self {
        Self {
            scene,
            pending_triangles: Vec::new(),
            group_origins: BTreeMap::new(),
            group_enabled: BTreeMap::new(),
            needs_rebuild: false,
            needs_refit: false,
        }
    }

    /// Replaces the entire scene and clears tracked entity group origins.
    pub fn replace_scene(&mut self, scene: AcousticScene) {
        self.scene = scene;
        self.pending_triangles.clear();
        self.group_origins.clear();
        self.group_enabled.clear();
        self.needs_rebuild = false;
        self.needs_refit = false;
    }

    /// Appends triangles from `mesh` into the scene BVH queue and schedules a rebuild.
    pub fn append_mesh(&mut self, mesh: &AcousticMesh) {
        self.pending_triangles.extend_from_slice(&mesh.triangles);
        self.needs_rebuild = true;
    }

    /// Appends a closed rectangular box room with distinct materials and schedules a rebuild.
    pub fn add_box_room(
        &mut self,
        center: [f32; 3],
        size: [f32; 3],
        wall_mat: MaterialId,
        floor_mat: MaterialId,
        ceiling_mat: MaterialId,
        group_id: u32,
    ) {
        let mesh = build_box_room_materials(
            AcousticVec3::from_array(center),
            AcousticVec3::from_array(size),
            wall_mat,
            floor_mat,
            ceiling_mat,
            group_id,
        );
        self.append_mesh(&mesh);
        self.group_origins.insert(group_id, center);
        self.group_enabled.insert(group_id, true);
    }

    /// Appends a closed solid slab (wall or door leaf) and schedules a rebuild.
    pub fn add_slab_wall(
        &mut self,
        center: [f32; 3],
        size: [f32; 3],
        material_id: MaterialId,
        group_id: u32,
    ) {
        let mesh = build_slab_wall(
            AcousticVec3::from_array(center),
            AcousticVec3::from_array(size),
            material_id,
            group_id,
        );
        self.append_mesh(&mesh);
        self.group_origins.insert(group_id, center);
        self.group_enabled.insert(group_id, true);
    }

    /// Appends a horizontal outdoor ground plane and schedules a rebuild.
    pub fn add_ground_plane(
        &mut self,
        center: [f32; 3],
        width: f32,
        depth: f32,
        material_id: MaterialId,
        group_id: u32,
    ) {
        let mesh = build_ground_plane(
            AcousticVec3::from_array(center),
            width,
            depth,
            material_id,
            group_id,
        );
        self.append_mesh(&mesh);
        self.group_origins.insert(group_id, center);
        self.group_enabled.insert(group_id, true);
    }

    /// Returns `true` if any triangle in the BVH or pending queue already carries `group_id`.
    #[must_use]
    pub fn has_group(&self, group_id: u32) -> bool {
        self.scene
            .bvh
            .triangles()
            .iter()
            .any(|t| t.group_id == group_id)
            || self
                .pending_triangles
                .iter()
                .any(|t| t.group_id == group_id)
    }

    /// Enables or disables all triangles belonging to `group_id` immediately.
    pub fn set_group_enabled(&mut self, group_id: u32, enabled: bool) -> usize {
        let mut changed = self.scene.set_group_enabled(group_id, enabled);
        for tri in &mut self.pending_triangles {
            if tri.group_id == group_id && tri.enabled != enabled {
                tri.enabled = enabled;
                changed += 1;
            }
        }
        self.group_enabled.insert(group_id, enabled);
        if changed > 0 {
            self.needs_refit = true;
        }
        changed
    }

    /// Translates all triangles in `group_id` by `delta` and marks BVH for refit.
    pub fn translate_group(&mut self, group_id: u32, delta: [f32; 3]) -> usize {
        let dv = AcousticVec3::from_array(delta).sanitize();
        let mut count = self.scene.translate_group(group_id, dv);
        for tri in &mut self.pending_triangles {
            if tri.group_id == group_id {
                tri.translate(dv);
                count += 1;
            }
        }
        if count > 0 {
            let entry = self
                .group_origins
                .entry(group_id)
                .or_insert([0.0, 0.0, 0.0]);
            entry[0] += dv.x();
            entry[1] += dv.y();
            entry[2] += dv.z();
            self.needs_refit = true;
        }
        count
    }

    /// Flushes any pending BVH rebuild or refit operations.
    pub fn flush_bvh(&mut self) {
        if !self.pending_triangles.is_empty() {
            let mut tris = self.scene.bvh.triangles().to_vec();
            tris.append(&mut self.pending_triangles);
            self.scene.bvh = AcousticBvh::build(tris);
            self.needs_rebuild = false;
            self.needs_refit = false;
        } else if self.needs_rebuild {
            self.scene.rebuild();
            self.needs_rebuild = false;
            self.needs_refit = false;
        } else if self.needs_refit {
            self.scene.refit();
            self.needs_refit = false;
        }
    }
}

/// ECS resource holding the raytracer instance and latest frame spatial outputs.
#[derive(Resource, Debug, Clone)]
pub struct AcousticRaytracerResource {
    /// Pure-Rust acoustic raytracer engine.
    pub tracer: AcousticRaytracer,
    /// Latest complete frame result produced by `trace_acoustics_system`.
    pub last_frame: AcousticFrameResult,
    /// Ready-to-consume `SpatialDspParams` keyed by `SpatialAudioEmitter::source_id`.
    pub spatial_params: BTreeMap<u64, SpatialDspParams>,
    /// Listener world-space position recorded during the latest trace tick.
    pub listener_pos: [f32; 3],
    /// Listener forward unit vector recorded during the latest trace tick.
    pub listener_forward: [f32; 3],
    /// Listener up unit vector recorded during the latest trace tick.
    pub listener_up: [f32; 3],
    /// Whether at least one `SpatialListener` entity was present on the latest tick.
    pub has_active_listener: bool,
    /// Monotonic counter of completed trace ticks.
    pub frame_count: u64,
}

impl Default for AcousticRaytracerResource {
    fn default() -> Self {
        Self::new(AcousticConfig::default())
    }
}

impl AcousticRaytracerResource {
    /// Creates a new raytracer resource with validated `config` (falling back to defaults if invalid).
    #[must_use]
    pub fn new(config: AcousticConfig) -> Self {
        let tracer =
            AcousticRaytracer::new(config).unwrap_or_else(|_| AcousticRaytracer::with_defaults());
        Self {
            tracer,
            last_frame: empty_frame_result(),
            spatial_params: BTreeMap::new(),
            listener_pos: [0.0, 0.0, 0.0],
            listener_forward: [0.0, 0.0, -1.0],
            listener_up: [0.0, 1.0, 0.0],
            has_active_listener: false,
            frame_count: 0,
        }
    }

    /// Returns the latest ray-traced [`RoomAcoustics`] estimate.
    #[must_use]
    pub const fn room(&self) -> &RoomAcoustics {
        &self.last_frame.room
    }

    /// Looks up the latest [`SpatialDspParams`] for `source_id`.
    #[must_use]
    pub fn dsp_params(&self, source_id: u64) -> Option<&SpatialDspParams> {
        self.spatial_params.get(&source_id)
    }

    /// Looks up the latest ray-traced surface hits across all emitters.
    #[must_use]
    pub fn surface_hits(&self) -> &[AcousticSurfaceHit] {
        &self.last_frame.surface_hits
    }
}

fn empty_frame_result() -> AcousticFrameResult {
    AcousticFrameResult {
        room: RoomAcoustics {
            room_volume_m3: 0.0,
            mean_free_path_m: 0.0,
            rt60_s: AcousticBands::uniform(bevy_raytraced_audio::MIN_RT60_S),
            avg_absorption: AcousticBands::ONE,
            outdoor_factor: 1.0,
            hit_fraction: 0.0,
        },
        emitters: Vec::new(),
        surface_hits: Vec::new(),
    }
}

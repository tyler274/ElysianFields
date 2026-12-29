//! Zero-allocation double-buffered render-world extraction holding pre-allocated
//! scene instances, camera matrices, 16-byte-aligned [`HosieryUniformBlock`],
//! `ef-bevy-table-3d` clarity state, and `ef-gpu-arena-verifier` frame budgets.

use bevy::prelude::{Res, ResMut, Resource};
use ef_bevy_table_3d::{BudgetTelemetryResource, ClarityTransitionState, CommanderCameraRig};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind};
use ef_render_viewport_plan::HosieryWeaveKind;
use ef_viewport_wgpu_bridge::{HosieryUniformBlock, build_hosiery_uniform_block};
use serde::{Deserialize, Serialize};

use crate::RendererError;

/// Default maximum pre-allocated extracted instances per buffer slot.
pub const DEFAULT_MAX_EXTRACTED_INSTANCES: usize = 64;

/// Number of canonical GPU arenas tracked per frame snapshot.
pub const TRACKED_GPU_ARENA_COUNT: usize = GpuArenaKind::ALL.len();

/// Compact per-instance render extraction record copied into the active write slot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExtractedInstance {
    /// Stable entity/cluster identifier for deterministic ordering.
    pub instance_id: u64,
    /// Column-major 4x4 world transform matrix.
    pub model_matrix: [f32; 16],
    /// Quantized LOD tier discriminant.
    pub lod_tier_id: u8,
    /// Encoded [`HosieryWeaveKind`] discriminant (`0..=3`).
    pub weave_mode_u32: u32,
    /// Bitmask capturing visibility, hero, and highlight state.
    pub visible_flags: u32,
}

impl ExtractedInstance {
    /// Identity-matrix instance helper for deterministic extraction tests and showcases.
    #[must_use]
    pub const fn identity(instance_id: u64, lod_tier_id: u8, weave_mode_u32: u32) -> Self {
        Self {
            instance_id,
            model_matrix: [
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ],
            lod_tier_id,
            weave_mode_u32,
            visible_flags: 1,
        }
    }
}

/// Snapshot of one bounded GPU arena's frame utilization and conservation verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaFrameBudgetSnapshot {
    /// Tracked GPU arena category.
    pub arena_kind: GpuArenaKind,
    /// Fixed capacity of the arena in bytes.
    pub capacity_bytes: u64,
    /// Currently live bytes allocated inside the arena.
    pub live_bytes: u64,
    /// High-water live byte mark observed on this arena.
    pub peak_live_bytes: u64,
    /// Peak utilization ratio in basis points (`0..=10_000`).
    pub high_water_ratio_bps: u32,
    /// Current arena frame counter.
    pub frame_index: u64,
    /// Exact byte-conservation verification status (`live + free == capacity`).
    pub conservation_ok: bool,
}

/// Self-contained extracted frame snapshot stored in each double-buffer slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractedFrameSnapshot {
    /// Monotonic frame index captured during extraction.
    pub frame_index: u64,
    /// Column-major 4x4 right-handed perspective view-projection matrix.
    pub camera_view_proj: [f32; 16],
    /// Camera eye world-space position `[x, y, z]`.
    pub camera_eye: [f32; 3],
    /// Camera look-at world-space target `[x, y, z]`.
    pub camera_look_at: [f32; 3],
    /// Pre-allocated instance buffer cleared and refilled in place each frame.
    pub instances: Vec<ExtractedInstance>,
    /// 48-byte, 16-byte-aligned hosiery shader uniform parameter block.
    pub hosiery_uniform: HosieryUniformBlock,
    /// Active tabletop tactical clarity transition state from `ef-bevy-table-3d`.
    pub clarity: ClarityTransitionState,
    /// Total live 3D card/cluster entities observed in `BudgetTelemetryResource`.
    pub active_3d_entities: usize,
    /// Full hero 3D entity count observed in `BudgetTelemetryResource`.
    pub hero_3d_count: usize,
    /// Pre-allocated bounded GPU arena utilization snapshots.
    pub arena_budgets: Vec<ArenaFrameBudgetSnapshot>,
}

impl ExtractedFrameSnapshot {
    /// Allocate a fresh snapshot slot with fixed initial capacities.
    #[must_use]
    pub fn with_capacity(max_instances: usize, max_arenas: usize) -> Self {
        let default_spec = HosieryWeaveKind::SheerNylonDenier20.default_spec();
        let hosiery_uniform =
            build_hosiery_uniform_block(&default_spec, default_spec.max_screen_coverage_px)
                .expect("default sheer nylon hosiery uniform block must pack cleanly");
        let camera = CommanderCameraRig::default();
        let camera_view_proj =
            build_camera_view_proj(camera.current_eye, camera.current_look_at, 16.0 / 9.0);

        Self {
            frame_index: 0,
            camera_view_proj,
            camera_eye: camera.current_eye,
            camera_look_at: camera.current_look_at,
            instances: Vec::with_capacity(max_instances),
            hosiery_uniform,
            clarity: ClarityTransitionState::default(),
            active_3d_entities: 0,
            hero_3d_count: 0,
            arena_budgets: Vec::with_capacity(max_arenas),
        }
    }

    /// Clear dynamic collections in place without releasing heap capacity.
    pub fn clear(&mut self) {
        self.instances.clear();
        self.arena_budgets.clear();
    }
}

/// Zero-allocation double-buffered render extractor swapping read/write slots
/// across frames while preserving pre-allocated vector capacities.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DoubleBufferedExtractor {
    slots: [ExtractedFrameSnapshot; 2],
    write_index: usize,
    swap_count: u64,
    initial_instance_capacities: [usize; 2],
    initial_arena_capacities: [usize; 2],
}

impl DoubleBufferedExtractor {
    /// Create a double-buffered extractor pre-allocated for `max_instances` per slot.
    #[must_use]
    pub fn new(max_instances: usize) -> Self {
        let slot_a = ExtractedFrameSnapshot::with_capacity(max_instances, TRACKED_GPU_ARENA_COUNT);
        let slot_b = ExtractedFrameSnapshot::with_capacity(max_instances, TRACKED_GPU_ARENA_COUNT);
        let initial_instance_capacities =
            [slot_a.instances.capacity(), slot_b.instances.capacity()];
        let initial_arena_capacities = [
            slot_a.arena_budgets.capacity(),
            slot_b.arena_budgets.capacity(),
        ];

        Self {
            slots: [slot_a, slot_b],
            write_index: 0,
            swap_count: 0,
            initial_instance_capacities,
            initial_arena_capacities,
        }
    }

    /// Prepare the active write slot for `frame_index` via capacity-preserving `clear()`.
    pub fn begin_extract_frame(&mut self, frame_index: u64) -> &mut ExtractedFrameSnapshot {
        let slot = &mut self.slots[self.write_index];
        slot.clear();
        slot.frame_index = frame_index;
        slot
    }

    /// Borrow the active write slot directly.
    pub fn write_slot_mut(&mut self) -> &mut ExtractedFrameSnapshot {
        &mut self.slots[self.write_index]
    }

    /// Borrow the active write slot immutably.
    #[must_use]
    pub fn write_slot(&self) -> &ExtractedFrameSnapshot {
        &self.slots[self.write_index]
    }

    /// Borrow the last committed read slot consumed by the render world.
    #[must_use]
    pub fn read_slot(&self) -> &ExtractedFrameSnapshot {
        &self.slots[1 - self.write_index]
    }

    /// Publish the current write slot as the new read slot and flip indices.
    pub fn commit_and_swap(&mut self) {
        self.write_index = 1 - self.write_index;
        self.swap_count = self.swap_count.saturating_add(1);
    }

    /// Total number of completed buffer swaps.
    #[must_use]
    pub const fn swap_count(&self) -> u64 {
        self.swap_count
    }

    /// Active write buffer slot index (`0` or `1`).
    #[must_use]
    pub const fn write_index(&self) -> usize {
        self.write_index
    }

    /// Active read buffer slot index (`0` or `1`).
    #[must_use]
    pub const fn read_index(&self) -> usize {
        1 - self.write_index
    }

    /// Current heap capacities of `instances` in both slots.
    #[must_use]
    pub fn slot_capacities(&self) -> [usize; 2] {
        [
            self.slots[0].instances.capacity(),
            self.slots[1].instances.capacity(),
        ]
    }

    /// Current heap capacities of `arena_budgets` in both slots.
    #[must_use]
    pub fn arena_capacities(&self) -> [usize; 2] {
        [
            self.slots[0].arena_budgets.capacity(),
            self.slots[1].arena_budgets.capacity(),
        ]
    }

    /// Verify that neither double-buffer slot grew beyond its warmup capacity.
    #[must_use]
    pub fn has_zero_capacity_growth(&self) -> bool {
        self.slot_capacities() == self.initial_instance_capacities
            && self.arena_capacities() == self.initial_arena_capacities
    }
}

impl Default for DoubleBufferedExtractor {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_EXTRACTED_INSTANCES)
    }
}

/// Configuration driving per-frame extraction from the main ECS world.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RendererFrameConfig {
    /// Active viewport aspect ratio (`width / height`).
    pub aspect_ratio: f32,
    /// Active hosiery weave preset packed into [`HosieryUniformBlock`].
    pub active_weave: HosieryWeaveKind,
    /// Projected screen coverage in pixels used for anti-moire mip-bias calculation.
    pub hosiery_coverage_px: f32,
    /// Monotonic frame counter advanced by the extraction system.
    pub next_frame_index: u64,
}

impl Default for RendererFrameConfig {
    fn default() -> Self {
        let spec = HosieryWeaveKind::SheerNylonDenier20.default_spec();
        Self {
            aspect_ratio: 16.0 / 9.0,
            active_weave: spec.weave_kind,
            hosiery_coverage_px: spec.max_screen_coverage_px,
            next_frame_index: 0,
        }
    }
}

/// Snapshot a slice of [`GpuArenaAllocator`] instances into the pre-allocated
/// destination vector without introducing extra allocations after warmup.
pub fn snapshot_gpu_arenas(
    arenas: &[GpuArenaAllocator],
    out: &mut Vec<ArenaFrameBudgetSnapshot>,
) -> Result<(), RendererError> {
    out.clear();
    for arena in arenas {
        arena.check_conservation()?;
        out.push(ArenaFrameBudgetSnapshot {
            arena_kind: arena.kind(),
            capacity_bytes: arena.capacity_bytes(),
            live_bytes: arena.live_bytes(),
            peak_live_bytes: arena.peak_live_bytes(),
            high_water_ratio_bps: arena.high_water_ratio_bps(),
            frame_index: arena.current_frame(),
            conservation_ok: true,
        });
    }
    Ok(())
}

/// Main-world Bevy system populating the write slot of [`DoubleBufferedExtractor`]
/// and swapping it cleanly for the render world.
pub fn extract_frame_to_double_buffer(
    mut config: ResMut<RendererFrameConfig>,
    mut extractor: ResMut<DoubleBufferedExtractor>,
    camera: Option<Res<CommanderCameraRig>>,
    clarity: Option<Res<ClarityTransitionState>>,
    telemetry: Option<Res<BudgetTelemetryResource>>,
) {
    let frame_index = config.next_frame_index;
    config.next_frame_index = config.next_frame_index.saturating_add(1);

    let aspect = if config.aspect_ratio.is_finite() && config.aspect_ratio > 0.0 {
        config.aspect_ratio
    } else {
        16.0 / 9.0
    };
    let weave_spec = config.active_weave.default_spec();
    let coverage = if config.hosiery_coverage_px.is_finite() && config.hosiery_coverage_px > 0.0 {
        config.hosiery_coverage_px
    } else {
        weave_spec.max_screen_coverage_px
    };

    let hosiery_uniform = build_hosiery_uniform_block(&weave_spec, coverage).unwrap_or_else(|_| {
        build_hosiery_uniform_block(&weave_spec, weave_spec.max_screen_coverage_px)
            .expect("default weave spec must always pack cleanly")
    });

    let (raw_eye, raw_look_at) = camera.map_or_else(
        || {
            let default_rig = CommanderCameraRig::default();
            (default_rig.current_eye, default_rig.current_look_at)
        },
        |rig| (rig.current_eye, rig.current_look_at),
    );
    let default_rig = CommanderCameraRig::default();
    let eye = sanitize_vec3(raw_eye, default_rig.current_eye);
    let look_at = sanitize_vec3(raw_look_at, default_rig.current_look_at);
    let clarity_state = clarity.map_or_else(ClarityTransitionState::default, |c| c.clone());
    let (active_3d_entities, hero_3d_count) =
        telemetry.map_or((0, 0), |t| (t.active_entities, t.hero_3d_count));

    let slot = extractor.begin_extract_frame(frame_index);
    slot.camera_eye = eye;
    slot.camera_look_at = look_at;
    slot.camera_view_proj = build_camera_view_proj(eye, look_at, aspect);
    slot.hosiery_uniform = hosiery_uniform;
    slot.clarity = clarity_state;
    slot.active_3d_entities = active_3d_entities;
    slot.hero_3d_count = hero_3d_count;

    let instance_count = active_3d_entities.min(slot.instances.capacity());
    for i in 0..instance_count {
        slot.instances.push(ExtractedInstance::identity(
            i as u64,
            u8::from(i >= hero_3d_count),
            hosiery_uniform.weave_mode_u32,
        ));
    }

    extractor.commit_and_swap();
}

/// Pure-Rust right-handed perspective view-projection matrix (`column-major`).
///
/// Non-finite camera vectors or aspect ratios fall back to deterministic finite defaults
/// so `camera_view_proj` never contains `NaN` or `Inf`.
#[must_use]
pub fn build_camera_view_proj(eye: [f32; 3], look_at: [f32; 3], aspect: f32) -> [f32; 16] {
    let default_rig = CommanderCameraRig::default();
    let safe_eye = sanitize_vec3(eye, default_rig.current_eye);
    let safe_look_at = sanitize_vec3(look_at, default_rig.current_look_at);
    let safe_aspect = if aspect.is_finite() {
        aspect.max(0.1)
    } else {
        16.0 / 9.0
    };
    let view = look_at_rh(safe_eye, safe_look_at, [0.0, 1.0, 0.0]);
    let proj = perspective_rh(45.0_f32.to_radians(), safe_aspect, 0.1, 200.0);
    let out = mul_mat4(proj, view);
    if out.iter().all(|v| v.is_finite()) {
        out
    } else {
        let fallback_view = look_at_rh(
            default_rig.current_eye,
            default_rig.current_look_at,
            [0.0, 1.0, 0.0],
        );
        mul_mat4(proj, fallback_view)
    }
}

fn sanitize_vec3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    if v[0].is_finite() && v[1].is_finite() && v[2].is_finite() {
        v
    } else {
        fallback
    }
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len_sq = dot3(v, v);
    if len_sq > 1.0e-12 && len_sq.is_finite() {
        let inv = 1.0 / len_sq.sqrt();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        fallback
    }
}

fn look_at_rh(eye: [f32; 3], center: [f32; 3], up: [f32; 3]) -> [f32; 16] {
    let f = normalize3(sub3(center, eye), [0.0, 0.0, -1.0]);
    let s = normalize3(cross3(f, up), [1.0, 0.0, 0.0]);
    let u = cross3(s, f);
    [
        s[0],
        u[0],
        -f[0],
        0.0,
        s[1],
        u[1],
        -f[1],
        0.0,
        s[2],
        u[2],
        -f[2],
        0.0,
        -dot3(s, eye),
        -dot3(u, eye),
        dot3(f, eye),
        1.0,
    ]
}

fn perspective_rh(fov_y_rad: f32, aspect: f32, z_near: f32, z_far: f32) -> [f32; 16] {
    let f = 1.0 / (fov_y_rad * 0.5).tan();
    let inv_range = 1.0 / (z_near - z_far);
    [
        f / aspect,
        0.0,
        0.0,
        0.0,
        0.0,
        f,
        0.0,
        0.0,
        0.0,
        0.0,
        z_far * inv_range,
        -1.0,
        0.0,
        0.0,
        z_near * z_far * inv_range,
        0.0,
    ]
}

fn mul_mat4(a: [f32; 16], b: [f32; 16]) -> [f32; 16] {
    let mut out = [0.0_f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[col * 4 + k]).sum();
        }
    }
    out
}

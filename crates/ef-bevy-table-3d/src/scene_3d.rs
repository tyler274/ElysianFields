//! Opt-in live Bevy `0.20.1` 3D PBR Commander tabletop scene plugin (`--features 3d-pbr`).
//!
//! Spawns a tactile 3D Commander arena battlefield with:
//! - `Camera3d` angled across all 4 Commander seats (>80% unobstructed table view)
//! - Key `DirectionalLight`, soft cool fill/rim `PointLight`s, and `GlobalAmbientLight`
//! - Procedural textured PBR arena table surface, battlefield divider trim, and seat lane inlays
//! - 3D tilted card slab meshes (`Card3dMesh`) synchronized from live board ECS state with
//!   smooth 90-degree tap rotation, emissive cyan/gold playability rims, land auto-tap halos,
//!   and hovering 3D holographic crystal prisms above hero/commander permanents
//! - Stacked 3D library, graveyard, and command-zone towers for all 4 seats
//! - Live `bevy_gizmos` 3D cubic Bezier targeting/attack/block/spell arcs
//! - Real `bevy_picking` 3D pointer hover/click observers emitting [`Table3dInteractionEvent`]

use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::asset::{Assets, RenderAssetUsages};
use bevy::camera::Camera3d;
use bevy::color::{Color, LinearRgba, Mix};
use bevy::ecs::message::MessageWriter;
use bevy::ecs::observer::On;
use bevy::ecs::query::{With, Without};
use bevy::ecs::schedule::{ApplyDeferred, IntoScheduleConfigs};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::gizmos::gizmos::Gizmos;
use bevy::image::Image;
use bevy::light::{DirectionalLight, GlobalAmbientLight, PointLight};
use bevy::material::AlphaMode;
use bevy::math::{Isometry3d, Quat, Vec3};
use bevy::mesh::{Indices, Mesh, Mesh3d, Meshable, PrimitiveTopology};
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};
use bevy::prelude::{
    App, ChildOf, Component, Entity, Handle, Message, Plugin, Resource, Startup, Transform, Update,
    Visibility,
};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::shape::{Cuboid, Cylinder, Plane3d};
use ef_arena_table_ux::TacticalClarityMode;
use ef_mtg_rules::{ObjectId, PlayerId};
use ef_procedural_card_art::{
    ArtSubjectKind, CardFaceRasterInput, CardLayoutMotif, EIGHT_HSR_PATHS, Rgba8Buffer,
    infer_layout_motif, render_card_foil_mr_rgba8, sanitize_ascii_badge_label,
};
use serde::{Deserialize, Serialize};

use crate::card_face_compose::compose_card_face_with_pips_and_bevel;
use crate::components::{Card3dEntity, SwarmClusterTransform};
use crate::fx_math::{
    CombatLungeKind, CombatLungeState, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M, SPELL_STACK_ANCHOR,
    ShockwaveRingSpec, SpellStackItemSpec, StackManaColor, TargetingArcStyle,
    compute_spell_stack_poses, compute_targeting_arc_controls,
    compute_token_fan_offsets_for_total_layers, evaluate_cubic_bezier_3d,
    logarithmic_token_fan_count, sample_commander_halo, sample_holo_crystal, sanitize_dt_secs,
    sanitize_world_coord, shockwave_inner_ring_sample, shockwave_ring_progress, tap_angle_eased,
    targeting_arc_apex, targeting_arc_endpoint_chevron,
};
use crate::plugin::{Tabletop3dRuntimePlugin, Tabletop3dScheduleSet};
use crate::resources::{
    ClarityTransitionState, CommanderCameraRig, RuntimeTimeStep, default_seat_anchor,
};
use crate::swarm_bridge::{
    SwarmBadgeAdapter, apply_swarm_badge_to_face_input, clamped_swarm_display_instances,
    enforce_swarm_badge_mesh_budget, sanitize_finite_f32, sanitize_finite_vec3,
    sync_swarm_badge_adapters_to_face_specs,
};
use crate::weather_gem_bridge::TabletopWeatherGemOutputs;

/// World-space table dimensions (width X, depth Z) sized for 4 Commander seats with generous margin.
pub const ARENA_TABLE_WIDTH: f32 = 16.0;
/// World-space arena table depth along the Z axis.
pub const ARENA_TABLE_DEPTH: f32 = 12.0;
/// Card slab physical width in tabletop meters.
pub const CARD_SLAB_WIDTH: f32 = 0.88;
/// Card slab physical height (thickness) in tabletop meters.
pub const CARD_SLAB_THICKNESS: f32 = 0.045;
/// Card slab physical length (portrait depth) in tabletop meters.
pub const CARD_SLAB_LENGTH: f32 = 1.24;
/// Minimum unobstructed table surface ratio required by the Commander framing budget.
pub const MIN_UNOBSTRUCTED_TABLE_RATIO: f32 = 0.80;

/// Procedural arena felt/stone grid albedo texture resolution.
const TABLE_TEXTURE_SIZE: u32 = 256;
/// Procedural zone card-stack edge striation texture resolution.
const ZONE_EDGE_TEXTURE_SIZE: u32 = 128;
/// Procedural zone top-cap texture width (matches MTG 63:88 card aspect ratio).
const ZONE_TOP_TEXTURE_WIDTH: u32 = 160;
/// Procedural zone top-cap texture height (matches MTG 63:88 card aspect ratio).
const ZONE_TOP_TEXTURE_HEIGHT: u32 = 224;
/// Thickness of the crisp non-squashed top cap slab resting atop each 3D zone stack.
const ZONE_TOP_CAP_THICKNESS: f32 = 0.018;
/// Exact common loop period in seconds for Commander halo (`2.4`, `0.65` rad/s) and
/// floating holographic crystal (`2.2`, `1.15`, `0.45` rad/s) frequencies (`gcd = 0.05` rad/s).
/// Wrapping `anim_time` modulo this constant stays well below `MAX_SAFE_DT_SECS` with zero seam.
const HALO_CRYSTAL_LOOP_PERIOD_SECS: f32 = 20.0 * TAU;

/// Base HDR emissive RGB tint for the golden Commander halo ring.
const COMMANDER_HALO_BASE_EMISSIVE: [f32; 3] = [3.2, 2.2, 0.45];

/// Minimum bounded emissive multiplier for pulsing translucent Stellaron crystals.
pub const STELLARON_EMISSIVE_MIN: f32 = 0.78;
/// Maximum bounded emissive multiplier for pulsing translucent Stellaron crystals.
pub const STELLARON_EMISSIVE_MAX: f32 = 1.22;
/// Angular frequency in rad/s for the Stellaron crystal emissive pulse (divisible by `0.05`
/// rad/s so it loops seamlessly over `HALO_CRYSTAL_LOOP_PERIOD_SECS = 20 * TAU`).
pub const STELLARON_EMISSIVE_PULSE_FREQ_RAD: f32 = 1.65;
/// Lower translucency alpha bound for Stellaron crystal base colors.
pub const STELLARON_ALPHA_MIN: f32 = 0.45;
/// Upper translucency alpha bound for Stellaron crystal base colors.
pub const STELLARON_ALPHA_MAX: f32 = 0.80;
/// Hard per-channel ceiling for Stellaron crystal linear HDR emissive glow.
pub const STELLARON_MAX_HDR_EMISSIVE: f32 = 2.60;
/// Hard per-channel base ceiling for Stellaron crystal linear emissive glow under LDR/WebGL2
/// (`0.80 * STELLARON_EMISSIVE_MAX = 0.976 <= 1.0`) so pulsing never clips channels to pale yellow/white.
pub const STELLARON_LDR_MAX_BASE_EMISSIVE: f32 = 0.80;
/// Active target flag selecting LDR-safe bounded emissive on `wasm32` WebGL2 builds while
/// preserving full HDR bloom emissive on native desktop targets.
pub const STELLARON_USE_LDR_EMISSIVE: bool = cfg!(target_arch = "wasm32");
/// Number of core Honkai: Star Rail Path emblems wired through `ef-procedural-card-art`.
pub const HSR_PATH_EMBLEM_COUNT: usize = EIGHT_HSR_PATHS.len();

/// Matches workspace `systems.rs` convention: `transition_duration_secs <= 0.0` (or non-finite)
/// activates `0 ms` reduced-motion calm poses.
#[inline]
fn is_reduced_motion(clarity: &ClarityTransitionState) -> bool {
    !clarity.transition_duration_secs.is_finite() || clarity.transition_duration_secs <= 0.0
}

#[inline]
const fn targeting_arc_style(kind: TargetingArcKind) -> TargetingArcStyle {
    match kind {
        TargetingArcKind::Attack => TargetingArcStyle::Attack,
        TargetingArcKind::Block => TargetingArcStyle::Block,
        TargetingArcKind::Target => TargetingArcStyle::Target,
        TargetingArcKind::Spell => TargetingArcStyle::Spell,
    }
}

/// Height of the low-profile metallic center/cross divider trim.
const DIVIDER_TRIM_HEIGHT: f32 = 0.012;
/// Width of the low-profile metallic center/cross divider trim.
const DIVIDER_TRIM_WIDTH: f32 = 0.035;
/// Height of the slim low-profile metallic seat edge rail trim.
const SEAT_LANE_TRIM_HEIGHT: f32 = 0.009;
/// Width of the slim low-profile metallic seat edge rail trim.
const SEAT_LANE_TRIM_WIDTH: f32 = 0.055;

/// Marker component for the primary 3D tabletop [`Camera3d`].
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct Tabletop3dCamera;

/// Marker component for the textured procedural PBR arena table surface.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct ArenaTableSurface;

/// Subtle mana-themed seat lane inlay along one of the 4 Commander edges.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ArenaSeatLane {
    /// Player seat index (`0..4`).
    pub seat_index: u8,
    /// RGB accent tint matching that seat's arena lane inlay.
    pub mana_accent: [f32; 3],
}

/// Optional visual metadata driving procedural RGBA8 card face and foil texture generation.
///
/// When omitted on a [`Card3dEntity`], [`default_face_spec_for_entity`] synthesizes a
/// deterministic fallback card face so existing callers stay 100% backward-compatible.
#[derive(Component, Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Card3dFaceSpec {
    /// Complete card face rasterization metadata (name, colors, mana pips, P/T, foil flags).
    pub input: CardFaceRasterInput,
}

impl Card3dFaceSpec {
    /// Wraps a [`CardFaceRasterInput`] as an ECS component.
    #[must_use]
    pub const fn new(input: CardFaceRasterInput) -> Self {
        Self { input }
    }
}

/// Per-card smoothed hover lift, camera-facing tilt, zoom-inspect scale, tap easing, and lunge state.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Card3dMotionState {
    /// Smoothed vertical lift offset in tabletop meters above base resting height.
    pub lift_offset: f32,
    /// Smoothed extra X-axis tilt in radians bringing the card face toward the camera.
    pub tilt_boost_radians: f32,
    /// Smoothed uniform scale multiplier (`1.0` at rest).
    pub scale_factor: f32,
    /// Normalized 90-degree tap easing cursor (`0.0` untapped, `1.0` tapped).
    pub tap_progress: f32,
    /// Optional active attack or block lunge arc state.
    pub active_lunge: Option<CombatLungeState>,
    /// Previous frame's tapped flag used to detect tap transitions for burst ring FX.
    pub last_is_tapped: bool,
    /// Cache key of the last bound card face material so material handles refresh only on change.
    pub bound_face_digest: Option<u64>,
}

impl Default for Card3dMotionState {
    fn default() -> Self {
        Self {
            lift_offset: 0.0,
            tilt_boost_radians: 0.0,
            scale_factor: 1.0,
            tap_progress: 0.0,
            active_lunge: None,
            last_is_tapped: false,
            bound_face_digest: None,
        }
    }
}

/// Global hover-lift and zoom-inspect tuning state for 3D card previews.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card3dInspectState {
    /// Optional card object currently pinned in zoomed 3D inspect preview.
    pub inspected_object: Option<ObjectId>,
    /// Vertical lift height applied while hovered.
    pub hover_lift_height: f32,
    /// Extra tilt toward camera applied while hovered (radians).
    pub hover_tilt_radians: f32,
    /// Uniform scale applied while hovered.
    pub hover_scale: f32,
    /// Vertical lift height applied while zoom-inspected.
    pub inspect_lift_height: f32,
    /// Extra tilt toward camera applied while zoom-inspected (radians).
    pub inspect_tilt_radians: f32,
    /// Uniform scale applied while zoom-inspected.
    pub inspect_scale: f32,
    /// Exponential interpolation rate for smooth hover/inspect motion.
    pub lerp_speed: f32,
}

impl Default for Card3dInspectState {
    fn default() -> Self {
        Self {
            inspected_object: None,
            hover_lift_height: 0.38,
            hover_tilt_radians: 0.34,
            hover_scale: 1.08,
            inspect_lift_height: 1.05,
            inspect_tilt_radians: 0.62,
            inspect_scale: 1.28,
            lerp_speed: 14.0,
        }
    }
}

/// Cache key identifying a unique procedural card face texture, P/T badge, and foil surface.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CardFaceCacheKey {
    /// Card template name (or fallback identity label).
    pub template_name: String,
    /// Card typeline controlling frame treatment and rarity gem.
    pub typeline: String,
    /// Color identity letters (W/U/B/R/G/C).
    pub color_identity: String,
    /// Mana cost string driving top-right mana pip bar.
    pub mana_cost: String,
    /// Optional HSR Path name.
    pub hsr_path: Option<String>,
    /// Optional creature `(power, toughness)` shield badge.
    pub power_toughness: Option<(i32, i32)>,
    /// Whether the card uses a glossy/metallic foil surface map.
    pub foil: bool,
    /// Whether the card is a Commander.
    pub commander: bool,
    /// Whether the card is Legendary.
    pub legendary: bool,
    /// G93.2 card layout motif controlling DFC/Saga/Planeswalker/Artifact overlays.
    pub layout_motif: CardLayoutMotif,
    /// Optional baked pure-ASCII token stack count badge (`None` when `count <= 1`).
    pub token_badge_count: Option<u64>,
}

impl From<&CardFaceRasterInput> for CardFaceCacheKey {
    fn from(input: &CardFaceRasterInput) -> Self {
        Self {
            template_name: input.name.clone(),
            typeline: input.typeline.clone(),
            color_identity: input.color_identity.clone(),
            mana_cost: input.mana_cost.clone(),
            hsr_path: input.hsr_path.clone(),
            power_toughness: input.power_toughness,
            foil: input.is_foil,
            commander: input.is_commander,
            legendary: input.is_legendary,
            layout_motif: infer_layout_motif(input),
            token_badge_count: None,
        }
    }
}

/// Cached Bevy [`Image`] and [`StandardMaterial`] handles keyed by [`CardFaceCacheKey`].
///
/// Guarantees zero per-frame GPU texture allocations across duplicate cards and updates.
#[derive(Resource, Debug, Default)]
pub struct CardFaceTextureCache {
    /// Cached sRGB base-color card face textures.
    pub face_images: HashMap<CardFaceCacheKey, Handle<Image>>,
    /// Cached linear metallic-roughness maps for foil/commander/legendary cards.
    pub foil_mr_images: HashMap<CardFaceCacheKey, Handle<Image>>,
    /// Cached PBR materials combining face albedo and optional foil MR map.
    pub materials: HashMap<CardFaceCacheKey, Handle<StandardMaterial>>,
    /// Total number of base-color card face `Image` assets allocated.
    pub face_allocations: u64,
    /// Total number of metallic-roughness `Image` assets allocated.
    pub foil_mr_allocations: u64,
    /// Total number of cache hits avoiding redundant rasterization/allocation.
    pub cache_hits: u64,
}

impl CardFaceTextureCache {
    /// Returns a cached [`StandardMaterial`] handle for `input`, rasterizing and uploading
    /// `Image` assets only on the first miss for each unique [`CardFaceCacheKey`].
    pub fn get_or_insert_material(
        &mut self,
        input: &CardFaceRasterInput,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        self.get_or_insert_material_with_count(input, 1, images, materials)
    }

    /// Returns a cached [`StandardMaterial`] handle for `input` with an optional baked pure-ASCII
    /// token stack count badge when `token_count > 1` (`x100`, `x10K`, `x1.0M`).
    pub fn get_or_insert_material_with_count(
        &mut self,
        input: &CardFaceRasterInput,
        token_count: u64,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        let mut key = CardFaceCacheKey::from(input);
        key.token_badge_count = (token_count > 1).then_some(token_count);
        if let Some(handle) = self.materials.get(&key) {
            self.cache_hits = self.cache_hits.saturating_add(1);
            return handle.clone();
        }

        let face_buf = compose_card_face_with_pips_and_bevel(input, key.layout_motif, token_count);
        let face_handle = images.add(rgba8_buffer_to_bevy_image(
            face_buf,
            TextureFormat::Rgba8UnormSrgb,
        ));
        self.face_images.insert(key.clone(), face_handle.clone());
        self.face_allocations = self.face_allocations.saturating_add(1);

        let is_foil = input.is_foil_surface();
        let mr_handle = if is_foil {
            let mr_buf = render_card_foil_mr_rgba8(input);
            let h = images.add(rgba8_buffer_to_bevy_image(
                mr_buf,
                TextureFormat::Rgba8Unorm,
            ));
            self.foil_mr_images.insert(key.clone(), h.clone());
            self.foil_mr_allocations = self.foil_mr_allocations.saturating_add(1);
            Some(h)
        } else {
            None
        };

        let mat = if let Some(mr_tex) = mr_handle {
            StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(face_handle),
                metallic_roughness_texture: Some(mr_tex),
                // Multiplied by texture G (roughness) and B (metallic).
                metallic: 1.0,
                perceptual_roughness: 1.0,
                reflectance: 0.65,
                ..StandardMaterial::default()
            }
        } else {
            StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(face_handle),
                metallic: 0.08,
                perceptual_roughness: 0.42,
                reflectance: 0.42,
                ..StandardMaterial::default()
            }
        };

        let mat_handle = materials.add(mat);
        self.materials.insert(key, mat_handle.clone());
        mat_handle
    }
}

/// Visual classification for expanding `bevy_gizmos` 3D burst rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardBurstKind {
    /// Permanent entering the battlefield.
    Summon,
    /// Spell cast onto the stack.
    Cast,
    /// Creature declared as an attacker / tapped for offensive action.
    Attack,
    /// High-energy shockwave emitted at the apex of an attack/block lunge arc.
    Impact,
}

/// One active expanding and fading 3D `bevy_gizmos` burst ring.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CardBurstRing {
    /// World-space center `[x, y, z]`.
    pub center: [f32; 3],
    /// Semantic burst kind driving palette and expansion radius.
    pub kind: CardBurstKind,
    /// Elapsed lifetime in seconds.
    pub age_secs: f32,
    /// Total duration before automatic removal in seconds.
    pub duration_secs: f32,
    /// Starting ring radius in tabletop meters.
    pub start_radius: f32,
    /// Ending ring radius in tabletop meters.
    pub end_radius: f32,
}

impl CardBurstRing {
    /// Pure-math shockwave curve specification matching this ring's radii and lifetime.
    #[must_use]
    pub const fn shockwave_spec(&self) -> ShockwaveRingSpec {
        ShockwaveRingSpec {
            start_radius: self.start_radius,
            end_radius: self.end_radius,
            duration_secs: self.duration_secs,
        }
    }

    /// Normalized lifetime progress clamped to `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        shockwave_ring_progress(self.age_secs, self.duration_secs)
    }

    /// Interpolated world-space outer radius using smooth G91.6 cubic ease-out shockwave math.
    #[must_use]
    pub fn current_radius(&self) -> f32 {
        self.shockwave_spec().sample_outer(self.age_secs, false).0
    }

    /// Interpolated outer opacity fading smoothly via G91.6 shockwave decay.
    #[must_use]
    pub fn current_alpha(&self) -> f32 {
        self.shockwave_spec().sample_outer(self.age_secs, false).1
    }

    /// Samples `(inner_radius, inner_alpha)` for the trailing secondary harmonic burst ring.
    #[must_use]
    pub fn current_inner_ring(&self, reduced_motion: bool) -> (f32, f32) {
        if reduced_motion {
            self.shockwave_spec().sample_inner(self.age_secs, true)
        } else {
            shockwave_inner_ring_sample(
                self.start_radius,
                self.end_radius,
                self.age_secs,
                self.duration_secs,
            )
        }
    }
}

/// Active queue of expanding 3D summon/cast/attack burst rings rendered via `bevy_gizmos`.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table3dBurstRingQueue {
    /// Live burst rings currently expanding and fading.
    pub rings: Vec<CardBurstRing>,
    /// Upper bound protecting frame budgets during huge token/storm turns.
    pub max_rings: usize,
}

impl Default for Table3dBurstRingQueue {
    fn default() -> Self {
        Self {
            rings: Vec::new(),
            max_rings: 64,
        }
    }
}

impl Table3dBurstRingQueue {
    /// Queues a new expanding burst ring at `center`.
    pub fn spawn_burst(&mut self, center: [f32; 3], kind: CardBurstKind) {
        let safe_center = sanitize_world_coord(center);
        let (duration_secs, start_radius, end_radius) = match kind {
            CardBurstKind::Summon => (0.68, 0.25, 1.45),
            CardBurstKind::Cast => (0.62, 0.30, 1.65),
            CardBurstKind::Attack => (0.55, 0.28, 1.35),
            CardBurstKind::Impact => (0.48, 0.20, 1.85),
        };
        if self.rings.len() >= self.max_rings.max(1) {
            self.rings.remove(0);
        }
        self.rings.push(CardBurstRing {
            center: [safe_center[0], safe_center[1] + 0.06, safe_center[2]],
            kind,
            age_secs: 0.0,
            duration_secs,
            start_radius,
            end_radius,
        });
    }

    /// Advances all burst rings by `dt_secs` and removes expired rings.
    pub fn tick(&mut self, dt_secs: f32) {
        let dt = sanitize_dt_secs(dt_secs);
        for ring in &mut self.rings {
            let dur = sanitize_finite_f32(ring.duration_secs, 0.0).max(0.0);
            ring.age_secs = (sanitize_dt_secs(ring.age_secs) + dt).min(dur + 1.0);
        }
        self.rings
            .retain(|r| r.duration_secs.is_finite() && r.age_secs < r.duration_secs);
    }
}

/// Tracks active arc signatures so `Attack` / `Spell` burst rings fire once per new arc.
#[derive(Resource, Debug, Default)]
pub struct BurstTriggerTracker {
    seen_arc_keys: HashSet<u64>,
}

/// Visual role distinguishing regular permanents from Commander / hero slabs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Card3dRole {
    /// Standard battlefield permanent slab.
    #[default]
    Standard,
    /// Commander or elevated hero permanent receiving gold trim and prism VFX.
    Commander,
}

/// Live pointer interaction state updated by `bevy_picking` 3D observers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardPointerState {
    /// Pointer is not hovering over this card slab.
    #[default]
    Idle,
    /// Pointer is currently hovering over this card slab.
    Hovered,
}

/// Live 3D card slab representation synchronized with [`Card3dEntity`] and [`SwarmClusterTransform`].
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card3dMesh {
    /// Representative rules object identifier.
    pub object_id: ObjectId,
    /// Cluster identifier matching [`Card3dEntity::cluster_id`].
    pub cluster_id: u64,
    /// Whether this permanent should smoothly rotate 90 degrees tapped.
    pub is_tapped: bool,
    /// Whether this card shows a glowing cyan playability rim.
    pub is_playable: bool,
    /// Whether this permanent is highlighted as an auto-tap mana source.
    pub is_auto_tap_land: bool,
    /// Whether this card represents a Commander / hero permanent receiving gold trim.
    pub role: Card3dRole,
    /// Live pointer hover state populated by `bevy_picking` observers.
    pub pointer_state: CardPointerState,
}

impl Card3dMesh {
    /// Returns `true` when this slab represents a Commander or hero permanent.
    #[must_use]
    pub const fn is_commander(&self) -> bool {
        matches!(self.role, Card3dRole::Commander)
    }

    /// Returns `true` when a 3D pointer is currently hovering over this slab.
    #[must_use]
    pub const fn is_hovered(&self) -> bool {
        matches!(self.pointer_state, CardPointerState::Hovered)
    }
}

/// Child emissive rim glow frame encircling a [`Card3dMesh`] slab.
#[derive(Component, Debug, Clone, Copy)]
pub struct Card3dRimGlow {
    /// Owner card entity driving playability/commander/hover tinting.
    pub owner: Entity,
}

/// Child golden halo ring encircling a Commander / hero [`Card3dMesh`] slab.
#[derive(Component, Debug, Clone, Copy)]
pub struct Card3dCommanderHalo {
    /// Owner Commander entity.
    pub owner: Entity,
    /// Accumulated pulse/rotation phase clock in seconds.
    pub anim_time: f32,
}

/// Child backing card slab forming a logarithmic 3D token stack fan (`1..=5` total meshes).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenFanLayerMesh {
    /// Primary owning cluster card entity.
    pub owner: Entity,
    /// Backing layer index (`1..=4`).
    pub layer_index: usize,
}

/// Floating 3D Spell Stack Tower card slab representing one item on the LIFO MTG stack.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct SpellStackTowerCard {
    /// Rules object identifier of the spell/ability on the stack.
    pub object_id: ObjectId,
    /// LIFO resolve order (`1` = top / resolves first).
    pub resolve_order: usize,
    /// Mana-color rim and beam palette.
    pub mana_color: StackManaColor,
    /// Rim border RGB tint.
    pub rim_rgb: [f32; 3],
    /// Vertical resolve-order beam RGB tint.
    pub beam_rgb: [f32; 3],
    /// Beam vertical span in tabletop meters.
    pub beam_height: f32,
    /// Optional targeting destination world coordinates.
    pub target_pos: Option<[f32; 3]>,
    /// `true` when this slab is on top of the stack.
    pub is_top_of_stack: bool,
}

/// Child mana-color emissive rim border encircling a [`SpellStackTowerCard`].
#[derive(Component, Debug, Clone, Copy)]
pub struct SpellStackRimBorder {
    /// Owning floating stack card entity.
    pub owner: Entity,
    /// Mana color tinting this rim border.
    pub mana_color: StackManaColor,
}

/// Live queue driving the 3D floating Spell Stack Tower.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct Table3dSpellStackQueue {
    /// Bottom-to-top LIFO stack items (`items.last()` resolves first).
    pub items: Vec<SpellStackItemSpec>,
    /// World-space pedestal anchor for the floating tower.
    pub anchor: [f32; 3],
}

impl Default for Table3dSpellStackQueue {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            anchor: SPELL_STACK_ANCHOR,
        }
    }
}

impl Table3dSpellStackQueue {
    /// Pushes a spell or ability onto the top of the 3D Spell Stack Tower.
    pub fn push(&mut self, item: SpellStackItemSpec) {
        self.items.push(item);
    }

    /// Pops the top (next-to-resolve) item from the 3D Spell Stack Tower.
    pub fn pop(&mut self) -> Option<SpellStackItemSpec> {
        self.items.pop()
    }

    /// Clears all items from the 3D Spell Stack Tower.
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// Pending combat lunge arc request queued for a battlefield permanent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CombatLungeRequest {
    /// Attacking or blocking permanent object identifier.
    pub object_id: ObjectId,
    /// Attack lunge or block intercept style.
    pub kind: CombatLungeKind,
    /// World-space target position `[x, y, z]` to lunge toward.
    pub target: [f32; 3],
}

/// Resource queue feeding smooth attack/block lunge arcs onto [`Card3dMotionState`].
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Table3dCombatLungeQueue {
    /// Unconsumed lunge requests applied on the next [`sync_card_3d_meshes`] tick.
    pub pending: Vec<CombatLungeRequest>,
}

impl Table3dCombatLungeQueue {
    /// Enqueues an attack lunge arc for `object_id` toward `target`.
    pub fn trigger_attack(&mut self, object_id: ObjectId, target: [f32; 3]) {
        self.pending.push(CombatLungeRequest {
            object_id,
            kind: CombatLungeKind::Attack,
            target,
        });
    }

    /// Enqueues a defensive block intercept lunge arc for `object_id` toward `target`.
    pub fn trigger_block(&mut self, object_id: ObjectId, target: [f32; 3]) {
        self.pending.push(CombatLungeRequest {
            object_id,
            kind: CombatLungeKind::Block,
            target,
        });
    }
}

/// Child auto-tap highlight halo ring seated underneath highlighted land slabs.
#[derive(Component, Debug, Clone, Copy)]
pub struct Card3dLandHalo {
    /// Owner card entity controlling halo visibility.
    pub owner: Entity,
}

/// Translucent faceted Stellaron crystal tint variant driven by HSR Path, color identity,
/// or Commander seat lane.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StellaronCrystalVariant {
    /// Astral Express gold (Commander / White-Red-Multicolor / Seat 2).
    #[default]
    AstralGold,
    /// Preservation cyan (Shield / Colorless-Azorius / Seat 0).
    PreservationCyan,
    /// Nihility violet (Void / Black / Seat 3).
    NihilityViolet,
    /// Hunt emerald (Precision / Green-Abundance / Seat 1).
    HuntEmerald,
    /// Erudition sapphire (Knowledge / Blue-Remembrance).
    EruditionSapphire,
}

/// Deterministic PBR material parameters for one translucent faceted Stellaron crystal variant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StellaronCrystalPbrSpec {
    /// Translucent sRGB base color (`alpha` strictly within [`STELLARON_ALPHA_MIN`]`..=`[`STELLARON_ALPHA_MAX`]).
    pub base_rgba: [f32; 4],
    /// Base linear HDR emissive tint (subtle and bounded under [`STELLARON_MAX_HDR_EMISSIVE`]).
    pub emissive_rgb: [f32; 3],
    /// Metallic facet response factor (`0.0..=1.0`).
    pub metallic: f32,
    /// Low perceptual roughness for sharp crystal facet glints (`0.0..=1.0`).
    pub perceptual_roughness: f32,
    /// Fresnel dielectric reflectance (`0.0..=1.0`).
    pub reflectance: f32,
}

impl StellaronCrystalPbrSpec {
    /// Returns linear emissive RGB scaled proportionally to stay inside `[0.0, 1.0]` even at
    /// peak pulse (`* STELLARON_EMISSIVE_MAX`) when `ldr_safe` is enabled (WebGL2 without HDR
    /// tonemapping), preserving exact chromatic hue ratios without clipping to pale yellow/white.
    #[must_use]
    pub fn effective_emissive_rgb(self, ldr_safe: bool) -> [f32; 3] {
        let er =
            sanitize_finite_f32(self.emissive_rgb[0], 0.5).clamp(0.0, STELLARON_MAX_HDR_EMISSIVE);
        let eg =
            sanitize_finite_f32(self.emissive_rgb[1], 0.5).clamp(0.0, STELLARON_MAX_HDR_EMISSIVE);
        let eb =
            sanitize_finite_f32(self.emissive_rgb[2], 0.5).clamp(0.0, STELLARON_MAX_HDR_EMISSIVE);
        if !ldr_safe {
            return [er, eg, eb];
        }
        let peak = er.max(eg).max(eb);
        if peak <= STELLARON_LDR_MAX_BASE_EMISSIVE || peak <= f32::EPSILON {
            return [er, eg, eb];
        }
        let scale = STELLARON_LDR_MAX_BASE_EMISSIVE / peak;
        [er * scale, eg * scale, eb * scale]
    }

    /// Builds a Bevy translucent [`StandardMaterial`] with `AlphaMode::Blend`, crisp facet
    /// specular response, and emissive glow tuned for either LDR/WebGL2 (`ldr_safe = true`)
    /// or native HDR (`ldr_safe = false`).
    #[must_use]
    pub fn build_material_for_target(self, ldr_safe: bool) -> StandardMaterial {
        let r = sanitize_finite_f32(self.base_rgba[0], 0.5).clamp(0.0, 1.0);
        let g = sanitize_finite_f32(self.base_rgba[1], 0.5).clamp(0.0, 1.0);
        let b = sanitize_finite_f32(self.base_rgba[2], 0.5).clamp(0.0, 1.0);
        let a = sanitize_finite_f32(self.base_rgba[3], 0.62)
            .clamp(STELLARON_ALPHA_MIN, STELLARON_ALPHA_MAX);
        let [er, eg, eb] = self.effective_emissive_rgb(ldr_safe);
        StandardMaterial {
            base_color: Color::srgba(r, g, b, a),
            emissive: LinearRgba::rgb(er, eg, eb),
            metallic: sanitize_finite_f32(self.metallic, 0.5).clamp(0.0, 1.0),
            perceptual_roughness: sanitize_finite_f32(self.perceptual_roughness, 0.12)
                .clamp(0.04, 1.0),
            reflectance: sanitize_finite_f32(self.reflectance, 0.85).clamp(0.0, 1.0),
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            ..StandardMaterial::default()
        }
    }

    /// Builds a Bevy translucent [`StandardMaterial`] with `AlphaMode::Blend`, crisp facet
    /// specular response, and target-appropriate bounded emissive glow (`LDR` on `wasm32`
    /// WebGL2, `HDR` on native desktop).
    #[must_use]
    pub fn build_material(self) -> StandardMaterial {
        self.build_material_for_target(STELLARON_USE_LDR_EMISSIVE)
    }
}

impl StellaronCrystalVariant {
    /// Complete ordered list of all 5 Stellaron crystal palette variants.
    pub const ALL: [Self; 5] = [
        Self::AstralGold,
        Self::PreservationCyan,
        Self::NihilityViolet,
        Self::HuntEmerald,
        Self::EruditionSapphire,
    ];

    /// Stable machine key for diagnostics and material lookup tables.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::AstralGold => "astral_gold",
            Self::PreservationCyan => "preservation_cyan",
            Self::NihilityViolet => "nihility_violet",
            Self::HuntEmerald => "hunt_emerald",
            Self::EruditionSapphire => "erudition_sapphire",
        }
    }

    /// Returns the deterministic PBR material parameters for this Stellaron crystal variant.
    ///
    /// Colors keep minor channels tightly suppressed so crystals stay saturated and distinct
    /// under warm key lighting in both WebGL2 and Vulkan tonemapping, while keeping peak pulsed
    /// emissive (`* STELLARON_EMISSIVE_MAX`) strictly below [`STELLARON_MAX_HDR_EMISSIVE`] and
    /// translucent alpha inside `0.55..=0.80`.
    #[must_use]
    pub const fn pbr_spec(self) -> StellaronCrystalPbrSpec {
        match self {
            Self::AstralGold => StellaronCrystalPbrSpec {
                base_rgba: [1.00, 0.72, 0.04, 0.74],
                emissive_rgb: [2.10, 1.26, 0.04],
                metallic: 0.64,
                perceptual_roughness: 0.12,
                reflectance: 0.74,
            },
            Self::PreservationCyan => StellaronCrystalPbrSpec {
                base_rgba: [0.02, 0.88, 1.00, 0.72],
                emissive_rgb: [0.02, 1.62, 2.10],
                metallic: 0.56,
                perceptual_roughness: 0.11,
                reflectance: 0.76,
            },
            Self::NihilityViolet => StellaronCrystalPbrSpec {
                base_rgba: [0.74, 0.06, 1.00, 0.74],
                emissive_rgb: [1.48, 0.04, 2.10],
                metallic: 0.60,
                perceptual_roughness: 0.12,
                reflectance: 0.72,
            },
            Self::HuntEmerald => StellaronCrystalPbrSpec {
                base_rgba: [0.04, 0.98, 0.28, 0.72],
                emissive_rgb: [0.04, 2.08, 0.32],
                metallic: 0.58,
                perceptual_roughness: 0.11,
                reflectance: 0.74,
            },
            Self::EruditionSapphire => StellaronCrystalPbrSpec {
                base_rgba: [0.04, 0.26, 1.00, 0.74],
                emissive_rgb: [0.04, 0.36, 2.12],
                metallic: 0.62,
                perceptual_roughness: 0.10,
                reflectance: 0.78,
            },
        }
    }

    /// Maps each Commander seat lane (`0..4`) to its matching Stellaron crystal hue.
    #[must_use]
    pub const fn from_seat_index(seat_index: u8) -> Self {
        match seat_index % 4 {
            0 => Self::PreservationCyan,
            1 => Self::HuntEmerald,
            2 => Self::AstralGold,
            _ => Self::NihilityViolet,
        }
    }

    /// Maps any of the 8 core HSR Paths (`EIGHT_HSR_PATHS`) to its matching Stellaron hue.
    #[must_use]
    pub const fn from_hsr_path(path: ArtSubjectKind) -> Self {
        match path {
            ArtSubjectKind::Preservation => Self::PreservationCyan,
            ArtSubjectKind::Hunt | ArtSubjectKind::Abundance => Self::HuntEmerald,
            ArtSubjectKind::Erudition | ArtSubjectKind::Remembrance => Self::EruditionSapphire,
            ArtSubjectKind::Nihility => Self::NihilityViolet,
            ArtSubjectKind::Harmony | ArtSubjectKind::Destruction => Self::AstralGold,
            _ => Self::AstralGold,
        }
    }

    fn from_path_label(label: &str) -> Option<Self> {
        let lower = label.to_ascii_lowercase();
        if lower.contains("preservation") || lower.contains("cyan") || lower.contains("shield") {
            Some(Self::from_hsr_path(ArtSubjectKind::Preservation))
        } else if lower.contains("nihility") || lower.contains("violet") || lower.contains("void") {
            Some(Self::from_hsr_path(ArtSubjectKind::Nihility))
        } else if lower.contains("hunt") || lower.contains("emerald") {
            Some(Self::from_hsr_path(ArtSubjectKind::Hunt))
        } else if lower.contains("abundance") {
            Some(Self::from_hsr_path(ArtSubjectKind::Abundance))
        } else if lower.contains("erudition") || lower.contains("sapphire") {
            Some(Self::from_hsr_path(ArtSubjectKind::Erudition))
        } else if lower.contains("remembrance") {
            Some(Self::from_hsr_path(ArtSubjectKind::Remembrance))
        } else if lower.contains("harmony") {
            Some(Self::from_hsr_path(ArtSubjectKind::Harmony))
        } else if lower.contains("destruction") {
            Some(Self::from_hsr_path(ArtSubjectKind::Destruction))
        } else if lower.contains("astral") || lower.contains("gold") || lower.contains("elation") {
            Some(Self::AstralGold)
        } else {
            None
        }
    }

    /// Returns `true` for generic placeholder aura labels stamped across all commander cards
    /// (such as `"astral_gold"` in live bridge sync) so they do not override seat-distinct
    /// crystal tinting when no explicit HSR Path is supplied.
    fn is_generic_default_aura(label: &str) -> bool {
        matches!(
            label.trim().to_ascii_lowercase().as_str(),
            "" | "astral_gold" | "default" | "commander" | "none"
        )
    }

    /// Resolves a deterministic Stellaron crystal variant from explicit HSR Path metadata,
    /// non-generic `path_aura_id`, optional Commander `seat_index`, and MTG color identity
    /// letters (`W`/`U`/`B`/`R`/`G`/`C`).
    ///
    /// When neither an explicit HSR Path nor a non-generic `path_aura_id` is set and a
    /// `seat_index` is provided, [`Self::from_seat_index`] guarantees all 4 pod seats receive
    /// 4 distinct vivid crystal tints instead of collapsing to `AstralGold`.
    #[must_use]
    pub fn from_card_metadata(
        path_aura_id: Option<&str>,
        hsr_path: Option<&str>,
        color_identity: &str,
        seat_index: Option<u8>,
    ) -> Self {
        if let Some(v) = hsr_path
            .filter(|label| !Self::is_generic_default_aura(label))
            .and_then(Self::from_path_label)
        {
            return v;
        }
        if let Some(v) = path_aura_id
            .filter(|label| !Self::is_generic_default_aura(label))
            .and_then(Self::from_path_label)
        {
            return v;
        }
        if let Some(seat) = seat_index {
            return Self::from_seat_index(seat);
        }

        let mut has_w = false;
        let mut has_u = false;
        let mut has_b = false;
        let mut has_r = false;
        let mut has_g = false;
        let mut has_c = false;
        for ch in color_identity.chars() {
            match ch.to_ascii_uppercase() {
                'W' => has_w = true,
                'U' => has_u = true,
                'B' => has_b = true,
                'R' => has_r = true,
                'G' => has_g = true,
                'C' => has_c = true,
                _ => {}
            }
        }
        let color_count =
            u8::from(has_w) + u8::from(has_u) + u8::from(has_b) + u8::from(has_r) + u8::from(has_g);
        if color_count >= 2 {
            if has_w && has_u && color_count == 2 {
                return Self::PreservationCyan;
            }
            return Self::AstralGold;
        }
        if has_u {
            Self::EruditionSapphire
        } else if has_b {
            Self::NihilityViolet
        } else if has_g {
            Self::HuntEmerald
        } else if has_w || has_r {
            Self::AstralGold
        } else if has_c {
            Self::PreservationCyan
        } else {
            Self::AstralGold
        }
    }
}

/// Infers the nearest Commander seat index (`0..4`) from tabletop world coordinates `[x, y, z]`.
#[must_use]
pub fn infer_seat_index_from_pos(world_pos: [f32; 3]) -> u8 {
    let x = sanitize_finite_f32(world_pos[0], 0.0);
    let z = sanitize_finite_f32(world_pos[2], 0.0);
    if x <= -3.5 {
        1
    } else if x >= 3.5 {
        3
    } else if z <= -1.0 {
        2
    } else {
        0
    }
}

/// Resolves the [`StellaronCrystalVariant`] for a live card entity, its face spec, and position.
#[must_use]
pub fn resolve_stellaron_variant_for_card(
    card: &Card3dEntity,
    face: &CardFaceRasterInput,
    world_pos: [f32; 3],
) -> StellaronCrystalVariant {
    let seat = infer_seat_index_from_pos(world_pos);
    StellaronCrystalVariant::from_card_metadata(
        card.path_aura_id.as_deref(),
        face.hsr_path.as_deref(),
        &face.color_identity,
        Some(seat),
    )
}

/// Samples a subtle bounded HDR emissive multiplier for a Stellaron crystal.
///
/// Honors `reduced_motion` and `TacticalFlatOverlay` by returning a calm steady `1.0`.
#[must_use]
pub fn sample_stellaron_emissive_factor(
    anim_time: f32,
    bob_phase: f32,
    flat_mode: bool,
    reduced_motion: bool,
) -> f32 {
    if reduced_motion || flat_mode {
        return 1.0;
    }
    let t = sanitize_dt_secs(anim_time);
    let p = sanitize_finite_f32(bob_phase, 0.0);
    let amplitude = (STELLARON_EMISSIVE_MAX - STELLARON_EMISSIVE_MIN) * 0.5;
    let wave = (t * STELLARON_EMISSIVE_PULSE_FREQ_RAD + p).sin();
    let raw = 1.0 + wave * amplitude;
    sanitize_finite_f32(raw, 1.0).clamp(STELLARON_EMISSIVE_MIN, STELLARON_EMISSIVE_MAX)
}

/// Hovering 3D faceted translucent Stellaron crystal floating above hero or aura-bound permanents.
#[derive(Component, Debug, Clone, Copy)]
pub struct Card3dHoloPrism {
    /// Owner card entity driving elevation and clarity flattening.
    pub owner: Entity,
    /// Deterministic sinusoidal phase offset.
    pub bob_phase: f32,
    /// Base hovering height above the card slab in tabletop meters.
    pub base_height: f32,
    /// Accumulated animation clock in seconds.
    pub anim_time: f32,
    /// Color-tinted translucent Stellaron crystal palette variant.
    pub variant: StellaronCrystalVariant,
}

/// Kind of stacked 3D zone tower placed beside each Commander seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneTowerKind {
    /// 99/100-card library stack.
    Library,
    /// Graveyard discard stack.
    Graveyard,
    /// Command zone pedestal stack.
    CommandZone,
}

/// Stacked 3D zone tower mesh scaled dynamically to live card counts.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneTower3d {
    /// Owning seat index (`0..4`).
    pub seat_index: u8,
    /// Zone represented by this tower.
    pub kind: ZoneTowerKind,
    /// Last rendered card count controlling vertical slab height.
    pub card_count: u32,
}

/// Non-squashed textured top-cap card slab resting flush atop a [`ZoneTower3d`] stack.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneTowerTopCap {
    /// Owning [`ZoneTower3d`] entity.
    pub owner: Entity,
    /// Owning seat index (`0..4`).
    pub seat_index: u8,
    /// Zone represented by this top cap.
    pub kind: ZoneTowerKind,
    /// Card count currently baked into this cap's ASCII corner badge.
    pub card_count: u32,
}

/// Subtle glowing low-profile perimeter bezel framing the base of a [`ZoneTower3d`] stack.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneTowerRimAccent {
    /// Owning [`ZoneTower3d`] entity.
    pub owner: Entity,
    /// Owning seat index (`0..4`).
    pub seat_index: u8,
    /// Zone represented by this rim bezel.
    pub kind: ZoneTowerKind,
}

/// Cached Bevy [`Image`] and [`StandardMaterial`] handles keyed by `(ZoneTowerKind, card_count)`
/// so all 4 Commander seats share identical sleeve/count textures with zero per-frame allocations.
#[derive(Resource, Debug, Default)]
pub struct ZoneTowerTextureCache {
    /// Cached sRGB top-cap textures (Astral Express sleeve, graveyard slab, astral cyan vault).
    pub top_images: HashMap<(ZoneTowerKind, u32), Handle<Image>>,
    /// Cached PBR materials wrapping each unique `(kind, card_count)` top-cap texture.
    pub top_materials: HashMap<(ZoneTowerKind, u32), Handle<StandardMaterial>>,
    /// Total number of unique top-cap `Image` assets allocated.
    pub top_allocations: u64,
    /// Total number of cache hits avoiding redundant texture generation.
    pub cache_hits: u64,
}

impl ZoneTowerTextureCache {
    /// Returns a cached top-cap [`StandardMaterial`] for `(kind, card_count)`, generating
    /// and uploading the procedural RGBA8 texture only on the first cache miss.
    pub fn get_or_insert_top_material(
        &mut self,
        kind: ZoneTowerKind,
        card_count: u32,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        let key = (kind, card_count);
        if let Some(handle) = self.top_materials.get(&key) {
            self.cache_hits = self.cache_hits.saturating_add(1);
            return handle.clone();
        }

        let tex = images.add(build_zone_top_cap_texture(kind, card_count));
        self.top_images.insert(key, tex.clone());
        self.top_allocations = self.top_allocations.saturating_add(1);

        let (metallic, roughness, reflectance) = match kind {
            ZoneTowerKind::Library => (0.28, 0.34, 0.55),
            ZoneTowerKind::Graveyard => (0.14, 0.52, 0.40),
            ZoneTowerKind::CommandZone => (0.42, 0.26, 0.62),
        };
        let mat = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(tex),
            metallic,
            perceptual_roughness: roughness,
            reflectance,
            ..StandardMaterial::default()
        });
        self.top_materials.insert(key, mat.clone());
        mat
    }
}

/// Visual classification for soaring 3D Bezier battlefield arcs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetingArcKind {
    /// Declared attacker arrow soaring across combat lanes.
    Attack,
    /// Declared blocker intercept curve.
    Block,
    /// Targeted spell or activated ability arc.
    Target,
    /// Stack spell resolution arc.
    Spell,
}

/// One active 3D cubic Bezier arc drawn with Bevy [`Gizmos`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BattlefieldTargetingArc {
    /// Arc origin in world coordinates `[x, y, z]`.
    pub source: [f32; 3],
    /// Arc destination in world coordinates `[x, y, z]`.
    pub target: [f32; 3],
    /// Semantic arc kind determining color and apex elevation.
    pub kind: TargetingArcKind,
}

/// Queue of active 3D Bezier arcs rendered each frame via `bevy_gizmos`.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Table3dTargetingArcQueue {
    /// Active arcs drawn during the current frame.
    pub arcs: Vec<BattlefieldTargetingArc>,
}

/// Per-seat zone card counts driving stacked 3D library/graveyard/command-zone towers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatZoneCounts {
    /// Cards remaining in library.
    pub library: u32,
    /// Cards currently in graveyard.
    pub graveyard: u32,
    /// Commanders currently resting in command zone.
    pub command_zone: u32,
}

impl Default for SeatZoneCounts {
    fn default() -> Self {
        Self {
            library: 92,
            graveyard: 4,
            command_zone: 1,
        }
    }
}

/// Resource tracking live zone tower counts for all 4 Commander seats.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table3dZoneTowers {
    /// Zone counts indexed by seat `0..4`.
    pub seats: [SeatZoneCounts; 4],
}

/// Clean ECS interaction message emitted by `bevy_picking` 3D pointer observers.
#[derive(Message, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Table3dInteractionEvent {
    /// Pointer hovered onto a 3D card slab.
    CardHovered {
        /// ECS entity of the card slab.
        entity_bits: u64,
        /// Rules object identifier of the card.
        object_id: ObjectId,
        /// Cluster identifier of the card.
        cluster_id: u64,
    },
    /// Pointer moved off a 3D card slab.
    CardUnhovered {
        /// ECS entity of the card slab.
        entity_bits: u64,
        /// Rules object identifier of the card.
        object_id: ObjectId,
        /// Cluster identifier of the card.
        cluster_id: u64,
    },
    /// Pointer clicked a 3D card slab.
    CardClicked {
        /// ECS entity of the card slab.
        entity_bits: u64,
        /// Rules object identifier of the card.
        object_id: ObjectId,
        /// Cluster identifier of the card.
        cluster_id: u64,
    },
}

/// Tuning knobs for [`EfTabletop3dScenePlugin`].
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table3dSceneConfig {
    /// Target minimum unobstructed table surface ratio (`>= 0.80`).
    pub min_unobstructed_ratio: f32,
    /// Angular slerp rate for smooth 90-degree tap rotation.
    pub tap_rotation_speed: f32,
    /// Number of line segments sampled per 3D Bezier targeting arc.
    pub arc_segments: usize,
    /// Populate sample combat/targeting arcs so the arena reads live immediately.
    pub spawn_demo_arcs: bool,
    /// Attach real `bevy_picking` hover/click observers to spawned card slabs.
    pub enable_picking_observers: bool,
    /// Subtle tilt angle in radians toward the local player camera.
    pub card_tilt_radians: f32,
}

impl Default for Table3dSceneConfig {
    fn default() -> Self {
        Self {
            min_unobstructed_ratio: MIN_UNOBSTRUCTED_TABLE_RATIO,
            tap_rotation_speed: 12.0,
            arc_segments: 24,
            spawn_demo_arcs: true,
            enable_picking_observers: true,
            card_tilt_radians: 0.08,
        }
    }
}

/// Cached procedural PBR mesh, texture, and material handles shared by tabletop entities.
#[derive(Resource, Debug, Clone)]
pub struct Table3dSceneAssets {
    /// Procedural PBR felt/stone arena table albedo texture.
    pub table_texture: Handle<Image>,
    /// Table surface material.
    pub table_material: Handle<StandardMaterial>,
    /// Subtle metallic arena divider trim material.
    pub divider_material: Handle<StandardMaterial>,
    /// Default matte card slab material.
    pub card_material: Handle<StandardMaterial>,
    /// Emissive cyan playability rim material.
    pub rim_cyan_material: Handle<StandardMaterial>,
    /// Emissive gold commander/hover rim material.
    pub rim_gold_material: Handle<StandardMaterial>,
    /// Idle dark rim material when unhighlighted.
    pub rim_idle_material: Handle<StandardMaterial>,
    /// Emissive emerald auto-tap land highlight halo material.
    pub land_halo_material: Handle<StandardMaterial>,
    /// Default translucent crystalline holographic prism material handle.
    pub holo_prism_material: Handle<StandardMaterial>,
    /// Per-variant translucent faceted Stellaron crystal PBR materials.
    pub holo_prism_materials: HashMap<StellaronCrystalVariant, Handle<StandardMaterial>>,
    /// Zone tower card-edge stack material (library default).
    pub tower_material: Handle<StandardMaterial>,
    /// Command zone pedestal material.
    pub command_tower_material: Handle<StandardMaterial>,
    /// Graveyard striated deck-edge stack material.
    pub graveyard_tower_material: Handle<StandardMaterial>,
    /// Hollow glowing rim bezel material for Library stacks (celestial gold/indigo).
    pub zone_rim_library_material: Handle<StandardMaterial>,
    /// Hollow glowing rim bezel material for Graveyard stacks (muted slate-violet).
    pub zone_rim_graveyard_material: Handle<StandardMaterial>,
    /// Hollow glowing rim bezel material for CommandZone/Exile stacks (astral cyan).
    pub zone_rim_command_material: Handle<StandardMaterial>,
    /// Emissive golden Commander halo ring material.
    pub commander_halo_material: Handle<StandardMaterial>,
    /// Darkened backing slab material used for logarithmic token stack fan layers.
    pub token_fan_material: Handle<StandardMaterial>,
    /// Cached emissive rim materials keyed by [`StackManaColor`] for the Spell Stack Tower.
    pub stack_rim_materials: HashMap<StackManaColor, Handle<StandardMaterial>>,
    /// Card slab mesh handle.
    pub card_slab_mesh: Handle<Mesh>,
    /// Slightly oversized thin rim border mesh handle.
    pub card_rim_mesh: Handle<Mesh>,
    /// Flat disc halo mesh handle for auto-tap land highlights.
    pub land_halo_mesh: Handle<Mesh>,
    /// Procedural golden ring mesh encircling Commander slabs.
    pub commander_halo_mesh: Handle<Mesh>,
    /// Low-poly crystal prism mesh handle hovering above hero permanents.
    pub holo_prism_mesh: Handle<Mesh>,
    /// Unit-height layered deck-stack mesh handle scaled vertically for zone towers.
    pub tower_mesh: Handle<Mesh>,
    /// Thin non-squashed upright-UV top cap slab mesh handle for zone stacks.
    pub tower_top_cap_mesh: Handle<Mesh>,
    /// Low-profile hollow rectangular rim bezel mesh encircling zone stack bases.
    pub tower_rim_mesh: Handle<Mesh>,
}

/// Real Bevy `0.20.1` 3D PBR Commander tabletop plugin.
///
/// Works cleanly in full windowed Bevy apps (`DefaultPlugins` / `PbrPlugin` + `GizmoPlugin`)
/// and degrades safely without panicking when mounted inside minimal headless apps lacking
/// asset resources (`Assets<Mesh>`, `Assets<StandardMaterial>`, `Assets<Image>`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct EfTabletop3dScenePlugin {
    /// Scene layout, gizmo arc, and picking configuration.
    pub config: Table3dSceneConfig,
}

impl Plugin for EfTabletop3dScenePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<Tabletop3dRuntimePlugin>() {
            app.add_plugins(Tabletop3dRuntimePlugin);
        }
        if !app.is_plugin_added::<bevy::gizmos::GizmoPlugin>()
            && app.world().contains_resource::<bevy::asset::AssetServer>()
        {
            use bevy::asset::AssetApp;
            use bevy::gizmos::config::DefaultGizmoConfigGroup;
            use bevy::gizmos::{AppGizmoBuilder, GizmoAsset, GizmoHandles};
            app.init_asset::<GizmoAsset>()
                .init_resource::<GizmoHandles>()
                .init_gizmo_group::<DefaultGizmoConfigGroup>();
        }

        let mut arcs = Table3dTargetingArcQueue::default();
        if self.config.spawn_demo_arcs {
            arcs.arcs = default_commander_demo_arcs();
        }

        app.insert_resource(self.config.clone())
            .insert_resource(arcs)
            .init_resource::<Table3dZoneTowers>()
            .init_resource::<ZoneTowerTextureCache>()
            .init_resource::<CardFaceTextureCache>()
            .init_resource::<Card3dInspectState>()
            .init_resource::<Table3dBurstRingQueue>()
            .init_resource::<BurstTriggerTracker>()
            .init_resource::<Table3dSpellStackQueue>()
            .init_resource::<Table3dCombatLungeQueue>()
            .add_message::<Table3dInteractionEvent>()
            .add_systems(Startup, setup_tabletop_3d_scene)
            .add_systems(
                Update,
                (
                    sync_swarm_badge_adapters_to_face_specs,
                    ApplyDeferred,
                    sync_card_3d_meshes,
                    sync_spell_stack_tower,
                    animate_holo_prisms_and_towers,
                    step_burst_rings,
                    sync_3d_camera_from_rig,
                    draw_targeting_gizmo_arcs.run_if(
                        bevy::ecs::schedule::common_conditions::resource_exists::<
                            bevy::gizmos::config::GizmoConfigStore,
                        >,
                    ),
                    draw_spell_stack_resolve_beams.run_if(
                        bevy::ecs::schedule::common_conditions::resource_exists::<
                            bevy::gizmos::config::GizmoConfigStore,
                        >,
                    ),
                    draw_burst_gizmo_rings.run_if(
                        bevy::ecs::schedule::common_conditions::resource_exists::<
                            bevy::gizmos::config::GizmoConfigStore,
                        >,
                    ),
                )
                    .chain()
                    .in_set(Tabletop3dScheduleSet::Scene3d),
            );
    }
}

/// Spawns the MTG Arena-inspired 3D Commander battlefield: camera, lighting rig,
/// procedural PBR arena table surface, divider trim, 4 mana-themed seat lane inlays,
/// and 12 stacked 3D zone towers (library, graveyard, command zone per seat).
pub fn setup_tabletop_3d_scene(
    mut commands: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    images: Option<ResMut<Assets<Image>>>,
    zone_towers: Res<Table3dZoneTowers>,
    mut zone_tex_cache: Option<ResMut<ZoneTowerTextureCache>>,
) {
    let (Some(mut meshes), Some(mut materials), Some(mut images)) = (meshes, materials, images)
    else {
        return;
    };

    let table_texture = images.add(build_procedural_arena_table_texture());
    let table_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.21, 0.25),
        base_color_texture: Some(table_texture.clone()),
        perceptual_roughness: 0.78,
        metallic: 0.08,
        reflectance: 0.35,
        ..StandardMaterial::default()
    });
    let divider_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.48, 0.42, 0.30),
        metallic: 0.86,
        perceptual_roughness: 0.24,
        emissive: LinearRgba::rgb(0.04, 0.03, 0.01),
        ..StandardMaterial::default()
    });
    let card_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.90, 0.88, 0.84),
        perceptual_roughness: 0.36,
        metallic: 0.06,
        ..StandardMaterial::default()
    });
    let rim_cyan_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.82, 0.96),
        emissive: LinearRgba::rgb(0.35, 2.2, 2.8),
        perceptual_roughness: 0.22,
        ..StandardMaterial::default()
    });
    let rim_gold_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.98, 0.80, 0.28),
        emissive: LinearRgba::rgb(2.6, 1.85, 0.35),
        metallic: 0.65,
        perceptual_roughness: 0.24,
        ..StandardMaterial::default()
    });
    let rim_idle_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.11, 0.14),
        perceptual_roughness: 0.55,
        metallic: 0.15,
        ..StandardMaterial::default()
    });
    let land_halo_material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.18, 0.95, 0.62, 0.72),
        emissive: LinearRgba::rgb(0.25, 1.9, 1.1),
        perceptual_roughness: 0.25,
        ..StandardMaterial::default()
    });
    let mut holo_prism_materials = HashMap::with_capacity(StellaronCrystalVariant::ALL.len());
    for variant in StellaronCrystalVariant::ALL {
        holo_prism_materials.insert(variant, materials.add(variant.pbr_spec().build_material()));
    }
    let holo_prism_material = holo_prism_materials
        .get(&StellaronCrystalVariant::PreservationCyan)
        .cloned()
        .unwrap_or_else(|| {
            materials.add(
                StellaronCrystalVariant::PreservationCyan
                    .pbr_spec()
                    .build_material(),
            )
        });
    let library_edge_tex = images.add(build_zone_stack_edge_texture(ZoneTowerKind::Library));
    let graveyard_edge_tex = images.add(build_zone_stack_edge_texture(ZoneTowerKind::Graveyard));
    let command_edge_tex = images.add(build_zone_stack_edge_texture(ZoneTowerKind::CommandZone));

    let tower_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(library_edge_tex),
        perceptual_roughness: 0.42,
        metallic: 0.24,
        reflectance: 0.48,
        ..StandardMaterial::default()
    });
    let graveyard_tower_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(graveyard_edge_tex),
        perceptual_roughness: 0.54,
        metallic: 0.16,
        reflectance: 0.38,
        ..StandardMaterial::default()
    });
    let command_tower_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(command_edge_tex),
        metallic: 0.55,
        perceptual_roughness: 0.30,
        reflectance: 0.58,
        ..StandardMaterial::default()
    });
    let zone_rim_library_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.94, 0.76, 0.30),
        emissive: LinearRgba::rgb(0.92, 0.66, 0.18),
        metallic: 0.72,
        perceptual_roughness: 0.24,
        ..StandardMaterial::default()
    });
    let zone_rim_graveyard_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.58, 0.48, 0.76),
        emissive: LinearRgba::rgb(0.36, 0.26, 0.58),
        metallic: 0.42,
        perceptual_roughness: 0.36,
        ..StandardMaterial::default()
    });
    let zone_rim_command_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.22, 0.84, 0.96),
        emissive: LinearRgba::rgb(0.24, 0.96, 1.28),
        metallic: 0.58,
        perceptual_roughness: 0.22,
        ..StandardMaterial::default()
    });
    let commander_halo_material = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.84, 0.28),
        emissive: LinearRgba::rgb(
            COMMANDER_HALO_BASE_EMISSIVE[0],
            COMMANDER_HALO_BASE_EMISSIVE[1],
            COMMANDER_HALO_BASE_EMISSIVE[2],
        ),
        metallic: 0.85,
        perceptual_roughness: 0.18,
        ..StandardMaterial::default()
    });
    let token_fan_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.22, 0.28),
        metallic: 0.22,
        perceptual_roughness: 0.48,
        ..StandardMaterial::default()
    });
    let mut stack_rim_materials = HashMap::with_capacity(StackManaColor::ALL.len());
    for mana_color in StackManaColor::ALL {
        let rgb = mana_color.rim_rgb();
        let mat = materials.add(StandardMaterial {
            base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
            emissive: LinearRgba::rgb(rgb[0] * 2.4, rgb[1] * 2.4, rgb[2] * 2.4),
            metallic: 0.45,
            perceptual_roughness: 0.22,
            ..StandardMaterial::default()
        });
        stack_rim_materials.insert(mana_color, mat);
    }

    let card_slab_mesh = meshes.add(build_card_slab_mesh());
    let card_rim_mesh = meshes.add(Cuboid::new(
        CARD_SLAB_WIDTH + 0.08,
        CARD_SLAB_THICKNESS * 0.65,
        CARD_SLAB_LENGTH + 0.08,
    ));
    let land_halo_mesh = meshes.add(Cylinder::new(CARD_SLAB_LENGTH * 0.58, 0.02));
    let commander_halo_mesh = meshes.add(build_commander_halo_mesh());
    let holo_prism_mesh = meshes.add(build_stellaron_crystal_mesh());
    let tower_mesh = meshes.add(build_layered_zone_stack_mesh());
    let tower_top_cap_mesh =
        meshes.add(build_card_slab_mesh_with_thickness(ZONE_TOP_CAP_THICKNESS));
    let tower_rim_mesh = meshes.add(build_zone_rim_frame_mesh());

    let assets = Table3dSceneAssets {
        table_texture,
        table_material: table_material.clone(),
        divider_material: divider_material.clone(),
        card_material,
        rim_cyan_material,
        rim_gold_material,
        rim_idle_material,
        land_halo_material,
        holo_prism_material,
        holo_prism_materials,
        tower_material: tower_material.clone(),
        command_tower_material: command_tower_material.clone(),
        graveyard_tower_material: graveyard_tower_material.clone(),
        zone_rim_library_material: zone_rim_library_material.clone(),
        zone_rim_graveyard_material: zone_rim_graveyard_material.clone(),
        zone_rim_command_material: zone_rim_command_material.clone(),
        commander_halo_material,
        token_fan_material,
        stack_rim_materials,
        card_slab_mesh,
        card_rim_mesh,
        land_halo_mesh,
        commander_halo_mesh,
        holo_prism_mesh,
        tower_mesh: tower_mesh.clone(),
        tower_top_cap_mesh: tower_top_cap_mesh.clone(),
        tower_rim_mesh: tower_rim_mesh.clone(),
    };

    // Primary angled Commander overview camera (>80% unobstructed table view).
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 12.0, 13.5).looking_at(Vec3::new(0.0, 0.0, -0.5), Vec3::Y),
        Tabletop3dCamera,
    ));

    // Warm key directional light + cool sky fill + subtle rim accent.
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.68, 0.74, 0.88),
        brightness: 260.0,
        ..GlobalAmbientLight::default()
    });
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.96, 0.88),
            illuminance: 12_500.0,
            shadow_maps_enabled: true,
            ..DirectionalLight::default()
        },
        Transform::from_xyz(7.5, 16.0, 9.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        PointLight {
            color: Color::srgb(0.55, 0.78, 1.0),
            intensity: 480_000.0,
            range: 28.0,
            ..PointLight::default()
        },
        Transform::from_xyz(-8.5, 7.2, -5.0),
    ));
    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.80, 0.56),
            intensity: 340_000.0,
            range: 24.0,
            ..PointLight::default()
        },
        Transform::from_xyz(8.5, 6.4, -4.5),
    ));

    // Textured procedural PBR Commander arena table surface.
    let table_mesh = meshes.add(
        Plane3d::default()
            .mesh()
            .size(ARENA_TABLE_WIDTH, ARENA_TABLE_DEPTH),
    );
    commands.spawn((
        Mesh3d(table_mesh),
        MeshMaterial3d(table_material),
        Transform::from_xyz(0.0, 0.0, 0.0),
        ArenaTableSurface,
    ));

    // Sleek low-profile metallic battlefield divider trim crossing center lane.
    let center_divider_mesh = meshes.add(Cuboid::new(
        ARENA_TABLE_WIDTH - 1.4,
        DIVIDER_TRIM_HEIGHT,
        DIVIDER_TRIM_WIDTH,
    ));
    commands.spawn((
        Mesh3d(center_divider_mesh),
        MeshMaterial3d(divider_material.clone()),
        Transform::from_xyz(0.0, DIVIDER_TRIM_HEIGHT * 0.5, 0.0),
    ));
    let cross_divider_mesh = meshes.add(Cuboid::new(
        DIVIDER_TRIM_WIDTH,
        DIVIDER_TRIM_HEIGHT,
        ARENA_TABLE_DEPTH - 1.4,
    ));
    commands.spawn((
        Mesh3d(cross_divider_mesh),
        MeshMaterial3d(divider_material),
        Transform::from_xyz(0.0, DIVIDER_TRIM_HEIGHT * 0.5, -0.5),
    ));

    // Sleek low-profile metallic seat trim strips keeping >80% of the table uncluttered.
    let seat_inlays: [(u8, [f32; 3], Vec3, Vec3); 4] = [
        (
            0,
            [0.24, 0.68, 0.94],
            Vec3::new(0.0, SEAT_LANE_TRIM_HEIGHT * 0.5, 5.2),
            Vec3::new(6.8, SEAT_LANE_TRIM_HEIGHT, SEAT_LANE_TRIM_WIDTH),
        ),
        (
            1,
            [0.26, 0.78, 0.52],
            Vec3::new(-7.1, SEAT_LANE_TRIM_HEIGHT * 0.5, -0.4),
            Vec3::new(SEAT_LANE_TRIM_WIDTH, SEAT_LANE_TRIM_HEIGHT, 5.8),
        ),
        (
            2,
            [0.92, 0.72, 0.28],
            Vec3::new(0.0, SEAT_LANE_TRIM_HEIGHT * 0.5, -5.2),
            Vec3::new(6.8, SEAT_LANE_TRIM_HEIGHT, SEAT_LANE_TRIM_WIDTH),
        ),
        (
            3,
            [0.82, 0.38, 0.62],
            Vec3::new(7.1, SEAT_LANE_TRIM_HEIGHT * 0.5, -0.4),
            Vec3::new(SEAT_LANE_TRIM_WIDTH, SEAT_LANE_TRIM_HEIGHT, 5.8),
        ),
    ];
    for (seat_index, accent, pos, scale) in seat_inlays {
        let inlay_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(accent[0], accent[1], accent[2]),
            emissive: LinearRgba::rgb(accent[0] * 0.26, accent[1] * 0.26, accent[2] * 0.26),
            metallic: 0.84,
            perceptual_roughness: 0.24,
            ..StandardMaterial::default()
        });
        let inlay_mesh = meshes.add(Cuboid::new(scale.x, scale.y, scale.z));
        commands.spawn((
            Mesh3d(inlay_mesh),
            MeshMaterial3d(inlay_mat),
            Transform::from_translation(pos),
            ArenaSeatLane {
                seat_index,
                mana_accent: accent,
            },
        ));
    }

    // Layered textured 3D library, graveyard, and command-zone stacks for all 4 Commander seats.
    let mut local_zone_cache = ZoneTowerTextureCache::default();
    for seat_index in 0_u8..4_u8 {
        let anchor = Vec3::from_array(default_seat_anchor(PlayerId(u32::from(seat_index)), true));
        let counts = zone_towers.seats[usize::from(seat_index)];
        let side = if anchor.x < 0.0 { 1.0 } else { -1.0 };

        let zones = [
            (
                ZoneTowerKind::Library,
                counts.library,
                Vec3::new(side * 2.55, 0.0, 0.75),
            ),
            (
                ZoneTowerKind::Graveyard,
                counts.graveyard,
                Vec3::new(side * 1.45, 0.0, 0.75),
            ),
            (
                ZoneTowerKind::CommandZone,
                counts.command_zone,
                Vec3::new(-side * 2.55, 0.0, 0.75),
            ),
        ];

        for (kind, card_count, offset) in zones {
            let height = tower_height_for_count(kind, card_count);
            let base_xz = anchor + offset;
            let (edge_mat, rim_mat) = match kind {
                ZoneTowerKind::Library => {
                    (tower_material.clone(), zone_rim_library_material.clone())
                }
                ZoneTowerKind::Graveyard => (
                    graveyard_tower_material.clone(),
                    zone_rim_graveyard_material.clone(),
                ),
                ZoneTowerKind::CommandZone => (
                    command_tower_material.clone(),
                    zone_rim_command_material.clone(),
                ),
            };
            let top_mat = if let Some(cache) = zone_tex_cache.as_deref_mut() {
                cache.get_or_insert_top_material(kind, card_count, &mut images, &mut materials)
            } else {
                local_zone_cache.get_or_insert_top_material(
                    kind,
                    card_count,
                    &mut images,
                    &mut materials,
                )
            };

            let tower_entity = commands
                .spawn((
                    Mesh3d(tower_mesh.clone()),
                    MeshMaterial3d(edge_mat),
                    Transform::from_translation(base_xz + Vec3::Y * (height * 0.5))
                        .with_scale(Vec3::new(1.0, height, 1.0)),
                    ZoneTower3d {
                        seat_index,
                        kind,
                        card_count,
                    },
                ))
                .id();

            // Crisp non-squashed upright top cap (Astral Express sleeve / graveyard / astral cyan vault).
            commands.spawn((
                Mesh3d(tower_top_cap_mesh.clone()),
                MeshMaterial3d(top_mat),
                Transform::from_translation(
                    base_xz + Vec3::Y * (height + ZONE_TOP_CAP_THICKNESS * 0.5),
                ),
                ZoneTowerTopCap {
                    owner: tower_entity,
                    seat_index,
                    kind,
                    card_count,
                },
            ));

            // Subtle hollow glowing zone rim bezel seated flush around the stack base.
            commands.spawn((
                Mesh3d(tower_rim_mesh.clone()),
                MeshMaterial3d(rim_mat),
                Transform::from_translation(base_xz + Vec3::Y * 0.009),
                Visibility::Visible,
                ZoneTowerRimAccent {
                    owner: tower_entity,
                    seat_index,
                    kind,
                },
            ));
        }
    }

    commands.insert_resource(assets);
}

type CardSyncQueryItem<'a> = (
    Entity,
    &'a Card3dEntity,
    &'a SwarmClusterTransform,
    Option<&'a SwarmBadgeAdapter>,
    &'a mut Transform,
    Option<&'a Card3dFaceSpec>,
    Option<&'a mut Card3dMesh>,
    Option<&'a mut Card3dMotionState>,
    Option<&'a mut MeshMaterial3d<StandardMaterial>>,
);

type RimGlowFilter = (Without<Card3dEntity>, Without<Card3dHoloPrism>);

type DefaultCardFaceTemplate = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<(i32, i32)>,
);

/// Synchronizes 3D tilted card slab meshes, procedural RGBA8 card face & foil textures,
/// baked pure-ASCII token count badges, logarithmic token stack fan backing layers (`<= 5` per
/// cluster, `<= 64` total at 1M tokens), eased 90-degree tap rotations, smooth attack/block
/// lunge arcs, hover-lift/inspect tilt, playability/commander rims & golden halos, auto-tap land
/// halos, hovering crystal prisms, summon/cast/attack/impact burst rings, and `bevy_picking`
/// observers from live [`Card3dEntity`] + [`SwarmClusterTransform`] components.
#[allow(clippy::too_many_arguments)]
pub fn sync_card_3d_meshes(
    mut commands: Commands,
    assets: Option<Res<Table3dSceneAssets>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut texture_cache: ResMut<CardFaceTextureCache>,
    inspect_state: Res<Card3dInspectState>,
    arc_queue: Res<Table3dTargetingArcQueue>,
    mut lunge_queue: ResMut<Table3dCombatLungeQueue>,
    mut burst_queue: ResMut<Table3dBurstRingQueue>,
    mut burst_tracker: ResMut<BurstTriggerTracker>,
    (config, clarity, time_step): (
        Res<Table3dSceneConfig>,
        Res<ClarityTransitionState>,
        Res<RuntimeTimeStep>,
    ),
    mut cards: Query<CardSyncQueryItem<'_>>,
    mut rims: Query<(&Card3dRimGlow, &mut MeshMaterial3d<StandardMaterial>), RimGlowFilter>,
    mut halos: Query<(&Card3dLandHalo, &mut Visibility)>,
    mut prisms: Query<
        (&mut Card3dHoloPrism, &mut MeshMaterial3d<StandardMaterial>),
        Without<Card3dEntity>,
    >,
    fan_layers: Query<(Entity, &TokenFanLayerMesh)>,
) {
    let Some(assets) = assets else {
        return;
    };
    let dt = sanitize_dt_secs(time_step.dt_secs);
    let reduced_motion = is_reduced_motion(&clarity);
    let motion_alpha = if reduced_motion {
        1.0
    } else {
        sanitize_finite_f32(1.0 - (-inspect_state.lerp_speed.max(0.1) * dt).exp(), 1.0)
            .clamp(0.0, 1.0)
    };
    let tap_rate =
        sanitize_finite_f32(config.tap_rotation_speed.max(0.5) * 0.28, 3.36).clamp(1.5, 6.0);

    // Emit cast/attack burst rings once for each newly appearing Attack or Spell arc.
    let mut current_arc_keys = HashSet::with_capacity(arc_queue.arcs.len());
    for arc in &arc_queue.arcs {
        let key = arc_signature_hash(arc);
        current_arc_keys.insert(key);
        if !burst_tracker.seen_arc_keys.contains(&key) {
            let safe_source = sanitize_world_coord(arc.source);
            match arc.kind {
                TargetingArcKind::Attack => {
                    burst_queue.spawn_burst(safe_source, CardBurstKind::Attack)
                }
                TargetingArcKind::Spell => {
                    burst_queue.spawn_burst(safe_source, CardBurstKind::Cast)
                }
                TargetingArcKind::Block | TargetingArcKind::Target => {}
            }
        }
    }
    burst_tracker.seen_arc_keys = current_arc_keys;

    // Drain pending lunge requests into a quick lookup map keyed by ObjectId.
    let mut pending_lunges: HashMap<ObjectId, CombatLungeRequest> = HashMap::new();
    for req in lunge_queue.pending.drain(..) {
        pending_lunges.insert(req.object_id, req);
    }

    // Compute globally bounded logarithmic token fan layers (1..=5 per cluster, <= 64 total),
    // honoring live `SwarmVisualBadge::display_instances` whenever present.
    let mut card_entities: Vec<Entity> = Vec::new();
    let mut counts_and_layers: Vec<(u64, usize)> = Vec::new();
    for (entity, _, swarm_tf, badge_opt, _, _, _, _, _) in &cards {
        let count = badge_opt.map_or(swarm_tf.count, |b| b.count);
        let desired_layers = badge_opt.map_or_else(
            || logarithmic_token_fan_count(count),
            clamped_swarm_display_instances,
        );
        card_entities.push(entity);
        counts_and_layers.push((count, desired_layers));
    }
    let fan_allocations =
        enforce_swarm_badge_mesh_budget(&counts_and_layers, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);
    let mut desired_fan_by_entity: HashMap<Entity, usize> =
        HashMap::with_capacity(card_entities.len());
    for (entity, total_layers) in card_entities.into_iter().zip(fan_allocations) {
        desired_fan_by_entity.insert(entity, total_layers);
    }

    let mut existing_fan_by_owner: HashMap<Entity, Vec<(Entity, usize)>> = HashMap::new();
    for (layer_entity, layer) in &fan_layers {
        existing_fan_by_owner
            .entry(layer.owner)
            .or_default()
            .push((layer_entity, layer.layer_index));
    }

    let mut prism_by_owner: HashMap<Entity, (StellaronCrystalVariant, [f32; 3])> = HashMap::new();
    for (
        entity,
        card,
        swarm_tf,
        badge_opt,
        mut transform,
        face_spec_opt,
        existing_mesh,
        existing_motion,
        existing_mat,
    ) in &mut cards
    {
        let token_count = badge_opt.map_or(swarm_tf.count, |b| b.count);
        let safe_current_pos = sanitize_world_coord(swarm_tf.current_pos);
        let mut resolved_face = face_spec_opt
            .map(|s| s.input.clone())
            .unwrap_or_else(|| default_face_spec_for_entity(card));
        if let Some(badge) = badge_opt {
            apply_swarm_badge_to_face_input(badge, &mut resolved_face);
        }
        let crystal_variant =
            resolve_stellaron_variant_for_card(card, &resolved_face, safe_current_pos);
        prism_by_owner.insert(entity, (crystal_variant, safe_current_pos));
        let face_digest = if token_count > 1 {
            resolved_face.cache_digest() ^ token_count.rotate_left(17)
        } else {
            resolved_face.cache_digest()
        };
        let is_inspected = inspect_state.inspected_object == Some(card.object_id);
        let desired_total_layers = desired_fan_by_entity.get(&entity).copied().unwrap_or(1);

        if let Some(mut card_mesh) = existing_mesh {
            card_mesh.object_id = card.object_id;
            card_mesh.cluster_id = card.cluster_id;
            card_mesh.role = if card.lod_tier.is_hero_3d() {
                Card3dRole::Commander
            } else {
                Card3dRole::Standard
            };

            let (target_lift, target_tilt, target_scale) =
                card_target_motion(card_mesh.is_hovered(), is_inspected, &inspect_state);

            let (
                lift,
                tilt_boost,
                scale,
                tap_progress,
                lunge_offset,
                lunge_pitch,
                lunge_scale,
                became_tapped,
                needs_mat_refresh,
            ) = if let Some(mut motion) = existing_motion {
                motion.lift_offset = sanitize_finite_f32(
                    motion.lift_offset + (target_lift - motion.lift_offset) * motion_alpha,
                    target_lift,
                );
                motion.tilt_boost_radians = sanitize_finite_f32(
                    motion.tilt_boost_radians
                        + (target_tilt - motion.tilt_boost_radians) * motion_alpha,
                    target_tilt,
                );
                motion.scale_factor = sanitize_finite_f32(
                    motion.scale_factor + (target_scale - motion.scale_factor) * motion_alpha,
                    target_scale,
                );

                let target_tap = if is_inspected || !card_mesh.is_tapped {
                    0.0
                } else {
                    1.0
                };
                if reduced_motion {
                    motion.tap_progress = target_tap;
                } else {
                    let cur_tap =
                        sanitize_finite_f32(motion.tap_progress, target_tap).clamp(0.0, 1.0);
                    motion.tap_progress = if cur_tap < target_tap {
                        (cur_tap + tap_rate * dt).min(target_tap)
                    } else if cur_tap > target_tap {
                        (cur_tap - tap_rate * dt).max(target_tap)
                    } else {
                        cur_tap
                    };
                }

                if let Some(req) = pending_lunges.remove(&card.object_id) {
                    motion.active_lunge = Some(CombatLungeState::new(
                        req.kind,
                        safe_current_pos,
                        sanitize_world_coord(req.target),
                    ));
                }

                let mut l_offset = [0.0_f32; 3];
                let mut l_pitch = 0.0_f32;
                let mut l_scale = 1.0_f32;
                if let Some(mut lunge) = motion.active_lunge {
                    if lunge.tick_with_reduced_motion(dt, reduced_motion) {
                        burst_queue.spawn_burst(
                            sanitize_world_coord(lunge.impact_point()),
                            CardBurstKind::Impact,
                        );
                    }
                    l_offset = lunge.sample_offset();
                    l_pitch = lunge.sample_pitch_radians();
                    l_scale = lunge.sample_recoil_scale();
                    if lunge.is_finished() {
                        motion.active_lunge = None;
                    } else {
                        motion.active_lunge = Some(lunge);
                    }
                }

                let newly_tapped = card_mesh.is_tapped && !motion.last_is_tapped;
                motion.last_is_tapped = card_mesh.is_tapped;
                let refresh = motion.bound_face_digest != Some(face_digest);
                if refresh {
                    motion.bound_face_digest = Some(face_digest);
                }
                (
                    motion.lift_offset,
                    motion.tilt_boost_radians,
                    motion.scale_factor,
                    motion.tap_progress,
                    l_offset,
                    l_pitch,
                    l_scale,
                    newly_tapped,
                    refresh,
                )
            } else {
                let init_tap = if is_inspected || !card_mesh.is_tapped {
                    0.0
                } else {
                    1.0
                };
                commands.entity(entity).insert(Card3dMotionState {
                    lift_offset: target_lift,
                    tilt_boost_radians: target_tilt,
                    scale_factor: target_scale,
                    tap_progress: init_tap,
                    active_lunge: None,
                    last_is_tapped: card_mesh.is_tapped,
                    bound_face_digest: Some(face_digest),
                });
                (
                    target_lift,
                    target_tilt,
                    target_scale,
                    init_tap,
                    [0.0; 3],
                    0.0,
                    1.0,
                    false,
                    true,
                )
            };

            let base_pos = Vec3::from_array(safe_current_pos)
                + Vec3::from_array(sanitize_finite_vec3(lunge_offset))
                + Vec3::Y * (CARD_SLAB_THICKNESS * 0.5 + 0.02 + sanitize_finite_f32(lift, 0.0));
            transform.translation = Vec3::from_array(sanitize_world_coord(base_pos.to_array()));
            let combined_scale = sanitize_finite_f32(scale * lunge_scale, 1.0).clamp(0.5, 2.5);
            transform.scale = Vec3::splat(combined_scale);

            if became_tapped {
                burst_queue.spawn_burst(safe_current_pos, CardBurstKind::Attack);
            }

            if needs_mat_refresh
                && let (Some(imgs), Some(mats), Some(mut mat_comp)) = (
                    images.as_deref_mut(),
                    materials.as_deref_mut(),
                    existing_mat,
                )
            {
                mat_comp.0 = texture_cache.get_or_insert_material_with_count(
                    &resolved_face,
                    token_count,
                    imgs,
                    mats,
                );
            }

            // Smooth eased 90-degree tap yaw combined with hover/inspect tilt and lunge pitch.
            let target_yaw =
                tap_angle_eased(sanitize_finite_f32(tap_progress, 0.0).clamp(0.0, 1.0));
            let elev = sanitize_finite_f32(swarm_tf.current_elevation, 0.0).clamp(0.0, 1.0);
            let base_tilt = sanitize_finite_f32(config.card_tilt_radians, 0.0) * elev;
            let combined_pitch =
                sanitize_finite_f32(base_tilt + tilt_boost + lunge_pitch, 0.0).clamp(-0.55, 1.25);
            transform.rotation =
                Quat::from_rotation_y(target_yaw) * Quat::from_rotation_x(combined_pitch);

            reconcile_token_fan_layers(
                &mut commands,
                entity,
                desired_total_layers,
                existing_fan_by_owner.remove(&entity).unwrap_or_default(),
                &assets,
            );
        } else {
            let is_commander = card.lod_tier.is_hero_3d();
            let base_pos =
                Vec3::from_array(safe_current_pos) + Vec3::Y * (CARD_SLAB_THICKNESS * 0.5 + 0.02);
            transform.translation = base_pos;
            transform.scale = Vec3::ONE;
            let initial_rot = Quat::from_rotation_x(
                config.card_tilt_radians * swarm_tf.current_elevation.clamp(0.0, 1.0),
            );
            transform.rotation = initial_rot;

            let bound_material = if let (Some(imgs), Some(mats)) =
                (images.as_deref_mut(), materials.as_deref_mut())
            {
                texture_cache.get_or_insert_material_with_count(
                    &resolved_face,
                    token_count,
                    imgs,
                    mats,
                )
            } else {
                assets.card_material.clone()
            };

            let mut ec = commands.entity(entity);
            ec.insert((
                Mesh3d(assets.card_slab_mesh.clone()),
                MeshMaterial3d(bound_material),
                Card3dMesh {
                    object_id: card.object_id,
                    cluster_id: card.cluster_id,
                    is_tapped: false,
                    is_playable: is_commander,
                    is_auto_tap_land: false,
                    role: if is_commander {
                        Card3dRole::Commander
                    } else {
                        Card3dRole::Standard
                    },
                    pointer_state: CardPointerState::Idle,
                },
                Card3dMotionState {
                    lift_offset: 0.0,
                    tilt_boost_radians: 0.0,
                    scale_factor: 1.0,
                    tap_progress: 0.0,
                    active_lunge: None,
                    last_is_tapped: false,
                    bound_face_digest: Some(face_digest),
                },
            ));

            burst_queue.spawn_burst(safe_current_pos, CardBurstKind::Summon);

            if config.enable_picking_observers {
                ec.observe(on_card_pointer_over)
                    .observe(on_card_pointer_out)
                    .observe(on_card_pointer_click);
            }

            // Emissive playability / commander rim frame.
            let initial_rim = if is_commander {
                assets.rim_gold_material.clone()
            } else {
                assets.rim_idle_material.clone()
            };
            commands.spawn((
                ChildOf(entity),
                Mesh3d(assets.card_rim_mesh.clone()),
                MeshMaterial3d(initial_rim),
                Transform::from_xyz(0.0, -0.012, 0.0),
                Card3dRimGlow { owner: entity },
            ));

            // Auto-tap land highlight halo (hidden until flagged as auto-tap source).
            commands.spawn((
                ChildOf(entity),
                Mesh3d(assets.land_halo_mesh.clone()),
                MeshMaterial3d(assets.land_halo_material.clone()),
                Transform::from_xyz(0.0, -0.028, 0.0),
                Visibility::Hidden,
                Card3dLandHalo { owner: entity },
            ));

            // Golden Commander halo ring encircling hero/commander slabs.
            if is_commander {
                commands.spawn((
                    ChildOf(entity),
                    Mesh3d(assets.commander_halo_mesh.clone()),
                    MeshMaterial3d(assets.commander_halo_material.clone()),
                    Transform::from_xyz(0.0, 0.06, 0.0),
                    Visibility::Visible,
                    Card3dCommanderHalo {
                        owner: entity,
                        anim_time: (card.cluster_id as f32) * 0.41,
                    },
                ));
            }

            // Hovering 3D faceted translucent Stellaron crystal above hero / aura-bound permanents.
            if is_commander || card.path_aura_id.is_some() {
                let base_height = if is_commander { 0.95 } else { 0.65 };
                let crystal_mat = assets
                    .holo_prism_materials
                    .get(&crystal_variant)
                    .cloned()
                    .unwrap_or_else(|| assets.holo_prism_material.clone());
                commands.spawn((
                    ChildOf(entity),
                    Mesh3d(assets.holo_prism_mesh.clone()),
                    MeshMaterial3d(crystal_mat),
                    Transform::from_xyz(0.0, base_height, 0.0),
                    Visibility::Visible,
                    Card3dHoloPrism {
                        owner: entity,
                        bob_phase: (card.cluster_id as f32) * 0.73,
                        base_height,
                        anim_time: 0.0,
                        variant: crystal_variant,
                    },
                ));
            }

            reconcile_token_fan_layers(
                &mut commands,
                entity,
                desired_total_layers,
                Vec::new(),
                &assets,
            );
        }
    }

    // Update rim glow emissive materials and auto-tap halo visibility cleanly.
    for (rim, mut mat_handle) in &mut rims {
        if let Ok((_, card, _, _, _, _, Some(card_mesh), _, _)) = cards.get(rim.owner) {
            let inspected = inspect_state.inspected_object == Some(card.object_id);
            mat_handle.0 = if card_mesh.is_commander() || card_mesh.is_hovered() || inspected {
                assets.rim_gold_material.clone()
            } else if card_mesh.is_playable {
                assets.rim_cyan_material.clone()
            } else {
                assets.rim_idle_material.clone()
            };
        }
    }

    for (halo, mut visibility) in &mut halos {
        if let Ok((_, _, _, _, _, _, Some(card_mesh), _, _)) = cards.get(halo.owner) {
            *visibility = if card_mesh.is_auto_tap_land {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
    }

    // Keep existing Stellaron crystal tint synchronized when a card's face spec or aura changes.
    for (mut prism, mut prism_mat) in &mut prisms {
        if let Some((desired_variant, _)) = prism_by_owner.get(&prism.owner)
            && prism.variant != *desired_variant
        {
            prism.variant = *desired_variant;
            prism_mat.0 = assets
                .holo_prism_materials
                .get(desired_variant)
                .cloned()
                .unwrap_or_else(|| assets.holo_prism_material.clone());
        }
    }
}

fn reconcile_token_fan_layers(
    commands: &mut Commands,
    owner: Entity,
    desired_total_layers: usize,
    existing: Vec<(Entity, usize)>,
    assets: &Table3dSceneAssets,
) {
    let desired_offsets = compute_token_fan_offsets_for_total_layers(desired_total_layers);
    let desired_count = desired_offsets.len();

    let mut present_by_idx: HashMap<usize, Entity> = HashMap::with_capacity(existing.len());
    for (layer_entity, layer_index) in existing {
        if layer_index == 0 || layer_index > desired_count {
            commands.entity(layer_entity).despawn();
        } else {
            present_by_idx.insert(layer_index, layer_entity);
        }
    }

    for offset in desired_offsets {
        if !present_by_idx.contains_key(&offset.layer_index) {
            commands.spawn((
                ChildOf(owner),
                Mesh3d(assets.card_slab_mesh.clone()),
                MeshMaterial3d(assets.token_fan_material.clone()),
                Transform::from_translation(Vec3::from_array(offset.local_translation))
                    .with_rotation(Quat::from_rotation_y(offset.local_yaw_radians)),
                TokenFanLayerMesh {
                    owner,
                    layer_index: offset.layer_index,
                },
            ));
        }
    }
}

/// Synchronizes floating 3D Spell Stack Tower slabs and mana-colored emissive rim borders
/// from [`Table3dSpellStackQueue`].
#[allow(clippy::too_many_arguments)]
pub fn sync_spell_stack_tower(
    mut commands: Commands,
    assets: Option<Res<Table3dSceneAssets>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut texture_cache: ResMut<CardFaceTextureCache>,
    stack_queue: Res<Table3dSpellStackQueue>,
    mut existing_cards: Query<(
        Entity,
        &mut SpellStackTowerCard,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
    existing_rims: Query<(Entity, &SpellStackRimBorder)>,
) {
    let Some(assets) = assets else {
        return;
    };

    let poses = compute_spell_stack_poses(&stack_queue.items, stack_queue.anchor);
    let visible_start = stack_queue.items.len().saturating_sub(poses.len());
    let visible_items = &stack_queue.items[visible_start..];

    let mut existing_by_id: HashMap<ObjectId, Entity> = HashMap::new();
    for (entity, card, _, _) in &existing_cards {
        existing_by_id.insert(card.object_id, entity);
    }

    let mut alive_ids: HashSet<ObjectId> = HashSet::with_capacity(poses.len());

    for (item, pose) in visible_items.iter().zip(poses.iter()) {
        alive_ids.insert(pose.object_id);
        let safe_label = sanitize_ascii_badge_label(&item.label);
        let face_input = CardFaceRasterInput {
            name: safe_label,
            typeline: sanitize_ascii_badge_label(&item.typeline),
            color_identity: item.color_identity.clone(),
            mana_cost: item.mana_cost.clone(),
            hsr_path: item.hsr_path.clone(),
            power_toughness: None,
            is_foil: pose.is_top_of_stack,
            is_commander: false,
            is_legendary: pose.is_top_of_stack,
        };
        let target_pos = pose.position;
        let target_rot = Quat::from_rotation_x(if pose.is_top_of_stack { 0.42 } else { 0.28 });
        let target_pos_opt = item
            .target_pos
            .map(|t| [t[0] as f32, t[1] as f32, t[2] as f32]);

        let face_mat =
            if let (Some(imgs), Some(mats)) = (images.as_deref_mut(), materials.as_deref_mut()) {
                texture_cache.get_or_insert_material(&face_input, imgs, mats)
            } else {
                assets.card_material.clone()
            };

        if let Some(entity) = existing_by_id.get(&pose.object_id).copied() {
            if let Ok((_, mut stack_card, mut tf, mut mat)) = existing_cards.get_mut(entity) {
                stack_card.resolve_order = pose.resolve_order;
                stack_card.mana_color = item.mana_color;
                stack_card.rim_rgb = pose.rim_rgb;
                stack_card.beam_rgb = pose.beam_rgb;
                stack_card.beam_height = pose.beam_height;
                stack_card.target_pos = target_pos_opt;
                stack_card.is_top_of_stack = pose.is_top_of_stack;
                tf.translation = Vec3::from_array(target_pos);
                tf.rotation = target_rot;
                mat.0 = face_mat;
            }
        } else {
            let rim_mat = assets
                .stack_rim_materials
                .get(&item.mana_color)
                .cloned()
                .unwrap_or_else(|| assets.rim_cyan_material.clone());
            let card_entity = commands
                .spawn((
                    Mesh3d(assets.card_slab_mesh.clone()),
                    MeshMaterial3d(face_mat),
                    Transform::from_translation(Vec3::from_array(target_pos))
                        .with_rotation(target_rot)
                        .with_scale(Vec3::splat(if pose.is_top_of_stack { 1.06 } else { 0.96 })),
                    SpellStackTowerCard {
                        object_id: pose.object_id,
                        resolve_order: pose.resolve_order,
                        mana_color: item.mana_color,
                        rim_rgb: pose.rim_rgb,
                        beam_rgb: pose.beam_rgb,
                        beam_height: pose.beam_height,
                        target_pos: target_pos_opt,
                        is_top_of_stack: pose.is_top_of_stack,
                    },
                ))
                .id();

            commands.spawn((
                ChildOf(card_entity),
                Mesh3d(assets.card_rim_mesh.clone()),
                MeshMaterial3d(rim_mat),
                Transform::from_xyz(0.0, -0.012, 0.0),
                SpellStackRimBorder {
                    owner: card_entity,
                    mana_color: item.mana_color,
                },
            ));
        }
    }

    // Despawn resolved/popped stack cards and their child rim borders.
    let mut despawned_owners = HashSet::new();
    for (entity, card, _, _) in &existing_cards {
        if !alive_ids.contains(&card.object_id) {
            despawned_owners.insert(entity);
            commands.entity(entity).despawn();
        }
    }
    for (rim_entity, rim) in &existing_rims {
        if despawned_owners.contains(&rim.owner) {
            commands.entity(rim_entity).despawn();
        }
    }
}

/// Renders vertical resolve-order beams through the 3D Spell Stack Tower via `bevy_gizmos`.
pub fn draw_spell_stack_resolve_beams(
    stack_cards: Query<(&SpellStackTowerCard, &Transform)>,
    mut gizmos: Gizmos,
) {
    let flat_rot = Quat::from_rotation_x(FRAC_PI_2);
    for (card, tf) in &stack_cards {
        let base = Vec3::new(tf.translation.x, 0.04, tf.translation.z);
        let top = Vec3::new(tf.translation.x, card.beam_height, tf.translation.z);
        let rgb = card.beam_rgb;
        let beam_alpha = if card.is_top_of_stack { 0.92 } else { 0.48 };
        let beam_color = Color::srgba(rgb[0], rgb[1], rgb[2], beam_alpha);

        gizmos.line(base, top, beam_color);
        gizmos.circle(
            Isometry3d::new(base, flat_rot),
            if card.is_top_of_stack { 0.62 } else { 0.42 },
            Color::srgba(rgb[0], rgb[1], rgb[2], beam_alpha * 0.72),
        );

        if card.is_top_of_stack {
            // Bright crown ring marking the next-to-resolve LIFO spell.
            gizmos.circle(
                Isometry3d::new(top, flat_rot),
                0.34,
                Color::srgba(1.0, 0.92, 0.46, 0.95),
            );
        }
    }
}

type TowerTransformFilter = (
    Without<Card3dHoloPrism>,
    Without<Card3dCommanderHalo>,
    Without<ZoneTowerTopCap>,
    Without<ZoneTowerRimAccent>,
);
type TowerCapTransformFilter = (
    Without<Card3dHoloPrism>,
    Without<Card3dCommanderHalo>,
    Without<ZoneTower3d>,
    Without<ZoneTowerRimAccent>,
);

/// Animates hovering holographic crystal prisms and golden Commander halos
/// (flattening in `TacticalFlatOverlay`) and scales layered 3D zone stacks plus their
/// textured Astral Express top caps and ASCII count badges from live counts.
#[allow(clippy::too_many_arguments)]
pub fn animate_holo_prisms_and_towers(
    time_step: Res<RuntimeTimeStep>,
    clarity: Res<ClarityTransitionState>,
    zone_towers: Res<Table3dZoneTowers>,
    assets: Option<Res<Table3dSceneAssets>>,
    mut zone_tex_cache: Option<ResMut<ZoneTowerTextureCache>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    swarms: Query<&SwarmClusterTransform>,
    mut prisms: Query<(&mut Card3dHoloPrism, &mut Transform, &mut Visibility)>,
    mut cmdr_halos: Query<
        (&mut Card3dCommanderHalo, &mut Transform, &mut Visibility),
        Without<Card3dHoloPrism>,
    >,
    mut towers: Query<(&mut ZoneTower3d, &mut Transform), TowerTransformFilter>,
    mut tower_caps: Query<
        (
            &mut ZoneTowerTopCap,
            &mut Transform,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        TowerCapTransformFilter,
    >,
    weather_outputs: Option<Res<TabletopWeatherGemOutputs>>,
) {
    let dt = sanitize_dt_secs(time_step.dt_secs);
    let flat_mode = clarity.active_mode == TacticalClarityMode::TacticalFlatOverlay;
    let reduced_motion = is_reduced_motion(&clarity);

    let mut prism_emissive_by_variant: HashMap<StellaronCrystalVariant, f32> = HashMap::new();
    for (mut prism, mut tf, mut visibility) in &mut prisms {
        prism.anim_time = if reduced_motion {
            0.0
        } else {
            (sanitize_dt_secs(prism.anim_time) + dt).rem_euclid(HALO_CRYSTAL_LOOP_PERIOD_SECS)
        };
        let elevation = swarms.get(prism.owner).map_or(1.0, |s| {
            sanitize_finite_f32(s.current_elevation, 0.0).clamp(0.0, 1.0)
        });
        let sample = sample_holo_crystal(
            prism.anim_time,
            prism.bob_phase,
            prism.base_height,
            elevation,
            flat_mode,
            reduced_motion,
        );
        *visibility = if sample.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        tf.translation.y = sample.height_offset;
        tf.rotation =
            Quat::from_rotation_y(sample.yaw_radians) * Quat::from_rotation_x(sample.pitch_radians);
        if sample.visible {
            let factor = sample_stellaron_emissive_factor(
                prism.anim_time,
                prism.bob_phase,
                flat_mode,
                reduced_motion,
            );
            prism_emissive_by_variant
                .entry(prism.variant)
                .and_modify(|cur| *cur = cur.max(factor))
                .or_insert(factor);
        }
    }

    let mut halo_emissive_intensity: Option<f32> = None;
    for (mut halo, mut tf, mut visibility) in &mut cmdr_halos {
        halo.anim_time = if reduced_motion {
            0.0
        } else {
            (sanitize_dt_secs(halo.anim_time) + dt).rem_euclid(HALO_CRYSTAL_LOOP_PERIOD_SECS)
        };
        let elevation = swarms.get(halo.owner).map_or(1.0, |s| {
            sanitize_finite_f32(s.current_elevation, 0.0).clamp(0.0, 1.0)
        });
        let sample = sample_commander_halo(halo.anim_time, elevation, flat_mode, reduced_motion);
        *visibility = if sample.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        tf.scale = Vec3::new(sample.scale_xz, 1.0, sample.scale_xz);
        tf.rotation = Quat::from_rotation_y(sample.yaw_radians);
        if sample.visible {
            halo_emissive_intensity = Some(
                halo_emissive_intensity.map_or(sample.emissive_intensity, |cur| {
                    cur.max(sample.emissive_intensity)
                }),
            );
        }
    }

    if let (Some(assets), Some(mats)) = (assets.as_deref(), materials.as_deref_mut()) {
        if let Some(mut mat) = mats.get_mut(&assets.commander_halo_material) {
            let intensity = sanitize_finite_f32(halo_emissive_intensity.unwrap_or(1.0), 1.0);
            if let Some(wx) = weather_outputs.as_deref()
                && !flat_mode
            {
                let optics = crate::commander_frame_optics::CommanderFrameOpticsUniforms::from_atmosphere_and_gem(
                    &wx.atmosphere,
                    1.54,
                    0.018,
                    (wx.atmosphere.gem_foil_emissive_scale * 0.5).clamp(0.0, 1.0),
                    [
                        COMMANDER_HALO_BASE_EMISSIVE[0].clamp(0.0, 1.0),
                        COMMANDER_HALO_BASE_EMISSIVE[1].clamp(0.0, 1.0),
                        COMMANDER_HALO_BASE_EMISSIVE[2].clamp(0.0, 1.0),
                    ],
                    0.0,
                    dt,
                );
                let rim = optics.refraction_rim_tint;
                mat.emissive =
                    LinearRgba::rgb(rim[0] * intensity, rim[1] * intensity, rim[2] * intensity);
                mat.perceptual_roughness = optics.frame_roughness;
            } else {
                mat.emissive = LinearRgba::rgb(
                    COMMANDER_HALO_BASE_EMISSIVE[0] * intensity,
                    COMMANDER_HALO_BASE_EMISSIVE[1] * intensity,
                    COMMANDER_HALO_BASE_EMISSIVE[2] * intensity,
                );
            }
        }
        let weather_flash_rgb = if flat_mode {
            [0.0, 0.0, 0.0]
        } else {
            weather_outputs
                .as_deref()
                .map_or([0.0, 0.0, 0.0], |w| w.atmosphere.arena_flash_emissive_rgb)
        };
        for variant in StellaronCrystalVariant::ALL {
            if let Some(handle) = assets.holo_prism_materials.get(&variant)
                && let Some(mut mat) = mats.get_mut(handle)
            {
                let spec = variant.pbr_spec();
                let base_emissive = spec.effective_emissive_rgb(STELLARON_USE_LDR_EMISSIVE);
                let emissive_ceiling = if STELLARON_USE_LDR_EMISSIVE {
                    1.0
                } else {
                    STELLARON_MAX_HDR_EMISSIVE
                };
                let factor = if reduced_motion || flat_mode {
                    1.0
                } else {
                    sanitize_finite_f32(
                        prism_emissive_by_variant
                            .get(&variant)
                            .copied()
                            .unwrap_or(1.0),
                        1.0,
                    )
                    .clamp(STELLARON_EMISSIVE_MIN, STELLARON_EMISSIVE_MAX)
                };
                mat.emissive = LinearRgba::rgb(
                    (base_emissive[0] * factor + sanitize_finite_f32(weather_flash_rgb[0], 0.0))
                        .clamp(0.0, emissive_ceiling),
                    (base_emissive[1] * factor + sanitize_finite_f32(weather_flash_rgb[1], 0.0))
                        .clamp(0.0, emissive_ceiling),
                    (base_emissive[2] * factor + sanitize_finite_f32(weather_flash_rgb[2], 0.0))
                        .clamp(0.0, emissive_ceiling),
                );
            }
        }
    }

    for (mut tower, mut tf) in &mut towers {
        let counts = zone_towers.seats[usize::from(tower.seat_index.min(3))];
        let desired_count = match tower.kind {
            ZoneTowerKind::Library => counts.library,
            ZoneTowerKind::Graveyard => counts.graveyard,
            ZoneTowerKind::CommandZone => counts.command_zone,
        };
        tower.card_count = desired_count;
        let target_height = tower_height_for_count(tower.kind, desired_count);
        tf.scale.y = target_height;
        tf.translation.y = target_height * 0.5;
    }

    for (mut cap, mut tf, mut mat_comp) in &mut tower_caps {
        let counts = zone_towers.seats[usize::from(cap.seat_index.min(3))];
        let desired_count = match cap.kind {
            ZoneTowerKind::Library => counts.library,
            ZoneTowerKind::Graveyard => counts.graveyard,
            ZoneTowerKind::CommandZone => counts.command_zone,
        };
        let target_height = tower_height_for_count(cap.kind, desired_count);
        tf.translation.y = target_height + ZONE_TOP_CAP_THICKNESS * 0.5;
        if cap.card_count != desired_count {
            cap.card_count = desired_count;
            if let (Some(cache), Some(imgs), Some(mats)) = (
                zone_tex_cache.as_deref_mut(),
                images.as_deref_mut(),
                materials.as_deref_mut(),
            ) {
                mat_comp.0 = cache.get_or_insert_top_material(cap.kind, desired_count, imgs, mats);
            }
        }
    }
}

/// Keeps the live Bevy [`Camera3d`] transform synchronized with [`CommanderCameraRig`].
pub fn sync_3d_camera_from_rig(
    rig: Res<CommanderCameraRig>,
    mut cameras: Query<&mut Transform, With<Tabletop3dCamera>>,
) {
    let eye = Vec3::from_array(rig.current_eye);
    let look_at = Vec3::from_array(rig.current_look_at);
    for mut tf in &mut cameras {
        *tf = Transform::from_translation(eye).looking_at(look_at, Vec3::Y);
    }
}

/// Canonical MTG Arena targeting arc gradient colors `(start_rgb, end_rgb)`.
#[must_use]
pub const fn targeting_arc_colors(kind: TargetingArcKind) -> ([f32; 3], [f32; 3]) {
    match kind {
        TargetingArcKind::Attack => ([0.96, 0.20, 0.16], [1.0, 0.48, 0.14]),
        TargetingArcKind::Block => ([0.98, 0.56, 0.12], [1.0, 0.78, 0.22]),
        TargetingArcKind::Target => ([0.18, 0.62, 1.0], [0.24, 0.92, 1.0]),
        TargetingArcKind::Spell => ([0.20, 0.74, 1.0], [0.52, 0.95, 1.0]),
    }
}

/// Renders active 3D cubic Bezier targeting, attack, block, and spell arcs via `bevy_gizmos`.
pub fn draw_targeting_gizmo_arcs(
    config: Res<Table3dSceneConfig>,
    arc_queue: Res<Table3dTargetingArcQueue>,
    mut gizmos: Gizmos,
) {
    let segments = config.arc_segments.max(4);
    for arc in &arc_queue.arcs {
        let start_arr = sanitize_world_coord(arc.source);
        let end_arr = sanitize_world_coord(arc.target);
        let style = targeting_arc_style(arc.kind);
        let apex = targeting_arc_apex(style, start_arr, end_arr);
        let (c0, c1) = compute_targeting_arc_controls(start_arr, end_arr, apex);
        let (s_rgb, e_rgb) = targeting_arc_colors(arc.kind);
        let start_color = Color::srgb(s_rgb[0], s_rgb[1], s_rgb[2]);
        let end_color = Color::srgb(e_rgb[0], e_rgb[1], e_rgb[2]);

        let samples: Vec<(Vec3, Color)> = (0..=segments)
            .map(|i| {
                let t = (i as f32) / (segments as f32);
                let pt = Vec3::from_array(evaluate_cubic_bezier_3d(start_arr, c0, c1, end_arr, t));
                let color = start_color.mix(&end_color, t);
                (pt, color)
            })
            .collect();
        gizmos.linestrip_gradient(samples);

        // Crisp 3D arrowhead chevron aligned with arrival Bezier tangent.
        let end = Vec3::from_array(end_arr);
        let (left, right) = targeting_arc_endpoint_chevron(start_arr, end_arr, c0, c1, 0.32, 0.16);
        gizmos.line(end, Vec3::from_array(left), end_color);
        gizmos.line(end, Vec3::from_array(right), end_color);
    }
}

/// Advances active 3D summon/cast/attack burst rings deterministically every tick,
/// settling immediately in `0 ms` when `reduced_motion` is active.
pub fn step_burst_rings(
    time_step: Res<RuntimeTimeStep>,
    clarity: Res<ClarityTransitionState>,
    mut bursts: ResMut<Table3dBurstRingQueue>,
) {
    if is_reduced_motion(&clarity) {
        bursts.rings.clear();
        return;
    }
    bursts.tick(sanitize_dt_secs(time_step.dt_secs));
}

/// Renders expanding and fading double-ring concentric `bevy_gizmos` 3D burst shockwaves.
pub fn draw_burst_gizmo_rings(
    clarity: Res<ClarityTransitionState>,
    bursts: Res<Table3dBurstRingQueue>,
    mut gizmos: Gizmos,
) {
    if is_reduced_motion(&clarity) {
        return;
    }
    let flat_rot = Quat::from_rotation_x(FRAC_PI_2);
    for ring in &bursts.rings {
        let (radius, alpha) = ring.shockwave_spec().sample_outer(ring.age_secs, false);
        if alpha <= 0.01 {
            continue;
        }
        let (inner_radius, inner_alpha) = ring.current_inner_ring(false);
        let (outer_rgb, inner_rgb) = match ring.kind {
            CardBurstKind::Summon => ((0.22, 0.94, 0.88), (0.98, 0.86, 0.36)),
            CardBurstKind::Cast => ((0.64, 0.42, 1.0), (0.28, 0.90, 1.0)),
            CardBurstKind::Attack => ((1.0, 0.36, 0.20), (1.0, 0.82, 0.24)),
            CardBurstKind::Impact => ((1.0, 0.94, 0.72), (1.0, 0.52, 0.16)),
        };
        let pos = Vec3::from_array(sanitize_world_coord(ring.center));
        let iso = Isometry3d::new(pos, flat_rot);
        gizmos.circle(
            iso,
            radius,
            Color::srgba(outer_rgb.0, outer_rgb.1, outer_rgb.2, alpha),
        );
        if inner_alpha > 0.01 {
            gizmos.circle(
                iso,
                inner_radius,
                Color::srgba(inner_rgb.0, inner_rgb.1, inner_rgb.2, inner_alpha),
            );
        }
    }
}

/// Computes target `(lift_offset, tilt_boost_radians, scale_factor)` for hover/inspect animation.
#[must_use]
pub fn card_target_motion(
    hovered: bool,
    inspected: bool,
    inspect_cfg: &Card3dInspectState,
) -> (f32, f32, f32) {
    if inspected {
        (
            inspect_cfg.inspect_lift_height,
            inspect_cfg.inspect_tilt_radians,
            inspect_cfg.inspect_scale,
        )
    } else if hovered {
        (
            inspect_cfg.hover_lift_height,
            inspect_cfg.hover_tilt_radians,
            inspect_cfg.hover_scale,
        )
    } else {
        (0.0, 0.0, 1.0)
    }
}

/// Synthesizes a rich deterministic fallback [`CardFaceRasterInput`] for cards that do not
/// carry an explicit [`Card3dFaceSpec`] component, spanning all 8 core HSR Paths and G93.2
/// layout motifs (`Artifact`, `Planeswalker`, `Saga`, `DFC Front`/`Back`, and `Land`).
#[must_use]
pub fn default_face_spec_for_entity(card: &Card3dEntity) -> CardFaceRasterInput {
    const PALETTE: [DefaultCardFaceTemplate; 14] = [
        (
            "Gepard, Shield of Belobog",
            "Legendary Creature - Guard",
            "W",
            "{2}{W}{W}",
            Some("Preservation"),
            Some((3, 5)),
        ),
        (
            "Herta, Station Genius",
            "Legendary Creature - Artificer",
            "U",
            "{2}{U}",
            Some("Erudition"),
            Some((2, 4)),
        ),
        (
            "Acheron, Horizon Drift",
            "Legendary Creature - Ronin",
            "B",
            "{3}{B}{B}",
            Some("Nihility"),
            Some((5, 4)),
        ),
        (
            "Jingliu, Lunar Edge",
            "Legendary Creature - Warrior",
            "BR",
            "{2}{B}{R}",
            Some("Destruction"),
            Some((5, 3)),
        ),
        (
            "Luocha, Arbor Physician",
            "Legendary Creature - Cleric",
            "WG",
            "{1}{W}{G}",
            Some("Abundance"),
            Some((3, 4)),
        ),
        (
            "Seele, Quantum Butterfly",
            "Legendary Creature - Assassin",
            "G",
            "{1}{G}{G}",
            Some("Hunt"),
            Some((4, 3)),
        ),
        (
            "Robin, Charmony Encore",
            "Legendary Creature - Bard",
            "W",
            "{2}{W}",
            Some("Harmony"),
            Some((2, 4)),
        ),
        (
            "Black Swan, Fated Arcana",
            "Legendary Creature - Seer",
            "U",
            "{2}{U}{B}",
            Some("Remembrance"),
            Some((3, 4)),
        ),
        (
            "Astral Express Astrolabe",
            "Legendary Artifact",
            "C",
            "{3}",
            Some("Erudition"),
            None,
        ),
        (
            "Welt, Starfall Sovereign",
            "Legendary Planeswalker - Welt",
            "UB",
            "{3}{U}{B}",
            Some("Nihility"),
            Some((4, 4)),
        ),
        (
            "Fall of the Stellaron",
            "Enchantment - Saga",
            "WR",
            "{2}{W}{R}",
            Some("Destruction"),
            None,
        ),
        (
            "Stelle, Trailblazer [F]",
            "Legendary DFC Creature - Scout",
            "W",
            "{1}{W}{U}",
            Some("Preservation"),
            Some((3, 3)),
        ),
        (
            "Stelle, Lance of Amber [B]",
            "Legendary DFC Back Creature",
            "R",
            "{2}{R}",
            Some("Preservation"),
            Some((4, 4)),
        ),
        ("Command Tower", "Land", "WUBRG", "", None, None),
    ];

    let is_commander = card.lod_tier.is_hero_3d();
    let idx = (card.object_id.0.wrapping_add(card.cluster_id) as usize) % PALETTE.len();
    let (name, typeline, colors, mana, path, pt) = if is_commander {
        PALETTE[idx % 8]
    } else {
        PALETTE[idx]
    };

    CardFaceRasterInput {
        name: name.to_owned(),
        typeline: typeline.to_owned(),
        color_identity: colors.to_owned(),
        mana_cost: mana.to_owned(),
        hsr_path: path.map(str::to_owned),
        power_toughness: pt,
        is_foil: is_commander || card.path_aura_id.is_some(),
        is_commander,
        is_legendary: is_commander || typeline.contains("Legendary"),
    }
}

/// Builds a flat-shaded faceted Stellaron crystal [`Mesh`] (36 jewel-cut triangles, 108 unique
/// vertices with outward unit face normals for crisp crystalline PBR specular highlights).
#[must_use]
pub fn build_stellaron_crystal_mesh() -> Mesh {
    const SIDES: usize = 6;
    const APEX_Y: f32 = 0.27;
    const CROWN_Y: f32 = 0.085;
    const CROWN_R: f32 = 0.145;
    const GIRDLE_R: f32 = 0.19;

    let top_apex = Vec3::new(0.0, APEX_Y, 0.0);
    let bottom_apex = Vec3::new(0.0, -APEX_Y, 0.0);
    let mut crown = [Vec3::ZERO; SIDES];
    let mut girdle = [Vec3::ZERO; SIDES];
    let mut pavilion = [Vec3::ZERO; SIDES];
    let step = TAU / (SIDES as f32);

    for i in 0..SIDES {
        let a = (i as f32) * step;
        let (sa, ca) = a.sin_cos();
        crown[i] = Vec3::new(ca * CROWN_R, CROWN_Y, sa * CROWN_R);
        pavilion[i] = Vec3::new(ca * CROWN_R, -CROWN_Y, sa * CROWN_R);

        let b = a + step * 0.5;
        let (sb, cb) = b.sin_cos();
        girdle[i] = Vec3::new(cb * GIRDLE_R, 0.0, sb * GIRDLE_R);
    }

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(SIDES * 6 * 3);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(SIDES * 6 * 3);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(SIDES * 6 * 3);
    let mut indices: Vec<u32> = Vec::with_capacity(SIDES * 6 * 3);

    let mut push_facet = |a: Vec3, b: Vec3, c: Vec3| {
        let centroid = (a + b + c) / 3.0;
        let mut n = (b - a).cross(c - a);
        let (vb, vc) = if n.dot(centroid) < 0.0 {
            n = -n;
            (c, b)
        } else {
            (b, c)
        };
        let unit_n = n.normalize_or_zero();
        let base = positions.len() as u32;
        positions.push(a.to_array());
        positions.push(vb.to_array());
        positions.push(vc.to_array());
        let n_arr = unit_n.to_array();
        normals.push(n_arr);
        normals.push(n_arr);
        normals.push(n_arr);
        uvs.push([0.5, 0.0]);
        uvs.push([0.0, 1.0]);
        uvs.push([1.0, 1.0]);
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    };

    for i in 0..SIDES {
        let next = (i + 1) % SIDES;
        // Upper spire cap.
        push_facet(top_apex, crown[next], crown[i]);
        // Staggered upper bezel band (diamond-cut jewel facets).
        push_facet(crown[i], crown[next], girdle[i]);
        push_facet(crown[next], girdle[next], girdle[i]);
        // Staggered lower bezel band.
        push_facet(girdle[i], girdle[next], pavilion[next]);
        push_facet(girdle[i], pavilion[next], pavilion[i]);
        // Lower spire cap.
        push_facet(bottom_apex, pavilion[i], pavilion[next]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Builds a flat 32-segment golden halo ring [`Mesh`] encircling Commander / hero slabs.
#[must_use]
pub fn build_commander_halo_mesh() -> Mesh {
    const SEGMENTS: usize = 32;
    let inner_r = CARD_SLAB_LENGTH * 0.56;
    let outer_r = inner_r + 0.085;
    let mut positions = Vec::with_capacity(SEGMENTS * 2);
    let mut normals = Vec::with_capacity(SEGMENTS * 2);
    let mut uvs = Vec::with_capacity(SEGMENTS * 2);
    let mut indices = Vec::with_capacity(SEGMENTS * 6);

    for i in 0..SEGMENTS {
        let theta = (i as f32) / (SEGMENTS as f32) * TAU;
        let (s, c) = theta.sin_cos();
        positions.push([c * inner_r, 0.0, s * inner_r]);
        positions.push([c * outer_r, 0.0, s * outer_r]);
        normals.push([0.0, 1.0, 0.0]);
        normals.push([0.0, 1.0, 0.0]);
        let u = (i as f32) / (SEGMENTS as f32);
        uvs.push([u, 0.0]);
        uvs.push([u, 1.0]);

        let base = (i * 2) as u32;
        let next = (((i + 1) % SEGMENTS) * 2) as u32;
        indices.extend_from_slice(&[base, next, base + 1, base + 1, next, next + 1]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Builds a thin 3D card slab [`Mesh`] whose `+Y` top face UVs map `[0,0]..[1,1]` upright
/// left-to-right facing the camera (`-Z` top edge, `+Z` bottom edge), while edge and bottom
/// faces sample a crisp border pixel `(0.02, 0.02)` so card stock edges never smear artwork.
#[must_use]
pub fn build_card_slab_mesh() -> Mesh {
    build_card_slab_mesh_with_thickness(CARD_SLAB_THICKNESS)
}

/// Builds a card slab [`Mesh`] with a custom thickness in tabletop meters and upright `+Y` UVs.
#[must_use]
pub fn build_card_slab_mesh_with_thickness(thickness: f32) -> Mesh {
    let hw = CARD_SLAB_WIDTH * 0.5;
    let ht = thickness.max(0.004) * 0.5;
    let hl = CARD_SLAB_LENGTH * 0.5;
    let edge_uv = [0.02_f32, 0.02_f32];

    let positions: Vec<[f32; 3]> = vec![
        // Top (+Y) face: TL, BL, BR, TR (facing +Y, top edge at -Z facing camera upright).
        [-hw, ht, -hl],
        [-hw, ht, hl],
        [hw, ht, hl],
        [hw, ht, -hl],
        // Bottom (-Y) face
        [-hw, -ht, hl],
        [-hw, -ht, -hl],
        [hw, -ht, -hl],
        [hw, -ht, hl],
        // Front (+Z) edge
        [-hw, ht, hl],
        [-hw, -ht, hl],
        [hw, -ht, hl],
        [hw, ht, hl],
        // Back (-Z) edge
        [hw, ht, -hl],
        [hw, -ht, -hl],
        [-hw, -ht, -hl],
        [-hw, ht, -hl],
        // Left (-X) edge
        [-hw, ht, -hl],
        [-hw, -ht, -hl],
        [-hw, -ht, hl],
        [-hw, ht, hl],
        // Right (+X) edge
        [hw, ht, hl],
        [hw, -ht, hl],
        [hw, -ht, -hl],
        [hw, ht, -hl],
    ];

    let normals: Vec<[f32; 3]> = vec![
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
        [0.0, 0.0, -1.0],
        [0.0, 0.0, -1.0],
        [0.0, 0.0, -1.0],
        [-1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
    ];

    let mut uvs = Vec::with_capacity(24);
    // Top face UVs: TL=(0,0), BL=(0,1), BR=(1,1), TR=(1,0).
    uvs.extend_from_slice(&[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]);
    for _ in 4..24 {
        uvs.push(edge_uv);
    }

    let mut indices: Vec<u32> = Vec::with_capacity(36);
    for face in 0_u32..6 {
        let base = face * 4;
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn rgba8_buffer_to_bevy_image(buf: Rgba8Buffer, format: TextureFormat) -> Image {
    Image::new(
        Extent3d {
            width: buf.width,
            height: buf.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        buf.pixels,
        format,
        RenderAssetUsages::default(),
    )
}

fn arc_signature_hash(arc: &BattlefieldTargetingArc) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let kind_byte = match arc.kind {
        TargetingArcKind::Attack => 1_u8,
        TargetingArcKind::Block => 2_u8,
        TargetingArcKind::Target => 3_u8,
        TargetingArcKind::Spell => 4_u8,
    };
    h ^= u64::from(kind_byte);
    h = h.wrapping_mul(0x0100_0000_01b3);
    for f in arc.source.iter().chain(arc.target.iter()) {
        for b in f.to_bits().to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// Real `bevy_picking` observer triggered when a 3D pointer hovers over a card slab.
pub fn on_card_pointer_over(
    event: On<PointerOver>,
    mut cards: Query<&mut Card3dMesh>,
    mut writer: MessageWriter<Table3dInteractionEvent>,
) {
    let target = event.event().entity;
    if let Ok(mut card) = cards.get_mut(target) {
        card.pointer_state = CardPointerState::Hovered;
        writer.write(Table3dInteractionEvent::CardHovered {
            entity_bits: target.to_bits(),
            object_id: card.object_id,
            cluster_id: card.cluster_id,
        });
    }
}

/// Real `bevy_picking` observer triggered when a 3D pointer leaves a card slab.
pub fn on_card_pointer_out(
    event: On<PointerOut>,
    mut cards: Query<&mut Card3dMesh>,
    mut writer: MessageWriter<Table3dInteractionEvent>,
) {
    let target = event.event().entity;
    if let Ok(mut card) = cards.get_mut(target) {
        card.pointer_state = CardPointerState::Idle;
        writer.write(Table3dInteractionEvent::CardUnhovered {
            entity_bits: target.to_bits(),
            object_id: card.object_id,
            cluster_id: card.cluster_id,
        });
    }
}

/// Real `bevy_picking` observer triggered when a 3D pointer clicks a card slab.
pub fn on_card_pointer_click(
    event: On<PointerClick>,
    cards: Query<&Card3dMesh>,
    mut writer: MessageWriter<Table3dInteractionEvent>,
) {
    let target = event.event().entity;
    if let Ok(card) = cards.get(target) {
        writer.write(Table3dInteractionEvent::CardClicked {
            entity_bits: target.to_bits(),
            object_id: card.object_id,
            cluster_id: card.cluster_id,
        });
    }
}

/// Computes deterministic cubic Bezier control points arching cleanly above the battlefield.
#[must_use]
pub fn targeting_arc_controls(start: Vec3, end: Vec3, apex: f32) -> (Vec3, Vec3) {
    let (c0, c1) = compute_targeting_arc_controls(start.to_array(), end.to_array(), apex);
    (Vec3::from_array(c0), Vec3::from_array(c1))
}

/// Evaluates a 3D cubic Bezier curve at parameter `t` in `0.0..=1.0`.
#[must_use]
pub fn cubic_bezier_3d(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    Vec3::from_array(evaluate_cubic_bezier_3d(
        p0.to_array(),
        p1.to_array(),
        p2.to_array(),
        p3.to_array(),
        t,
    ))
}

/// Computes the realistic proportional vertical height for a given zone card count.
///
/// Sized relative to [`CARD_SLAB_WIDTH`] (`0.88m`) so a full 99-card Commander deck rests at
/// `~0.39m` (roughly `44%` of card width) instead of a towering monolith.
#[must_use]
pub fn tower_height_for_count(kind: ZoneTowerKind, card_count: u32) -> f32 {
    if card_count == 0 {
        return 0.018;
    }
    match kind {
        ZoneTowerKind::Library => (0.032 + (card_count as f32) * 0.0036).clamp(0.032, 0.42),
        ZoneTowerKind::Graveyard => (0.024 + (card_count as f32) * 0.0034).clamp(0.024, 0.34),
        ZoneTowerKind::CommandZone => (0.032 + (card_count as f32) * 0.024).clamp(0.032, 0.16),
    }
}

/// Builds a 3-tier slightly staggered unit-height deck-stack [`Mesh`] (`y` in `-0.5..=0.5`)
/// with clean outward normals and continuous vertical side UVs so layered card-edge striations
/// wrap every side convincingly without flat monolithic box edges.
#[must_use]
pub fn build_layered_zone_stack_mesh() -> Mesh {
    struct StackTier {
        y0: f32,
        y1: f32,
        ox: f32,
        oz: f32,
        yaw: f32,
        scale: f32,
        v0: f32,
        v1: f32,
    }
    struct QuadFace {
        corners: [[f32; 3]; 4],
        normal: [f32; 3],
    }

    let tiers = [
        StackTier {
            y0: -0.50,
            y1: -0.16,
            ox: 0.0,
            oz: 0.0,
            yaw: 0.028,
            scale: 1.0,
            v0: 0.0,
            v1: 0.34,
        },
        StackTier {
            y0: -0.16,
            y1: 0.18,
            ox: 0.014,
            oz: -0.010,
            yaw: -0.022,
            scale: 0.985,
            v0: 0.34,
            v1: 0.68,
        },
        StackTier {
            y0: 0.18,
            y1: 0.50,
            ox: 0.0,
            oz: 0.0,
            yaw: 0.0,
            scale: 1.0,
            v0: 0.68,
            v1: 1.0,
        },
    ];

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(tiers.len() * 24);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(tiers.len() * 24);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(tiers.len() * 24);
    let mut indices: Vec<u32> = Vec::with_capacity(tiers.len() * 36);
    let solid_cap_uv = [0.02_f32, 0.02_f32];

    for tier in tiers {
        let hw = CARD_SLAB_WIDTH * 0.5 * tier.scale;
        let hl = CARD_SLAB_LENGTH * 0.5 * tier.scale;
        let (sy, cy) = tier.yaw.sin_cos();

        let rot_pt = |x: f32, y: f32, z: f32| -> [f32; 3] {
            [x * cy + z * sy + tier.ox, y, -x * sy + z * cy + tier.oz]
        };
        let rot_n =
            |nx: f32, ny: f32, nz: f32| -> [f32; 3] { [nx * cy + nz * sy, ny, -nx * sy + nz * cy] };

        let side_faces = [
            // Front (+Z)
            QuadFace {
                corners: [
                    rot_pt(-hw, tier.y1, hl),
                    rot_pt(-hw, tier.y0, hl),
                    rot_pt(hw, tier.y0, hl),
                    rot_pt(hw, tier.y1, hl),
                ],
                normal: rot_n(0.0, 0.0, 1.0),
            },
            // Back (-Z)
            QuadFace {
                corners: [
                    rot_pt(hw, tier.y1, -hl),
                    rot_pt(hw, tier.y0, -hl),
                    rot_pt(-hw, tier.y0, -hl),
                    rot_pt(-hw, tier.y1, -hl),
                ],
                normal: rot_n(0.0, 0.0, -1.0),
            },
            // Left (-X)
            QuadFace {
                corners: [
                    rot_pt(-hw, tier.y1, -hl),
                    rot_pt(-hw, tier.y0, -hl),
                    rot_pt(-hw, tier.y0, hl),
                    rot_pt(-hw, tier.y1, hl),
                ],
                normal: rot_n(-1.0, 0.0, 0.0),
            },
            // Right (+X)
            QuadFace {
                corners: [
                    rot_pt(hw, tier.y1, hl),
                    rot_pt(hw, tier.y0, hl),
                    rot_pt(hw, tier.y0, -hl),
                    rot_pt(hw, tier.y1, -hl),
                ],
                normal: rot_n(1.0, 0.0, 0.0),
            },
        ];

        for face in side_faces {
            let base = positions.len() as u32;
            positions.extend_from_slice(&face.corners);
            normals.extend_from_slice(&[face.normal; 4]);
            uvs.extend_from_slice(&[
                [0.0, tier.v1],
                [0.0, tier.v0],
                [1.0, tier.v0],
                [1.0, tier.v1],
            ]);
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        // Top (+Y) and Bottom (-Y) caps sampling a solid border texel.
        let top_base = positions.len() as u32;
        positions.extend_from_slice(&[
            rot_pt(-hw, tier.y1, -hl),
            rot_pt(-hw, tier.y1, hl),
            rot_pt(hw, tier.y1, hl),
            rot_pt(hw, tier.y1, -hl),
        ]);
        normals.extend_from_slice(&[[0.0, 1.0, 0.0]; 4]);
        uvs.extend_from_slice(&[solid_cap_uv; 4]);
        indices.extend_from_slice(&[
            top_base,
            top_base + 1,
            top_base + 2,
            top_base,
            top_base + 2,
            top_base + 3,
        ]);

        let bot_base = positions.len() as u32;
        positions.extend_from_slice(&[
            rot_pt(-hw, tier.y0, hl),
            rot_pt(-hw, tier.y0, -hl),
            rot_pt(hw, tier.y0, -hl),
            rot_pt(hw, tier.y0, hl),
        ]);
        normals.extend_from_slice(&[[0.0, -1.0, 0.0]; 4]);
        uvs.extend_from_slice(&[solid_cap_uv; 4]);
        indices.extend_from_slice(&[
            bot_base,
            bot_base + 1,
            bot_base + 2,
            bot_base,
            bot_base + 2,
            bot_base + 3,
        ]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Builds a sleek low-profile hollow rectangular perimeter bezel [`Mesh`] encircling a zone
/// stack footprint without z-fighting underneath the stack.
#[must_use]
pub fn build_zone_rim_frame_mesh() -> Mesh {
    let ihw = CARD_SLAB_WIDTH * 0.5 + 0.015;
    let ihl = CARD_SLAB_LENGTH * 0.5 + 0.015;
    let ohw = ihw + 0.048;
    let ohl = ihl + 0.048;
    let hy = 0.009;

    // 4 non-overlapping rectangular rim bars forming a clean frame.
    let bars: [(f32, f32, f32, f32); 4] = [
        (-ohw, ohw, ihl, ohl),   // front (+Z)
        (-ohw, ohw, -ohl, -ihl), // back (-Z)
        (-ohw, -ihw, -ihl, ihl), // left (-X)
        (ihw, ohw, -ihl, ihl),   // right (+X)
    ];

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(bars.len() * 20);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(bars.len() * 20);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(bars.len() * 20);
    let mut indices: Vec<u32> = Vec::with_capacity(bars.len() * 30);

    struct QuadFace {
        corners: [[f32; 3]; 4],
        normal: [f32; 3],
    }

    for (x0, x1, z0, z1) in bars {
        let faces = [
            // Top (+Y)
            QuadFace {
                corners: [[x0, hy, z0], [x0, hy, z1], [x1, hy, z1], [x1, hy, z0]],
                normal: [0.0, 1.0, 0.0],
            },
            // Front (+Z)
            QuadFace {
                corners: [[x0, hy, z1], [x0, -hy, z1], [x1, -hy, z1], [x1, hy, z1]],
                normal: [0.0, 0.0, 1.0],
            },
            // Back (-Z)
            QuadFace {
                corners: [[x1, hy, z0], [x1, -hy, z0], [x0, -hy, z0], [x0, hy, z0]],
                normal: [0.0, 0.0, -1.0],
            },
            // Left (-X)
            QuadFace {
                corners: [[x0, hy, z0], [x0, -hy, z0], [x0, -hy, z1], [x0, hy, z1]],
                normal: [-1.0, 0.0, 0.0],
            },
            // Right (+X)
            QuadFace {
                corners: [[x1, hy, z1], [x1, -hy, z1], [x1, -hy, z0], [x1, hy, z0]],
                normal: [1.0, 0.0, 0.0],
            },
        ];

        for face in faces {
            let base = positions.len() as u32;
            positions.extend_from_slice(&face.corners);
            normals.extend_from_slice(&[face.normal; 4]);
            uvs.extend_from_slice(&[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]);
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Builds a deterministic `128x128` RGBA8 layered card-edge striation texture tailored to each
/// [`ZoneTowerKind`] so stacked sides show tactile horizontal card layers and gilded rims.
#[must_use]
pub fn build_zone_stack_edge_texture(kind: ZoneTowerKind) -> Image {
    let size = ZONE_EDGE_TEXTURE_SIZE;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);

    for y in 0..size {
        let row_in_card = y % 4;
        let card_idx = y / 4;
        let packet_seam = y % 32 == 0;
        let card_jitter =
            ((((card_idx.wrapping_mul(37)).wrapping_add(13)) % 19) as f32 - 9.0) * 1.4;

        let (base_r, base_g, base_b) = match kind {
            ZoneTowerKind::Library => match row_in_card {
                0 => (18.0, 20.0, 42.0),    // crisp dark shadow groove between cards
                1 => (48.0, 56.0, 108.0),   // indigo sleeve edge
                2 => (212.0, 182.0, 114.0), // celestial gold/ivory card edge catch-light
                _ => (154.0, 132.0, 92.0),  // warm parchment cardstock body
            },
            ZoneTowerKind::Graveyard => match row_in_card {
                0 => (22.0, 18.0, 32.0),
                1 => (64.0, 56.0, 86.0),
                2 => (144.0, 134.0, 166.0),
                _ => (96.0, 86.0, 116.0),
            },
            ZoneTowerKind::CommandZone => {
                if y < 6 || y >= size - 6 {
                    (218.0, 182.0, 92.0) // brushed gold top/bottom pedestal bevel
                } else if y % 16 == 8 || y % 16 == 9 {
                    (58.0, 206.0, 236.0) // glowing astral cyan inlay channel
                } else {
                    match row_in_card {
                        0 => (16.0, 22.0, 34.0),
                        1 => (38.0, 54.0, 74.0),
                        2 => (62.0, 88.0, 112.0),
                        _ => (30.0, 42.0, 58.0),
                    }
                }
            }
        };

        for x in 0..size {
            let nx = (x as f32) / (size as f32);
            let grain = ((x as f32 * 0.61 + card_idx as f32 * 1.9).sin()) * 4.5;
            // Subtle dark edge shading toward left/right corners for 3D stack crispness.
            let corner_dist = nx.min(1.0 - nx);
            let edge_shade = if corner_dist < 0.06 {
                0.62 + (corner_dist / 0.06) * 0.38
            } else {
                1.0
            };
            let seam_boost = if packet_seam { 0.72 } else { 1.0 };

            let r = (base_r + card_jitter + grain) * edge_shade * seam_boost;
            let g = (base_g + card_jitter * 0.85 + grain) * edge_shade * seam_boost;
            let b = (base_b + card_jitter * 0.7 + grain) * edge_shade * seam_boost;

            pixels.push(r.clamp(0.0, 255.0) as u8);
            pixels.push(g.clamp(0.0, 255.0) as u8);
            pixels.push(b.clamp(0.0, 255.0) as u8);
            pixels.push(255);
        }
    }

    Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// Builds a deterministic `160x224` RGBA8 top-cap texture for a [`ZoneTower3d`] stack:
/// - `Library`: ornate Astral Express cosmic card-back sleeve (indigo velvet, gold filigree,
///   diagonal star-rail orbits, central 8-point starburst compass rose, twinkling starfield)
/// - `Graveyard`: weathered slate-violet slab with cracked hourglass/memory-shard motif
/// - `CommandZone`: astral cyan celestial vault slab with diamond prism & gold corner rivets
///
/// Every non-empty and empty cap includes a high-contrast pure-ASCII zone label and count pill.
#[must_use]
pub fn build_zone_top_cap_texture(kind: ZoneTowerKind, card_count: u32) -> Image {
    let w = ZONE_TOP_TEXTURE_WIDTH;
    let h = ZONE_TOP_TEXTURE_HEIGHT;
    let mut buf = Rgba8Canvas::new(w, h);
    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.5;
    let cy = hf * 0.5 - 6.0;

    if card_count == 0 {
        // Recessed empty zone mat with dashed outline and large pure-ASCII "0".
        let accent = match kind {
            ZoneTowerKind::Library => [224, 184, 92],
            ZoneTowerKind::Graveyard => [146, 128, 182],
            ZoneTowerKind::CommandZone => [62, 212, 240],
        };
        for y in 0..h {
            for x in 0..w {
                let dx = (x as f32 - cx) / (wf * 0.5);
                let dy = (y as f32 - cy) / (hf * 0.5);
                let d = (dx * dx + dy * dy).sqrt();
                let vign = (1.0 - d * 0.35).clamp(0.55, 1.0);
                buf.set_rgb(
                    x,
                    y,
                    [
                        (18.0 * vign) as u8,
                        (20.0 * vign) as u8,
                        (30.0 * vign) as u8,
                    ],
                );
            }
        }
        buf.stroke_dashed_rect(10, 10, w - 11, h - 11, 2, 10, 6, accent);
        buf.stroke_ring(cx, cy, 34.0, 1.8, accent, 145);
        let tag = zone_ascii_tag(kind);
        buf.draw_ascii_centered(tag, w / 2, 28, 2, accent);
        buf.draw_ascii_centered("0", w / 2, (cy as u32).saturating_sub(10), 4, accent);
        return buf.into_image();
    }

    match kind {
        ZoneTowerKind::Library => {
            // Deep velvet indigo cosmic backdrop with subtle diagonal nebula wash.
            for y in 0..h {
                for x in 0..w {
                    let nx = (x as f32 - cx) / (wf * 0.5);
                    let ny = (y as f32 - cy) / (hf * 0.5);
                    let rad = (nx * nx + ny * ny).sqrt();
                    let glow = (1.0 - rad * 0.72).clamp(0.0, 1.0);
                    let band = (-(nx * 0.75 + ny * 0.52).powi(2) * 5.0).exp();
                    let r = 11.0 + glow * 26.0 + band * 18.0;
                    let g = 15.0 + glow * 30.0 + band * 24.0;
                    let b = 38.0 + glow * 58.0 + band * 48.0;
                    buf.set_rgb(
                        x,
                        y,
                        [r.min(255.0) as u8, g.min(255.0) as u8, b.min(255.0) as u8],
                    );
                }
            }

            // Deterministic twinkling starfield sparkles.
            let mut seed: u32 = 0x5A3F_91D7;
            for _ in 0..68 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let sx = 18 + (seed % (w - 36));
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let sy = 18 + (seed % (h - 36));
                let bright = (seed >> 24) > 175;
                let col = if bright {
                    [255, 244, 210]
                } else {
                    [168, 196, 255]
                };
                buf.blend_pixel(sx as i32, sy as i32, col, if bright { 235 } else { 155 });
                if bright {
                    buf.blend_pixel(sx as i32 - 1, sy as i32, col, 130);
                    buf.blend_pixel(sx as i32 + 1, sy as i32, col, 130);
                    buf.blend_pixel(sx as i32, sy as i32 - 1, col, 130);
                    buf.blend_pixel(sx as i32, sy as i32 + 1, col, 130);
                }
            }

            let gold = [234, 194, 96];
            let pale_gold = [255, 232, 168];
            let indigo_mid = [46, 58, 122];

            // Outer celestial gold double filigree border & corner brackets.
            buf.stroke_rect(6, 6, w - 7, h - 7, 3, gold);
            buf.stroke_rect(13, 13, w - 14, h - 14, 1, [196, 162, 82]);
            buf.fill_diamond(14.0, 14.0, 7.0, 7.0, pale_gold, 245);
            buf.fill_diamond(wf - 14.0, 14.0, 7.0, 7.0, pale_gold, 245);
            buf.fill_diamond(14.0, hf - 14.0, 7.0, 7.0, pale_gold, 245);
            buf.fill_diamond(wf - 14.0, hf - 14.0, 7.0, 7.0, pale_gold, 245);

            // Diagonal Astral Express star-rail orbital ellipses.
            buf.stroke_tilted_ellipse(cx, cy, 62.0, 24.0, -0.58, 2.1, gold, 225);
            buf.stroke_tilted_ellipse(cx, cy, 52.0, 18.0, 0.52, 1.5, [132, 208, 255], 185);
            // Tiny golden railcar glint along the primary star-rail orbit.
            buf.fill_circle(cx + 38.0, cy - 26.0, 3.6, pale_gold, 250);
            buf.fill_circle(cx - 42.0, cy + 28.0, 2.8, [160, 228, 255], 235);

            // Central radiant medallion & 8-point Astral Express compass rose starburst.
            buf.fill_circle(cx, cy, 38.0, [20, 26, 64], 230);
            buf.stroke_ring(cx, cy, 38.0, 2.6, gold, 248);
            buf.stroke_ring(cx, cy, 31.0, 1.4, indigo_mid, 220);

            // 4 diagonal secondary spikes.
            for (dx, dy) in [(1.0_f32, 1.0_f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let len = 24.0;
                buf.draw_line(
                    cx,
                    cy,
                    cx + dx * len * 0.707,
                    cy + dy * len * 0.707,
                    2.4,
                    [200, 168, 92],
                    235,
                );
            }
            // 4 cardinal primary star spikes.
            buf.fill_diamond(cx, cy, 46.0, 7.5, gold, 250);
            buf.fill_diamond(cx, cy, 7.5, 48.0, gold, 250);
            buf.fill_diamond(cx, cy, 30.0, 4.2, pale_gold, 255);
            buf.fill_diamond(cx, cy, 4.2, 32.0, pale_gold, 255);
            buf.fill_circle(cx, cy, 6.5, [255, 250, 230], 255);

            // High-contrast top label & bottom ASCII count readout pill.
            buf.fill_rect_alpha(46, 20, w - 46, 38, [10, 14, 30], 220);
            buf.stroke_rect(46, 20, w - 47, 38, 1, gold);
            buf.draw_ascii_centered("LIB", w / 2, 24, 2, pale_gold);

            let count_str = format_zone_count_ascii(card_count);
            let scale = if count_str.len() <= 2 { 4 } else { 3 };
            draw_zone_count_pill(&mut buf, &count_str, scale, [10, 14, 30], gold, pale_gold);
        }
        ZoneTowerKind::Graveyard => {
            // Moody slate-violet weathered backdrop.
            for y in 0..h {
                for x in 0..w {
                    let nx = (x as f32 - cx) / (wf * 0.5);
                    let ny = (y as f32 - cy) / (hf * 0.5);
                    let rad = (nx * nx + ny * ny).sqrt();
                    let glow = (1.0 - rad * 0.65).clamp(0.0, 1.0);
                    let grain = (((x * 13 + y * 29) % 17) as f32 - 8.0) * 0.45;
                    let r = 26.0 + glow * 26.0 + grain;
                    let g = 22.0 + glow * 20.0 + grain;
                    let b = 42.0 + glow * 34.0 + grain;
                    buf.set_rgb(
                        x,
                        y,
                        [
                            r.clamp(0.0, 255.0) as u8,
                            g.clamp(0.0, 255.0) as u8,
                            b.clamp(0.0, 255.0) as u8,
                        ],
                    );
                }
            }

            let violet = [156, 134, 196];
            let silver = [216, 206, 232];
            buf.stroke_rect(7, 7, w - 8, h - 8, 3, violet);
            buf.stroke_rect(14, 14, w - 15, h - 15, 1, [98, 84, 128]);

            // Subtle weathered diagonal memory-fracture lines.
            buf.draw_line(22.0, 44.0, 56.0, 82.0, 1.4, [118, 102, 152], 140);
            buf.draw_line(134.0, 148.0, 106.0, 118.0, 1.4, [118, 102, 152], 140);

            // Central slate-violet hourglass / memory shard emblem.
            buf.stroke_ring(cx, cy, 36.0, 2.2, violet, 220);
            buf.fill_diamond(cx, cy - 16.0, 18.0, 16.0, [114, 96, 148], 235);
            buf.fill_diamond(cx, cy + 16.0, 18.0, 16.0, [92, 76, 126], 235);
            buf.draw_line(cx - 22.0, cy - 30.0, cx + 22.0, cy - 30.0, 3.0, silver, 235);
            buf.draw_line(cx - 22.0, cy + 30.0, cx + 22.0, cy + 30.0, 3.0, silver, 235);
            buf.fill_circle(cx, cy, 3.5, silver, 245);

            buf.fill_rect_alpha(52, 20, w - 52, 38, [18, 14, 28], 220);
            buf.stroke_rect(52, 20, w - 53, 38, 1, violet);
            buf.draw_ascii_centered("GY", w / 2, 24, 2, silver);

            let count_str = format_zone_count_ascii(card_count);
            let scale = if count_str.len() <= 2 { 4 } else { 3 };
            draw_zone_count_pill(&mut buf, &count_str, scale, [18, 14, 28], violet, silver);
        }
        ZoneTowerKind::CommandZone => {
            // Abyssal astral cyan celestial vault backdrop.
            for y in 0..h {
                for x in 0..w {
                    let nx = (x as f32 - cx) / (wf * 0.5);
                    let ny = (y as f32 - cy) / (hf * 0.5);
                    let rad = (nx * nx + ny * ny).sqrt();
                    let glow = (1.0 - rad * 0.68).clamp(0.0, 1.0);
                    let r = 8.0 + glow * 16.0;
                    let g = 24.0 + glow * 54.0;
                    let b = 38.0 + glow * 72.0;
                    buf.set_rgb(
                        x,
                        y,
                        [r.min(255.0) as u8, g.min(255.0) as u8, b.min(255.0) as u8],
                    );
                }
            }

            let cyan = [62, 214, 242];
            let ice = [208, 248, 255];
            let gold = [234, 194, 96];
            buf.stroke_rect(6, 6, w - 7, h - 7, 3, cyan);
            buf.stroke_rect(13, 13, w - 14, h - 14, 1, gold);
            buf.fill_diamond(14.0, 14.0, 6.0, 6.0, gold, 245);
            buf.fill_diamond(wf - 14.0, 14.0, 6.0, 6.0, gold, 245);
            buf.fill_diamond(14.0, hf - 14.0, 6.0, 6.0, gold, 245);
            buf.fill_diamond(wf - 14.0, hf - 14.0, 6.0, 6.0, gold, 245);

            // Luminous concentric astral vault rings & floating prism diamond.
            buf.stroke_ring(cx, cy, 40.0, 2.4, cyan, 240);
            buf.stroke_ring(cx, cy, 30.0, 1.4, gold, 220);
            buf.fill_diamond(cx, cy, 20.0, 28.0, [26, 132, 168], 240);
            buf.fill_diamond(cx, cy, 11.0, 17.0, ice, 245);
            buf.fill_circle(cx, cy, 4.0, [255, 255, 255], 255);

            buf.fill_rect_alpha(44, 20, w - 44, 38, [8, 20, 32], 222);
            buf.stroke_rect(44, 20, w - 45, 38, 1, cyan);
            buf.draw_ascii_centered("CMD", w / 2, 24, 2, ice);

            let count_str = format_zone_count_ascii(card_count);
            let scale = if count_str.len() <= 2 { 4 } else { 3 };
            draw_zone_count_pill(&mut buf, &count_str, scale, [8, 20, 32], cyan, ice);
        }
    }

    buf.into_image()
}

fn zone_ascii_tag(kind: ZoneTowerKind) -> &'static str {
    match kind {
        ZoneTowerKind::Library => "LIB",
        ZoneTowerKind::Graveyard => "GY",
        ZoneTowerKind::CommandZone => "CMD",
    }
}

fn format_zone_count_ascii(count: u32) -> String {
    if count >= 1_000 {
        format!("{}K", count / 1_000)
    } else {
        count.to_string()
    }
}

fn draw_zone_count_pill(
    buf: &mut Rgba8Canvas,
    text: &str,
    scale: u32,
    bg: [u8; 3],
    border: [u8; 3],
    fg: [u8; 3],
) {
    let char_w = 3 * scale;
    let gap = scale;
    let text_w = if text.is_empty() {
        0
    } else {
        (text.len() as u32) * (char_w + gap) - gap
    };
    let text_h = 5 * scale;
    let pad_x = 12;
    let pad_y = 6;
    let pill_w = (text_w + pad_x * 2).max(52).min(buf.width - 20);
    let pill_h = text_h + pad_y * 2;
    let x0 = (buf.width - pill_w) / 2;
    let x1 = x0 + pill_w;
    let y1 = buf.height - 16;
    let y0 = y1.saturating_sub(pill_h);

    buf.fill_rect_alpha(x0, y0, x1, y1, bg, 236);
    buf.stroke_rect(
        x0,
        y0,
        x1.saturating_sub(1),
        y1.saturating_sub(1),
        2,
        border,
    );
    buf.draw_ascii_centered(text, buf.width / 2, y0 + pad_y, scale, fg);
}

struct Rgba8Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Rgba8Canvas {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        }
    }

    fn set_rgb(&mut self, x: u32, y: u32, rgb: [u8; 3]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let i = ((y * self.width + x) * 4) as usize;
        self.pixels[i] = rgb[0];
        self.pixels[i + 1] = rgb[1];
        self.pixels[i + 2] = rgb[2];
        self.pixels[i + 3] = 255;
    }

    fn blend_pixel(&mut self, x: i32, y: i32, rgb: [u8; 3], alpha: u8) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let a = f32::from(alpha) / 255.0;
        let inv = 1.0 - a;
        let i = (((y as u32) * self.width + (x as u32)) * 4) as usize;
        self.pixels[i] =
            (f32::from(self.pixels[i]) * inv + f32::from(rgb[0]) * a).clamp(0.0, 255.0) as u8;
        self.pixels[i + 1] =
            (f32::from(self.pixels[i + 1]) * inv + f32::from(rgb[1]) * a).clamp(0.0, 255.0) as u8;
        self.pixels[i + 2] =
            (f32::from(self.pixels[i + 2]) * inv + f32::from(rgb[2]) * a).clamp(0.0, 255.0) as u8;
        self.pixels[i + 3] = 255;
    }

    fn fill_rect_alpha(&mut self, x0: u32, y0: u32, x1: u32, y1: u32, rgb: [u8; 3], alpha: u8) {
        for y in y0..y1.min(self.height) {
            for x in x0..x1.min(self.width) {
                self.blend_pixel(x as i32, y as i32, rgb, alpha);
            }
        }
    }

    fn stroke_rect(&mut self, x0: u32, y0: u32, x1: u32, y1: u32, thick: u32, rgb: [u8; 3]) {
        for t in 0..thick {
            for x in x0..=x1 {
                self.set_rgb(x, y0 + t, rgb);
                self.set_rgb(x, y1.saturating_sub(t), rgb);
            }
            for y in y0..=y1 {
                self.set_rgb(x0 + t, y, rgb);
                self.set_rgb(x1.saturating_sub(t), y, rgb);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_dashed_rect(
        &mut self,
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
        thick: u32,
        dash: u32,
        gap: u32,
        rgb: [u8; 3],
    ) {
        let period = (dash + gap).max(1);
        for t in 0..thick {
            for x in x0..=x1 {
                if ((x - x0) % period) < dash {
                    self.set_rgb(x, y0 + t, rgb);
                    self.set_rgb(x, y1.saturating_sub(t), rgb);
                }
            }
            for y in y0..=y1 {
                if ((y - y0) % period) < dash {
                    self.set_rgb(x0 + t, y, rgb);
                    self.set_rgb(x1.saturating_sub(t), y, rgb);
                }
            }
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, rgb: [u8; 3], alpha: u8) {
        let min_x = (cx - radius - 1.0).floor() as i32;
        let max_x = (cx + radius + 1.0).ceil() as i32;
        let min_y = (cy - radius - 1.0).floor() as i32;
        let max_y = (cy + radius + 1.0).ceil() as i32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                if d <= radius {
                    let edge = (radius - d).clamp(0.0, 1.0);
                    self.blend_pixel(x, y, rgb, (f32::from(alpha) * edge) as u8);
                }
            }
        }
    }

    fn stroke_ring(&mut self, cx: f32, cy: f32, radius: f32, thick: f32, rgb: [u8; 3], alpha: u8) {
        let half_t = thick * 0.5;
        let outer = radius + half_t + 1.0;
        let min_x = (cx - outer).floor() as i32;
        let max_x = (cx + outer).ceil() as i32;
        let min_y = (cy - outer).floor() as i32;
        let max_y = (cy + outer).ceil() as i32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                let dist = (d - radius).abs();
                if dist <= half_t + 0.8 {
                    let cov = (half_t + 0.8 - dist).clamp(0.0, 1.0);
                    self.blend_pixel(x, y, rgb, (f32::from(alpha) * cov) as u8);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_tilted_ellipse(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        angle: f32,
        thick: f32,
        rgb: [u8; 3],
        alpha: u8,
    ) {
        let (sa, ca) = angle.sin_cos();
        let steps = 180;
        for i in 0..steps {
            let t = (i as f32) / (steps as f32) * TAU;
            let (st, ct) = t.sin_cos();
            let ex = ct * rx;
            let ey = st * ry;
            let px = cx + ex * ca - ey * sa;
            let py = cy + ex * sa + ey * ca;
            self.fill_circle(px, py, thick * 0.55, rgb, alpha);
        }
    }

    fn fill_diamond(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rgb: [u8; 3], alpha: u8) {
        let min_x = (cx - rx - 1.0).floor() as i32;
        let max_x = (cx + rx + 1.0).ceil() as i32;
        let min_y = (cy - ry - 1.0).floor() as i32;
        let max_y = (cy + ry + 1.0).ceil() as i32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let d = (x as f32 - cx).abs() / rx.max(0.5) + (y as f32 - cy).abs() / ry.max(0.5);
                if d <= 1.05 {
                    let cov = ((1.05 - d) * 6.0).clamp(0.0, 1.0);
                    self.blend_pixel(x, y, rgb, (f32::from(alpha) * cov) as u8);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_line(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        width: f32,
        rgb: [u8; 3],
        alpha: u8,
    ) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let steps = (len * 1.5).ceil() as usize;
        for i in 0..=steps {
            let t = (i as f32) / (steps as f32);
            self.fill_circle(x0 + dx * t, y0 + dy * t, width * 0.5, rgb, alpha);
        }
    }

    fn draw_ascii_centered(
        &mut self,
        text: &str,
        center_x: u32,
        top_y: u32,
        scale: u32,
        rgb: [u8; 3],
    ) {
        if text.is_empty() {
            return;
        }
        let s = scale.max(1);
        let char_w = 3 * s;
        let gap = s;
        let total_w = (text.len() as u32) * (char_w + gap) - gap;
        let mut cursor_x = center_x.saturating_sub(total_w / 2);

        for ch in text.chars() {
            let rows = ascii_glyph_3x5(ch.to_ascii_uppercase());
            for (ry, bits) in rows.iter().enumerate() {
                for rx in 0..3_u32 {
                    if (bits >> (2 - rx)) & 1 == 1 {
                        for sy in 0..s {
                            for sx in 0..s {
                                self.set_rgb(
                                    cursor_x + rx * s + sx,
                                    top_y + (ry as u32) * s + sy,
                                    rgb,
                                );
                            }
                        }
                    }
                }
            }
            cursor_x = cursor_x.saturating_add(char_w + gap);
        }
    }

    fn into_image(self) -> Image {
        Image::new(
            Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            self.pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        )
    }
}

const fn ascii_glyph_3x5(ch: char) -> [u8; 5] {
    match ch {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b111, 0b100, 0b100, 0b100, 0b111],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'G' => [0b111, 0b100, 0b101, 0b101, 0b111],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'K' => [0b101, 0b101, 0b110, 0b101, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' => [0b101, 0b111, 0b111, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        _ => [0; 5],
    }
}

/// Returns sample MTG Arena-inspired Commander combat/targeting arcs for instant visual readability.
#[must_use]
pub fn default_commander_demo_arcs() -> Vec<BattlefieldTargetingArc> {
    vec![
        BattlefieldTargetingArc {
            source: [-0.6, 0.2, 2.8],
            target: [0.0, 0.2, -3.5],
            kind: TargetingArcKind::Attack,
        },
        BattlefieldTargetingArc {
            source: [1.2, 0.2, 2.8],
            target: [-4.6, 0.2, -2.0],
            kind: TargetingArcKind::Target,
        },
    ]
}

/// Builds a deterministic 256x256 RGBA8 procedural PBR arena table texture featuring
/// concentric tactical rings, quadrant dividers, and subtle surface grain.
#[must_use]
pub fn build_procedural_arena_table_texture() -> Image {
    let size = TABLE_TEXTURE_SIZE;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    let half = (size as f32) * 0.5;

    for y in 0..size {
        for x in 0..size {
            let nx = ((x as f32) - half) / half;
            let ny = ((y as f32) - half) / half;
            let dist = (nx * nx + ny * ny).sqrt();

            // Subtle deterministic stone/felt grain via trigonometric hash.
            let grain = ((x as f32 * 0.37).sin() * (y as f32 * 0.41).cos()) * 0.5 + 0.5;
            let vignette = (1.0 - dist * 0.32).clamp(0.55, 1.0);

            let ring_outer = (dist - 0.72).abs() < 0.012;
            let ring_inner = (dist - 0.34).abs() < 0.009;
            let grid_line = (x % 32 == 0 || y % 32 == 0) && dist < 0.92;
            let angle_spoke = {
                let theta = ny.atan2(nx);
                let diag = ((theta * 2.0) / PI).fract().abs();
                (diag < 0.012 || diag > 0.988) && dist > 0.34 && dist < 0.72
            };

            let (mut r, mut g, mut b) = (
                34.0 + grain * 10.0,
                42.0 + grain * 12.0,
                52.0 + grain * 14.0,
            );
            r *= vignette;
            g *= vignette;
            b *= vignette;

            if grid_line {
                r += 10.0;
                g += 13.0;
                b += 16.0;
            }
            if ring_outer || ring_inner || angle_spoke {
                r = 128.0;
                g = 112.0;
                b = 78.0;
            }

            pixels.push(r.clamp(0.0, 255.0) as u8);
            pixels.push(g.clamp(0.0, 255.0) as u8);
            pixels.push(b.clamp(0.0, 255.0) as u8);
            pixels.push(255);
        }
    }

    Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_arena_texture_has_expected_rgba_dimensions() {
        let img = build_procedural_arena_table_texture();
        let expected = (TABLE_TEXTURE_SIZE * TABLE_TEXTURE_SIZE * 4) as usize;
        assert_eq!(img.data.as_ref().map(Vec::len), Some(expected));
    }

    #[test]
    fn bezier_targeting_arc_endpoints_and_apex_match() {
        let start = Vec3::new(0.0, 0.2, 3.0);
        let end = Vec3::new(0.0, 0.2, -3.0);
        let (c0, c1) = targeting_arc_controls(start, end, 2.0);
        assert!((cubic_bezier_3d(start, c0, c1, end, 0.0) - start).length() < 1e-5);
        assert!((cubic_bezier_3d(start, c0, c1, end, 1.0) - end).length() < 1e-5);
        let mid = cubic_bezier_3d(start, c0, c1, end, 0.5);
        assert!(mid.y > 1.5);
    }

    #[test]
    fn tower_height_scales_monotonically_with_card_count() {
        assert!(
            tower_height_for_count(ZoneTowerKind::Library, 99)
                > tower_height_for_count(ZoneTowerKind::Library, 20)
        );
        assert!(
            tower_height_for_count(ZoneTowerKind::Library, 1)
                > tower_height_for_count(ZoneTowerKind::Library, 0)
        );
    }

    #[test]
    fn card_slab_mesh_top_face_uvs_and_normals_face_camera_upright() {
        let mesh = build_card_slab_mesh();
        let uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0).expect("uv0 present") {
            bevy::mesh::VertexAttributeValues::Float32x2(v) => v,
            other => panic!("unexpected uv0 format: {other:?}"),
        };
        let normals = match mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .expect("normals present")
        {
            bevy::mesh::VertexAttributeValues::Float32x3(v) => v,
            other => panic!("unexpected normal format: {other:?}"),
        };
        assert_eq!(
            &uvs[0..4],
            &[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]
        );
        assert!(normals[0..4].iter().all(|n| (n[1] - 1.0).abs() < 1e-5));
    }

    #[test]
    fn burst_ring_queue_expands_fades_and_expires() {
        let mut q = Table3dBurstRingQueue::default();
        q.spawn_burst([1.0, 0.0, 2.0], CardBurstKind::Summon);
        assert_eq!(q.rings.len(), 1);
        let r0 = q.rings[0].current_radius();
        let a0 = q.rings[0].current_alpha();
        q.tick(0.25);
        assert_eq!(q.rings.len(), 1);
        assert!(q.rings[0].current_radius() > r0);
        assert!(q.rings[0].current_alpha() < a0);
        q.tick(1.0);
        assert!(q.rings.is_empty());
    }
}

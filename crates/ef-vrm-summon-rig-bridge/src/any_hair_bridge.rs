//! Bridge converting `bevy-any-hair` grooms into `ef-vrm-summon-rig-bridge`
//! 120 Hz shoulder-drape hair-contact strand chains, `avian-avbd-cloth`
//! compatible constraint descriptors, and validated `SpringBoneChain` assets,
//! plus PMX hair-material bone-chain extraction into `ScalpProxy` and
//! `HairFlowField` inputs.
//!
//! Pure-Rust (`#![forbid(unsafe_code)]`), `wasm32-unknown-unknown`-clean, and
//! pure ASCII.

use std::collections::{BTreeMap, BTreeSet};

use bevy_any_hair::{
    AnyHairGroom, BangsZone, GuideConfig, HairFlowField, HairlineMask, MasterGuide, PartingLine,
    PonytailCollar, ScalpEllipsoid, ScalpProxy, TemplePocket, Vec3 as AnyHairVec3, Whorl,
};
use ef_cloth_hair_sim::HairSupportZone;
use ef_hoyo_model_catalog::{BevyRigBlueprint, SemanticTag};
use ef_rig_anim::HumanoidBone;
use serde::{Deserialize, Serialize};

use crate::error::{Result, VrmSummonError};
use crate::pmx_hair_contact::{
    HAIR_SOLVER_STEP_MS, HairContactSolver, HairSkinSample, HairStrandSpec, HairSupportZoneKind,
    MAT4_IDENTITY, Mat4Cols, RigAttachmentMetrics, mat4_from_quat_translation,
    mat4_transform_point, mat4_transform_vector, quat_from_euler_yxz,
};
use crate::rig::{
    MAX_SPRING_BONE_CHAIN_NODES, MAX_TOTAL_SPRING_BONE_NODES, SpringBoneChain, SpringBoneNode,
};

/// Maximum `xpbd_bind_u` treated as a fixed hard-pinned root anchor.
pub const ROOT_PIN_BIND_U_EPS: f32 = 1.0e-6;
/// Default maximum articulated master guide chains routed to `HairContactSolver`.
pub const DEFAULT_MAX_GUIDE_CHAINS: usize = 32;
/// Default maximum articulated links emitted per guide chain.
pub const DEFAULT_LINKS_PER_CHAIN: usize = 5;
/// Default model-space head origin aligned with the shoulder-drape solver.
pub const DEFAULT_HEAD_ORIGIN_M: [f32; 3] = [0.0, 1.507, 0.005];
/// Default skull collision radius in meters aligned with `pmx_hair_contact`.
pub const DEFAULT_SKULL_RADIUS_M: f32 = 0.087;
/// Default neck collision radius in meters aligned with `pmx_hair_contact`.
pub const DEFAULT_NECK_RADIUS_M: f32 = 0.056;
/// Default shoulder collision radius in meters aligned with `pmx_hair_contact`.
pub const DEFAULT_SHOULDER_RADIUS_M: f32 = 0.071;
/// Default compliant strand stretch stiffness (N/m equivalent).
pub const DEFAULT_AVBD_STRETCH_STIFFNESS: f32 = 1.0e5;
/// Default high-stiffness ponytail collar tether stiffness (N/m equivalent).
pub const DEFAULT_AVBD_COLLAR_TETHER_STIFFNESS: f32 = 1.0e6;
/// Default hard root-anchor pin stiffness (N/m equivalent).
pub const DEFAULT_AVBD_ROOT_PIN_STIFFNESS: f32 = 1.0e7;
/// Default strand bending stiffness.
pub const DEFAULT_AVBD_BEND_STIFFNESS: f32 = 250.0;
/// Default surface-hold threshold above which soft hold pins are emitted.
pub const DEFAULT_SOFT_PIN_THRESHOLD: f32 = 0.35;
/// Default root displacement tolerance in meters during sway verification.
pub const MAX_ROOT_PIN_DRIFT_M: f32 = 1.0e-4;
/// Default minimum head/shoulder non-penetration tolerance in meters.
pub const CLEARANCE_VERIFY_TOLERANCE_M: f32 = 1.0e-3;

const DEFAULT_HEAD_JOINT_INDEX: usize = 0;
const DEFAULT_CHEST_JOINT_INDEX: usize = 1;
const DEFAULT_BASE_JOINT_INDEX: usize = 2;

/// Distance constraint classification aligned with `avian-avbd-cloth`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvbdHairDistanceKind {
    /// Compliant hair lock stretch edge.
    ClothStretch,
    /// Stiff collar gather band or anchor tether.
    InextensibleStrap,
}

mod serde_force_limit {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(value: &f64, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        if value.is_finite() {
            serializer.serialize_f64(*value)
        } else {
            serializer.serialize_none()
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> std::result::Result<f64, D::Error>
    where
        D: Deserializer<'de>,
    {
        let opt = Option::<f64>::deserialize(deserializer)?;
        Ok(opt.unwrap_or(f64::INFINITY))
    }
}

/// Pairwise distance constraint descriptor serde-compatible with
/// `avian_avbd_cloth::DistanceConstraint`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AvbdHairDistanceConstraint {
    /// First vertex index into `AvbdHairConstraintSet::vertices`.
    pub a: usize,
    /// Second vertex index into `AvbdHairConstraintSet::vertices`.
    pub b: usize,
    /// Rest separation in meters.
    pub rest_length: f32,
    /// Target stiffness coefficient (N/m equivalent).
    pub stiffness: f32,
    /// Constraint classification affecting default penalty ramping.
    pub kind: AvbdHairDistanceKind,
    /// Augmented Lagrangian dual multiplier (warm-start initial value).
    pub lambda: f64,
    /// Initial adaptive penalty stiffness.
    pub penalty: f64,
    /// Upper bound on absolute dual force (`f64::INFINITY` for hard equality; serialized as JSON `null`).
    #[serde(with = "serde_force_limit")]
    pub force_limit: f64,
}

impl AvbdHairDistanceConstraint {
    /// Constructs a compliant stretch or stiff tether constraint matching
    /// `avian-avbd-cloth` penalty initialization.
    #[must_use]
    pub fn new(
        a: usize,
        b: usize,
        rest_length: f32,
        stiffness: f32,
        kind: AvbdHairDistanceKind,
    ) -> Self {
        let clamped_stiffness = if stiffness.is_finite() {
            stiffness.max(0.0)
        } else {
            0.0
        };
        let clamped_rest = if rest_length.is_finite() {
            rest_length.max(0.0)
        } else {
            0.0
        };
        let penalty = match kind {
            AvbdHairDistanceKind::ClothStretch => f64::from(clamped_stiffness),
            AvbdHairDistanceKind::InextensibleStrap => {
                (f64::from(clamped_stiffness) * 0.25).max(1.0)
            }
        };
        Self {
            a,
            b,
            rest_length: clamped_rest,
            stiffness: clamped_stiffness,
            kind,
            lambda: 0.0,
            penalty,
            force_limit: f64::INFINITY,
        }
    }
}

/// Positional pin constraint descriptor serde-compatible with
/// `avian_avbd_cloth::PinConstraint` (pure `[f32; 3]` target for `wasm32`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AvbdHairPinConstraint {
    /// Constrained vertex index into `AvbdHairConstraintSet::vertices`.
    pub vertex: usize,
    /// Target rest position in model-space meters.
    pub target: [f32; 3],
    /// Penalty stiffness for soft surface-hold pins (or hard AL target).
    pub stiffness: f32,
    /// When `true`, locks the vertex strictly at `target` (root anchor).
    pub hard: bool,
}

/// Three-vertex strand bending constraint descriptor compatible with AVBD dual
/// multiplier warm-starting.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AvbdHairBendConstraint {
    /// Preceding strand vertex index.
    pub prev: usize,
    /// Pivot/center strand vertex index.
    pub center: usize,
    /// Following strand vertex index.
    pub next: usize,
    /// Rest bend angle in radians between `(center - prev)` and `(next - center)`.
    pub rest_angle_rad: f32,
    /// Target bending stiffness.
    pub stiffness: f32,
    /// Augmented Lagrangian dual multiplier.
    pub lambda: f64,
    /// Initial adaptive penalty stiffness.
    pub penalty: f64,
    /// Tie group identifier (`0` for free hair, non-zero for gathered collars).
    pub tie_group_id: u16,
}

/// Per-vertex metadata linking AVBD solver vertices back to `bevy-any-hair`
/// master guide attributes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AvbdHairVertexBinding {
    /// Index in `AvbdHairConstraintSet::vertices`.
    pub vertex: usize,
    /// Source `MasterGuide::id` (`u32::MAX` for synthetic collar anchor nodes).
    pub guide_id: u32,
    /// Local index along the source master guide (`0` = root).
    pub local_index: usize,
    /// Parametric coordinate `xpbd_bind_u` in `[0.0, 1.0]`.
    pub xpbd_bind_u: f32,
    /// Surface-hold compliance factor `xpbd_surface_hold` in `[0.0, 1.0]`.
    pub xpbd_surface_hold: f32,
    /// Ponytail/gather collar identifier (`0` = free-flowing).
    pub tie_group_id: u16,
    /// True when this vertex is locked via a hard pin (`xpbd_bind_u <= eps`).
    pub is_root_pinned: bool,
    /// True when this vertex is a synthetic ponytail collar anchor node.
    pub is_collar_anchor: bool,
    /// Anatomical support zone assigned for shoulder-drape contact solving.
    pub support: HairSupportZoneKind,
}

/// Complete engine-neutral AVBD constraint set exported from a hair groom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AvbdHairConstraintSet {
    /// Model-space rest vertex positions in meters.
    pub vertices: Vec<[f32; 3]>,
    /// Per-vertex groom metadata aligned 1:1 with `vertices`.
    pub vertex_bindings: Vec<AvbdHairVertexBinding>,
    /// Hard root pins and soft surface-hold pins.
    pub pins: Vec<AvbdHairPinConstraint>,
    /// Edge stretch and collar tether distance constraints.
    pub distances: Vec<AvbdHairDistanceConstraint>,
    /// Three-vertex strand bending constraints.
    pub bends: Vec<AvbdHairBendConstraint>,
    /// Sorted unique non-zero ponytail/gather tie group identifiers.
    pub tie_group_ids: Vec<u16>,
}

/// Configuration controlling how a `bevy-any-hair` groom is converted into
/// 120 Hz shoulder-drape strand chains and AVBD constraint descriptors.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HairGroomBridgeConfig {
    /// Maximum master guides converted into articulated `HairContactSolver` chains.
    pub max_guide_chains: usize,
    /// Maximum articulated links generated per master guide chain.
    pub links_per_chain: usize,
    /// Optional cap on master guides emitted into `AvbdHairConstraintSet`.
    /// When `None`, every master guide in the groom is included.
    pub max_avbd_guides: Option<usize>,
    /// Model-space origin offset added to head-local `bevy-any-hair` coordinates.
    pub head_origin_m: [f32; 3],
    /// Joint index mapped to the head/skull bone in the solver palette.
    pub head_joint_index: usize,
    /// Optional joint index mapped to the chest/torso bone in the solver palette.
    pub chest_joint_index: Option<usize>,
    /// First palette joint index allocated to articulated hair links.
    pub base_joint_index: usize,
    /// Minimum scalp/head clearance in meters.
    pub min_clearance_m: f32,
    /// Skull sphere clearance radius in meters.
    pub skull_radius_m: f32,
    /// Neck capsule clearance radius in meters.
    pub neck_radius_m: f32,
    /// Shoulder capsule clearance radius in meters.
    pub shoulder_radius_m: f32,
    /// Minimum `xpbd_surface_hold` required to emit a soft hold pin.
    pub soft_pin_threshold: f32,
    /// Compliant stretch edge stiffness (N/m equivalent).
    pub stretch_stiffness: f32,
    /// High-stiffness collar tether stiffness (N/m equivalent).
    pub collar_tether_stiffness: f32,
    /// Hard root anchor pin stiffness (N/m equivalent).
    pub root_pin_stiffness: f32,
    /// Bending constraint stiffness.
    pub bend_stiffness: f32,
    /// Base damped harmonic natural frequency (rad/s).
    pub base_frequency_rad_s: f32,
    /// Extra frequency stiffness added to ponytail-collar strands (rad/s).
    pub collar_frequency_boost: f32,
    /// Angular impulse coupling factor.
    pub base_inertia: f32,
    /// Maximum allowed angular swing offset (radians).
    pub max_swing_rad: f32,
}

impl Default for HairGroomBridgeConfig {
    fn default() -> Self {
        Self {
            max_guide_chains: DEFAULT_MAX_GUIDE_CHAINS,
            links_per_chain: DEFAULT_LINKS_PER_CHAIN,
            max_avbd_guides: None,
            head_origin_m: DEFAULT_HEAD_ORIGIN_M,
            head_joint_index: DEFAULT_HEAD_JOINT_INDEX,
            chest_joint_index: Some(DEFAULT_CHEST_JOINT_INDEX),
            base_joint_index: DEFAULT_BASE_JOINT_INDEX,
            min_clearance_m: 0.0025,
            skull_radius_m: DEFAULT_SKULL_RADIUS_M,
            neck_radius_m: DEFAULT_NECK_RADIUS_M,
            shoulder_radius_m: DEFAULT_SHOULDER_RADIUS_M,
            soft_pin_threshold: DEFAULT_SOFT_PIN_THRESHOLD,
            stretch_stiffness: DEFAULT_AVBD_STRETCH_STIFFNESS,
            collar_tether_stiffness: DEFAULT_AVBD_COLLAR_TETHER_STIFFNESS,
            root_pin_stiffness: DEFAULT_AVBD_ROOT_PIN_STIFFNESS,
            bend_stiffness: DEFAULT_AVBD_BEND_STIFFNESS,
            base_frequency_rad_s: 18.0,
            collar_frequency_boost: 8.0,
            base_inertia: 0.32,
            max_swing_rad: 0.32,
        }
    }
}

/// Deterministic summary produced by a 120 Hz sway simulation check.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HairSwaySimulationReport {
    /// Number of frame ticks simulated.
    pub steps_executed: usize,
    /// Number of fixed 120 Hz spring substeps integrated.
    pub substeps_executed: u64,
    /// Maximum displacement of any root anchor relative to the posed head (m).
    pub max_root_displacement_m: f32,
    /// Maximum dynamic displacement of any strand tip relative to rigid head follow (m).
    pub max_tip_displacement_m: f32,
    /// Minimum signed clearance of any evaluated tip/joint against the skull sphere (m).
    pub min_head_clearance_m: f32,
    /// Minimum signed clearance of any evaluated tip/joint against neck/shoulder capsules (m).
    pub min_shoulder_clearance_m: f32,
    /// Pivot continuity and exact segment-length metrics from `HairContactSolver`.
    pub attachment_metrics: RigAttachmentMetrics,
    /// True when every simulated matrix and clearance metric is finite.
    pub all_finite: bool,
    /// True when roots stayed pinned, tips moved dynamically, and clearances held.
    pub passed: bool,
}

/// Complete binding bridging a `bevy-any-hair` groom into `HairContactSolver`
/// articulated strand chains and `avian-avbd-cloth` constraint descriptors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairGroomPhysicsBinding {
    /// Configuration applied when building this binding.
    pub config: HairGroomBridgeConfig,
    /// Source master guide IDs selected for articulated 120 Hz contact solving.
    pub selected_guide_ids: Vec<u32>,
    /// Parent-first articulated strand specifications for `HairContactSolver`.
    pub strand_specs: Vec<HairStrandSpec>,
    /// Front torso skinning samples for chest-drape contact passes.
    pub front_samples: Vec<HairSkinSample>,
    /// Rear torso skinning samples for back-cascade contact passes.
    pub rear_samples: Vec<HairSkinSample>,
    /// Engine-neutral `avian-avbd-cloth`-compatible constraint descriptors.
    pub avbd_constraints: AvbdHairConstraintSet,
    /// Model-space scalp ellipsoid center in meters.
    pub scalp_center_m: [f32; 3],
    /// Scalp ellipsoid radii in meters.
    pub scalp_radii_m: [f32; 3],
    /// Number of unique non-zero ponytail/gather tie groups present.
    pub tie_group_count: usize,
    /// Number of hard-pinned root anchor vertices in `avbd_constraints`.
    pub pinned_root_count: usize,
    /// Number of dynamic (non-hard-pinned) tip vertices tracked in `avbd_constraints`.
    pub dynamic_tip_count: usize,
}

/// Derived `bevy-any-hair` scalp proxy, flow field, hairline mask, and guide
/// config extracted from a PMX `BevyRigBlueprint`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PmxHairScalpFlow {
    /// Fitted head scalp proxy with analytic ellipsoid and UV-sphere BVH.
    pub scalp: ScalpProxy,
    /// Continuous 3D flow field reflecting observed PMX hair bone clusters.
    pub flow: HairFlowField,
    /// Hairline mask separating forehead, crown, temples, and nape.
    pub hairline: HairlineMask,
    /// Validated `GuideConfig` sized to the observed PMX hair length extents.
    pub guide_config: GuideConfig,
    /// Number of hair bones detected in the PMX skeleton.
    pub hair_bone_count: usize,
    /// Number of rear/back hair bones detected.
    pub rear_bone_count: usize,
    /// Number of front/bangs hair bones detected.
    pub front_bone_count: usize,
    /// Number of lateral/temple/side hair bones detected.
    pub side_bone_count: usize,
    /// Number of ponytail/twin-tail gather collars synthesized.
    pub detected_collar_count: usize,
}

fn v3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn v3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn v3_scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn v3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn v3_len_sq(a: [f32; 3]) -> f32 {
    v3_dot(a, a)
}

fn v3_len(a: [f32; 3]) -> f32 {
    v3_len_sq(a).sqrt()
}

fn v3_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    v3_len(v3_sub(a, b))
}

fn v3_norm_or(a: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let lsq = v3_len_sq(a);
    if lsq > 1.0e-12 && lsq.is_finite() {
        let inv = 1.0 / lsq.sqrt();
        [a[0] * inv, a[1] * inv, a[2] * inv]
    } else {
        fallback
    }
}

fn v3_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn v3_is_finite(a: [f32; 3]) -> bool {
    a[0].is_finite() && a[1].is_finite() && a[2].is_finite()
}

fn q4_norm(q: [f32; 4]) -> [f32; 4] {
    let lsq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if lsq > 1.0e-12 && lsq.is_finite() {
        let inv = 1.0 / lsq.sqrt();
        [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn q4_mul_v(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let t = v3_scale(v3_cross(u, v), 2.0);
    v3_add(v, v3_add(v3_scale(t, q[3]), v3_cross(u, t)))
}

fn q4_from_rotation_arc(from: [f32; 3], to: [f32; 3]) -> [f32; 4] {
    let f = v3_norm_or(from, [0.0, -1.0, 0.0]);
    let t = v3_norm_or(to, f);
    let d = v3_dot(f, t);
    if d > 0.999_999 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    if d < -0.999_999 {
        let ortho = if f[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let axis = v3_norm_or(v3_cross(f, ortho), [1.0, 0.0, 0.0]);
        return [axis[0], axis[1], axis[2], 0.0];
    }
    let c = v3_cross(f, t);
    q4_norm([c[0], c[1], c[2], 1.0 + d])
}

fn validate_positive_finite(field: &'static str, value: f32) -> Result<()> {
    if !value.is_finite() {
        return Err(VrmSummonError::NonFiniteValue { field });
    }
    if value <= 0.0 {
        return Err(VrmSummonError::OutOfRange {
            field,
            detail: format!("expected > 0.0, got {value}"),
        });
    }
    Ok(())
}

fn validate_non_negative_finite(field: &'static str, value: f32) -> Result<()> {
    if !value.is_finite() {
        return Err(VrmSummonError::NonFiniteValue { field });
    }
    if value < 0.0 {
        return Err(VrmSummonError::OutOfRange {
            field,
            detail: format!("expected >= 0.0, got {value}"),
        });
    }
    Ok(())
}

fn validate_config(cfg: &HairGroomBridgeConfig) -> Result<()> {
    if cfg.max_guide_chains == 0 {
        return Err(VrmSummonError::OutOfRange {
            field: "max_guide_chains",
            detail: "must be at least 1".to_owned(),
        });
    }
    if cfg.links_per_chain == 0 {
        return Err(VrmSummonError::OutOfRange {
            field: "links_per_chain",
            detail: "must be at least 1".to_owned(),
        });
    }
    if !v3_is_finite(cfg.head_origin_m) {
        return Err(VrmSummonError::NonFiniteValue {
            field: "head_origin_m",
        });
    }
    validate_non_negative_finite("min_clearance_m", cfg.min_clearance_m)?;
    validate_positive_finite("skull_radius_m", cfg.skull_radius_m)?;
    validate_positive_finite("neck_radius_m", cfg.neck_radius_m)?;
    validate_positive_finite("shoulder_radius_m", cfg.shoulder_radius_m)?;
    validate_positive_finite("stretch_stiffness", cfg.stretch_stiffness)?;
    validate_positive_finite("collar_tether_stiffness", cfg.collar_tether_stiffness)?;
    validate_positive_finite("root_pin_stiffness", cfg.root_pin_stiffness)?;
    validate_non_negative_finite("bend_stiffness", cfg.bend_stiffness)?;
    validate_positive_finite("base_frequency_rad_s", cfg.base_frequency_rad_s)?;
    validate_non_negative_finite("collar_frequency_boost", cfg.collar_frequency_boost)?;
    validate_non_negative_finite("base_inertia", cfg.base_inertia)?;
    validate_positive_finite("max_swing_rad", cfg.max_swing_rad)?;
    if !cfg.soft_pin_threshold.is_finite() || !(0.0..=1.0).contains(&cfg.soft_pin_threshold) {
        return Err(VrmSummonError::OutOfRange {
            field: "soft_pin_threshold",
            detail: format!("expected [0.0, 1.0], got {}", cfg.soft_pin_threshold),
        });
    }
    Ok(())
}

fn classify_guide_support(guide: &MasterGuide, link_index: usize) -> HairSupportZoneKind {
    let Some(root) = guide.points.first() else {
        return HairSupportZoneKind::Head;
    };
    if guide.is_bangs || (root.z > 0.04 && root.y > 0.025) {
        HairSupportZoneKind::Head
    } else if root.z < -0.015 {
        HairSupportZoneKind::Back
    } else if root.x.abs() > 0.055 {
        if link_index == 0 {
            HairSupportZoneKind::Temple
        } else {
            HairSupportZoneKind::Chest
        }
    } else {
        HairSupportZoneKind::Chest
    }
}

fn select_evenly_spaced_indices(total: usize, max_count: usize) -> Vec<usize> {
    if total == 0 || max_count == 0 {
        return Vec::new();
    }
    if total <= max_count {
        return (0..total).collect();
    }
    if max_count == 1 {
        return vec![0];
    }
    let mut out = Vec::with_capacity(max_count);
    for i in 0..max_count {
        let idx = (i * (total - 1)) / (max_count - 1);
        if out.last().copied() != Some(idx) {
            out.push(idx);
        }
    }
    out
}

fn compute_bend_angle(prev: [f32; 3], center: [f32; 3], next: [f32; 3]) -> f32 {
    let d0 = v3_norm_or(v3_sub(center, prev), [0.0, -1.0, 0.0]);
    let d1 = v3_norm_or(v3_sub(next, center), d0);
    v3_dot(d0, d1).clamp(-1.0, 1.0).acos()
}

fn build_avbd_constraints(
    groom: &AnyHairGroom,
    config: &HairGroomBridgeConfig,
) -> (AvbdHairConstraintSet, usize, usize) {
    let guide_indices = match config.max_avbd_guides {
        Some(limit) => select_evenly_spaced_indices(groom.strands.master_guides.len(), limit),
        None => (0..groom.strands.master_guides.len()).collect(),
    };

    let mut vertices = Vec::new();
    let mut vertex_bindings = Vec::new();
    let mut pins = Vec::new();
    let mut distances = Vec::new();
    let mut bends = Vec::new();
    let mut tie_set = BTreeSet::new();
    let mut pinned_root_count = 0usize;
    let mut dynamic_tip_count = 0usize;

    let collar_map: BTreeMap<u16, &PonytailCollar> = groom
        .flow
        .ponytail_collars
        .iter()
        .map(|c| (c.id, c))
        .collect();
    let mut collar_anchor_vertices: BTreeMap<u16, usize> = BTreeMap::new();

    for guide_idx in guide_indices {
        let guide = &groom.strands.master_guides[guide_idx];
        let pt_count = guide.points.len();
        if pt_count < 2 {
            continue;
        }
        if guide.tie_group_id != 0 {
            tie_set.insert(guide.tie_group_id);
        }

        let start_vertex = vertices.len();
        let support_root = classify_guide_support(guide, 0);
        let support_body = classify_guide_support(guide, 1);

        let mut closest_collar_v = None;
        let mut closest_collar_dist_sq = f32::INFINITY;
        let collar_anchor_model = collar_map
            .get(&guide.tie_group_id)
            .map(|c| v3_add(config.head_origin_m, c.anchor.to_array()));

        for (i, pt) in guide.points.iter().enumerate() {
            let model_pos = v3_add(config.head_origin_m, pt.to_array());
            let bind_u = guide.xpbd_bind_u.get(i).copied().unwrap_or_else(|| {
                if pt_count <= 1 {
                    0.0
                } else {
                    (i as f32 / (pt_count - 1) as f32).clamp(0.0, 1.0)
                }
            });
            let surface_hold = guide.xpbd_surface_hold.get(i).copied().unwrap_or(0.0);
            let is_root_pinned = i == 0 || bind_u <= ROOT_PIN_BIND_U_EPS;
            let vertex_idx = vertices.len();

            vertices.push(model_pos);
            vertex_bindings.push(AvbdHairVertexBinding {
                vertex: vertex_idx,
                guide_id: guide.id,
                local_index: i,
                xpbd_bind_u: bind_u,
                xpbd_surface_hold: surface_hold,
                tie_group_id: guide.tie_group_id,
                is_root_pinned,
                is_collar_anchor: false,
                support: if i == 0 { support_root } else { support_body },
            });

            if is_root_pinned {
                pins.push(AvbdHairPinConstraint {
                    vertex: vertex_idx,
                    target: model_pos,
                    stiffness: config.root_pin_stiffness,
                    hard: true,
                });
                pinned_root_count += 1;
            } else if surface_hold >= config.soft_pin_threshold {
                pins.push(AvbdHairPinConstraint {
                    vertex: vertex_idx,
                    target: model_pos,
                    stiffness: (surface_hold * config.stretch_stiffness).max(1.0),
                    hard: false,
                });
            }

            if i + 1 == pt_count && !is_root_pinned {
                dynamic_tip_count += 1;
            }

            if let Some(anchor_pos) = collar_anchor_model {
                let d_sq = v3_len_sq(v3_sub(model_pos, anchor_pos));
                if d_sq < closest_collar_dist_sq {
                    closest_collar_dist_sq = d_sq;
                    closest_collar_v = Some((vertex_idx, model_pos));
                }
            }
        }

        for i in 0..pt_count - 1 {
            let a = start_vertex + i;
            let b = start_vertex + i + 1;
            let rest_len = v3_dist(vertices[a], vertices[b]);
            let bind_u = vertex_bindings[a].xpbd_bind_u;
            let is_collar_band = guide.tie_group_id != 0 && bind_u <= 0.35;
            let (kind, stiffness) = if is_collar_band {
                (
                    AvbdHairDistanceKind::InextensibleStrap,
                    config.collar_tether_stiffness,
                )
            } else {
                (AvbdHairDistanceKind::ClothStretch, config.stretch_stiffness)
            };
            distances.push(AvbdHairDistanceConstraint::new(
                a, b, rest_len, stiffness, kind,
            ));
        }

        for i in 1..pt_count - 1 {
            let prev = start_vertex + i - 1;
            let center = start_vertex + i;
            let next = start_vertex + i + 1;
            let rest_angle_rad =
                compute_bend_angle(vertices[prev], vertices[center], vertices[next]);
            bends.push(AvbdHairBendConstraint {
                prev,
                center,
                next,
                rest_angle_rad,
                stiffness: config.bend_stiffness,
                lambda: 0.0,
                penalty: f64::from(config.bend_stiffness),
                tie_group_id: guide.tie_group_id,
            });
        }

        if let (Some(collar), Some((collar_v, collar_v_pos))) =
            (collar_map.get(&guide.tie_group_id), closest_collar_v)
        {
            let anchor_pos = v3_add(config.head_origin_m, collar.anchor.to_array());
            let anchor_idx = *collar_anchor_vertices.entry(collar.id).or_insert_with(|| {
                let idx = vertices.len();
                vertices.push(anchor_pos);
                vertex_bindings.push(AvbdHairVertexBinding {
                    vertex: idx,
                    guide_id: u32::MAX,
                    local_index: 0,
                    xpbd_bind_u: 0.0,
                    xpbd_surface_hold: 1.0,
                    tie_group_id: collar.id,
                    is_root_pinned: true,
                    is_collar_anchor: true,
                    support: HairSupportZoneKind::Head,
                });
                pins.push(AvbdHairPinConstraint {
                    vertex: idx,
                    target: anchor_pos,
                    stiffness: config.root_pin_stiffness,
                    hard: true,
                });
                idx
            });
            let tether_rest = v3_dist(collar_v_pos, anchor_pos).max(collar.collar_radius);
            let tether_stiffness =
                (config.collar_tether_stiffness * collar.stiffness.clamp(0.1, 1.0)).max(1.0);
            distances.push(AvbdHairDistanceConstraint::new(
                collar_v,
                anchor_idx,
                tether_rest,
                tether_stiffness,
                AvbdHairDistanceKind::InextensibleStrap,
            ));
        }
    }

    let tie_group_ids: Vec<u16> = tie_set.into_iter().collect();
    let set = AvbdHairConstraintSet {
        vertices,
        vertex_bindings,
        pins,
        distances,
        bends,
        tie_group_ids,
    };
    (set, pinned_root_count, dynamic_tip_count)
}

fn build_articulated_strands(
    groom: &AnyHairGroom,
    config: &HairGroomBridgeConfig,
) -> (
    Vec<u32>,
    Vec<HairStrandSpec>,
    Vec<HairSkinSample>,
    Vec<HairSkinSample>,
) {
    let selected_indices =
        select_evenly_spaced_indices(groom.strands.master_guides.len(), config.max_guide_chains);

    let mut selected_guide_ids = Vec::with_capacity(selected_indices.len());
    let mut strand_specs = Vec::new();
    let mut front_samples = Vec::new();
    let mut rear_samples = Vec::new();
    let mut next_joint = config.base_joint_index;

    for guide_idx in selected_indices {
        let guide = &groom.strands.master_guides[guide_idx];
        let pt_count = guide.points.len();
        if pt_count < 2 {
            continue;
        }
        selected_guide_ids.push(guide.id);

        let knot_count = (config.links_per_chain + 1).min(pt_count).max(2);
        let knot_indices = select_evenly_spaced_indices(pt_count, knot_count);
        let link_count = knot_indices.len() - 1;
        let mut chain_strand_indices = Vec::with_capacity(link_count);
        let mut prev_strand: Option<usize> = None;

        for link_i in 0..link_count {
            let idx_a = knot_indices[link_i];
            let idx_b = knot_indices[link_i + 1];
            let root = v3_add(config.head_origin_m, guide.points[idx_a].to_array());
            let tip = v3_add(config.head_origin_m, guide.points[idx_b].to_array());
            let seg = v3_sub(tip, root);
            let length = v3_len(seg).max(0.005);
            let axis = v3_norm_or(seg, [0.0, -1.0, 0.0]);
            let bind_u = guide.xpbd_bind_u.get(idx_a).copied().unwrap_or(0.0);
            let hold = guide.xpbd_surface_hold.get(idx_a).copied().unwrap_or(0.0);

            let support = classify_guide_support(guide, link_i);
            let collar_boost = if guide.tie_group_id != 0 {
                config.collar_frequency_boost * (1.0 - bind_u * 0.5)
            } else {
                0.0
            };
            let bangs_boost = if guide.is_bangs { 14.0 } else { 0.0 };
            let frequency = config.base_frequency_rad_s + bangs_boost + collar_boost + hold * 6.0;
            let inertia = config.base_inertia * (1.0 - 0.35 * hold).max(0.12);
            let max_swing = config.max_swing_rad * (1.0 - 0.3 * hold).max(0.10);

            let strand_idx = strand_specs.len();
            let joint = next_joint;
            next_joint += 1;

            strand_specs.push(HairStrandSpec {
                joint,
                parent: prev_strand,
                root,
                axis,
                length,
                frequency,
                inertia,
                max_swing,
                support,
            });
            chain_strand_indices.push(strand_idx);
            prev_strand = Some(strand_idx);

            if matches!(
                support,
                HairSupportZoneKind::Chest | HairSupportZoneKind::Back
            ) {
                let mut levers = Vec::new();
                for &ancestor_idx in &chain_strand_indices {
                    let anc = &strand_specs[ancestor_idx];
                    if matches!(
                        anc.support,
                        HairSupportZoneKind::Chest | HairSupportZoneKind::Back
                    ) {
                        levers.push((ancestor_idx, v3_sub(tip, anc.root)));
                    }
                }
                if !levers.is_empty() && joint <= u16::MAX as usize {
                    let sample = HairSkinSample {
                        pos: tip,
                        joints: [joint as u16, 0, 0, 0],
                        weights: [1.0, 0.0, 0.0, 0.0],
                        levers,
                    };
                    if support == HairSupportZoneKind::Back {
                        rear_samples.push(sample);
                    } else {
                        front_samples.push(sample);
                    }
                }
            }
        }
    }

    (
        selected_guide_ids,
        strand_specs,
        front_samples,
        rear_samples,
    )
}

fn skull_signed_distance(
    point: [f32; 3],
    head_pose: &Mat4Cols,
    skull_local: [f32; 3],
    radius: f32,
) -> f32 {
    let center = mat4_transform_point(head_pose, skull_local);
    v3_dist(point, center) - radius
}

fn neck_shoulder_signed_distance(point: [f32; 3], neck_radius: f32, shoulder_radius: f32) -> f32 {
    let neck_pt = [0.0, point[1].clamp(1.34, 1.445), -0.009];
    let shoulder_pt = [point[0].clamp(-0.115, 0.115), 1.321, -0.01];
    let d_neck = v3_dist(point, neck_pt) - neck_radius;
    let d_shoulder = v3_dist(point, shoulder_pt) - shoulder_radius;
    d_neck.min(d_shoulder)
}

fn quad_tris(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) -> [[[f32; 3]; 3]; 2] {
    [[a, b, c], [a, c, d]]
}

/// Returns a deterministic stationary torso shell aligned with the
/// shoulder-drape depth grid for offline testing and preview simulations.
#[must_use]
pub fn default_shoulder_torso_triangles() -> Vec<[[f32; 3]; 3]> {
    let mut tris = Vec::with_capacity(4);
    tris.extend_from_slice(&quad_tris(
        [-0.14, 1.12, 0.08],
        [0.14, 1.12, 0.08],
        [0.14, 1.40, 0.06],
        [-0.14, 1.40, 0.06],
    ));
    tris.extend_from_slice(&quad_tris(
        [-0.14, 1.12, -0.07],
        [-0.14, 1.40, -0.05],
        [0.14, 1.40, -0.05],
        [0.14, 1.12, -0.07],
    ));
    tris
}

impl HairGroomPhysicsBinding {
    /// Converts a `bevy-any-hair` [`AnyHairGroom`] into articulated 120 Hz
    /// shoulder-drape strand chains plus `avian-avbd-cloth`-compatible
    /// constraint descriptors.
    pub fn from_groom(groom: &AnyHairGroom, config: HairGroomBridgeConfig) -> Result<Self> {
        validate_config(&config)?;
        if groom.strands.master_guides.is_empty() {
            return Err(VrmSummonError::OutOfRange {
                field: "master_guides",
                detail: "groom must contain at least one master guide".to_owned(),
            });
        }

        let (avbd_constraints, pinned_root_count, dynamic_tip_count) =
            build_avbd_constraints(groom, &config);
        let (selected_guide_ids, strand_specs, front_samples, rear_samples) =
            build_articulated_strands(groom, &config);

        if strand_specs.is_empty() {
            return Err(VrmSummonError::OutOfRange {
                field: "strand_specs",
                detail: "no articulated hair links could be built from master guides".to_owned(),
            });
        }

        let scalp_center_m = v3_add(
            config.head_origin_m,
            groom.scalp.ellipsoid.center.to_array(),
        );
        let scalp_radii_m = groom.scalp.ellipsoid.radii.to_array();
        let tie_group_count = avbd_constraints.tie_group_ids.len();

        Ok(Self {
            config,
            selected_guide_ids,
            strand_specs,
            front_samples,
            rear_samples,
            avbd_constraints,
            scalp_center_m,
            scalp_radii_m,
            tie_group_count,
            pinned_root_count,
            dynamic_tip_count,
        })
    }

    /// Returns the minimum palette length required to evaluate this binding in
    /// [`HairContactSolver`].
    #[must_use]
    pub fn required_palette_len(&self) -> usize {
        let mut max_idx = self.config.head_joint_index;
        if let Some(chest) = self.config.chest_joint_index {
            max_idx = max_idx.max(chest);
        }
        for s in &self.strand_specs {
            max_idx = max_idx.max(s.joint);
        }
        max_idx + 1
    }

    /// Constructs a [`HairContactSolver`] wired with this binding's articulated
    /// strand specs, skinning samples, and stationary torso triangles.
    #[must_use]
    pub fn build_contact_solver(&self, body_triangles: &[[[f32; 3]; 3]]) -> HairContactSolver {
        HairContactSolver::from_geometry(
            self.strand_specs.clone(),
            self.config.chest_joint_index,
            body_triangles,
            &self.front_samples,
            &self.rear_samples,
        )
    }

    /// Applies one frame of the 120 Hz shoulder-drape solver followed by an
    /// exact parent-first skull/neck/shoulder non-penetration projection pass.
    ///
    /// Preserves exact pivot continuity and rest segment lengths.
    pub fn apply_with_clearance(
        &self,
        solver: &mut HairContactSolver,
        now_ms: f64,
        head_xyzw: [f32; 4],
        head_joint_matrix: Mat4Cols,
        palette: &mut [Mat4Cols],
    ) {
        solver.apply(now_ms, head_xyzw, palette);
        self.enforce_head_shoulder_clearance(palette, head_joint_matrix);
    }

    /// Projects every articulated strand tip strictly outside the posed skull
    /// sphere and neck/shoulder capsules while keeping pivots attached and
    /// segment lengths exact.
    pub fn enforce_head_shoulder_clearance(
        &self,
        palette: &mut [Mat4Cols],
        head_joint_matrix: Mat4Cols,
    ) {
        let skull_local = self.config.head_origin_m;
        let skull_center = mat4_transform_point(&head_joint_matrix, skull_local);

        for s in &self.strand_specs {
            if s.joint >= palette.len() {
                continue;
            }
            let parent_m = s
                .parent
                .and_then(|p| palette.get(self.strand_specs[p].joint).copied())
                .unwrap_or(head_joint_matrix);
            let pivot = mat4_transform_point(&parent_m, s.root);
            let bind_tip = v3_add(s.root, v3_scale(s.axis, s.length));
            let cur_dir = v3_norm_or(mat4_transform_vector(&palette[s.joint], s.axis), s.axis);
            let mut end = v3_add(pivot, v3_scale(cur_dir, s.length));

            let eff_skull_r = self
                .config
                .skull_radius_m
                .min(v3_dist(bind_tip, skull_local));
            let bind_neck_pt = [0.0, bind_tip[1].clamp(1.34, 1.445), -0.009];
            let bind_shoulder_pt = [bind_tip[0].clamp(-0.115, 0.115), 1.321, -0.01];
            let eff_neck_r = self
                .config
                .neck_radius_m
                .min(v3_dist(bind_tip, bind_neck_pt));
            let eff_shoulder_r = self
                .config
                .shoulder_radius_m
                .min(v3_dist(bind_tip, bind_shoulder_pt));

            let mut adjusted = false;
            let margin = 3.0e-4_f32;
            for _ in 0..12 {
                let mut push = [0.0_f32; 3];
                let mut pushed = false;
                // 1. Posed skull sphere clearance.
                let skull_sep = v3_sub(end, skull_center);
                let skull_dist = v3_len(skull_sep);
                if skull_dist < eff_skull_r {
                    let n = v3_norm_or(skull_sep, cur_dir);
                    push = v3_add(push, v3_scale(n, eff_skull_r + margin - skull_dist));
                    pushed = true;
                }
                // 2. Neck & shoulder capsule clearance above lower torso cutoff.
                if end[1] > 1.22 {
                    let neck_pt = [0.0, end[1].clamp(1.34, 1.445), -0.009];
                    let neck_sep = v3_sub(end, neck_pt);
                    let neck_dist = v3_len(neck_sep);
                    if neck_dist < eff_neck_r {
                        let n = v3_norm_or(neck_sep, cur_dir);
                        push = v3_add(push, v3_scale(n, eff_neck_r + margin - neck_dist));
                        pushed = true;
                    }
                    let sh_pt = [end[0].clamp(-0.115, 0.115), 1.321, -0.01];
                    let sh_sep = v3_sub(end, sh_pt);
                    let sh_dist = v3_len(sh_sep);
                    if sh_dist < eff_shoulder_r {
                        let n = v3_norm_or(sh_sep, cur_dir);
                        push = v3_add(push, v3_scale(n, eff_shoulder_r + margin - sh_dist));
                        pushed = true;
                    }
                }
                if !pushed {
                    break;
                }
                adjusted = true;
                end = v3_add(end, push);
                let dir = v3_norm_or(v3_sub(end, pivot), cur_dir);
                end = v3_add(pivot, v3_scale(dir, s.length));
            }

            // Re-seat matrix strictly on `pivot` preserving exact segment length.
            let final_dir = if adjusted {
                v3_norm_or(v3_sub(end, pivot), cur_dir)
            } else {
                cur_dir
            };
            let rot = q4_from_rotation_arc(s.axis, final_dir);
            let rot_root = q4_mul_v(rot, s.root);
            palette[s.joint] = mat4_from_quat_translation(rot, v3_sub(pivot, rot_root));
        }
    }

    /// Runs a deterministic 120 Hz head-sway verification pass checking:
    /// - root anchors stay pinned to the posed head frame (`<= 0.1 mm`)
    /// - tip vertices respond dynamically to angular acceleration
    /// - links respect skull and neck/shoulder non-penetration clearances
    /// - pivot attachments and segment lengths remain exact and finite
    #[must_use]
    pub fn simulate_sway_120hz(
        &self,
        body_triangles: &[[[f32; 3]; 3]],
        steps: usize,
        max_yaw_rad: f32,
        max_pitch_rad: f32,
    ) -> HairSwaySimulationReport {
        let mut solver = self.build_contact_solver(body_triangles);
        let palette_len = self.required_palette_len();
        let head_pivot = [0.0, 1.443, 0.0];
        let skull_local = self.config.head_origin_m;

        let mut max_root_displacement_m = 0.0_f32;
        let mut max_tip_displacement_m = 0.0_f32;
        let mut min_head_clearance_m = f32::INFINITY;
        let mut min_shoulder_clearance_m = f32::INFINITY;
        let mut all_finite = true;
        let mut last_attachment = RigAttachmentMetrics {
            max_pivot_error_m: 0.0,
            max_length_error_m: 0.0,
            all_finite: true,
        };

        let mut child_set = BTreeSet::new();
        for s in &self.strand_specs {
            if let Some(p) = s.parent {
                child_set.insert(p);
            }
        }

        let mut palette = vec![MAT4_IDENTITY; palette_len];
        let step_count = steps.max(1);
        for step in 0..step_count {
            let now_ms = step as f64 * HAIR_SOLVER_STEP_MS;
            let phase = step as f32 * (std::f32::consts::TAU / 60.0);
            let yaw = max_yaw_rad * phase.sin();
            let pitch = max_pitch_rad * (0.5 * phase).sin();
            let head_q = quat_from_euler_yxz(yaw, pitch, 0.0);

            // Rigidly rotate head frame about the neck/head pivot.
            let rotated_pivot = mat4_transform_vector(
                &mat4_from_quat_translation(head_q, [0.0, 0.0, 0.0]),
                head_pivot,
            );
            let head_m = mat4_from_quat_translation(head_q, v3_sub(head_pivot, rotated_pivot));

            palette.fill(MAT4_IDENTITY);
            if self.config.head_joint_index < palette.len() {
                palette[self.config.head_joint_index] = head_m;
            }
            for s in &self.strand_specs {
                if s.joint < palette.len() {
                    palette[s.joint] = head_m;
                }
            }

            self.apply_with_clearance(&mut solver, now_ms, head_q, head_m, &mut palette);
            let metrics = solver.check_attachment_and_lengths(&palette, head_m);
            all_finite &= metrics.all_finite;
            last_attachment.max_pivot_error_m = last_attachment
                .max_pivot_error_m
                .max(metrics.max_pivot_error_m);
            last_attachment.max_length_error_m = last_attachment
                .max_length_error_m
                .max(metrics.max_length_error_m);
            last_attachment.all_finite &= metrics.all_finite;

            for (idx, s) in self.strand_specs.iter().enumerate() {
                if s.joint >= palette.len() {
                    continue;
                }
                let m = &palette[s.joint];
                if s.parent.is_none() {
                    let expected_root = mat4_transform_point(&head_m, s.root);
                    let actual_root = mat4_transform_point(m, s.root);
                    let drift = v3_dist(actual_root, expected_root);
                    max_root_displacement_m = max_root_displacement_m.max(drift);
                }

                let bind_tip = v3_add(s.root, v3_scale(s.axis, s.length));
                let actual_tip = mat4_transform_point(m, bind_tip);
                if !v3_is_finite(actual_tip) {
                    all_finite = false;
                    continue;
                }

                if !child_set.contains(&idx) {
                    let rigid_tip = mat4_transform_point(&head_m, bind_tip);
                    let disp = v3_dist(actual_tip, rigid_tip);
                    max_tip_displacement_m = max_tip_displacement_m.max(disp);
                }

                // Evaluate clearance relative to the skull sphere and neck/shoulder capsules
                // clamped to bind-pose rest clearance (matching `HairContactSolver`).
                let bind_skull_dist = v3_dist(bind_tip, skull_local);
                let eff_skull_r = self.config.skull_radius_m.min(bind_skull_dist);
                let skull_sd = skull_signed_distance(actual_tip, &head_m, skull_local, eff_skull_r);
                if skull_sd.is_finite() {
                    min_head_clearance_m = min_head_clearance_m.min(skull_sd);
                }

                if actual_tip[1] > 1.22 {
                    let bind_neck_pt = [0.0, bind_tip[1].clamp(1.34, 1.445), -0.009];
                    let bind_shoulder_pt = [bind_tip[0].clamp(-0.115, 0.115), 1.321, -0.01];
                    let eff_neck_r = self
                        .config
                        .neck_radius_m
                        .min(v3_dist(bind_tip, bind_neck_pt));
                    let eff_shoulder_r = self
                        .config
                        .shoulder_radius_m
                        .min(v3_dist(bind_tip, bind_shoulder_pt));
                    let sd = neck_shoulder_signed_distance(actual_tip, eff_neck_r, eff_shoulder_r);
                    if sd.is_finite() {
                        min_shoulder_clearance_m = min_shoulder_clearance_m.min(sd);
                    }
                }
            }
        }

        if !min_head_clearance_m.is_finite() {
            min_head_clearance_m = 0.0;
        }
        if !min_shoulder_clearance_m.is_finite() {
            min_shoulder_clearance_m = 0.0;
        }

        let passed = all_finite
            && max_root_displacement_m <= MAX_ROOT_PIN_DRIFT_M
            && max_tip_displacement_m > 0.0
            && min_head_clearance_m >= -CLEARANCE_VERIFY_TOLERANCE_M
            && min_shoulder_clearance_m >= -CLEARANCE_VERIFY_TOLERANCE_M;

        HairSwaySimulationReport {
            steps_executed: step_count,
            substeps_executed: solver.substep_count(),
            max_root_displacement_m,
            max_tip_displacement_m,
            min_head_clearance_m,
            min_shoulder_clearance_m,
            attachment_metrics: last_attachment,
            all_finite,
            passed,
        }
    }

    /// Exports bounded [`SpringBoneChain`] descriptors compatible with
    /// `VrmSummonBinding`, respecting per-chain and total node budgets.
    #[must_use]
    pub fn to_spring_bone_chains(&self, max_chains: usize) -> Vec<SpringBoneChain> {
        let mut by_root: Vec<Vec<&HairStrandSpec>> = Vec::new();
        let mut root_to_group: BTreeMap<usize, usize> = BTreeMap::new();

        for (i, s) in self.strand_specs.iter().enumerate() {
            if let Some(p) = s.parent
                && let Some(&g) = root_to_group.get(&p)
            {
                by_root[g].push(s);
                root_to_group.insert(i, g);
                continue;
            }
            let g = by_root.len();
            by_root.push(vec![s]);
            root_to_group.insert(i, g);
        }

        let mut out = Vec::new();
        let mut budget_left = MAX_TOTAL_SPRING_BONE_NODES;
        for (idx, chain) in by_root.into_iter().take(max_chains).enumerate() {
            if budget_left == 0 {
                break;
            }
            let take_n = chain
                .len()
                .min(MAX_SPRING_BONE_CHAIN_NODES)
                .min(budget_left);
            if take_n == 0 {
                continue;
            }
            let support_zone = match chain[0].support {
                HairSupportZoneKind::Head => HairSupportZone::Head,
                HairSupportZoneKind::Temple => HairSupportZone::Temple,
                HairSupportZoneKind::Chest => HairSupportZone::Chest,
                HairSupportZoneKind::Back => HairSupportZone::Back,
            };
            let nodes = chain[..take_n]
                .iter()
                .enumerate()
                .map(|(n, spec)| SpringBoneNode {
                    name: format!("any_hair_{idx:02}_n{n:02}"),
                    local_offset: v3_scale(spec.axis, spec.length),
                    hit_radius: self.config.min_clearance_m.max(0.008),
                })
                .collect();
            out.push(SpringBoneChain {
                chain_id: format!("any_hair_{idx:02}"),
                root_bone: HumanoidBone::Head,
                support_zone,
                stiffness: 0.45,
                drag_force: 0.35,
                gravity_power: 0.85,
                nodes,
            });
            budget_left = budget_left.saturating_sub(take_n);
        }
        out
    }
}

/// Derives a `bevy-any-hair` [`ScalpProxy`], [`HairFlowField`], [`HairlineMask`],
/// and [`GuideConfig`] from PMX hair-material bone chains inside a
/// [`BevyRigBlueprint`].
pub fn pmx_blueprint_to_scalp_and_flow(
    blueprint: &BevyRigBlueprint,
    unit_scale_to_meters: f32,
) -> Result<PmxHairScalpFlow> {
    if !unit_scale_to_meters.is_finite() || unit_scale_to_meters <= 0.0 {
        return Err(VrmSummonError::OutOfRange {
            field: "unit_scale_to_meters",
            detail: format!("expected finite value > 0.0, got {unit_scale_to_meters}"),
        });
    }

    let mut head_center: Option<[f32; 3]> = None;
    let mut hair_positions = Vec::new();
    let mut front_positions = Vec::new();
    let mut back_positions = Vec::new();
    let mut side_positions = Vec::new();
    let mut tail_positions = Vec::new();

    for bone in &blueprint.skeleton.bones {
        let lower = format!("{} {}", bone.name, bone.name_en).to_ascii_lowercase();
        let pos = v3_scale(bone.bind_translation, unit_scale_to_meters);
        if !v3_is_finite(pos) {
            continue;
        }
        if head_center.is_none()
            && (lower == "head"
                || lower.contains("head_bone")
                || lower.ends_with(" head")
                || bone.name == "\u{982d}")
        {
            head_center = Some(pos);
        }
        if bone.tags.contains(&SemanticTag::HairChain) || lower.contains("hair") {
            hair_positions.push(pos);
            let is_front =
                lower.contains("front") || lower.contains("bang") || lower.contains("hairf");
            let is_tail = lower.contains("tail") || lower.contains("ponytail");
            let is_back = lower.contains("back")
                || lower.contains("rear")
                || lower.contains("hairb")
                || is_tail;
            let is_side =
                lower.contains("side") || lower.contains("hairl") || lower.contains("hairr");
            if is_front {
                front_positions.push(pos);
            }
            if is_back {
                back_positions.push(pos);
            }
            if is_side {
                side_positions.push(pos);
            }
            if is_tail {
                tail_positions.push(pos);
            }
        }
    }

    // Include hair submesh vertices when estimating bounds if no hair bones exist.
    if hair_positions.is_empty() {
        for sub in &blueprint.mesh.submeshes {
            if !sub.tags.contains(&SemanticTag::HairChain) {
                continue;
            }
            let start = sub.index_start as usize;
            let end = start.saturating_add(sub.index_count as usize);
            if let Some(indices) = blueprint.mesh.indices.get(start..end) {
                for &vi in indices {
                    if let Some(&raw) = blueprint.mesh.positions.get(vi as usize) {
                        let p = v3_scale(raw, unit_scale_to_meters);
                        if v3_is_finite(p) {
                            hair_positions.push(p);
                        }
                    }
                }
            }
        }
    }

    let origin = head_center.unwrap_or_else(|| {
        if hair_positions.is_empty() {
            DEFAULT_HEAD_ORIGIN_M
        } else {
            let mut sum = [0.0_f32; 3];
            for &p in &hair_positions {
                sum = v3_add(sum, p);
            }
            v3_scale(sum, 1.0 / hair_positions.len() as f32)
        }
    });

    // Estimate scalp radii from upper hair points in head-local coordinates.
    let mut max_abs_x = 0.088_f32;
    let mut max_abs_y = 0.105_f32;
    let mut max_abs_z = 0.098_f32;
    let mut max_drop_back = 0.0_f32;
    let mut max_drop_front = 0.0_f32;

    for &p in &hair_positions {
        let local = v3_sub(p, origin);
        if local[1] >= -0.05 {
            max_abs_x = max_abs_x.max(local[0].abs().min(0.135));
            max_abs_y = max_abs_y.max(local[1].abs().min(0.140));
            max_abs_z = max_abs_z.max(local[2].abs().min(0.135));
        }
        if local[1] < 0.0 {
            if local[2] >= 0.02 {
                max_drop_front = max_drop_front.max(-local[1]);
            } else {
                max_drop_back = max_drop_back.max(-local[1]);
            }
        }
    }

    let ellipsoid = ScalpEllipsoid::new(
        AnyHairVec3::ZERO,
        AnyHairVec3::new(
            max_abs_x.clamp(0.065, 0.14),
            max_abs_y.clamp(0.075, 0.145),
            max_abs_z.clamp(0.070, 0.14),
        ),
        0.0025,
    )
    .map_err(|err| VrmSummonError::ClothHairSim(err.to_string()))?;
    let scalp = ScalpProxy::uv_sphere(ellipsoid, 10, 16);

    // Synthesize flow field from observed bone clusters.
    let mut flow = HairFlowField {
        gravity_dir: AnyHairVec3::new(0.0, -1.0, 0.0),
        parting_lines: vec![PartingLine {
            start: AnyHairVec3::new(0.0, ellipsoid.radii.y * 0.78, ellipsoid.radii.z * 0.74),
            end: AnyHairVec3::new(0.0, ellipsoid.radii.y * 0.99, -ellipsoid.radii.z * 0.26),
            width: 0.055,
            strength: 1.15,
        }],
        whorls: vec![Whorl {
            center: AnyHairVec3::new(0.008, ellipsoid.radii.y * 0.93, -ellipsoid.radii.z * 0.36),
            radius: 0.055,
            spin: 0.65,
            radial_bias: 0.9,
        }],
        bangs: if !front_positions.is_empty() || hair_positions.is_empty() {
            vec![BangsZone {
                forehead_center: AnyHairVec3::new(
                    0.0,
                    ellipsoid.radii.y * 0.65,
                    ellipsoid.radii.z * 0.80,
                ),
                half_width: 0.056,
                height: 0.042,
                drop_dir: AnyHairVec3::new(0.0, -0.92, 0.39),
                strength: 1.35,
            }]
        } else {
            Vec::new()
        },
        temple_pockets: vec![
            TemplePocket {
                side_sign: -1.0,
                center: AnyHairVec3::new(
                    -ellipsoid.radii.x * 0.84,
                    ellipsoid.radii.y * 0.23,
                    ellipsoid.radii.z * 0.57,
                ),
                radius: 0.042,
                sweep_dir: AnyHairVec3::new(-0.18, -0.96, 0.22),
                strength: 1.0,
            },
            TemplePocket {
                side_sign: 1.0,
                center: AnyHairVec3::new(
                    ellipsoid.radii.x * 0.84,
                    ellipsoid.radii.y * 0.23,
                    ellipsoid.radii.z * 0.57,
                ),
                radius: 0.042,
                sweep_dir: AnyHairVec3::new(0.18, -0.96, 0.22),
                strength: 1.0,
            },
        ],
        braid_seams: Vec::new(),
        ponytail_collars: Vec::new(),
    };

    if !tail_positions.is_empty() {
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut center = Vec::new();
        for &p in &tail_positions {
            let local = v3_sub(p, origin);
            if local[0] < -0.04 {
                left.push(local);
            } else if local[0] > 0.04 {
                right.push(local);
            } else {
                center.push(local);
            }
        }
        let average = |pts: &[[f32; 3]]| -> AnyHairVec3 {
            let mut s = [0.0_f32; 3];
            for &p in pts {
                s = v3_add(s, p);
            }
            let a = v3_scale(s, 1.0 / pts.len() as f32);
            AnyHairVec3::new(
                a[0].clamp(-0.14, 0.14),
                a[1].clamp(-0.08, 0.12),
                a[2].clamp(-0.14, 0.02),
            )
        };
        let mut next_id = 1u16;
        if !left.is_empty() && !right.is_empty() {
            flow.ponytail_collars.push(PonytailCollar {
                id: next_id,
                anchor: average(&left),
                gather_dir: AnyHairVec3::new(-0.30, -0.92, -0.25),
                influence_radius: 0.14,
                collar_radius: 0.015,
                stiffness: 0.85,
            });
            next_id += 1;
            flow.ponytail_collars.push(PonytailCollar {
                id: next_id,
                anchor: average(&right),
                gather_dir: AnyHairVec3::new(0.30, -0.92, -0.25),
                influence_radius: 0.14,
                collar_radius: 0.015,
                stiffness: 0.85,
            });
        } else {
            let anchor = if !center.is_empty() {
                average(&center)
            } else if !left.is_empty() {
                average(&left)
            } else {
                average(&right)
            };
            flow.ponytail_collars.push(PonytailCollar {
                id: next_id,
                anchor,
                gather_dir: AnyHairVec3::new(0.0, -0.96, -0.28),
                influence_radius: 0.13,
                collar_radius: 0.017,
                stiffness: 0.88,
            });
        }
    }

    let base_length = if max_drop_back > 0.05 {
        max_drop_back.clamp(0.12, 0.55)
    } else {
        0.28
    };
    let bangs_length = if max_drop_front > 0.03 {
        max_drop_front.clamp(0.07, 0.20)
    } else {
        0.11
    };

    let guide_config = GuideConfig {
        base_length,
        bangs_length,
        ..GuideConfig::default()
    };
    guide_config
        .validate()
        .map_err(|err| VrmSummonError::ClothHairSim(err.to_string()))?;

    let detected_collar_count = flow.ponytail_collars.len();
    Ok(PmxHairScalpFlow {
        scalp,
        flow,
        hairline: HairlineMask::default(),
        guide_config,
        hair_bone_count: hair_positions.len(),
        rear_bone_count: back_positions.len(),
        front_bone_count: front_positions.len(),
        side_bone_count: side_positions.len(),
        detected_collar_count,
    })
}

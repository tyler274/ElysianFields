//! Humanoid VRM summon binding descriptors, spring-bone chain validation,
//! card-to-tabletop spawn transform clamping, and 0 ms skip-animation enforcement.

use std::collections::BTreeMap;

use ef_cloth_hair_sim::{
    BodyCapsule, HairNode, HairSolver, HairStrand, HairSupportZone, SimulationArenaBudget,
};
use ef_rig_anim::{
    BodyColliderCapsule, HumanoidBone, HumanoidSkeleton, SkeletonProportions, TransformPose, Vec3,
    extract_cloth_collider_capsules,
};
use ef_vfx_timeline::{AnimationPaceMode, CompiledChoreography};
use ef_vrm_stage::SpeakingState;
use serde::{Deserialize, Serialize};

use crate::error::{Result, VrmSummonError};

/// Minimum allowed uniform scale for a summoned VRM figurine on the tabletop.
pub const MIN_SUMMON_SCALE: f32 = 0.08;
/// Maximum allowed uniform scale for a summoned VRM figurine on the tabletop.
pub const MAX_SUMMON_SCALE: f32 = 1.60;
/// Maximum permitted spring-bone nodes in a single chain.
pub const MAX_SPRING_BONE_CHAIN_NODES: usize = 16;
/// Maximum permitted spring-bone nodes across a single summoned VRM binding.
pub const MAX_TOTAL_SPRING_BONE_NODES: usize = 96;
/// Maximum tabletop X half-extent in world meters.
pub const TABLETOP_HALF_EXTENT_X: f32 = 6.0;
/// Maximum tabletop Z half-extent in world meters.
pub const TABLETOP_HALF_EXTENT_Z: f32 = 4.0;
/// Minimum tabletop elevation Y in world meters.
pub const TABLETOP_MIN_Y: f32 = 0.0;
/// Maximum tabletop elevation Y in world meters.
pub const TABLETOP_MAX_Y: f32 = 4.5;
/// Canonical card anchor width in meters (standard 63 mm scale).
pub const CARD_ANCHOR_WIDTH_M: f32 = 0.063;
/// Canonical card anchor height in meters (standard 88 mm scale).
pub const CARD_ANCHOR_HEIGHT_M: f32 = 0.088;

/// Logical Stage3D actor slot paired with deterministic blocking coordinates.
///
/// Mirrors the canonical zone coordinates defined in `ef_vrm_stage::stage_zone_position`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageSlot {
    /// Elevated narrator balcony position (`[0.0, 4.2, 6.5]`).
    OffstageNarrator,
    /// Center tabletop showcase slot (`[0.0, 0.0, 0.0]`).
    Center,
    /// Left flank summon slot (`[-3.5, 0.0, 0.5]`).
    StageLeft,
    /// Right flank summon slot (`[3.5, 0.0, 0.5]`).
    StageRight,
    /// Backline boss/commander slot (`[0.0, 0.2, -3.2]`).
    Upstage,
}

impl StageSlot {
    /// All five canonical Stage3D actor slots in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::OffstageNarrator,
        Self::Center,
        Self::StageLeft,
        Self::StageRight,
        Self::Upstage,
    ];

    /// Deterministic world coordinate matching `ef_vrm_stage::stage_zone_position`.
    #[must_use]
    pub const fn world_position(self) -> [f32; 3] {
        match self {
            Self::OffstageNarrator => [0.0, 4.2, 6.5],
            Self::Center => [0.0, 0.0, 0.0],
            Self::StageLeft => [-3.5, 0.0, 0.5],
            Self::StageRight => [3.5, 0.0, 0.5],
            Self::Upstage => [0.0, 0.2, -3.2],
        }
    }

    /// Stable snake_case label for telemetry and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OffstageNarrator => "offstage_narrator",
            Self::Center => "center",
            Self::StageLeft => "stage_left",
            Self::StageRight => "stage_right",
            Self::Upstage => "upstage",
        }
    }
}

/// Secondary-motion joint specification belonging to a [`SpringBoneChain`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpringBoneNode {
    /// Local node label (e.g., `"hair_back_01"`).
    pub name: String,
    /// Local offset relative to the previous node in meters.
    pub local_offset: [f32; 3],
    /// Spherical collision hit radius in meters (`>= 0.0`).
    pub hit_radius: f32,
}

/// VRM 1.0–style spring-bone secondary motion chain bound to a humanoid root bone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpringBoneChain {
    /// Unique chain identifier on the character rig.
    pub chain_id: String,
    /// Anchor bone slot on the bound [`HumanoidSkeleton`].
    pub root_bone: HumanoidBone,
    /// Anatomical support zone for hair/cloth simulation pairing.
    pub support_zone: HairSupportZone,
    /// Restoring spring stiffness in `[0.0, 1.0]`.
    pub stiffness: f32,
    /// Velocity drag damping in `[0.0, 1.0]`.
    pub drag_force: f32,
    /// Gravity multiplier in `[0.0, 2.0]`.
    pub gravity_power: f32,
    /// Ordered nodes from root attachment to tip.
    pub nodes: Vec<SpringBoneNode>,
}

impl SpringBoneChain {
    /// Constructs a validated default hair or ribbon spring-bone chain hanging downward.
    #[must_use]
    pub fn default_chain(
        chain_id: impl Into<String>,
        root_bone: HumanoidBone,
        support_zone: HairSupportZone,
        node_count: usize,
        segment_len: f32,
    ) -> Self {
        let count = node_count.clamp(1, MAX_SPRING_BONE_CHAIN_NODES);
        let safe_len = if segment_len.is_finite() && segment_len > 0.0 {
            segment_len
        } else {
            0.05
        };
        let nodes = (0..count)
            .map(|i| SpringBoneNode {
                name: format!("node_{i:02}"),
                local_offset: [0.0, -safe_len, -0.004],
                hit_radius: 0.015,
            })
            .collect();
        Self {
            chain_id: chain_id.into(),
            root_bone,
            support_zone,
            stiffness: 0.42,
            drag_force: 0.35,
            gravity_power: 0.85,
            nodes,
        }
    }

    /// Computes total chain rest length across all non-root segments.
    #[must_use]
    pub fn rest_length_m(&self) -> f32 {
        self.nodes
            .iter()
            .skip(1)
            .map(|n| vec3_len(n.local_offset))
            .sum()
    }
}

/// Physical tabletop anchor corresponding to a played card's slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonCardAnchor {
    /// Unique card object identifier.
    pub object_id: u64,
    /// Desired tabletop world position `[x, y, z]` in meters.
    pub position: [f32; 3],
    /// Desired yaw rotation around world +Y in radians.
    pub yaw_rad: f32,
    /// Requested uniform scale factor before tabletop clamping.
    pub requested_scale: f32,
}

/// Clamped, finite card-to-tabletop spawn transform ready for Stage3D and Bevy 0.20.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardToTabletopTransform {
    /// Card object identifier.
    pub object_id: u64,
    /// Clamped tabletop spawn world position `[x, y, z]` in meters.
    pub world_position: [f32; 3],
    /// Normalized yaw angle in `(-PI, PI]`.
    pub yaw_rad: f32,
    /// Final clamped uniform scale within `[MIN_SUMMON_SCALE, MAX_SUMMON_SCALE]`.
    pub clamped_scale: f32,
    /// True if position or scale required clamping to tabletop bounds.
    pub was_clamped: bool,
    /// Scaled physical footprint width in meters.
    pub footprint_width_m: f32,
    /// Scaled physical footprint depth in meters.
    pub footprint_depth_m: f32,
}

/// Complete humanoid VRM summon binding connecting rig, spring bones, Stage3D slot,
/// and card-to-tabletop spawn transform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VrmSummonBinding {
    /// Unique actor identifier matching Stage3D / Voicebox cast IDs.
    pub actor_id: String,
    /// Display name of the summoned character or entity.
    pub display_name: String,
    /// Logical Stage3D slot holding the summoned performer.
    pub stage_slot: StageSlot,
    /// Active vocal state mapped from `ef-vrm-stage`.
    pub speaking_state: SpeakingState,
    /// Validated 19-bone humanoid skeleton.
    pub skeleton: HumanoidSkeleton,
    /// Clamped spawn transform anchoring the figurine above its card.
    pub spawn_transform: CardToTabletopTransform,
    /// Secondary-motion spring-bone chains attached to `skeleton`.
    pub spring_chains: Vec<SpringBoneChain>,
}

/// Clamps a requested summon uniform scale into `[MIN_SUMMON_SCALE, MAX_SUMMON_SCALE]`.
///
/// Rejects `NaN` or infinite inputs with [`VrmSummonError::NonFiniteValue`].
pub fn clamp_summon_scale(requested: f32) -> Result<(f32, bool)> {
    if !requested.is_finite() {
        return Err(VrmSummonError::NonFiniteValue {
            field: "requested_scale",
        });
    }
    let clamped = requested.clamp(MIN_SUMMON_SCALE, MAX_SUMMON_SCALE);
    let was_clamped = (clamped - requested).abs() > f32::EPSILON;
    Ok((clamped, was_clamped))
}

/// Computes a safe, bounds-clamped [`CardToTabletopTransform`] from a card anchor.
pub fn compute_spawn_transform(anchor: &SummonCardAnchor) -> Result<CardToTabletopTransform> {
    if !is_finite3(anchor.position) {
        return Err(VrmSummonError::NonFiniteValue {
            field: "anchor.position",
        });
    }
    if !anchor.yaw_rad.is_finite() {
        return Err(VrmSummonError::NonFiniteValue {
            field: "anchor.yaw_rad",
        });
    }

    let (clamped_scale, scale_clamped) = clamp_summon_scale(anchor.requested_scale)?;

    let wx = anchor.position[0].clamp(-TABLETOP_HALF_EXTENT_X, TABLETOP_HALF_EXTENT_X);
    let wy = anchor.position[1].clamp(TABLETOP_MIN_Y, TABLETOP_MAX_Y);
    let wz = anchor.position[2].clamp(-TABLETOP_HALF_EXTENT_Z, TABLETOP_HALF_EXTENT_Z);

    let pos_clamped = (wx - anchor.position[0]).abs() > f32::EPSILON
        || (wy - anchor.position[1]).abs() > f32::EPSILON
        || (wz - anchor.position[2]).abs() > f32::EPSILON;

    let two_pi = std::f32::consts::TAU;
    let mut yaw = anchor.yaw_rad.rem_euclid(two_pi);
    if yaw > std::f32::consts::PI {
        yaw -= two_pi;
    }

    // Ensure footprint scales strictly with clamped_scale relative to card baseline.
    let footprint_scale = (clamped_scale / MIN_SUMMON_SCALE).max(1.0);
    Ok(CardToTabletopTransform {
        object_id: anchor.object_id,
        world_position: [wx, wy, wz],
        yaw_rad: yaw,
        clamped_scale,
        was_clamped: scale_clamped || pos_clamped,
        footprint_width_m: CARD_ANCHOR_WIDTH_M * footprint_scale,
        footprint_depth_m: CARD_ANCHOR_HEIGHT_M * footprint_scale,
    })
}

/// Validates a single spring-bone chain against a bound [`HumanoidSkeleton`].
pub fn validate_spring_bone_chain(
    chain: &SpringBoneChain,
    skeleton: &HumanoidSkeleton,
) -> Result<()> {
    if chain.chain_id.trim().is_empty() {
        return Err(VrmSummonError::EmptyIdentifier {
            field: "spring_chain.chain_id",
        });
    }
    if chain.nodes.is_empty() {
        return Err(VrmSummonError::InvalidSpringBoneChain {
            chain: chain.chain_id.clone(),
            reason: "chain must contain at least one node".to_owned(),
        });
    }
    if chain.nodes.len() > MAX_SPRING_BONE_CHAIN_NODES {
        return Err(VrmSummonError::InvalidSpringBoneChain {
            chain: chain.chain_id.clone(),
            reason: format!(
                "node count {} exceeds per-chain cap {}",
                chain.nodes.len(),
                MAX_SPRING_BONE_CHAIN_NODES
            ),
        });
    }
    if !skeleton.bones.iter().any(|b| b.slot == chain.root_bone) {
        return Err(VrmSummonError::InvalidSpringBoneChain {
            chain: chain.chain_id.clone(),
            reason: format!("root bone {:?} not present in skeleton", chain.root_bone),
        });
    }
    check_unit_range("spring_chain.stiffness", chain.stiffness, 0.0, 1.0)?;
    check_unit_range("spring_chain.drag_force", chain.drag_force, 0.0, 1.0)?;
    check_unit_range("spring_chain.gravity_power", chain.gravity_power, 0.0, 2.0)?;

    for node in &chain.nodes {
        if node.name.trim().is_empty() {
            return Err(VrmSummonError::EmptyIdentifier {
                field: "spring_node.name",
            });
        }
        if !is_finite3(node.local_offset) {
            return Err(VrmSummonError::NonFiniteValue {
                field: "spring_node.local_offset",
            });
        }
        if !node.hit_radius.is_finite() {
            return Err(VrmSummonError::NonFiniteValue {
                field: "spring_node.hit_radius",
            });
        }
        if node.hit_radius < 0.0 {
            return Err(VrmSummonError::OutOfRange {
                field: "spring_node.hit_radius",
                detail: format!("must be >= 0.0, got {}", node.hit_radius),
            });
        }
    }

    Ok(())
}

/// Validates a full [`VrmSummonBinding`] including skeleton, spawn transform,
/// all spring-bone chains, and aggregate node budget.
pub fn validate_binding(binding: &VrmSummonBinding) -> Result<()> {
    if binding.actor_id.trim().is_empty() {
        return Err(VrmSummonError::EmptyIdentifier { field: "actor_id" });
    }
    if binding.display_name.trim().is_empty() {
        return Err(VrmSummonError::EmptyIdentifier {
            field: "display_name",
        });
    }
    binding
        .skeleton
        .validate()
        .map_err(|e| VrmSummonError::RigAnim(e.to_string()))?;

    let t = &binding.spawn_transform;
    if !is_finite3(t.world_position) || !t.yaw_rad.is_finite() || !t.clamped_scale.is_finite() {
        return Err(VrmSummonError::NonFiniteValue {
            field: "spawn_transform",
        });
    }
    if t.clamped_scale < MIN_SUMMON_SCALE || t.clamped_scale > MAX_SUMMON_SCALE {
        return Err(VrmSummonError::OutOfRange {
            field: "spawn_transform.clamped_scale",
            detail: format!(
                "{} outside [{MIN_SUMMON_SCALE}, {MAX_SUMMON_SCALE}]",
                t.clamped_scale
            ),
        });
    }

    let mut total_nodes = 0usize;
    for chain in &binding.spring_chains {
        validate_spring_bone_chain(chain, &binding.skeleton)?;
        total_nodes = total_nodes.saturating_add(chain.nodes.len());
    }
    if total_nodes > MAX_TOTAL_SPRING_BONE_NODES {
        return Err(VrmSummonError::SpringBoneBudgetExceeded {
            actual: total_nodes,
            max: MAX_TOTAL_SPRING_BONE_NODES,
        });
    }
    Ok(())
}

/// Computes scaled anatomical proportions for the binding's skeleton.
#[must_use]
pub fn binding_proportions(binding: &VrmSummonBinding) -> SkeletonProportions {
    binding.skeleton.proportions()
}

/// Exports world-space body collider capsules from `binding` for `ef-cloth-hair-sim`.
pub fn export_binding_capsules(binding: &VrmSummonBinding) -> Result<Vec<BodyColliderCapsule>> {
    let world_poses = binding
        .skeleton
        .compute_world_poses(&BTreeMap::new())
        .map_err(|e| VrmSummonError::RigAnim(e.to_string()))?;
    Ok(extract_cloth_collider_capsules(
        &binding.skeleton,
        &world_poses,
    ))
}

/// Builds a deterministic [`HairSolver`] populated from `binding`'s spring-bone chains
/// and runs `steps` fixed 120 Hz simulation steps against exported body capsules.
pub fn preview_spring_bone_hair_sim(
    binding: &VrmSummonBinding,
    steps: usize,
) -> Result<(usize, usize, bool)> {
    validate_binding(binding)?;
    let world_poses: BTreeMap<HumanoidBone, TransformPose> = binding
        .skeleton
        .compute_world_poses(&BTreeMap::new())
        .map_err(|e| VrmSummonError::RigAnim(e.to_string()))?;
    let sim_capsules: Vec<BodyCapsule> =
        extract_cloth_collider_capsules(&binding.skeleton, &world_poses)
            .into_iter()
            .map(BodyColliderCapsule::to_sim_capsule)
            .collect();

    let budget = SimulationArenaBudget::default();
    let mut solver = HairSolver::new(budget);

    for chain in &binding.spring_chains {
        let root_pose = world_poses
            .get(&chain.root_bone)
            .copied()
            .unwrap_or(TransformPose::IDENTITY);
        let mut cursor = [
            root_pose.translation.x,
            root_pose.translation.y,
            root_pose.translation.z,
        ];
        let mut nodes = Vec::with_capacity(chain.nodes.len());
        let mut total_seg = 0.0_f32;
        let mut seg_count = 0usize;

        for (idx, snode) in chain.nodes.iter().enumerate() {
            if idx > 0 {
                let d = vec3_len(snode.local_offset);
                total_seg += d;
                seg_count += 1;
                cursor = [
                    cursor[0] + snode.local_offset[0],
                    cursor[1] + snode.local_offset[1],
                    cursor[2] + snode.local_offset[2],
                ];
            }
            let inv_mass = if idx == 0 { 0.0 } else { 1.0 };
            nodes.push(HairNode {
                pos: cursor,
                prev_pos: cursor,
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass,
            });
        }

        let segment_length = if seg_count > 0 {
            (total_seg / seg_count as f32).max(0.01)
        } else {
            0.05
        };

        let strand = HairStrand {
            support: chain.support_zone,
            segment_length,
            stretch_compliance: (1.0 - chain.stiffness) * 0.002,
            bend_compliance: (1.0 - chain.stiffness) * 0.02,
            nodes,
        };
        solver
            .add_strand(strand)
            .map_err(|e| VrmSummonError::ClothHairSim(e.to_string()))?;
    }

    for _ in 0..steps {
        solver
            .step([0.0, -9.81, 0.0], &sim_capsules, 2)
            .map_err(|e| VrmSummonError::ClothHairSim(e.to_string()))?;
    }

    let all_finite = solver.strands.iter().all(|s| {
        s.nodes.iter().all(|n| {
            is_finite3(n.pos)
                && is_finite3(n.prev_pos)
                && n.orientation_quat.iter().all(|c| c.is_finite())
        })
    });

    Ok((solver.total_nodes(), sim_capsules.len(), all_finite))
}

/// Resolves the effective animation blocking duration for `pace_mode`.
///
/// Always guarantees `0 ms` for [`AnimationPaceMode::InstantTacticalSkip`].
#[must_use]
pub fn resolve_entry_duration_ms(cinematic_ms: u64, pace_mode: AnimationPaceMode) -> u64 {
    if matches!(pace_mode, AnimationPaceMode::InstantTacticalSkip) {
        return 0;
    }
    pace_mode.scale_duration_ms(cinematic_ms)
}

/// Enforces the hard `0 ms` blocking contract on any compiled choreography in skip mode.
pub fn enforce_skip_pace(choreo: &CompiledChoreography) -> Result<()> {
    if matches!(choreo.pace_mode, AnimationPaceMode::InstantTacticalSkip)
        && choreo.blocking_duration_ms != 0
    {
        return Err(VrmSummonError::SkipAnimationBlocks {
            actual_ms: choreo.blocking_duration_ms,
        });
    }
    if matches!(choreo.pace_mode, AnimationPaceMode::InstantTacticalSkip)
        && choreo.total_duration_ms != 0
    {
        return Err(VrmSummonError::SkipAnimationBlocks {
            actual_ms: choreo.total_duration_ms,
        });
    }
    Ok(())
}

/// Builds a canonical showcase VRM summon binding at `stage_slot`.
pub fn build_default_summon_binding(
    actor_id: impl Into<String>,
    display_name: impl Into<String>,
    object_id: u64,
    stage_slot: StageSlot,
    requested_scale: f32,
) -> Result<VrmSummonBinding> {
    let pos = stage_slot.world_position();
    let spawn_transform = compute_spawn_transform(&SummonCardAnchor {
        object_id,
        position: [pos[0], pos[1], pos[2]],
        yaw_rad: 0.0,
        requested_scale,
    })?;

    let skeleton = HumanoidSkeleton::standard_vrm_skeleton(spawn_transform.clamped_scale.max(0.25));
    let spring_chains = vec![
        SpringBoneChain::default_chain(
            "hair_back_center",
            HumanoidBone::Head,
            HairSupportZone::Head,
            6,
            0.055,
        ),
        SpringBoneChain::default_chain(
            "hair_bangs_left",
            HumanoidBone::Head,
            HairSupportZone::Temple,
            4,
            0.04,
        ),
        SpringBoneChain::default_chain(
            "coat_ribbon_back",
            HumanoidBone::Spine,
            HairSupportZone::Back,
            5,
            0.065,
        ),
    ];

    let binding = VrmSummonBinding {
        actor_id: actor_id.into(),
        display_name: display_name.into(),
        stage_slot,
        speaking_state: SpeakingState::Idle,
        skeleton,
        spawn_transform,
        spring_chains,
    };
    validate_binding(&binding)?;
    Ok(binding)
}

#[inline]
pub(crate) fn is_finite3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

#[inline]
fn vec3_len(v: [f32; 3]) -> f32 {
    Vec3::new(v[0], v[1], v[2]).length()
}

fn check_unit_range(field: &'static str, value: f32, min: f32, max: f32) -> Result<()> {
    if !value.is_finite() {
        return Err(VrmSummonError::NonFiniteValue { field });
    }
    if value < min || value > max {
        return Err(VrmSummonError::OutOfRange {
            field,
            detail: format!("{value} outside [{min}, {max}]"),
        });
    }
    Ok(())
}

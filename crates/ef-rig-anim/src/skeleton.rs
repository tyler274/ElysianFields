//! 19-bone humanoid VRM/glTF skeleton hierarchy, validation, proportions, and FK solver.

use std::collections::{BTreeMap, BTreeSet};

use ef_asset_pipeline::mesh_rig::{BoneDef as AssetBoneDef, HumanoidSlot};
use serde::{Deserialize, Serialize};

use crate::RigAnimError;
use crate::math::{Quat, TransformPose, Vec3};

/// Canonical 19-bone humanoid rig slots mapped onto VRM 1.0 / glTF hierarchies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanoidBone {
    Hips,
    Spine,
    Chest,
    Neck,
    Head,
    LeftShoulder,
    LeftUpperArm,
    LeftLowerArm,
    LeftHand,
    RightShoulder,
    RightUpperArm,
    RightLowerArm,
    RightHand,
    LeftUpperLeg,
    LeftLowerLeg,
    LeftFoot,
    RightUpperLeg,
    RightLowerLeg,
    RightFoot,
}

impl HumanoidBone {
    /// Complete ordered list of all 19 canonical humanoid bones.
    pub const ALL: [Self; 19] = [
        Self::Hips,
        Self::Spine,
        Self::Chest,
        Self::Neck,
        Self::Head,
        Self::LeftShoulder,
        Self::LeftUpperArm,
        Self::LeftLowerArm,
        Self::LeftHand,
        Self::RightShoulder,
        Self::RightUpperArm,
        Self::RightLowerArm,
        Self::RightHand,
        Self::LeftUpperLeg,
        Self::LeftLowerLeg,
        Self::LeftFoot,
        Self::RightUpperLeg,
        Self::RightLowerLeg,
        Self::RightFoot,
    ];

    /// Returns `true` for bones driven by upper-body animation masks.
    #[must_use]
    pub const fn is_upper_body(self) -> bool {
        matches!(
            self,
            Self::Spine
                | Self::Chest
                | Self::Neck
                | Self::Head
                | Self::LeftShoulder
                | Self::LeftUpperArm
                | Self::LeftLowerArm
                | Self::LeftHand
                | Self::RightShoulder
                | Self::RightUpperArm
                | Self::RightLowerArm
                | Self::RightHand
        )
    }

    /// Maps this bone slot to the corresponding [`ef_asset_pipeline::mesh_rig::HumanoidSlot`].
    #[must_use]
    pub const fn to_humanoid_slot(self) -> HumanoidSlot {
        match self {
            Self::Hips => HumanoidSlot::Hips,
            Self::Spine => HumanoidSlot::Spine,
            Self::Chest => HumanoidSlot::Chest,
            Self::Neck => HumanoidSlot::Neck,
            Self::Head => HumanoidSlot::Head,
            Self::LeftShoulder => HumanoidSlot::LeftShoulder,
            Self::LeftUpperArm => HumanoidSlot::LeftUpperArm,
            Self::LeftLowerArm => HumanoidSlot::LeftLowerArm,
            Self::LeftHand => HumanoidSlot::LeftHand,
            Self::RightShoulder => HumanoidSlot::RightShoulder,
            Self::RightUpperArm => HumanoidSlot::RightUpperArm,
            Self::RightLowerArm => HumanoidSlot::RightLowerArm,
            Self::RightHand => HumanoidSlot::RightHand,
            Self::LeftUpperLeg => HumanoidSlot::LeftUpperLeg,
            Self::LeftLowerLeg => HumanoidSlot::LeftLowerLeg,
            Self::LeftFoot => HumanoidSlot::LeftFoot,
            Self::RightUpperLeg => HumanoidSlot::RightUpperLeg,
            Self::RightLowerLeg => HumanoidSlot::RightLowerLeg,
            Self::RightFoot => HumanoidSlot::RightFoot,
        }
    }

    /// Converts from [`ef_asset_pipeline::mesh_rig::HumanoidSlot`], returning `None` for
    /// optional slots outside the 19-bone core (such as `UpperChest`).
    #[must_use]
    pub const fn from_humanoid_slot(slot: HumanoidSlot) -> Option<Self> {
        match slot {
            HumanoidSlot::Hips => Some(Self::Hips),
            HumanoidSlot::Spine => Some(Self::Spine),
            HumanoidSlot::Chest => Some(Self::Chest),
            HumanoidSlot::UpperChest => None,
            HumanoidSlot::Neck => Some(Self::Neck),
            HumanoidSlot::Head => Some(Self::Head),
            HumanoidSlot::LeftShoulder => Some(Self::LeftShoulder),
            HumanoidSlot::LeftUpperArm => Some(Self::LeftUpperArm),
            HumanoidSlot::LeftLowerArm => Some(Self::LeftLowerArm),
            HumanoidSlot::LeftHand => Some(Self::LeftHand),
            HumanoidSlot::RightShoulder => Some(Self::RightShoulder),
            HumanoidSlot::RightUpperArm => Some(Self::RightUpperArm),
            HumanoidSlot::RightLowerArm => Some(Self::RightLowerArm),
            HumanoidSlot::RightHand => Some(Self::RightHand),
            HumanoidSlot::LeftUpperLeg => Some(Self::LeftUpperLeg),
            HumanoidSlot::LeftLowerLeg => Some(Self::LeftLowerLeg),
            HumanoidSlot::LeftFoot => Some(Self::LeftFoot),
            HumanoidSlot::RightUpperLeg => Some(Self::RightUpperLeg),
            HumanoidSlot::RightLowerLeg => Some(Self::RightLowerLeg),
            HumanoidSlot::RightFoot => Some(Self::RightFoot),
        }
    }

    /// Canonical snake_case identifier matching glTF/VRM slot naming.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hips => "hips",
            Self::Spine => "spine",
            Self::Chest => "chest",
            Self::Neck => "neck",
            Self::Head => "head",
            Self::LeftShoulder => "left_shoulder",
            Self::LeftUpperArm => "left_upper_arm",
            Self::LeftLowerArm => "left_lower_arm",
            Self::LeftHand => "left_hand",
            Self::RightShoulder => "right_shoulder",
            Self::RightUpperArm => "right_upper_arm",
            Self::RightLowerArm => "right_lower_arm",
            Self::RightHand => "right_hand",
            Self::LeftUpperLeg => "left_upper_leg",
            Self::LeftLowerLeg => "left_lower_leg",
            Self::LeftFoot => "left_foot",
            Self::RightUpperLeg => "right_upper_leg",
            Self::RightLowerLeg => "right_lower_leg",
            Self::RightFoot => "right_foot",
        }
    }
}

/// Definition of a single bone entry inside a [`HumanoidSkeleton`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneDef {
    pub slot: HumanoidBone,
    pub parent: Option<HumanoidBone>,
    pub rest_local_pose: TransformPose,
}

/// Anatomical metric summary derived from a skeleton's rest world poses.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkeletonProportions {
    pub hip_height: f32,
    pub leg_length: f32,
    pub shoulder_width: f32,
    pub total_height: f32,
}

/// Validated 19-bone humanoid skeleton with rest local transforms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HumanoidSkeleton {
    pub name: String,
    pub bones: Vec<BoneDef>,
}

impl HumanoidSkeleton {
    /// Builds a standard 19-bone T-pose VRM skeleton whose total height matches `scale` meters.
    ///
    /// Non-finite or non-positive scale values fall back to `1.0` meter.
    #[must_use]
    pub fn standard_vrm_skeleton(scale: f32) -> Self {
        let s = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let bone =
            |slot: HumanoidBone, parent: Option<HumanoidBone>, x: f32, y: f32, z: f32| BoneDef {
                slot,
                parent,
                rest_local_pose: TransformPose::new(
                    Vec3::new(x * s, y * s, z * s),
                    Quat::IDENTITY,
                    Vec3::ONE,
                ),
            };

        let bones = vec![
            bone(HumanoidBone::Hips, None, 0.0, 0.53, 0.0),
            bone(
                HumanoidBone::Spine,
                Some(HumanoidBone::Hips),
                0.0,
                0.06,
                0.0,
            ),
            bone(
                HumanoidBone::Chest,
                Some(HumanoidBone::Spine),
                0.0,
                0.11,
                0.0,
            ),
            bone(
                HumanoidBone::Neck,
                Some(HumanoidBone::Chest),
                0.0,
                0.12,
                0.0,
            ),
            bone(HumanoidBone::Head, Some(HumanoidBone::Neck), 0.0, 0.06, 0.0),
            bone(
                HumanoidBone::LeftShoulder,
                Some(HumanoidBone::Chest),
                0.03,
                0.09,
                0.0,
            ),
            bone(
                HumanoidBone::LeftUpperArm,
                Some(HumanoidBone::LeftShoulder),
                0.075,
                0.0,
                0.0,
            ),
            bone(
                HumanoidBone::LeftLowerArm,
                Some(HumanoidBone::LeftUpperArm),
                0.16,
                0.0,
                0.0,
            ),
            bone(
                HumanoidBone::LeftHand,
                Some(HumanoidBone::LeftLowerArm),
                0.15,
                0.0,
                0.0,
            ),
            bone(
                HumanoidBone::RightShoulder,
                Some(HumanoidBone::Chest),
                -0.03,
                0.09,
                0.0,
            ),
            bone(
                HumanoidBone::RightUpperArm,
                Some(HumanoidBone::RightShoulder),
                -0.075,
                0.0,
                0.0,
            ),
            bone(
                HumanoidBone::RightLowerArm,
                Some(HumanoidBone::RightUpperArm),
                -0.16,
                0.0,
                0.0,
            ),
            bone(
                HumanoidBone::RightHand,
                Some(HumanoidBone::RightLowerArm),
                -0.15,
                0.0,
                0.0,
            ),
            bone(
                HumanoidBone::LeftUpperLeg,
                Some(HumanoidBone::Hips),
                0.055,
                -0.02,
                0.0,
            ),
            bone(
                HumanoidBone::LeftLowerLeg,
                Some(HumanoidBone::LeftUpperLeg),
                0.0,
                -0.24,
                0.0,
            ),
            bone(
                HumanoidBone::LeftFoot,
                Some(HumanoidBone::LeftLowerLeg),
                0.0,
                -0.23,
                0.0,
            ),
            bone(
                HumanoidBone::RightUpperLeg,
                Some(HumanoidBone::Hips),
                -0.055,
                -0.02,
                0.0,
            ),
            bone(
                HumanoidBone::RightLowerLeg,
                Some(HumanoidBone::RightUpperLeg),
                0.0,
                -0.24,
                0.0,
            ),
            bone(
                HumanoidBone::RightFoot,
                Some(HumanoidBone::RightLowerLeg),
                0.0,
                -0.23,
                0.0,
            ),
        ];

        Self {
            name: format!("standard_vrm_{s:.3}m"),
            bones,
        }
    }

    /// Validates bone uniqueness, finite rest transforms, parent existence, and acyclicity.
    pub fn validate(&self) -> Result<(), RigAnimError> {
        if self.bones.is_empty() {
            return Err(RigAnimError::EmptySkeleton);
        }

        let mut by_slot: BTreeMap<HumanoidBone, Option<HumanoidBone>> = BTreeMap::new();
        for bone in &self.bones {
            if !bone.rest_local_pose.is_finite() {
                return Err(RigAnimError::NonFiniteTransform(format!(
                    "rest pose for bone {:?}",
                    bone.slot
                )));
            }
            if by_slot.insert(bone.slot, bone.parent).is_some() {
                return Err(RigAnimError::DuplicateBone(bone.slot));
            }
        }

        for bone in &self.bones {
            if let Some(parent) = bone.parent
                && !by_slot.contains_key(&parent)
            {
                return Err(RigAnimError::UnknownParent {
                    bone: bone.slot,
                    parent,
                });
            }
        }

        // 3-state cycle detection: absent = unvisited, false = visiting, true = verified acyclic.
        let mut visit_state: BTreeMap<HumanoidBone, bool> = BTreeMap::new();
        for bone in &self.bones {
            if visit_state.contains_key(&bone.slot) {
                continue;
            }
            let mut cursor = Some(bone.slot);
            let mut trail = Vec::new();
            while let Some(slot) = cursor {
                match visit_state.get(&slot).copied() {
                    None => {
                        visit_state.insert(slot, false);
                        trail.push(slot);
                        cursor = by_slot.get(&slot).copied().flatten();
                    }
                    Some(false) => {
                        return Err(RigAnimError::CycleDetected(slot));
                    }
                    Some(true) => break,
                }
            }
            for visited in trail {
                visit_state.insert(visited, true);
            }
        }

        Ok(())
    }

    /// Returns a map from bone slot to its rest local transform.
    #[must_use]
    pub fn rest_local_map(&self) -> BTreeMap<HumanoidBone, TransformPose> {
        let mut map = BTreeMap::new();
        for bone in &self.bones {
            map.insert(bone.slot, bone.rest_local_pose);
        }
        map
    }

    /// Computes skeleton proportions from rest-pose world positions.
    #[must_use]
    pub fn proportions(&self) -> SkeletonProportions {
        let world = self
            .compute_world_poses(&BTreeMap::new())
            .unwrap_or_else(|_| self.rest_local_map());

        let hip_height = world
            .get(&HumanoidBone::Hips)
            .map_or(0.0, |p| p.translation.y);

        let left_leg = chain_length(
            &world,
            HumanoidBone::LeftUpperLeg,
            HumanoidBone::LeftLowerLeg,
            HumanoidBone::LeftFoot,
        );
        let right_leg = chain_length(
            &world,
            HumanoidBone::RightUpperLeg,
            HumanoidBone::RightLowerLeg,
            HumanoidBone::RightFoot,
        );
        let leg_length = match (left_leg, right_leg) {
            (Some(l), Some(r)) => 0.5 * (l + r),
            (Some(l), None) => l,
            (None, Some(r)) => r,
            (None, None) => 0.0,
        };

        let shoulder_width = pair_distance(
            &world,
            HumanoidBone::LeftUpperArm,
            HumanoidBone::RightUpperArm,
        )
        .or_else(|| {
            pair_distance(
                &world,
                HumanoidBone::LeftShoulder,
                HumanoidBone::RightShoulder,
            )
        })
        .unwrap_or(0.0);

        let mut min_y = 0.0_f32;
        let mut max_y = 0.0_f32;
        let mut initialized = false;
        for pose in world.values() {
            let y = pose.translation.y;
            if !initialized {
                min_y = y;
                max_y = y;
                initialized = true;
            } else {
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }

        if let Some(head) = world.get(&HumanoidBone::Head) {
            let crown_clearance = world
                .get(&HumanoidBone::Neck)
                .map_or(0.12 * hip_height.max(1.0), |neck| {
                    (head.translation.y - neck.translation.y).abs() * 2.0
                });
            max_y = max_y.max(head.translation.y + crown_clearance);
        }

        let total_height = if initialized {
            (max_y - min_y.min(0.0)).max(0.0)
        } else {
            0.0
        };

        SkeletonProportions {
            hip_height,
            leg_length,
            shoulder_width,
            total_height,
        }
    }

    /// Evaluates forward kinematics for every bone using `locals` (missing bones fall back to rest).
    pub fn compute_world_poses(
        &self,
        locals: &BTreeMap<HumanoidBone, TransformPose>,
    ) -> Result<BTreeMap<HumanoidBone, TransformPose>, RigAnimError> {
        self.validate()?;

        for (slot, pose) in locals {
            if !pose.is_finite() {
                return Err(RigAnimError::NonFiniteTransform(format!(
                    "local pose for bone {slot:?}"
                )));
            }
        }

        let bone_map: BTreeMap<HumanoidBone, &BoneDef> =
            self.bones.iter().map(|b| (b.slot, b)).collect();
        let mut world: BTreeMap<HumanoidBone, TransformPose> = BTreeMap::new();
        let mut resolving: BTreeSet<HumanoidBone> = BTreeSet::new();

        for bone in &self.bones {
            resolve_world_pose(bone.slot, &bone_map, locals, &mut resolving, &mut world)?;
        }

        Ok(world)
    }

    /// Exports this skeleton into [`ef_asset_pipeline::mesh_rig::BoneDef`] entries.
    #[must_use]
    pub fn to_asset_bone_defs(&self) -> Vec<AssetBoneDef> {
        let index_by_slot: BTreeMap<HumanoidBone, u16> = self
            .bones
            .iter()
            .enumerate()
            .filter_map(|(i, b)| u16::try_from(i).ok().map(|idx| (b.slot, idx)))
            .collect();

        self.bones
            .iter()
            .map(|b| AssetBoneDef {
                name: b.slot.as_str().to_owned(),
                parent_index: b
                    .parent
                    .and_then(|parent| index_by_slot.get(&parent).copied()),
                humanoid_slot: Some(b.slot.to_humanoid_slot()),
            })
            .collect()
    }
}

fn resolve_world_pose(
    slot: HumanoidBone,
    bone_map: &BTreeMap<HumanoidBone, &BoneDef>,
    locals: &BTreeMap<HumanoidBone, TransformPose>,
    resolving: &mut BTreeSet<HumanoidBone>,
    world: &mut BTreeMap<HumanoidBone, TransformPose>,
) -> Result<TransformPose, RigAnimError> {
    if let Some(cached) = world.get(&slot).copied() {
        return Ok(cached);
    }
    if !resolving.insert(slot) {
        return Err(RigAnimError::CycleDetected(slot));
    }

    let def = bone_map[&slot];
    let local = locals.get(&slot).copied().unwrap_or(def.rest_local_pose);
    let computed = match def.parent {
        None => TransformPose::new(local.translation, local.rotation.normalize(), local.scale),
        Some(parent) => {
            let parent_world = resolve_world_pose(parent, bone_map, locals, resolving, world)?;
            parent_world.compose(local)
        }
    };

    resolving.remove(&slot);
    world.insert(slot, computed);
    Ok(computed)
}

fn chain_length(
    world: &BTreeMap<HumanoidBone, TransformPose>,
    upper: HumanoidBone,
    lower: HumanoidBone,
    foot: HumanoidBone,
) -> Option<f32> {
    let u = world.get(&upper)?;
    let l = world.get(&lower)?;
    let f = world.get(&foot)?;
    let upper_len = l.translation.sub(u.translation).length();
    let lower_len = f.translation.sub(l.translation).length();
    Some(upper_len + lower_len)
}

fn pair_distance(
    world: &BTreeMap<HumanoidBone, TransformPose>,
    a: HumanoidBone,
    b: HumanoidBone,
) -> Option<f32> {
    let pa = world.get(&a)?;
    let pb = world.get(&b)?;
    Some(pb.translation.sub(pa.translation).length())
}

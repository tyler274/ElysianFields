//! glTF/VRM mesh budget, 4-bone skinning, hierarchy, and inverse-bind validation.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// VRM 1.0 humanoid bone slot identifiers used for rig completeness validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanoidSlot {
    Hips,
    Spine,
    Chest,
    UpperChest,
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

impl HumanoidSlot {
    /// Minimum required core slots for a valid humanoid VRM rig.
    pub const REQUIRED_CORE: [Self; 5] = [
        Self::Hips,
        Self::Spine,
        Self::Head,
        Self::LeftUpperLeg,
        Self::RightUpperLeg,
    ];
}

/// Per-vertex linear blend skinning sample (up to 4 bone influences).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VertexSkinSample {
    /// Indices into the asset's bone table.
    pub joints: [u16; 4],
    /// Normalized non-negative blend weights corresponding to `joints`.
    pub weights: [f32; 4],
}

/// Skeleton bone entry in a glTF/VRM asset specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoneDef {
    /// Unique bone name within the skeleton.
    pub name: String,
    /// Optional index of the parent bone in the bone table.
    pub parent_index: Option<u16>,
    /// Optional VRM humanoid slot mapping.
    pub humanoid_slot: Option<HumanoidSlot>,
}

/// Sub-mesh primitive statistics inside a glTF/VRM asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshPrimitiveSpec {
    /// Logical primitive name.
    pub name: String,
    /// Vertex count of this primitive.
    pub vertex_count: u32,
    /// Triangle count of this primitive.
    pub triangle_count: u32,
    /// Logical material reference name.
    pub material_ref: String,
    /// Number of morph targets attached to this primitive.
    pub morph_target_count: u32,
}

/// Geometry, bone, material, and morph budgets for a given LOD tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LodBudget {
    /// Target LOD tier (0 = hero/highest detail).
    pub lod_level: u8,
    /// Maximum total vertices permitted.
    pub max_vertices: u32,
    /// Maximum total triangles permitted.
    pub max_triangles: u32,
    /// Maximum skeleton bone count permitted.
    pub max_bones: u32,
    /// Maximum material references permitted.
    pub max_materials: u32,
    /// Maximum morph targets permitted.
    pub max_morph_targets: u32,
}

impl Default for LodBudget {
    fn default() -> Self {
        Self {
            lod_level: 0,
            max_vertices: 120_000,
            max_triangles: 80_000,
            max_bones: 256,
            max_materials: 16,
            max_morph_targets: 64,
        }
    }
}

/// Headless specification of a glTF/VRM rigged mesh asset for validation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GltfVrmAssetSpec {
    /// Unique logical asset identifier.
    pub asset_id: String,
    /// Sub-mesh primitives included in the asset.
    #[serde(default)]
    pub meshes: Vec<MeshPrimitiveSpec>,
    /// Reported total vertex count across all primitives.
    pub vertex_count: u32,
    /// Reported total triangle count across all primitives.
    pub triangle_count: u32,
    /// Ordered skeleton bone table.
    pub bones: Vec<BoneDef>,
    /// Per-vertex 4-influence skinning samples.
    pub skin_samples: Vec<VertexSkinSample>,
    /// Inverse bind matrices (column-major `[[f32; 4]; 4]`), one per bone.
    pub inverse_bind_matrices: Vec<[[f32; 4]; 4]>,
    /// Material identifiers referenced by the asset.
    #[serde(default)]
    pub material_refs: Vec<String>,
    /// Optional morph target names.
    #[serde(default)]
    pub morph_targets: Vec<String>,
}

/// Machine-readable diagnostic category for mesh/rig validation issues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshIssueCode {
    EmptyAssetId,
    VertexBudgetExceeded,
    TriangleBudgetExceeded,
    MeshCountMismatch,
    MaterialBudgetExceeded,
    UnknownMaterialRef,
    MorphBudgetExceeded,
    BoneBudgetExceeded,
    EmptyBoneName,
    DuplicateBoneName,
    ParentOutOfBounds,
    BoneHierarchyCycle,
    DuplicateHumanoidSlot,
    MissingHumanoidSlot,
    InverseBindCountMismatch,
    InvalidInverseBindMatrix,
    InvalidSkinWeight,
    SkinWeightSumMismatch,
    JointOutOfBounds,
}

/// Individual validation finding produced by [`validate_mesh_rig`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshValidationIssue {
    /// Structured diagnostic code.
    pub code: MeshIssueCode,
    /// Human-readable description of the problem.
    pub message: String,
    /// Optional offending bone, mesh, or vertex-sample index.
    pub index: Option<usize>,
}

/// Aggregate result of validating a [`GltfVrmAssetSpec`] against a [`LodBudget`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshValidationReport {
    /// Identifier of the validated asset.
    pub asset_id: String,
    /// `true` when zero issues were recorded.
    pub passed: bool,
    /// Effective total vertex count checked against the budget.
    pub total_vertices: u32,
    /// Effective total triangle count checked against the budget.
    pub total_triangles: u32,
    /// Total bone entries inspected.
    pub bone_count: usize,
    /// Total skin samples inspected.
    pub skin_sample_count: usize,
    /// Required core VRM humanoid slots absent from the rig.
    pub missing_humanoid_slots: Vec<HumanoidSlot>,
    /// Ordered list of validation findings.
    pub issues: Vec<MeshValidationIssue>,
}

const WEIGHT_SUM_TOLERANCE: f32 = 1.0e-4;
const MIN_IBM_DETERMINANT: f32 = 1.0e-6;

/// Validates vertex/triangle/LOD budgets, 4-bone skin weights, bone hierarchy
/// acyclicity, inverse-bind matrix integrity, and core VRM humanoid slots.
#[must_use]
pub fn validate_mesh_rig(spec: &GltfVrmAssetSpec, budget: &LodBudget) -> MeshValidationReport {
    let mut issues = Vec::new();
    let mut missing_humanoid_slots = Vec::new();

    if spec.asset_id.trim().is_empty() {
        push_issue(
            &mut issues,
            MeshIssueCode::EmptyAssetId,
            "asset_id must not be empty".to_owned(),
            None,
        );
    }

    let (total_vertices, total_triangles) =
        validate_geometry_and_materials(spec, budget, &mut issues);
    validate_bones_and_humanoid(spec, budget, &mut missing_humanoid_slots, &mut issues);
    validate_inverse_bind_matrices(spec, &mut issues);
    validate_skin_samples(spec, &mut issues);

    MeshValidationReport {
        asset_id: spec.asset_id.clone(),
        passed: issues.is_empty(),
        total_vertices,
        total_triangles,
        bone_count: spec.bones.len(),
        skin_sample_count: spec.skin_samples.len(),
        missing_humanoid_slots,
        issues,
    }
}

fn validate_geometry_and_materials(
    spec: &GltfVrmAssetSpec,
    budget: &LodBudget,
    issues: &mut Vec<MeshValidationIssue>,
) -> (u32, u32) {
    let material_set: BTreeSet<&str> = spec.material_refs.iter().map(String::as_str).collect();
    let mut sum_vertices = 0_u32;
    let mut sum_triangles = 0_u32;

    for (idx, prim) in spec.meshes.iter().enumerate() {
        sum_vertices = sum_vertices.saturating_add(prim.vertex_count);
        sum_triangles = sum_triangles.saturating_add(prim.triangle_count);

        if !material_set.contains(prim.material_ref.as_str()) {
            push_issue(
                issues,
                MeshIssueCode::UnknownMaterialRef,
                format!(
                    "mesh primitive '{}' references undeclared material '{}'",
                    prim.name, prim.material_ref
                ),
                Some(idx),
            );
        }

        if prim.morph_target_count > budget.max_morph_targets {
            push_issue(
                issues,
                MeshIssueCode::MorphBudgetExceeded,
                format!(
                    "mesh primitive '{}' morph targets {} exceed LOD {} budget {}",
                    prim.name, prim.morph_target_count, budget.lod_level, budget.max_morph_targets
                ),
                Some(idx),
            );
        }
    }

    if !spec.meshes.is_empty()
        && (sum_vertices != spec.vertex_count || sum_triangles != spec.triangle_count)
    {
        push_issue(
            issues,
            MeshIssueCode::MeshCountMismatch,
            format!(
                "reported counts ({}v/{}t) do not match primitive totals ({}v/{}t)",
                spec.vertex_count, spec.triangle_count, sum_vertices, sum_triangles
            ),
            None,
        );
    }

    let total_vertices = spec.vertex_count.max(sum_vertices);
    let total_triangles = spec.triangle_count.max(sum_triangles);

    if total_vertices > budget.max_vertices {
        push_issue(
            issues,
            MeshIssueCode::VertexBudgetExceeded,
            format!(
                "vertex count {} exceeds LOD {} budget {}",
                total_vertices, budget.lod_level, budget.max_vertices
            ),
            None,
        );
    }
    if total_triangles > budget.max_triangles {
        push_issue(
            issues,
            MeshIssueCode::TriangleBudgetExceeded,
            format!(
                "triangle count {} exceeds LOD {} budget {}",
                total_triangles, budget.lod_level, budget.max_triangles
            ),
            None,
        );
    }
    if spec.material_refs.len() > budget.max_materials as usize {
        push_issue(
            issues,
            MeshIssueCode::MaterialBudgetExceeded,
            format!(
                "material count {} exceeds LOD {} budget {}",
                spec.material_refs.len(),
                budget.lod_level,
                budget.max_materials
            ),
            None,
        );
    }
    if spec.morph_targets.len() > budget.max_morph_targets as usize {
        push_issue(
            issues,
            MeshIssueCode::MorphBudgetExceeded,
            format!(
                "morph target count {} exceeds LOD {} budget {}",
                spec.morph_targets.len(),
                budget.lod_level,
                budget.max_morph_targets
            ),
            None,
        );
    }

    (total_vertices, total_triangles)
}

fn validate_bones_and_humanoid(
    spec: &GltfVrmAssetSpec,
    budget: &LodBudget,
    missing_humanoid_slots: &mut Vec<HumanoidSlot>,
    issues: &mut Vec<MeshValidationIssue>,
) {
    let bone_count = spec.bones.len();
    if bone_count > budget.max_bones as usize {
        push_issue(
            issues,
            MeshIssueCode::BoneBudgetExceeded,
            format!(
                "bone count {} exceeds LOD {} budget {}",
                bone_count, budget.lod_level, budget.max_bones
            ),
            None,
        );
    }

    let mut seen_names = BTreeSet::new();
    let mut seen_slots: BTreeMap<HumanoidSlot, usize> = BTreeMap::new();

    for (idx, bone) in spec.bones.iter().enumerate() {
        let trimmed = bone.name.trim();
        if trimmed.is_empty() {
            push_issue(
                issues,
                MeshIssueCode::EmptyBoneName,
                format!("bone {idx} has an empty name"),
                Some(idx),
            );
        } else if !seen_names.insert(trimmed) {
            push_issue(
                issues,
                MeshIssueCode::DuplicateBoneName,
                format!("duplicate bone name '{trimmed}'"),
                Some(idx),
            );
        }

        if let Some(parent) = bone.parent_index
            && usize::from(parent) >= bone_count
        {
            push_issue(
                issues,
                MeshIssueCode::ParentOutOfBounds,
                format!(
                    "bone '{}' parent index {} is out of bounds for {} bones",
                    bone.name, parent, bone_count
                ),
                Some(idx),
            );
        }

        if let Some(slot) = bone.humanoid_slot
            && let Some(prev) = seen_slots.insert(slot, idx)
        {
            push_issue(
                issues,
                MeshIssueCode::DuplicateHumanoidSlot,
                format!("humanoid slot '{slot:?}' assigned to both bone {prev} and bone {idx}"),
                Some(idx),
            );
        }
    }

    // Detect parent-chain cycles using 3-state visitation (0 = unvisited, 1 = visiting, 2 = done).
    let mut state = vec![0_u8; bone_count];
    for start in 0..bone_count {
        if state[start] != 0 {
            continue;
        }
        let mut cursor = Some(start);
        let mut trail = Vec::new();
        while let Some(idx) = cursor {
            match state[idx] {
                0 => {
                    state[idx] = 1;
                    trail.push(idx);
                    cursor = spec.bones[idx]
                        .parent_index
                        .map(usize::from)
                        .filter(|&p| p < bone_count);
                }
                1 => {
                    push_issue(
                        issues,
                        MeshIssueCode::BoneHierarchyCycle,
                        format!(
                            "cycle detected in bone hierarchy involving bone {} ('{}')",
                            idx, spec.bones[idx].name
                        ),
                        Some(idx),
                    );
                    break;
                }
                _ => break,
            }
        }
        for visited in trail {
            state[visited] = 2;
        }
    }

    for required in HumanoidSlot::REQUIRED_CORE {
        if !seen_slots.contains_key(&required) {
            missing_humanoid_slots.push(required);
            push_issue(
                issues,
                MeshIssueCode::MissingHumanoidSlot,
                format!("missing required core VRM humanoid slot '{required:?}'"),
                None,
            );
        }
    }
}

fn validate_inverse_bind_matrices(spec: &GltfVrmAssetSpec, issues: &mut Vec<MeshValidationIssue>) {
    if spec.inverse_bind_matrices.len() != spec.bones.len() {
        push_issue(
            issues,
            MeshIssueCode::InverseBindCountMismatch,
            format!(
                "inverse_bind_matrices count {} does not match bone count {}",
                spec.inverse_bind_matrices.len(),
                spec.bones.len()
            ),
            None,
        );
    }

    for (idx, mat) in spec.inverse_bind_matrices.iter().enumerate() {
        if mat
            .iter()
            .flat_map(|col| col.iter())
            .any(|v| !v.is_finite())
        {
            push_issue(
                issues,
                MeshIssueCode::InvalidInverseBindMatrix,
                format!("inverse bind matrix {idx} contains non-finite entries"),
                Some(idx),
            );
            continue;
        }

        let det = determinant_4x4(mat);
        if !det.is_finite() || det.abs() <= MIN_IBM_DETERMINANT {
            push_issue(
                issues,
                MeshIssueCode::InvalidInverseBindMatrix,
                format!("inverse bind matrix {idx} is singular or near-zero (det={det:.6e})"),
                Some(idx),
            );
        }
    }
}

fn validate_skin_samples(spec: &GltfVrmAssetSpec, issues: &mut Vec<MeshValidationIssue>) {
    let bone_count = spec.bones.len();

    for (sample_idx, sample) in spec.skin_samples.iter().enumerate() {
        let mut weight_sum = 0.0_f32;
        let mut weights_valid = true;

        for slot in 0..4 {
            let joint = usize::from(sample.joints[slot]);
            let weight = sample.weights[slot];

            if joint >= bone_count {
                push_issue(
                    issues,
                    MeshIssueCode::JointOutOfBounds,
                    format!(
                        "skin sample {sample_idx} slot {slot} joint {joint} out of bounds for {bone_count} bones"
                    ),
                    Some(sample_idx),
                );
            }

            if !weight.is_finite() || weight < 0.0 {
                weights_valid = false;
                push_issue(
                    issues,
                    MeshIssueCode::InvalidSkinWeight,
                    format!("skin sample {sample_idx} slot {slot} has invalid weight {weight}"),
                    Some(sample_idx),
                );
            } else {
                weight_sum += weight;
            }
        }

        if weights_valid
            && (!weight_sum.is_finite() || (weight_sum - 1.0).abs() > WEIGHT_SUM_TOLERANCE)
        {
            push_issue(
                issues,
                MeshIssueCode::SkinWeightSumMismatch,
                format!(
                    "skin sample {sample_idx} weights sum to {weight_sum:.6}, expected 1.0 +/- {WEIGHT_SUM_TOLERANCE}"
                ),
                Some(sample_idx),
            );
        }
    }
}

fn determinant_4x4(m: &[[f32; 4]; 4]) -> f32 {
    let s0 = m[0][0] * m[1][1] - m[1][0] * m[0][1];
    let s1 = m[0][0] * m[1][2] - m[1][0] * m[0][2];
    let s2 = m[0][0] * m[1][3] - m[1][0] * m[0][3];
    let s3 = m[0][1] * m[1][2] - m[1][1] * m[0][2];
    let s4 = m[0][1] * m[1][3] - m[1][1] * m[0][3];
    let s5 = m[0][2] * m[1][3] - m[1][2] * m[0][3];

    let c5 = m[2][2] * m[3][3] - m[3][2] * m[2][3];
    let c4 = m[2][1] * m[3][3] - m[3][1] * m[2][3];
    let c3 = m[2][1] * m[3][2] - m[3][1] * m[2][2];
    let c2 = m[2][0] * m[3][3] - m[3][0] * m[2][3];
    let c1 = m[2][0] * m[3][2] - m[3][0] * m[2][2];
    let c0 = m[2][0] * m[3][1] - m[3][0] * m[2][1];

    s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0
}

fn push_issue(
    issues: &mut Vec<MeshValidationIssue>,
    code: MeshIssueCode,
    message: String,
    index: Option<usize>,
) {
    issues.push(MeshValidationIssue {
        code,
        message,
        index,
    });
}

//! Pure-data (`serde` + `wasm32`-clean) converter from parsed PMX models into
//! Bevy `SkinnedMesh` buffers, skeleton inverse-bindpose matrices, semantic
//! submesh slots, and `avian3d` collider / 6-DOF spring joint blueprints.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::classifier::{RigPhysicsExtraction, SemanticTag, extract_rig_physics};
use crate::pmx::{JointKind, PmxModel, RigidBodyMode, RigidBodyShape, SphereMode, WeightDeform};

/// Target coordinate convention for exported positions, normals, winding, and
/// rigid-body frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CoordinateSpace {
    /// Preserves raw PMX left-handed Y-up coordinates and clockwise winding.
    PmxLeftHanded,
    /// Negates Z and reverses triangle winding for Bevy right-handed Y-up.
    #[default]
    BevyRightHanded,
}

/// Options controlling blueprint conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BlueprintOptions {
    pub coordinate_space: CoordinateSpace,
}

/// Errors encountered while converting a [`PmxModel`] into a [`BevyRigBlueprint`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum BlueprintError {
    #[error(
        "material {material_index} surface range {start}..{end} exceeds index count {index_count}"
    )]
    MaterialSurfaceOutOfRange {
        material_index: usize,
        start: usize,
        end: usize,
        index_count: usize,
    },

    #[error("triangle index count {0} is not divisible by 3")]
    InvalidTriangleCount(usize),
}

/// Sparse per-vertex SDEF parameters preserved for custom WGSL/WESL skinning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SdefVertexParams {
    pub vertex_index: u32,
    pub c: [f32; 3],
    pub r0: [f32; 3],
    pub r1: [f32; 3],
}

/// Material submesh range linked to semantic shader tags.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubmeshSlot {
    pub material_index: usize,
    pub name: String,
    pub name_en: String,
    pub index_start: u32,
    pub index_count: u32,
    pub texture_path: Option<String>,
    pub sphere_texture_path: Option<String>,
    pub sphere_mode: SphereMode,
    pub double_sided: bool,
    pub alpha_cutout_hint: bool,
    pub tags: Vec<SemanticTag>,
}

/// Bevy-ready skinned mesh buffer descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkinnedMeshBlueprint {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub additional_uvs: Vec<Vec<[f32; 4]>>,
    pub indices: Vec<u32>,
    pub joint_indices: Vec<[u16; 4]>,
    pub joint_weights: Vec<[f32; 4]>,
    pub sdef_params: Vec<SdefVertexParams>,
    pub submeshes: Vec<SubmeshSlot>,
}

/// Single skeleton bone with column-major 4x4 inverse bindpose matrix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneBlueprint {
    pub index: usize,
    pub name: String,
    pub name_en: String,
    pub parent: Option<usize>,
    pub bind_translation: [f32; 3],
    pub inverse_bindpose: [[f32; 4]; 4],
    pub tags: Vec<SemanticTag>,
}

/// Complete skeleton descriptor matching `SkinnedMesh` joint slots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkeletonBlueprint {
    pub bones: Vec<BoneBlueprint>,
}

/// Pure-data collision shape matching `avian3d` primitives.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ColliderShapeBlueprint {
    Sphere { radius: f32 },
    Box { half_extents: [f32; 3] },
    Capsule { radius: f32, half_height: f32 },
}

/// Pure-data collider descriptor mapped from an MMD rigid body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AvianColliderBlueprint {
    pub rigid_body_index: usize,
    pub name: String,
    pub name_en: String,
    pub bone_index: Option<usize>,
    pub group: u8,
    pub non_collision_mask: u16,
    pub shape: ColliderShapeBlueprint,
    pub position: [f32; 3],
    pub rotation_euler: [f32; 3],
    pub mass: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub restitution: f32,
    pub friction: f32,
    pub mode: RigidBodyMode,
    pub tags: Vec<SemanticTag>,
}

/// Pure-data 6-DOF spring joint descriptor mapped from an MMD joint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AvianSpringJointBlueprint {
    pub joint_index: usize,
    pub name: String,
    pub name_en: String,
    pub kind: JointKind,
    pub rigid_body_a: Option<usize>,
    pub rigid_body_b: Option<usize>,
    pub anchor_position: [f32; 3],
    pub anchor_rotation_euler: [f32; 3],
    pub linear_lower: [f32; 3],
    pub linear_upper: [f32; 3],
    pub angular_lower: [f32; 3],
    pub angular_upper: [f32; 3],
    pub spring_linear_stiffness: [f32; 3],
    pub spring_angular_stiffness: [f32; 3],
}

/// Complete `avian3d` physics blueprint extracted from PMX rigid bodies & joints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AvianPhysicsBlueprint {
    pub colliders: Vec<AvianColliderBlueprint>,
    pub joints: Vec<AvianSpringJointBlueprint>,
}

/// Complete Bevy `SkinnedMesh` + `avian3d` rig blueprint derived from a PMX model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BevyRigBlueprint {
    pub model_name: String,
    pub model_name_en: String,
    pub source_version: f32,
    pub coordinate_space: CoordinateSpace,
    pub mesh: SkinnedMeshBlueprint,
    pub skeleton: SkeletonBlueprint,
    pub physics: AvianPhysicsBlueprint,
    pub extraction: RigPhysicsExtraction,
}

/// Converts a parsed [`PmxModel`] using default Bevy right-handed conversion.
pub fn build_rig_blueprint(model: &PmxModel) -> Result<BevyRigBlueprint, BlueprintError> {
    build_rig_blueprint_with_options(model, BlueprintOptions::default())
}

/// Converts a parsed [`PmxModel`] into a pure-data [`BevyRigBlueprint`].
pub fn build_rig_blueprint_with_options(
    model: &PmxModel,
    options: BlueprintOptions,
) -> Result<BevyRigBlueprint, BlueprintError> {
    if !model.indices.len().is_multiple_of(3) {
        return Err(BlueprintError::InvalidTriangleCount(model.indices.len()));
    }

    let extraction = extract_rig_physics(model);
    let space = options.coordinate_space;
    let bone_count = model.bones.len();

    let mut positions = Vec::with_capacity(model.vertices.len());
    let mut normals = Vec::with_capacity(model.vertices.len());
    let mut uvs = Vec::with_capacity(model.vertices.len());
    let mut joint_indices = Vec::with_capacity(model.vertices.len());
    let mut joint_weights = Vec::with_capacity(model.vertices.len());
    let mut sdef_params = Vec::new();
    let add_uv_slots = model.header.globals.additional_vec4_count as usize;
    let mut additional_uvs: Vec<Vec<[f32; 4]>> = (0..add_uv_slots)
        .map(|_| Vec::with_capacity(model.vertices.len()))
        .collect();

    for (v_idx, v) in model.vertices.iter().enumerate() {
        positions.push(convert_vec3(v.position, space));
        normals.push(convert_vec3(v.normal, space));
        uvs.push(sanitize_finite_vec2(v.uv));

        for (slot, dst) in additional_uvs.iter_mut().enumerate() {
            dst.push(sanitize_finite_vec4(
                v.additional_uvs.get(slot).copied().unwrap_or([0.0; 4]),
            ));
        }

        let (ji, jw, maybe_sdef) = normalize_weights(&v.weight_deform, bone_count);
        joint_indices.push(ji);
        joint_weights.push(jw);

        if let Some((c, r0, r1)) = maybe_sdef {
            sdef_params.push(SdefVertexParams {
                vertex_index: v_idx as u32,
                c: convert_vec3(c, space),
                r0: convert_vec3(r0, space),
                r1: convert_vec3(r1, space),
            });
        }
    }

    let mut indices = model.indices.clone();
    if space == CoordinateSpace::BevyRightHanded {
        for tri in indices.as_chunks_mut::<3>().0 {
            tri.swap(1, 2);
        }
    }

    let mut submeshes = Vec::with_capacity(model.materials.len());
    let mut cursor = 0usize;
    for (mat_idx, mat) in model.materials.iter().enumerate() {
        let count = mat.surface_count as usize;
        let end = cursor.saturating_add(count);
        if end > indices.len() {
            return Err(BlueprintError::MaterialSurfaceOutOfRange {
                material_index: mat_idx,
                start: cursor,
                end,
                index_count: indices.len(),
            });
        }
        let tags = extraction.materials[mat_idx].tags.clone();
        let alpha_cutout_hint = mat.diffuse[3] < 0.999
            || tags.iter().any(|t| {
                matches!(
                    t,
                    SemanticTag::LaceTrim
                        | SemanticTag::HosieryStockings
                        | SemanticTag::EyeHighlight
                )
            });

        submeshes.push(SubmeshSlot {
            material_index: mat_idx,
            name: mat.name.clone(),
            name_en: mat.name_en.clone(),
            index_start: cursor as u32,
            index_count: mat.surface_count,
            texture_path: mat
                .texture_index
                .and_then(|i| model.textures.get(i as usize).cloned()),
            sphere_texture_path: mat
                .sphere_texture_index
                .and_then(|i| model.textures.get(i as usize).cloned()),
            sphere_mode: mat.sphere_mode,
            double_sided: mat.draw_flags.no_cull(),
            alpha_cutout_hint,
            tags,
        });
        cursor = end;
    }

    let bones = model
        .bones
        .iter()
        .enumerate()
        .map(|(index, b)| {
            let bind_translation = convert_vec3(b.position, space);
            BoneBlueprint {
                index,
                name: b.name.clone(),
                name_en: b.name_en.clone(),
                parent: b.parent_index.map(|i| i as usize),
                bind_translation,
                // PMX bone bind frames are translation-only in model space, so
                // the inverse bindpose is the column-major inverse translation.
                inverse_bindpose: [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [
                        -bind_translation[0],
                        -bind_translation[1],
                        -bind_translation[2],
                        1.0,
                    ],
                ],
                tags: extraction.bones[index].tags.clone(),
            }
        })
        .collect();

    let colliders = model
        .rigid_bodies
        .iter()
        .enumerate()
        .map(|(index, rb)| {
            let shape = match rb.shape {
                RigidBodyShape::Sphere => ColliderShapeBlueprint::Sphere {
                    radius: sanitize_nonneg(rb.size[0]),
                },
                RigidBodyShape::Box => ColliderShapeBlueprint::Box {
                    half_extents: [
                        sanitize_nonneg(rb.size[0]),
                        sanitize_nonneg(rb.size[1]),
                        sanitize_nonneg(rb.size[2]),
                    ],
                },
                RigidBodyShape::Capsule => ColliderShapeBlueprint::Capsule {
                    radius: sanitize_nonneg(rb.size[0]),
                    half_height: sanitize_nonneg(rb.size[1] * 0.5),
                },
            };

            AvianColliderBlueprint {
                rigid_body_index: index,
                name: rb.name.clone(),
                name_en: rb.name_en.clone(),
                bone_index: rb.bone_index.map(|i| i as usize),
                group: rb.group,
                non_collision_mask: rb.non_collision_mask,
                shape,
                position: convert_vec3(rb.position, space),
                rotation_euler: convert_euler(rb.rotation, space),
                mass: sanitize_nonneg(rb.mass),
                linear_damping: sanitize_nonneg(rb.linear_damping),
                angular_damping: sanitize_nonneg(rb.angular_damping),
                restitution: sanitize_nonneg(rb.restitution),
                friction: sanitize_nonneg(rb.friction),
                mode: rb.mode,
                tags: extraction.rigid_bodies[index].tags.clone(),
            }
        })
        .collect();

    let joints = model
        .joints
        .iter()
        .enumerate()
        .map(|(index, j)| {
            let (linear_lower, linear_upper) =
                convert_limits(j.translation_lower, j.translation_upper, space);
            let (angular_lower, angular_upper) =
                convert_limits(j.rotation_lower, j.rotation_upper, space);
            AvianSpringJointBlueprint {
                joint_index: index,
                name: j.name.clone(),
                name_en: j.name_en.clone(),
                kind: j.kind,
                rigid_body_a: j.rigid_body_a.map(|i| i as usize),
                rigid_body_b: j.rigid_body_b.map(|i| i as usize),
                anchor_position: convert_vec3(j.position, space),
                anchor_rotation_euler: convert_euler(j.rotation, space),
                linear_lower,
                linear_upper,
                angular_lower,
                angular_upper,
                spring_linear_stiffness: sanitize_nonneg_vec3(j.spring_translation),
                spring_angular_stiffness: sanitize_nonneg_vec3(j.spring_rotation),
            }
        })
        .collect();

    Ok(BevyRigBlueprint {
        model_name: model.name.clone(),
        model_name_en: model.name_en.clone(),
        source_version: model.header.version,
        coordinate_space: space,
        mesh: SkinnedMeshBlueprint {
            positions,
            normals,
            uvs,
            additional_uvs,
            indices,
            joint_indices,
            joint_weights,
            sdef_params,
            submeshes,
        },
        skeleton: SkeletonBlueprint { bones },
        physics: AvianPhysicsBlueprint { colliders, joints },
        extraction,
    })
}

const fn sanitize_finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

const fn sanitize_finite_vec2(v: [f32; 2]) -> [f32; 2] {
    [sanitize_finite(v[0]), sanitize_finite(v[1])]
}

const fn sanitize_finite_vec3(v: [f32; 3]) -> [f32; 3] {
    [
        sanitize_finite(v[0]),
        sanitize_finite(v[1]),
        sanitize_finite(v[2]),
    ]
}

const fn sanitize_finite_vec4(v: [f32; 4]) -> [f32; 4] {
    [
        sanitize_finite(v[0]),
        sanitize_finite(v[1]),
        sanitize_finite(v[2]),
        sanitize_finite(v[3]),
    ]
}

const fn sanitize_nonneg_vec3(v: [f32; 3]) -> [f32; 3] {
    [
        sanitize_nonneg(v[0]),
        sanitize_nonneg(v[1]),
        sanitize_nonneg(v[2]),
    ]
}

const fn convert_vec3(v: [f32; 3], space: CoordinateSpace) -> [f32; 3] {
    let s = sanitize_finite_vec3(v);
    match space {
        CoordinateSpace::PmxLeftHanded => s,
        CoordinateSpace::BevyRightHanded => [s[0], s[1], -s[2]],
    }
}

const fn convert_euler(r: [f32; 3], space: CoordinateSpace) -> [f32; 3] {
    let s = sanitize_finite_vec3(r);
    match space {
        CoordinateSpace::PmxLeftHanded => s,
        CoordinateSpace::BevyRightHanded => [-s[0], -s[1], s[2]],
    }
}

fn convert_limits(
    lower: [f32; 3],
    upper: [f32; 3],
    space: CoordinateSpace,
) -> ([f32; 3], [f32; 3]) {
    let lo = sanitize_finite_vec3(lower);
    let hi = sanitize_finite_vec3(upper);
    match space {
        CoordinateSpace::PmxLeftHanded => (lo, hi),
        CoordinateSpace::BevyRightHanded => ([lo[0], lo[1], -hi[2]], [hi[0], hi[1], -lo[2]]),
    }
}

fn clamp_bone_index(bone: Option<u32>, bone_count: usize) -> u16 {
    let Some(idx) = bone else {
        return 0;
    };
    if bone_count == 0 {
        return 0;
    }
    let clamped = (idx as usize).min(bone_count - 1);
    u16::try_from(clamped).unwrap_or(0)
}

const fn sanitize_nonneg(x: f32) -> f32 {
    if x.is_finite() && x > 0.0 { x } else { 0.0 }
}

fn sanitize_weight(w: f32) -> f32 {
    sanitize_nonneg(w)
}

type SdefTriple = ([f32; 3], [f32; 3], [f32; 3]);

fn normalize_weights(
    deform: &WeightDeform,
    bone_count: usize,
) -> ([u16; 4], [f32; 4], Option<SdefTriple>) {
    let (raw_indices, raw_weights, sdef) = match *deform {
        WeightDeform::Bdef1 { bone0 } => (
            [clamp_bone_index(bone0, bone_count), 0, 0, 0],
            [1.0, 0.0, 0.0, 0.0],
            None,
        ),
        WeightDeform::Bdef2 {
            bone0,
            bone1,
            weight0,
        } => {
            let w0 = sanitize_weight(weight0).clamp(0.0, 1.0);
            (
                [
                    clamp_bone_index(bone0, bone_count),
                    clamp_bone_index(bone1, bone_count),
                    0,
                    0,
                ],
                [w0, 1.0 - w0, 0.0, 0.0],
                None,
            )
        }
        WeightDeform::Sdef {
            bone0,
            bone1,
            weight0,
            c,
            r0,
            r1,
        } => {
            let w0 = sanitize_weight(weight0).clamp(0.0, 1.0);
            (
                [
                    clamp_bone_index(bone0, bone_count),
                    clamp_bone_index(bone1, bone_count),
                    0,
                    0,
                ],
                [w0, 1.0 - w0, 0.0, 0.0],
                Some((c, r0, r1)),
            )
        }
        WeightDeform::Bdef4 { bones, weights } | WeightDeform::Qdef { bones, weights } => (
            [
                clamp_bone_index(bones[0], bone_count),
                clamp_bone_index(bones[1], bone_count),
                clamp_bone_index(bones[2], bone_count),
                clamp_bone_index(bones[3], bone_count),
            ],
            [
                sanitize_weight(weights[0]),
                sanitize_weight(weights[1]),
                sanitize_weight(weights[2]),
                sanitize_weight(weights[3]),
            ],
            None,
        ),
    };

    let sum: f64 = raw_weights.iter().map(|&w| f64::from(w)).sum();
    if !sum.is_finite() || sum <= f64::from(f32::EPSILON) {
        ([raw_indices[0], 0, 0, 0], [1.0, 0.0, 0.0, 0.0], sdef)
    } else {
        (
            raw_indices,
            [
                (f64::from(raw_weights[0]) / sum) as f32,
                (f64::from(raw_weights[1]) / sum) as f32,
                (f64::from(raw_weights[2]) / sum) as f32,
                (f64::from(raw_weights[3]) / sum) as f32,
            ],
            sdef,
        )
    }
}

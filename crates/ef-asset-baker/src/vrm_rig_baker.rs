//! Full 19-bone humanoid VRM glTF 2.0 `.glb` summon rig baker with 8 cloth-collider
//! capsules and validated `HosierySidecarSpec` attachment.

use std::collections::BTreeMap;

use ef_asset_pipeline::{
    CompressionFormat, GltfVrmAssetSpec, HosierySidecarSpec, LodBudget, MaterialManifest,
    MeshPrimitiveSpec, PbrChannelKind, PbrChannelSpec, VertexSkinSample,
    validate_material_manifest, validate_mesh_rig,
};
use ef_card_assets::{
    CardAssetInput, GLB_CHUNK_BIN, GLB_CHUNK_JSON, GLB_MAGIC, GLB_VERSION, build_hosiery_sidecar,
    fnv1a_64, sanitize_card_id,
};
use ef_cloth_hair_sim::{HosieryPreset, evaluate_hosiery_transmittance};
use ef_hsr_sets::CardRarity;
use ef_rig_anim::{
    BodyColliderCapsule, HumanoidBone, HumanoidSkeleton, TransformPose,
    extract_cloth_collider_capsules,
};
use ef_vfx_summon::path_palette;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::AssetBakerError;

const FLOAT_COMPONENT: u32 = 5126;
const USHORT_COMPONENT: u32 = 5123;
const ARRAY_BUFFER: u32 = 34_962;
const ELEMENT_ARRAY_BUFFER: u32 = 34_963;

/// Baked 19-bone VRM summon rig artifact bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BakedVrmRigBundle {
    /// Spec-compliant glTF 2.0 binary `.glb` carrying all 19 humanoid bones.
    pub glb_bytes: Vec<u8>,
    /// Asset rig specification validated via `ef_asset_pipeline::validate_mesh_rig`.
    pub mesh_spec: GltfVrmAssetSpec,
    /// Eight bone-bound body collider capsules for `ef-cloth-hair-sim`.
    pub collider_capsules: Vec<BodyColliderCapsule>,
    /// Optional validated hosiery optical sidecar when `input.hosiery_preset_key` is `Some`.
    pub hosiery_sidecar: Option<HosierySidecarSpec>,
    /// `true` when `validate_mesh_rig` reported zero issues.
    pub validation_passed: bool,
}

/// Maximum permitted humanoid VRM height scale factor in meters.
pub const MAX_VRM_SCALE: f32 = 100.0;

/// Bakes a spec-compliant 19-bone VRM glTF 2.0 `.glb` summon rig using
/// `ef_rig_anim::HumanoidSkeleton::standard_vrm_skeleton(scale)`, normalized 4-bone skin
/// weights summing to `1.0`, finite invertible inverse bind matrices, 8 cloth-collider
/// capsules, and an optional validated [`HosierySidecarSpec`].
pub fn bake_19bone_vrm_summon_glb(
    input: &CardAssetInput,
    scale: f32,
) -> Result<BakedVrmRigBundle, AssetBakerError> {
    if !scale.is_finite() || scale <= 0.0 || scale > MAX_VRM_SCALE {
        return Err(AssetBakerError::InvalidConfig {
            reason: format!("vrm scale must be finite in (0.0, {MAX_VRM_SCALE}], got {scale}"),
        });
    }

    let safe_id = sanitize_card_id(input.spec.id.as_str());
    let material_ref = format!("{safe_id}_vrm19_mat");
    let skeleton = HumanoidSkeleton::standard_vrm_skeleton(scale);
    let world_poses = skeleton.compute_world_poses(&BTreeMap::new())?;
    let collider_capsules = extract_cloth_collider_capsules(&skeleton, &world_poses);

    let asset_bones = skeleton.to_asset_bone_defs();
    let index_by_slot: BTreeMap<HumanoidBone, usize> = skeleton
        .bones
        .iter()
        .enumerate()
        .map(|(idx, bone)| (bone.slot, idx))
        .collect();

    // Column-major inverse bind matrices canceling each bone's rest world translation.
    let mut inverse_bind_matrices = Vec::with_capacity(skeleton.bones.len());
    for bone in &skeleton.bones {
        let wp = world_poses.get(&bone.slot).copied().unwrap_or_default();
        let t = wp.translation;
        inverse_bind_matrices.push([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [-t.x, -t.y, -t.z, 1.0],
        ]);
    }

    // Build an articulated box primitive segment for every one of the 19 bones.
    let bone_count = skeleton.bones.len();
    let mut positions = Vec::with_capacity(bone_count * 24);
    let mut normals = Vec::with_capacity(bone_count * 24);
    let mut uvs = Vec::with_capacity(bone_count * 24);
    let mut joints = Vec::with_capacity(bone_count * 24);
    let mut weights = Vec::with_capacity(bone_count * 24);
    let mut indices = Vec::with_capacity(bone_count * 36);
    let mut skin_samples = Vec::with_capacity(bone_count * 24);

    for (bone_idx, bone) in skeleton.bones.iter().enumerate() {
        let wp = world_poses.get(&bone.slot).copied().unwrap_or_default();
        let half = bone_segment_half_extents(bone.slot, scale);
        let center = bone_segment_center(bone.slot, wp, scale);
        let base_vertex =
            u16::try_from(positions.len()).map_err(|_overflow| AssetBakerError::InvalidConfig {
                reason: "19-bone rig vertex index exceeded u16 range".to_owned(),
            })?;

        append_box(
            center,
            half,
            &mut positions,
            &mut normals,
            &mut uvs,
            &mut indices,
            base_vertex,
        );

        let joint_idx = bone_idx as u16;
        let (j_arr, w_arr) = match bone.parent.and_then(|p| index_by_slot.get(&p).copied()) {
            Some(parent_idx) => (
                [joint_idx, parent_idx as u16, 0, 0],
                [0.85_f32, 0.15_f32, 0.0, 0.0],
            ),
            None => ([joint_idx, 0, 0, 0], [1.0_f32, 0.0, 0.0, 0.0]),
        };

        for _ in 0..24 {
            joints.push(j_arr);
            weights.push(w_arr);
            skin_samples.push(VertexSkinSample {
                joints: j_arr,
                weights: w_arr,
            });
        }
    }

    let mut bin = Vec::with_capacity(32_768);
    let mut views = Vec::new();
    let mut accessors = Vec::new();

    let (pos_min, pos_max) = vec3_bounds(&positions);
    if !pos_min.iter().chain(pos_max.iter()).all(|v| v.is_finite()) {
        return Err(AssetBakerError::InvalidConfig {
            reason: "19-bone rig vertex bounds are non-finite".to_owned(),
        });
    }
    let pos_acc = push_vec3_accessor(
        &mut bin,
        &mut views,
        &mut accessors,
        &positions,
        Some((pos_min, pos_max)),
    );
    let nrm_acc = push_vec3_accessor(&mut bin, &mut views, &mut accessors, &normals, None);
    let uv_acc = push_vec2_accessor(&mut bin, &mut views, &mut accessors, &uvs);
    let jnt_acc = push_vec4_u16_accessor(&mut bin, &mut views, &mut accessors, &joints);
    let wgt_acc = push_vec4_f32_accessor(&mut bin, &mut views, &mut accessors, &weights);
    let idx_acc = push_u16_index_accessor(&mut bin, &mut views, &mut accessors, &indices);
    let ibm_acc = push_mat4_accessor(&mut bin, &mut views, &mut accessors, &inverse_bind_matrices);

    // Build glTF node list: node 0 is the skinned mesh, nodes 1..=19 are the humanoid bones.
    let mut children_map: Vec<Vec<usize>> = vec![Vec::new(); bone_count];
    for (idx, bone) in skeleton.bones.iter().enumerate() {
        if let Some(parent_idx) = bone.parent.and_then(|p| index_by_slot.get(&p).copied()) {
            children_map[parent_idx].push(idx + 1);
        }
    }

    let mut nodes = Vec::with_capacity(bone_count + 1);
    nodes.push(json!({
        "name": format!("{safe_id}_summon_mesh"),
        "mesh": 0,
        "skin": 0
    }));
    for (idx, bone) in skeleton.bones.iter().enumerate() {
        let local = bone.rest_local_pose.translation.to_array();
        let mut node = json!({
            "name": bone.slot.as_str(),
            "translation": local
        });
        if !children_map[idx].is_empty() {
            node["children"] = json!(children_map[idx]);
        }
        nodes.push(node);
    }

    let joint_node_indices: Vec<usize> = (1..=bone_count).collect();
    let [r, g, b] = srgb_to_linear_rgb(input.palette_rgb);
    let (metallic, roughness) = rarity_pbr(input.spec.rarity);
    let emissive = path_palette(input.spec.path);

    let gltf = json!({
        "asset": {
            "version": "2.0",
            "generator": "ef-asset-baker"
        },
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": nodes,
        "skins": [{
            "name": format!("{safe_id}_vrm19_skin"),
            "inverseBindMatrices": ibm_acc,
            "skeleton": 1,
            "joints": joint_node_indices
        }],
        "materials": [{
            "name": material_ref,
            "pbrMetallicRoughness": {
                "baseColorFactor": [r, g, b, 0.96],
                "metallicFactor": metallic,
                "roughnessFactor": roughness
            },
            "emissiveFactor": [
                (emissive.r * 0.25).clamp(0.0, 1.0),
                (emissive.g * 0.25).clamp(0.0, 1.0),
                (emissive.b * 0.25).clamp(0.0, 1.0)
            ],
            "alphaMode": "BLEND"
        }],
        "meshes": [{
            "name": format!("{safe_id}_vrm19_proxy"),
            "primitives": [{
                "attributes": {
                    "POSITION": pos_acc,
                    "NORMAL": nrm_acc,
                    "TEXCOORD_0": uv_acc,
                    "JOINTS_0": jnt_acc,
                    "WEIGHTS_0": wgt_acc
                },
                "indices": idx_acc,
                "material": 0
            }]
        }],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{ "byteLength": bin.len() }]
    });

    let vertex_count = positions.len() as u32;
    let triangle_count = (indices.len() / 3) as u32;
    let mesh_spec = GltfVrmAssetSpec {
        asset_id: format!("{safe_id}_vrm19_summon"),
        meshes: vec![MeshPrimitiveSpec {
            name: "humanoid_19bone_proxy".to_owned(),
            vertex_count,
            triangle_count,
            material_ref: material_ref.clone(),
            morph_target_count: 0,
        }],
        vertex_count,
        triangle_count,
        bones: asset_bones,
        skin_samples,
        inverse_bind_matrices,
        material_refs: vec![material_ref],
        morph_targets: Vec::new(),
    };

    let report = validate_mesh_rig(&mesh_spec, &LodBudget::default());
    if !report.passed {
        let summary = report
            .issues
            .iter()
            .map(|issue| issue.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(AssetBakerError::MeshRigValidation {
            card_id: safe_id,
            issues: report.issues.len(),
            summary,
        });
    }

    let hosiery_sidecar = build_validated_hosiery_sidecar(input, &safe_id)?;
    let glb_bytes = pack_glb(&gltf, &bin)?;

    Ok(BakedVrmRigBundle {
        glb_bytes,
        mesh_spec,
        collider_capsules,
        hosiery_sidecar,
        validation_passed: report.passed,
    })
}

fn build_validated_hosiery_sidecar(
    input: &CardAssetInput,
    safe_id: &str,
) -> Result<Option<HosierySidecarSpec>, AssetBakerError> {
    let Some(raw_key) = input.hosiery_preset_key.as_deref() else {
        return Ok(None);
    };

    let sidecar = build_hosiery_sidecar(input).unwrap_or_else(|| {
        let preset = map_descriptive_hosiery_preset(raw_key);
        let optical_params = preset.optical_params();
        let sample = evaluate_hosiery_transmittance(1.0, 1.0, &optical_params);
        let max_absorption_sigma = (optical_params.extinction_sigma + 10.0).max(50.0);
        let min_transmittance = (sample.transmittance - 0.05).clamp(0.0, 1.0);
        let max_transmittance = (sample.transmittance + 0.05).clamp(min_transmittance, 1.0);
        let checksum_seed = format!("{safe_id}:{raw_key}");
        let guide_buffer_checksum = fnv1a_64(checksum_seed.as_bytes()).max(1);

        HosierySidecarSpec {
            preset: Some(preset),
            optical_params,
            min_transmittance,
            max_transmittance,
            max_absorption_sigma,
            guide_buffer_checksum,
            guide_buffer_len: 64,
        }
    });

    let material = MaterialManifest {
        material_id: format!("{safe_id}_hosiery_mat"),
        pbr_channels: vec![PbrChannelSpec {
            channel: PbrChannelKind::BaseColor,
            asset_key: format!("key_art/{safe_id}_albedo.png"),
            compression: CompressionFormat::Ktx2Uastc,
            srgb: true,
            min_dim: 16,
            max_dim: 4096,
        }],
        hosiery: Some(sidecar.clone()),
        compression_profile: CompressionFormat::Ktx2Uastc,
    };

    let mat_report = validate_material_manifest(&material);
    if !mat_report.passed {
        let summary = mat_report
            .issues
            .iter()
            .map(|issue| issue.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(AssetBakerError::MaterialValidation {
            card_id: safe_id.to_owned(),
            issues: mat_report.issues.len(),
            summary,
        });
    }

    Ok(Some(sidecar))
}

fn map_descriptive_hosiery_preset(key: &str) -> HosieryPreset {
    let lower = key.trim().to_ascii_lowercase();
    if lower.contains("fishnet_wide") || (lower.contains("fishnet") && lower.contains("wide")) {
        HosieryPreset::FishnetWide
    } else if lower.contains("fishnet") || lower.contains("spider") || lower.contains("net") {
        HosieryPreset::FishnetFine
    } else if lower.contains("lace") || lower.contains("garter") || lower.contains("trim") {
        HosieryPreset::LaceGarterTrim
    } else if lower.contains("ultra") {
        HosieryPreset::Denier5UltraSheer
    } else if lower.contains("sheer") || lower.contains("silk") || lower.contains("veil") {
        HosieryPreset::Denier15SheerSilk
    } else if lower.contains("matte") || lower.contains("tights") {
        HosieryPreset::Denier80MatteTights
    } else {
        HosieryPreset::Denier40SemiOpaque
    }
}

fn bone_segment_center(bone: HumanoidBone, world_pose: TransformPose, scale: f32) -> [f32; 3] {
    let t = world_pose.translation;
    match bone {
        HumanoidBone::Head => [t.x, t.y + 0.055 * scale, t.z],
        HumanoidBone::LeftFoot | HumanoidBone::RightFoot => [t.x, t.y, t.z + 0.03 * scale],
        _ => [t.x, t.y, t.z],
    }
}

fn bone_segment_half_extents(bone: HumanoidBone, scale: f32) -> [f32; 3] {
    let [hx, hy, hz] = match bone {
        HumanoidBone::Hips => [0.095, 0.045, 0.060],
        HumanoidBone::Spine => [0.088, 0.052, 0.058],
        HumanoidBone::Chest => [0.105, 0.068, 0.065],
        HumanoidBone::Neck => [0.036, 0.032, 0.036],
        HumanoidBone::Head => [0.072, 0.078, 0.076],
        HumanoidBone::LeftShoulder | HumanoidBone::RightShoulder => [0.045, 0.028, 0.032],
        HumanoidBone::LeftUpperArm | HumanoidBone::RightUpperArm => [0.065, 0.028, 0.028],
        HumanoidBone::LeftLowerArm | HumanoidBone::RightLowerArm => [0.060, 0.024, 0.024],
        HumanoidBone::LeftHand | HumanoidBone::RightHand => [0.032, 0.018, 0.028],
        HumanoidBone::LeftUpperLeg | HumanoidBone::RightUpperLeg => [0.042, 0.110, 0.042],
        HumanoidBone::LeftLowerLeg | HumanoidBone::RightLowerLeg => [0.032, 0.105, 0.032],
        HumanoidBone::LeftFoot | HumanoidBone::RightFoot => [0.032, 0.022, 0.058],
    };
    [hx * scale, hy * scale, hz * scale]
}

fn pack_glb(gltf_json: &Value, bin: &[u8]) -> Result<Vec<u8>, AssetBakerError> {
    let mut json_bytes =
        serde_json::to_vec(gltf_json).map_err(|source| AssetBakerError::Serialization {
            context: "19-bone VRM glTF JSON chunk".to_owned(),
            source,
        })?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let mut bin_bytes = bin.to_vec();
    while !bin_bytes.len().is_multiple_of(4) {
        bin_bytes.push(0);
    }

    let total_len = 12_usize
        .checked_add(8)
        .and_then(|n| n.checked_add(json_bytes.len()))
        .and_then(|n| n.checked_add(8))
        .and_then(|n| n.checked_add(bin_bytes.len()))
        .ok_or_else(|| AssetBakerError::InvalidConfig {
            reason: "GLB total byte length overflow".to_owned(),
        })?;
    let total_len_u32 =
        u32::try_from(total_len).map_err(|_overflow| AssetBakerError::InvalidConfig {
            reason: "GLB total byte length exceeded u32::MAX".to_owned(),
        })?;
    let json_len_u32 =
        u32::try_from(json_bytes.len()).map_err(|_overflow| AssetBakerError::InvalidConfig {
            reason: "GLB JSON chunk exceeded u32::MAX".to_owned(),
        })?;
    let bin_len_u32 =
        u32::try_from(bin_bytes.len()).map_err(|_overflow| AssetBakerError::InvalidConfig {
            reason: "GLB BIN chunk exceeded u32::MAX".to_owned(),
        })?;
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    out.extend_from_slice(&GLB_VERSION.to_le_bytes());
    out.extend_from_slice(&total_len_u32.to_le_bytes());

    out.extend_from_slice(&json_len_u32.to_le_bytes());
    out.extend_from_slice(&GLB_CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&json_bytes);

    out.extend_from_slice(&bin_len_u32.to_le_bytes());
    out.extend_from_slice(&GLB_CHUNK_BIN.to_le_bytes());
    out.extend_from_slice(&bin_bytes);
    Ok(out)
}

fn append_box(
    center: [f32; 3],
    half: [f32; 3],
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u16>,
    base: u16,
) {
    let [cx, cy, cz] = center;
    let [hx, hy, hz] = half;
    let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
        (
            [
                [cx - hx, cy - hy, cz + hz],
                [cx + hx, cy - hy, cz + hz],
                [cx + hx, cy + hy, cz + hz],
                [cx - hx, cy + hy, cz + hz],
            ],
            [0.0, 0.0, 1.0],
        ),
        (
            [
                [cx + hx, cy - hy, cz - hz],
                [cx - hx, cy - hy, cz - hz],
                [cx - hx, cy + hy, cz - hz],
                [cx + hx, cy + hy, cz - hz],
            ],
            [0.0, 0.0, -1.0],
        ),
        (
            [
                [cx + hx, cy - hy, cz + hz],
                [cx + hx, cy - hy, cz - hz],
                [cx + hx, cy + hy, cz - hz],
                [cx + hx, cy + hy, cz + hz],
            ],
            [1.0, 0.0, 0.0],
        ),
        (
            [
                [cx - hx, cy - hy, cz - hz],
                [cx - hx, cy - hy, cz + hz],
                [cx - hx, cy + hy, cz + hz],
                [cx - hx, cy + hy, cz - hz],
            ],
            [-1.0, 0.0, 0.0],
        ),
        (
            [
                [cx - hx, cy + hy, cz + hz],
                [cx + hx, cy + hy, cz + hz],
                [cx + hx, cy + hy, cz - hz],
                [cx - hx, cy + hy, cz - hz],
            ],
            [0.0, 1.0, 0.0],
        ),
        (
            [
                [cx - hx, cy - hy, cz - hz],
                [cx + hx, cy - hy, cz - hz],
                [cx + hx, cy - hy, cz + hz],
                [cx - hx, cy - hy, cz + hz],
            ],
            [0.0, -1.0, 0.0],
        ),
    ];

    let face_uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for (face_idx, (verts, normal)) in faces.into_iter().enumerate() {
        let v0 = base + (face_idx as u16) * 4;
        for (i, pos) in verts.into_iter().enumerate() {
            positions.push(pos);
            normals.push(normal);
            uvs.push(face_uvs[i]);
        }
        indices.extend_from_slice(&[v0, v0 + 1, v0 + 2, v0, v0 + 2, v0 + 3]);
    }
}

fn align_bin_4(bin: &mut Vec<u8>) {
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
}

fn push_vec3_accessor(
    bin: &mut Vec<u8>,
    views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
    data: &[[f32; 3]],
    bounds: Option<([f32; 3], [f32; 3])>,
) -> usize {
    align_bin_4(bin);
    let offset = bin.len();
    for v in data {
        for c in v {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let byte_len = bin.len() - offset;
    let view_idx = views.len();
    views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len,
        "target": ARRAY_BUFFER
    }));
    let acc_idx = accessors.len();
    let mut acc = json!({
        "bufferView": view_idx,
        "componentType": FLOAT_COMPONENT,
        "count": data.len(),
        "type": "VEC3"
    });
    if let Some((min, max)) = bounds {
        acc["min"] = json!(min);
        acc["max"] = json!(max);
    }
    accessors.push(acc);
    acc_idx
}

fn push_vec2_accessor(
    bin: &mut Vec<u8>,
    views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
    data: &[[f32; 2]],
) -> usize {
    align_bin_4(bin);
    let offset = bin.len();
    for v in data {
        for c in v {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let byte_len = bin.len() - offset;
    let view_idx = views.len();
    views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len,
        "target": ARRAY_BUFFER
    }));
    let acc_idx = accessors.len();
    accessors.push(json!({
        "bufferView": view_idx,
        "componentType": FLOAT_COMPONENT,
        "count": data.len(),
        "type": "VEC2"
    }));
    acc_idx
}

fn push_vec4_u16_accessor(
    bin: &mut Vec<u8>,
    views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
    data: &[[u16; 4]],
) -> usize {
    align_bin_4(bin);
    let offset = bin.len();
    for v in data {
        for c in v {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let byte_len = bin.len() - offset;
    let view_idx = views.len();
    views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len,
        "target": ARRAY_BUFFER
    }));
    let acc_idx = accessors.len();
    accessors.push(json!({
        "bufferView": view_idx,
        "componentType": USHORT_COMPONENT,
        "count": data.len(),
        "type": "VEC4"
    }));
    acc_idx
}

fn push_vec4_f32_accessor(
    bin: &mut Vec<u8>,
    views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
    data: &[[f32; 4]],
) -> usize {
    align_bin_4(bin);
    let offset = bin.len();
    for v in data {
        for c in v {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let byte_len = bin.len() - offset;
    let view_idx = views.len();
    views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len,
        "target": ARRAY_BUFFER
    }));
    let acc_idx = accessors.len();
    accessors.push(json!({
        "bufferView": view_idx,
        "componentType": FLOAT_COMPONENT,
        "count": data.len(),
        "type": "VEC4"
    }));
    acc_idx
}

fn push_u16_index_accessor(
    bin: &mut Vec<u8>,
    views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
    data: &[u16],
) -> usize {
    align_bin_4(bin);
    let offset = bin.len();
    for idx in data {
        bin.extend_from_slice(&idx.to_le_bytes());
    }
    let byte_len = bin.len() - offset;
    let view_idx = views.len();
    views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len,
        "target": ELEMENT_ARRAY_BUFFER
    }));
    let acc_idx = accessors.len();
    accessors.push(json!({
        "bufferView": view_idx,
        "componentType": USHORT_COMPONENT,
        "count": data.len(),
        "type": "SCALAR"
    }));
    acc_idx
}

fn push_mat4_accessor(
    bin: &mut Vec<u8>,
    views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
    matrices: &[[[f32; 4]; 4]],
) -> usize {
    align_bin_4(bin);
    let offset = bin.len();
    for mat in matrices {
        for col in mat {
            for entry in col {
                bin.extend_from_slice(&entry.to_le_bytes());
            }
        }
    }
    let byte_len = bin.len() - offset;
    let view_idx = views.len();
    views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": byte_len
    }));
    let acc_idx = accessors.len();
    accessors.push(json!({
        "bufferView": view_idx,
        "componentType": FLOAT_COMPONENT,
        "count": matrices.len(),
        "type": "MAT4"
    }));
    acc_idx
}

fn vec3_bounds(data: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for v in data {
        for axis in 0..3 {
            min[axis] = min[axis].min(v[axis]);
            max[axis] = max[axis].max(v[axis]);
        }
    }
    (min, max)
}

fn srgb_to_linear_rgb([r, g, b]: [u8; 3]) -> [f32; 3] {
    let conv = |c: u8| -> f32 {
        let s = f32::from(c) / 255.0;
        if s <= 0.040_45 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    [conv(r), conv(g), conv(b)]
}

const fn rarity_pbr(rarity: CardRarity) -> (f32, f32) {
    match rarity {
        CardRarity::Common => (0.05, 0.78),
        CardRarity::Uncommon => (0.18, 0.56),
        CardRarity::Rare => (0.48, 0.34),
        CardRarity::Mythic => (0.78, 0.22),
    }
}

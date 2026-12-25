//! Pure-Rust glTF 2.0 Binary (`.glb`) card slab and skinned humanoid summon rig emitter,
//! plus `HosierySidecarSpec`, `MaterialManifest`, and `VfxBindingMeta` builders.

use ef_asset_pipeline::{
    BoneDef, CompressionFormat, GltfVrmAssetSpec, HosierySidecarSpec, HumanoidSlot,
    MaterialManifest, MeshPrimitiveSpec, PbrChannelKind, PbrChannelSpec, VertexSkinSample,
};
use ef_cloth_hair_sim::evaluate_hosiery_transmittance;
use ef_hsr_sets::CardRarity;
use ef_vfx_summon::{ShaderAssetCatalog, element_palette, path_palette};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::types::{
    CardAssetInput, SummonProxyKind, fnv1a_64, resolve_hosiery_preset, sanitize_card_id,
};

/// glTF binary container magic (`"glTF"` in little-endian).
pub const GLB_MAGIC: u32 = 0x4654_6C67;
/// glTF specification version written by this crate.
pub const GLB_VERSION: u32 = 2;
/// glTF binary JSON chunk identifier (`"JSON"` in little-endian).
pub const GLB_CHUNK_JSON: u32 = 0x4E4F_534A;
/// glTF binary BIN chunk identifier (`"BIN\0"` in little-endian).
pub const GLB_CHUNK_BIN: u32 = 0x004E_4942;

const FLOAT_COMPONENT: u32 = 5126;
const USHORT_COMPONENT: u32 = 5123;
const ARRAY_BUFFER: u32 = 34_962;
const ELEMENT_ARRAY_BUFFER: u32 = 34_963;

/// Metadata binding a card to `ef-vfx-summon` shaders and HDR linear palettes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VfxBindingMeta {
    /// Sanitized card identifier.
    pub card_id: String,
    /// Logical VFX preset key.
    pub vfx_preset_key: String,
    /// Summon proxy category driving hologram/dissolve staging.
    pub summon_kind: SummonProxyKind,
    /// Primary Path HDR linear RGBA color.
    pub path_color_linear: [f32; 4],
    /// Optional combat Element HDR linear RGBA color.
    pub element_color_linear: Option<[f32; 4]>,
    /// Embedded shader names referenced from `ef_vfx_summon`.
    pub shader_entry_keys: Vec<String>,
}

/// Emits a valid glTF 2.0 `.glb` beveled rectangular card slab mesh with
/// `POSITION`, `NORMAL`, `TEXCOORD_0`, indices, and PBR metallic-roughness material.
#[must_use]
pub fn generate_card_slab_glb(input: &CardAssetInput) -> Vec<u8> {
    let mut bin = Vec::with_capacity(2048);
    let mut views = Vec::new();
    let mut accessors = Vec::new();

    let slab = build_beveled_slab_geometry();
    let (pos_min, pos_max) = vec3_bounds(&slab.positions);

    let pos_acc = push_vec3_accessor(
        &mut bin,
        &mut views,
        &mut accessors,
        &slab.positions,
        Some((pos_min, pos_max)),
    );
    let nrm_acc = push_vec3_accessor(&mut bin, &mut views, &mut accessors, &slab.normals, None);
    let uv_acc = push_vec2_accessor(&mut bin, &mut views, &mut accessors, &slab.uvs);
    let idx_acc = push_u16_index_accessor(&mut bin, &mut views, &mut accessors, &slab.indices);

    let [r, g, b] = srgb_to_linear_rgb(input.palette_rgb);
    let (metallic, roughness) = rarity_pbr(input.spec.rarity);
    let mat_name = format!("{}_slab_mat", sanitize_card_id(input.spec.id.as_str()));

    let gltf = json!({
        "asset": {
            "version": "2.0",
            "generator": "ef-card-assets"
        },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{
            "name": format!("{}_slab", sanitize_card_id(input.spec.id.as_str())),
            "mesh": 0
        }],
        "materials": [{
            "name": mat_name,
            "pbrMetallicRoughness": {
                "baseColorFactor": [r, g, b, 1.0],
                "metallicFactor": metallic,
                "roughnessFactor": roughness
            }
        }],
        "meshes": [{
            "name": "card_slab_mesh",
            "primitives": [{
                "attributes": {
                    "POSITION": pos_acc,
                    "NORMAL": nrm_acc,
                    "TEXCOORD_0": uv_acc
                },
                "indices": idx_acc,
                "material": 0
            }]
        }],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{ "byteLength": bin.len() }]
    });

    pack_glb(&gltf, &bin)
}

/// Emits a valid glTF 2.0 `.glb` skinned humanoid summon proxy rigged to all 5 core
/// VRM humanoid bones (`Hips`, `Spine`, `Head`, `LeftUpperLeg`, `RightUpperLeg`) along
/// with a matching [`GltfVrmAssetSpec`] validated by `ef_asset_pipeline::validate_mesh_rig`.
#[must_use]
pub fn generate_summon_rig_glb(input: &CardAssetInput) -> (Vec<u8>, GltfVrmAssetSpec) {
    let safe_id = sanitize_card_id(input.spec.id.as_str());
    let material_ref = format!("{safe_id}_hologram_mat");

    let bones = vec![
        BoneDef {
            name: "Hips".to_owned(),
            parent_index: None,
            humanoid_slot: Some(HumanoidSlot::Hips),
        },
        BoneDef {
            name: "Spine".to_owned(),
            parent_index: Some(0),
            humanoid_slot: Some(HumanoidSlot::Spine),
        },
        BoneDef {
            name: "Head".to_owned(),
            parent_index: Some(1),
            humanoid_slot: Some(HumanoidSlot::Head),
        },
        BoneDef {
            name: "LeftUpperLeg".to_owned(),
            parent_index: Some(0),
            humanoid_slot: Some(HumanoidSlot::LeftUpperLeg),
        },
        BoneDef {
            name: "RightUpperLeg".to_owned(),
            parent_index: Some(0),
            humanoid_slot: Some(HumanoidSlot::RightUpperLeg),
        },
    ];

    // World-space bind positions of each bone (column-major inverse bind matrices cancel translation).
    let bone_world_pos: [[f32; 3]; 5] = [
        [0.0, 0.90, 0.0],   // Hips
        [0.0, 1.18, 0.0],   // Spine
        [0.0, 1.56, 0.0],   // Head
        [-0.12, 0.85, 0.0], // LeftUpperLeg
        [0.12, 0.85, 0.0],  // RightUpperLeg
    ];
    let bone_local_pos: [[f32; 3]; 5] = [
        bone_world_pos[0],
        [0.0, 0.28, 0.0],
        [0.0, 0.38, 0.0],
        [-0.12, -0.05, 0.0],
        [0.12, -0.05, 0.0],
    ];
    let inverse_bind_matrices: Vec<[[f32; 4]; 4]> = bone_world_pos
        .iter()
        .map(|&[x, y, z]| {
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [-x, -y, -z, 1.0],
            ]
        })
        .collect();

    // Five articulated limb/torso boxes bound to their respective bone with smooth hip/spine blends.
    let segments: [BoneSegment; 5] = [
        BoneSegment {
            center: [0.0, 0.92, 0.0],
            half: [0.16, 0.09, 0.10],
            joints: [0, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        },
        BoneSegment {
            center: [0.0, 1.24, 0.0],
            half: [0.19, 0.22, 0.11],
            joints: [1, 0, 0, 0],
            weights: [0.85, 0.15, 0.0, 0.0],
        },
        BoneSegment {
            center: [0.0, 1.66, 0.0],
            half: [0.12, 0.12, 0.12],
            joints: [2, 1, 0, 0],
            weights: [0.90, 0.10, 0.0, 0.0],
        },
        BoneSegment {
            center: [-0.12, 0.43, 0.0],
            half: [0.08, 0.42, 0.08],
            joints: [3, 0, 0, 0],
            weights: [0.88, 0.12, 0.0, 0.0],
        },
        BoneSegment {
            center: [0.12, 0.43, 0.0],
            half: [0.08, 0.42, 0.08],
            joints: [4, 0, 0, 0],
            weights: [0.88, 0.12, 0.0, 0.0],
        },
    ];

    let mut positions = Vec::with_capacity(segments.len() * 24);
    let mut normals = Vec::with_capacity(segments.len() * 24);
    let mut uvs = Vec::with_capacity(segments.len() * 24);
    let mut joints = Vec::with_capacity(segments.len() * 24);
    let mut weights = Vec::with_capacity(segments.len() * 24);
    let mut indices = Vec::with_capacity(segments.len() * 36);
    let mut skin_samples = Vec::with_capacity(segments.len() * 24);

    for seg in segments {
        let base_vertex = positions.len() as u16;
        append_box(
            seg.center,
            seg.half,
            &mut positions,
            &mut normals,
            &mut uvs,
            &mut indices,
            base_vertex,
        );
        for _ in 0..24 {
            joints.push(seg.joints);
            weights.push(seg.weights);
            skin_samples.push(VertexSkinSample {
                joints: seg.joints,
                weights: seg.weights,
            });
        }
    }

    let mut bin = Vec::with_capacity(8192);
    let mut views = Vec::new();
    let mut accessors = Vec::new();

    let (pos_min, pos_max) = vec3_bounds(&positions);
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

    let [r, g, b] = srgb_to_linear_rgb(input.palette_rgb);
    let (metallic, roughness) = rarity_pbr(input.spec.rarity);
    let emissive = path_palette(input.spec.path);

    let gltf = json!({
        "asset": {
            "version": "2.0",
            "generator": "ef-card-assets"
        },
        "scene": 0,
        "scenes": [{ "nodes": [0, 1] }],
        "nodes": [
            {
                "name": format!("{safe_id}_summon_mesh"),
                "mesh": 0,
                "skin": 0
            },
            {
                "name": "Hips",
                "translation": bone_local_pos[0],
                "children": [2, 4, 5]
            },
            {
                "name": "Spine",
                "translation": bone_local_pos[1],
                "children": [3]
            },
            {
                "name": "Head",
                "translation": bone_local_pos[2]
            },
            {
                "name": "LeftUpperLeg",
                "translation": bone_local_pos[3]
            },
            {
                "name": "RightUpperLeg",
                "translation": bone_local_pos[4]
            }
        ],
        "skins": [{
            "name": format!("{safe_id}_vrm_skin"),
            "inverseBindMatrices": ibm_acc,
            "skeleton": 1,
            "joints": [1, 2, 3, 4, 5]
        }],
        "materials": [{
            "name": material_ref,
            "pbrMetallicRoughness": {
                "baseColorFactor": [r, g, b, 0.92],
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
            "name": format!("{safe_id}_summon_proxy"),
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
    let spec = GltfVrmAssetSpec {
        asset_id: format!("{safe_id}_summon"),
        meshes: vec![MeshPrimitiveSpec {
            name: "humanoid_proxy".to_owned(),
            vertex_count,
            triangle_count,
            material_ref: material_ref.clone(),
            morph_target_count: 0,
        }],
        vertex_count,
        triangle_count,
        bones,
        skin_samples,
        inverse_bind_matrices,
        material_refs: vec![material_ref],
        morph_targets: Vec::new(),
    };

    (pack_glb(&gltf, &bin), spec)
}

/// Builds a validated [`HosierySidecarSpec`] linked to `ef-cloth-hair-sim` when the card
/// declares a recognized `hosiery_preset_key`.
#[must_use]
pub fn build_hosiery_sidecar(input: &CardAssetInput) -> Option<HosierySidecarSpec> {
    let key = input.hosiery_preset_key.as_deref()?;
    let preset = resolve_hosiery_preset(key)?;
    let optical_params = preset.optical_params();
    let sample = evaluate_hosiery_transmittance(1.0, 1.0, &optical_params);
    let max_absorption_sigma = (optical_params.extinction_sigma + 10.0).max(50.0);
    let min_transmittance = (sample.transmittance - 0.05).clamp(0.0, 1.0);
    let max_transmittance = (sample.transmittance + 0.05).clamp(min_transmittance, 1.0);
    let checksum_seed = format!("{}:{key}", sanitize_card_id(input.spec.id.as_str()));
    let guide_buffer_checksum = fnv1a_64(checksum_seed.as_bytes()).max(1);

    Some(HosierySidecarSpec {
        preset: Some(preset),
        optical_params,
        min_transmittance,
        max_transmittance,
        max_absorption_sigma,
        guide_buffer_checksum,
        guide_buffer_len: 64,
    })
}

/// Builds a validated PBR [`MaterialManifest`] with optional foil emissive channel and
/// `ef-cloth-hair-sim` hosiery sidecar.
#[must_use]
pub fn build_material_manifest(input: &CardAssetInput, sanitized_id: &str) -> MaterialManifest {
    let mut pbr_channels = vec![
        PbrChannelSpec {
            channel: PbrChannelKind::BaseColor,
            asset_key: format!("png/{sanitized_id}.png"),
            compression: CompressionFormat::Ktx2Uastc,
            srgb: true,
            min_dim: 32,
            max_dim: 2048,
        },
        PbrChannelSpec {
            channel: PbrChannelKind::Normal,
            asset_key: format!("normals/{sanitized_id}_nrm.png"),
            compression: CompressionFormat::Bc7Linear,
            srgb: false,
            min_dim: 32,
            max_dim: 2048,
        },
        PbrChannelSpec {
            channel: PbrChannelKind::MetallicRoughness,
            asset_key: format!("pbr/{sanitized_id}_mr.png"),
            compression: CompressionFormat::Bc7Linear,
            srgb: false,
            min_dim: 32,
            max_dim: 2048,
        },
    ];

    if matches!(input.spec.rarity, CardRarity::Rare | CardRarity::Mythic) {
        pbr_channels.push(PbrChannelSpec {
            channel: PbrChannelKind::Emissive,
            asset_key: format!("png/{sanitized_id}_foil.png"),
            compression: CompressionFormat::Ktx2Uastc,
            srgb: true,
            min_dim: 32,
            max_dim: 2048,
        });
    }

    MaterialManifest {
        material_id: format!("{sanitized_id}_mat"),
        pbr_channels,
        hosiery: build_hosiery_sidecar(input),
        compression_profile: CompressionFormat::Ktx2Uastc,
    }
}

/// Builds VFX binding metadata linking the card to `ef-vfx-summon` shaders and palettes.
#[must_use]
pub fn build_vfx_binding(input: &CardAssetInput, sanitized_id: &str) -> VfxBindingMeta {
    let path_c = path_palette(input.spec.path);
    let elem_c = input.spec.element.map(element_palette);
    let shader_entry_keys = ShaderAssetCatalog::embedded()
        .entries()
        .into_iter()
        .map(|(name, _)| name.to_owned())
        .collect();

    VfxBindingMeta {
        card_id: sanitized_id.to_owned(),
        vfx_preset_key: input.vfx_preset_key.clone(),
        summon_kind: input.summon_kind,
        path_color_linear: [path_c.r, path_c.g, path_c.b, path_c.a],
        element_color_linear: elem_c.map(|c| [c.r, c.g, c.b, c.a]),
        shader_entry_keys,
    }
}

fn pack_glb(gltf_json: &Value, bin: &[u8]) -> Vec<u8> {
    let mut json_bytes = serde_json::to_vec(gltf_json).unwrap_or_else(|_| b"{}".to_vec());
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let mut bin_bytes = bin.to_vec();
    while !bin_bytes.len().is_multiple_of(4) {
        bin_bytes.push(0);
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin_bytes.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    out.extend_from_slice(&GLB_VERSION.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());

    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&GLB_CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&json_bytes);

    out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&GLB_CHUNK_BIN.to_le_bytes());
    out.extend_from_slice(&bin_bytes);
    out
}

struct BoneSegment {
    center: [f32; 3],
    half: [f32; 3],
    joints: [u16; 4],
    weights: [f32; 4],
}

struct SlabGeometry {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

fn build_beveled_slab_geometry() -> SlabGeometry {
    let mut positions = Vec::with_capacity(24);
    let mut normals = Vec::with_capacity(24);
    let mut uvs = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    // Standard 63x88mm MTG card proportions scaled to decimeters for crisp tabletop viewing.
    append_box(
        [0.0, 0.0, 0.0],
        [0.315, 0.440, 0.008],
        &mut positions,
        &mut normals,
        &mut uvs,
        &mut indices,
        0,
    );
    SlabGeometry {
        positions,
        normals,
        uvs,
        indices,
    }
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
        // Front (+Z)
        (
            [
                [cx - hx, cy - hy, cz + hz],
                [cx + hx, cy - hy, cz + hz],
                [cx + hx, cy + hy, cz + hz],
                [cx - hx, cy + hy, cz + hz],
            ],
            [0.0, 0.0, 1.0],
        ),
        // Back (-Z)
        (
            [
                [cx + hx, cy - hy, cz - hz],
                [cx - hx, cy - hy, cz - hz],
                [cx - hx, cy + hy, cz - hz],
                [cx + hx, cy + hy, cz - hz],
            ],
            [0.0, 0.0, -1.0],
        ),
        // Right (+X)
        (
            [
                [cx + hx, cy - hy, cz + hz],
                [cx + hx, cy - hy, cz - hz],
                [cx + hx, cy + hy, cz - hz],
                [cx + hx, cy + hy, cz + hz],
            ],
            [1.0, 0.0, 0.0],
        ),
        // Left (-X)
        (
            [
                [cx - hx, cy - hy, cz - hz],
                [cx - hx, cy - hy, cz + hz],
                [cx - hx, cy + hy, cz + hz],
                [cx - hx, cy + hy, cz - hz],
            ],
            [-1.0, 0.0, 0.0],
        ),
        // Top (+Y)
        (
            [
                [cx - hx, cy + hy, cz + hz],
                [cx + hx, cy + hy, cz + hz],
                [cx + hx, cy + hy, cz - hz],
                [cx - hx, cy + hy, cz - hz],
            ],
            [0.0, 1.0, 0.0],
        ),
        // Bottom (-Y)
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

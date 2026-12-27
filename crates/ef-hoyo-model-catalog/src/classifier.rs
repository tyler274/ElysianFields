//! CJK and English semantic classifier for PMX materials, bones, and MMD
//! rigid bodies, plus deterministic physics/hosiery/cloth extraction.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::pmx::{PmxModel, RigidBodyMode};

/// Semantic categories used to drive cloth, hosiery, jiggle, and shader
/// pipelines downstream (`avian-avbd-cloth` and `bevy-wesl-hosiery`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SemanticTag {
    HosieryStockings,
    GarterStrap,
    LaceTrim,
    SkindentationZone,
    SoftTissueJiggle,
    HairChain,
    SkirtCloth,
    AbyssalVoid,
    FaceStencil,
    EyeHighlight,
    StandardBody,
}

/// Laterality inferred from MMD bone or rigid-body naming conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum JiggleSide {
    Left,
    Right,
    Center,
}

/// Classified PMX material entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassifiedMaterial {
    pub index: usize,
    pub name: String,
    pub name_en: String,
    pub tags: Vec<SemanticTag>,
}

/// Classified PMX bone entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassifiedBone {
    pub index: usize,
    pub name: String,
    pub name_en: String,
    pub tags: Vec<SemanticTag>,
}

/// Classified MMD rigid body entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassifiedRigidBody {
    pub index: usize,
    pub name: String,
    pub name_en: String,
    pub bone_index: Option<usize>,
    pub mode: RigidBodyMode,
    pub tags: Vec<SemanticTag>,
}

/// Connected chain of dynamic rigid bodies joined by MMD 6-DOF spring joints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpringChain {
    pub id: usize,
    pub dominant_tag: SemanticTag,
    pub rigid_body_indices: Vec<usize>,
    pub joint_indices: Vec<usize>,
    pub anchor_bone_index: Option<usize>,
}

/// Static or bone-aligned rigid body usable as a cloth/hair collision proxy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColliderProxy {
    pub rigid_body_index: usize,
    pub bone_index: Option<usize>,
    pub group: u8,
    pub non_collision_mask: u16,
    pub position: [f32; 3],
    pub tags: Vec<SemanticTag>,
}

/// Extracted garter-strap spline anchor metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GarterStrapAttachment {
    pub name: String,
    pub bone_index: Option<usize>,
    pub parent_bone_index: Option<usize>,
    pub rigid_body_indices: Vec<usize>,
    pub material_indices: Vec<usize>,
    pub anchor_position: Option<[f32; 3]>,
}

/// Grouped soft-tissue jiggle bones/bodies by dominant anatomical side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JiggleBoneGroup {
    pub name: String,
    pub side: JiggleSide,
    pub bone_indices: Vec<usize>,
    pub rigid_body_indices: Vec<usize>,
}

/// Candidate skindentation zone for tight-band hosiery/strap indentation shaders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkindentationZone {
    pub name: String,
    pub side: JiggleSide,
    pub bone_indices: Vec<usize>,
    pub material_indices: Vec<usize>,
    pub rigid_body_indices: Vec<usize>,
    pub center_hint: Option<[f32; 3]>,
}

/// Deterministic extraction report fed into downstream cloth and hosiery crates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigPhysicsExtraction {
    pub materials: Vec<ClassifiedMaterial>,
    pub bones: Vec<ClassifiedBone>,
    pub rigid_bodies: Vec<ClassifiedRigidBody>,
    pub spring_chains: Vec<SpringChain>,
    pub collider_proxies: Vec<ColliderProxy>,
    pub garter_straps: Vec<GarterStrapAttachment>,
    pub jiggle_groups: Vec<JiggleBoneGroup>,
    pub skindentation_zones: Vec<SkindentationZone>,
    pub abyssal_void_materials: Vec<usize>,
    pub face_stencil_materials: Vec<usize>,
    pub eye_highlight_materials: Vec<usize>,
}

const HOSIERY_KEYWORDS: &[&str] = &[
    "stocking",
    "hosiery",
    "tights",
    "pantyhose",
    "thighhigh",
    "thigh_high",
    "kneehigh",
    "knee_high",
    "legwear",
    "nylon",
    "sheer",
    "sock",
    "ストッキング",
    "タイツ",
    "ニーソ",
    "ニーハイ",
    "靴下",
    "丝袜",
    "黑丝",
    "白丝",
    "连裤袜",
    "长筒袜",
    "过膝袜",
    "吊带袜",
    "袜",
];

const GARTER_KEYWORDS: &[&str] = &[
    "garter",
    "suspender",
    "strap",
    "thighband",
    "thigh_band",
    "legband",
    "leg_band",
    "belt_thigh",
    "harness",
    "ガーター",
    "吊带",
    "腿环",
    "袜带",
    "绑带",
    "束腿",
    "腿带",
];

const LACE_KEYWORDS: &[&str] = &[
    "lace",
    "frill",
    "ruffle",
    "embroid",
    "scallop",
    "mesh_trim",
    "lacetrim",
    "lace_trim",
    "レース",
    "フリル",
    "蕾丝",
    "花边",
    "荷叶边",
    "褶边",
];

const SKINDENTATION_KEYWORDS: &[&str] = &[
    "skindent",
    "squish",
    "pinch",
    "thigh_indent",
    "cuff_indent",
    "tight_band",
    "indentation",
    "flesh_indent",
    "肉感",
    "食い込み",
    "勒肉",
    "压痕",
    "大腿压痕",
    "紧缚",
];

const JIGGLE_KEYWORDS: &[&str] = &[
    "bust",
    "breast",
    "chest",
    "boob",
    "oppai",
    "jiggle",
    "soft_tissue",
    "butt",
    "glute",
    "hip_soft",
    "thigh_soft",
    "thigh_jiggle",
    "chest_phys",
    "胸",
    "おっぱい",
    "乳",
    "尻",
    "揺れ",
    "丰满",
    "软肉",
    "乳摇",
    "臀",
    "屁股",
    "晃动",
];

const HAIR_KEYWORDS: &[&str] = &[
    "hair",
    "bang",
    "ahoge",
    "ponytail",
    "twintail",
    "twin_tail",
    "braid",
    "sidelock",
    "side_lock",
    "strand",
    "髪",
    "ツインテ",
    "ポニテ",
    "三つ編み",
    "アホ毛",
    "头发",
    "刘海",
    "马尾",
    "双马尾",
    "辫",
    "鬓角",
    "呆毛",
    "发丝",
    "发尾",
    "发束",
    "长发",
    "短发",
    "前发",
    "后发",
];

const SKIRT_CLOTH_KEYWORDS: &[&str] = &[
    "skirt",
    "dress",
    "cape",
    "cloak",
    "coat",
    "ribbon",
    "sash",
    "scarf",
    "hem",
    "pleat",
    "gown",
    "veil",
    "robe",
    "mantle",
    "tailcoat",
    "drape",
    "tassel",
    "sleeve",
    "cloth",
    "スカート",
    "ドレス",
    "マント",
    "コート",
    "リボン",
    "スカーフ",
    "裾",
    "袖",
    "布",
    "裙",
    "披风",
    "斗篷",
    "外套",
    "飘带",
    "丝带",
    "围巾",
    "下摆",
    "袖子",
    "流苏",
    "头纱",
    "袍",
    "衣摆",
];

const ABYSSAL_VOID_KEYWORDS: &[&str] = &[
    "abyss",
    "void",
    "quantum",
    "nebula",
    "starfield",
    "cosmic",
    "rift",
    "singularity",
    "vortex",
    "darkmatter",
    "dark_matter",
    "galaxy",
    "shadow_veil",
    "アビス",
    "虚無",
    "量子",
    "星雲",
    "深淵",
    "虚空",
    "深渊",
    "星云",
    "暗物质",
    "裂隙",
    "奇点",
    "黑洞",
    "星空",
];

const FACE_STENCIL_KEYWORDS: &[&str] = &[
    "face",
    "facial",
    "eyebrow",
    "brow",
    "eyelash",
    "lash",
    "eyelid",
    "mouth",
    "teeth",
    "tongue",
    "lip",
    "cheek",
    "nose",
    "blush",
    "stencil",
    "顔",
    "眉",
    "まつ毛",
    "口",
    "歯",
    "舌",
    "唇",
    "頬",
    "鼻",
    "照れ",
    "脸",
    "面部",
    "面",
    "睫毛",
    "嘴",
    "牙",
    "腮红",
];

const EYE_HIGHLIGHT_KEYWORDS: &[&str] = &[
    "eye_hi",
    "eyehi",
    "highlight",
    "eye_star",
    "catchlight",
    "iris",
    "pupil",
    "eye_spec",
    "eye_sparkle",
    "cornea",
    "eyeball",
    "eye_glow",
    "eye_white",
    "ハイライト",
    "瞳",
    "白目",
    "黒目",
    "眼神",
    "高光",
    "瞳孔",
    "虹膜",
    "眼白",
    "眼睛",
    "目",
];

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

fn has_bare_eye_token(haystack: &str) -> bool {
    haystack
        .split(|c: char| !c.is_alphanumeric())
        .any(|tok| matches!(tok, "eye" | "eyes"))
}

fn is_bare_face_eye_suppressor(haystack: &str) -> bool {
    contains_any(
        haystack,
        &[
            "eyebrow",
            "eyelash",
            "eyelid",
            "brow",
            "lash",
            "眉",
            "まつ毛",
            "睫毛",
        ],
    )
}

fn combined_lower(name: &str, name_en: &str) -> String {
    let mut combined = String::with_capacity(name.len() + name_en.len() + 1);
    combined.push_str(&name.to_lowercase());
    combined.push(' ');
    combined.push_str(&name_en.to_lowercase());
    combined
}

/// Classifies a PMX material name pair (`name`, `name_en`) into one or more
/// deterministic [`SemanticTag`] values.
#[must_use]
pub fn classify_material(name: &str, name_en: &str) -> Vec<SemanticTag> {
    classify_names(name, name_en)
}

/// Classifies a PMX bone name pair (`name`, `name_en`) into one or more
/// deterministic [`SemanticTag`] values.
#[must_use]
pub fn classify_bone(name: &str, name_en: &str) -> Vec<SemanticTag> {
    classify_names(name, name_en)
}

/// Classifies an MMD rigid-body name pair (`name`, `name_en`) into one or more
/// deterministic [`SemanticTag`] values.
#[must_use]
pub fn classify_rigid_body(name: &str, name_en: &str) -> Vec<SemanticTag> {
    classify_names(name, name_en)
}

fn classify_names(name: &str, name_en: &str) -> Vec<SemanticTag> {
    let hay = combined_lower(name, name_en);
    let mut tags = BTreeSet::new();

    if contains_any(&hay, HOSIERY_KEYWORDS) {
        tags.insert(SemanticTag::HosieryStockings);
    }
    if contains_any(&hay, GARTER_KEYWORDS) {
        tags.insert(SemanticTag::GarterStrap);
    }
    if contains_any(&hay, LACE_KEYWORDS) {
        tags.insert(SemanticTag::LaceTrim);
    }
    if contains_any(&hay, SKINDENTATION_KEYWORDS) {
        tags.insert(SemanticTag::SkindentationZone);
    }
    if contains_any(&hay, JIGGLE_KEYWORDS) {
        tags.insert(SemanticTag::SoftTissueJiggle);
    }
    if contains_any(&hay, HAIR_KEYWORDS) {
        tags.insert(SemanticTag::HairChain);
    }
    if contains_any(&hay, SKIRT_CLOTH_KEYWORDS) {
        tags.insert(SemanticTag::SkirtCloth);
    }
    if contains_any(&hay, ABYSSAL_VOID_KEYWORDS) {
        tags.insert(SemanticTag::AbyssalVoid);
    }
    if contains_any(&hay, FACE_STENCIL_KEYWORDS) {
        tags.insert(SemanticTag::FaceStencil);
    }
    let eye_explicit = contains_any(&hay, EYE_HIGHLIGHT_KEYWORDS);
    let eye_bare = has_bare_eye_token(&hay) && !is_bare_face_eye_suppressor(&hay);
    if eye_explicit || eye_bare {
        tags.insert(SemanticTag::EyeHighlight);
    }

    if tags.is_empty() {
        tags.insert(SemanticTag::StandardBody);
    }
    tags.into_iter().collect()
}

fn infer_side(name: &str, name_en: &str) -> JiggleSide {
    let raw = format!("{name} {name_en}");
    let lower = raw.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let is_left = raw.contains('左')
        || lower.starts_with("l_")
        || lower.contains("_l_")
        || lower.ends_with("_l")
        || tokens.iter().any(|t| matches!(*t, "left" | "l"));
    let is_right = raw.contains('右')
        || lower.starts_with("r_")
        || lower.contains("_r_")
        || lower.ends_with("_r")
        || tokens.iter().any(|t| matches!(*t, "right" | "r"));

    match (is_left, is_right) {
        (true, false) => JiggleSide::Left,
        (false, true) => JiggleSide::Right,
        _ => JiggleSide::Center,
    }
}

fn dominant_tag(tag_counts: &BTreeMap<SemanticTag, usize>) -> SemanticTag {
    tag_counts
        .iter()
        .filter(|(tag, _)| **tag != SemanticTag::StandardBody)
        .max_by(|(tag_a, cnt_a), (tag_b, cnt_b)| cnt_a.cmp(cnt_b).then_with(|| tag_b.cmp(tag_a)))
        .map_or(SemanticTag::StandardBody, |(tag, _)| *tag)
}

/// Extracts classified materials, bones, rigid bodies, connected spring chains,
/// collision proxies, garter-strap attachments, jiggle groups, and
/// skindentation zones from a parsed [`PmxModel`].
#[must_use]
pub fn extract_rig_physics(model: &PmxModel) -> RigPhysicsExtraction {
    let materials: Vec<ClassifiedMaterial> = model
        .materials
        .iter()
        .enumerate()
        .map(|(index, m)| ClassifiedMaterial {
            index,
            name: m.name.clone(),
            name_en: m.name_en.clone(),
            tags: classify_material(&m.name, &m.name_en),
        })
        .collect();

    let bones: Vec<ClassifiedBone> = model
        .bones
        .iter()
        .enumerate()
        .map(|(index, b)| ClassifiedBone {
            index,
            name: b.name.clone(),
            name_en: b.name_en.clone(),
            tags: classify_bone(&b.name, &b.name_en),
        })
        .collect();

    let rigid_bodies: Vec<ClassifiedRigidBody> = model
        .rigid_bodies
        .iter()
        .enumerate()
        .map(|(index, rb)| ClassifiedRigidBody {
            index,
            name: rb.name.clone(),
            name_en: rb.name_en.clone(),
            bone_index: rb.bone_index.map(|i| i as usize),
            mode: rb.mode,
            tags: classify_rigid_body(&rb.name, &rb.name_en),
        })
        .collect();

    let spring_chains = build_spring_chains(model, &rigid_bodies);

    let collider_proxies = rigid_bodies
        .iter()
        .filter(|rb| rb.mode == RigidBodyMode::Static)
        .map(|rb| {
            let raw = &model.rigid_bodies[rb.index];
            ColliderProxy {
                rigid_body_index: rb.index,
                bone_index: rb.bone_index,
                group: raw.group,
                non_collision_mask: raw.non_collision_mask,
                position: raw.position,
                tags: rb.tags.clone(),
            }
        })
        .collect();

    let garter_straps = build_garter_straps(model, &materials, &bones, &rigid_bodies);
    let jiggle_groups = build_jiggle_groups(&bones, &rigid_bodies);
    let skindentation_zones = build_skindentation_zones(model, &materials, &bones, &rigid_bodies);

    let abyssal_void_materials = materials_with_tag(&materials, SemanticTag::AbyssalVoid);
    let face_stencil_materials = materials_with_tag(&materials, SemanticTag::FaceStencil);
    let eye_highlight_materials = materials_with_tag(&materials, SemanticTag::EyeHighlight);

    RigPhysicsExtraction {
        materials,
        bones,
        rigid_bodies,
        spring_chains,
        collider_proxies,
        garter_straps,
        jiggle_groups,
        skindentation_zones,
        abyssal_void_materials,
        face_stencil_materials,
        eye_highlight_materials,
    }
}

fn materials_with_tag(materials: &[ClassifiedMaterial], target: SemanticTag) -> Vec<usize> {
    materials
        .iter()
        .filter(|m| m.tags.contains(&target))
        .map(|m| m.index)
        .collect()
}

fn build_spring_chains(
    model: &PmxModel,
    classified_bodies: &[ClassifiedRigidBody],
) -> Vec<SpringChain> {
    let body_count = model.rigid_bodies.len();
    if body_count == 0 {
        return Vec::new();
    }

    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); body_count];
    for (j_idx, joint) in model.joints.iter().enumerate() {
        let (Some(a), Some(b)) = (joint.rigid_body_a, joint.rigid_body_b) else {
            continue;
        };
        let (a, b) = (a as usize, b as usize);
        if a >= body_count || b >= body_count {
            continue;
        }
        adj[a].push((b, j_idx));
        adj[b].push((a, j_idx));
    }

    let mut visited = vec![false; body_count];
    let mut chains = Vec::new();
    let mut next_id = 0usize;

    for start in 0..body_count {
        if visited[start] || classified_bodies[start].mode == RigidBodyMode::Static {
            continue;
        }
        let mut stack = vec![start];
        let mut chain_bodies = Vec::new();
        let mut chain_joints = BTreeSet::new();
        let mut anchor_bone = None;
        let mut tag_counts: BTreeMap<SemanticTag, usize> = BTreeMap::new();

        while let Some(curr) = stack.pop() {
            if visited[curr] {
                continue;
            }
            visited[curr] = true;
            chain_bodies.push(curr);

            for &tag in &classified_bodies[curr].tags {
                *tag_counts.entry(tag).or_insert(0) += 1;
            }

            for &(neighbor, joint_idx) in &adj[curr] {
                chain_joints.insert(joint_idx);
                if classified_bodies[neighbor].mode == RigidBodyMode::Static {
                    if anchor_bone.is_none() {
                        anchor_bone = classified_bodies[neighbor].bone_index;
                    }
                } else if !visited[neighbor] {
                    stack.push(neighbor);
                }
            }
        }

        if chain_bodies.is_empty() {
            continue;
        }
        chain_bodies.sort_unstable();
        if anchor_bone.is_none() {
            anchor_bone = chain_bodies
                .iter()
                .find_map(|&idx| classified_bodies[idx].bone_index);
        }

        chains.push(SpringChain {
            id: next_id,
            dominant_tag: dominant_tag(&tag_counts),
            rigid_body_indices: chain_bodies,
            joint_indices: chain_joints.into_iter().collect(),
            anchor_bone_index: anchor_bone,
        });
        next_id += 1;
    }

    chains
}

fn build_garter_straps(
    model: &PmxModel,
    materials: &[ClassifiedMaterial],
    bones: &[ClassifiedBone],
    rigid_bodies: &[ClassifiedRigidBody],
) -> Vec<GarterStrapAttachment> {
    let garter_mats: Vec<usize> = materials_with_tag(materials, SemanticTag::GarterStrap);
    let mut attachments = Vec::new();

    for bone in bones
        .iter()
        .filter(|b| b.tags.contains(&SemanticTag::GarterStrap))
    {
        let raw_bone = &model.bones[bone.index];
        let rb_indices: Vec<usize> = rigid_bodies
            .iter()
            .filter(|rb| rb.bone_index == Some(bone.index))
            .map(|rb| rb.index)
            .collect();
        attachments.push(GarterStrapAttachment {
            name: if bone.name_en.is_empty() {
                bone.name.clone()
            } else {
                bone.name_en.clone()
            },
            bone_index: Some(bone.index),
            parent_bone_index: raw_bone.parent_index.map(|p| p as usize),
            rigid_body_indices: rb_indices,
            material_indices: garter_mats.clone(),
            anchor_position: Some(raw_bone.position),
        });
    }

    if attachments.is_empty() && !garter_mats.is_empty() {
        let rb_indices: Vec<usize> = rigid_bodies
            .iter()
            .filter(|rb| rb.tags.contains(&SemanticTag::GarterStrap))
            .map(|rb| rb.index)
            .collect();
        let anchor_position = rb_indices
            .first()
            .map(|&idx| model.rigid_bodies[idx].position);
        let first_mat = &materials[garter_mats[0]];
        attachments.push(GarterStrapAttachment {
            name: if first_mat.name_en.is_empty() {
                first_mat.name.clone()
            } else {
                first_mat.name_en.clone()
            },
            bone_index: None,
            parent_bone_index: None,
            rigid_body_indices: rb_indices,
            material_indices: garter_mats,
            anchor_position,
        });
    }

    attachments
}

fn build_jiggle_groups(
    bones: &[ClassifiedBone],
    rigid_bodies: &[ClassifiedRigidBody],
) -> Vec<JiggleBoneGroup> {
    let mut grouped: BTreeMap<JiggleSide, (Vec<usize>, Vec<usize>)> = BTreeMap::new();

    for bone in bones
        .iter()
        .filter(|b| b.tags.contains(&SemanticTag::SoftTissueJiggle))
    {
        let side = infer_side(&bone.name, &bone.name_en);
        grouped.entry(side).or_default().0.push(bone.index);
    }

    for rb in rigid_bodies
        .iter()
        .filter(|rb| rb.tags.contains(&SemanticTag::SoftTissueJiggle))
    {
        let side = infer_side(&rb.name, &rb.name_en);
        grouped.entry(side).or_default().1.push(rb.index);
    }

    grouped
        .into_iter()
        .map(|(side, (bone_indices, rigid_body_indices))| {
            let label = match side {
                JiggleSide::Left => "jiggle_left",
                JiggleSide::Right => "jiggle_right",
                JiggleSide::Center => "jiggle_center",
            };
            JiggleBoneGroup {
                name: label.to_owned(),
                side,
                bone_indices,
                rigid_body_indices,
            }
        })
        .collect()
}

#[derive(Default)]
struct SkindentBucket {
    bones: Vec<usize>,
    materials: Vec<usize>,
    rigid_bodies: Vec<usize>,
}

fn build_skindentation_zones(
    model: &PmxModel,
    materials: &[ClassifiedMaterial],
    bones: &[ClassifiedBone],
    rigid_bodies: &[ClassifiedRigidBody],
) -> Vec<SkindentationZone> {
    let mut by_side: BTreeMap<JiggleSide, SkindentBucket> = BTreeMap::new();

    for mat in materials.iter().filter(|m| {
        m.tags.contains(&SemanticTag::SkindentationZone)
            || (m.tags.contains(&SemanticTag::HosieryStockings)
                && m.tags.contains(&SemanticTag::GarterStrap))
    }) {
        let side = infer_side(&mat.name, &mat.name_en);
        by_side.entry(side).or_default().materials.push(mat.index);
    }

    for bone in bones
        .iter()
        .filter(|b| b.tags.contains(&SemanticTag::SkindentationZone))
    {
        let side = infer_side(&bone.name, &bone.name_en);
        by_side.entry(side).or_default().bones.push(bone.index);
    }

    for rb in rigid_bodies
        .iter()
        .filter(|rb| rb.tags.contains(&SemanticTag::SkindentationZone))
    {
        let side = infer_side(&rb.name, &rb.name_en);
        by_side.entry(side).or_default().rigid_bodies.push(rb.index);
    }

    by_side
        .into_iter()
        .map(|(side, bucket)| {
            let center_hint = bucket
                .bones
                .first()
                .map(|&idx| model.bones[idx].position)
                .or_else(|| {
                    bucket
                        .rigid_bodies
                        .first()
                        .map(|&idx| model.rigid_bodies[idx].position)
                });
            let name = match side {
                JiggleSide::Left => "skindent_left",
                JiggleSide::Right => "skindent_right",
                JiggleSide::Center => "skindent_center",
            };
            SkindentationZone {
                name: name.to_owned(),
                side,
                bone_indices: bucket.bones,
                material_indices: bucket.materials,
                rigid_body_indices: bucket.rigid_bodies,
                center_hint,
            }
        })
        .collect()
}

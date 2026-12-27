//! Strict, bounds-checked pure-Rust parser for PMX 2.0 and PMX 2.1 binary
//! model files (MikuMikuDance / MMD extended format).

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Magic signature at offset 0 of every valid PMX file (`"PMX "`).
pub const PMX_MAGIC: [u8; 4] = *b"PMX ";

/// Upper bounds enforced while parsing untrusted or malformed PMX binaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmxLimits {
    pub max_file_bytes: usize,
    pub max_text_bytes: usize,
    pub max_vertices: usize,
    pub max_indices: usize,
    pub max_textures: usize,
    pub max_materials: usize,
    pub max_bones: usize,
    pub max_ik_links: usize,
    pub max_morphs: usize,
    pub max_morph_offsets: usize,
    pub max_display_frames: usize,
    pub max_display_frame_items: usize,
    pub max_rigid_bodies: usize,
    pub max_joints: usize,
}

impl Default for PmxLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 256 * 1024 * 1024,
            max_text_bytes: 1024 * 1024,
            max_vertices: 5_000_000,
            max_indices: 15_000_000,
            max_textures: 10_000,
            max_materials: 10_000,
            max_bones: 100_000,
            max_ik_links: 1_024,
            max_morphs: 100_000,
            max_morph_offsets: 10_000_000,
            max_display_frames: 10_000,
            max_display_frame_items: 1_000_000,
            max_rigid_bodies: 100_000,
            max_joints: 100_000,
        }
    }
}

/// Errors produced when validating or decoding a PMX binary payload.
#[derive(Debug, Error, PartialEq)]
pub enum PmxError {
    #[error("input size {actual} bytes exceeds limit {limit} bytes")]
    InputTooLarge { actual: usize, limit: usize },

    #[error(
        "unexpected end of file at offset {offset} (needed {needed} bytes, remaining {remaining})"
    )]
    UnexpectedEof {
        offset: usize,
        needed: usize,
        remaining: usize,
    },

    #[error("invalid PMX magic signature: {0:?}")]
    InvalidMagic([u8; 4]),

    #[error("unsupported PMX version: {0}")]
    UnsupportedVersion(f32),

    #[error("invalid PMX globals length {0} (must be at least 8)")]
    InvalidGlobalsLength(u8),

    #[error("invalid PMX text encoding id: {0}")]
    InvalidTextEncoding(u8),

    #[error("invalid additional vec4 count {0} (must be 0..=4)")]
    InvalidAddVec4Count(u8),

    #[error("invalid {field} index byte size {size} (must be 1, 2, or 4)")]
    InvalidIndexSize { field: &'static str, size: u8 },

    #[error("negative or invalid count {count} for {field}")]
    NegativeCount { field: &'static str, count: i32 },

    #[error("{field} count {count} exceeds limit {limit}")]
    LimitExceeded {
        field: &'static str,
        count: usize,
        limit: usize,
    },

    #[error("invalid UTF-8 text at offset {offset}: {detail}")]
    InvalidUtf8 { offset: usize, detail: String },

    #[error("invalid UTF-16LE text at offset {offset}: {detail}")]
    InvalidUtf16 { offset: usize, detail: String },

    #[error("invalid vertex weight deform type: {0}")]
    InvalidWeightDeformType(u8),

    #[error("vertex index count {0} is not a multiple of 3")]
    IndexCountNotTriangleMultiple(usize),

    #[error("negative vertex index {value} in {field}")]
    NegativeVertexIndex { field: &'static str, value: i32 },

    #[error("invalid material sphere mode: {0}")]
    InvalidSphereMode(u8),

    #[error("invalid material toon mode: {0}")]
    InvalidToonMode(u8),

    #[error("invalid morph kind: {0}")]
    InvalidMorphKind(u8),

    #[error("invalid display frame item kind: {0}")]
    InvalidDisplayFrameItemKind(u8),

    #[error("invalid rigid body shape: {0}")]
    InvalidRigidBodyShape(u8),

    #[error("invalid rigid body physics mode: {0}")]
    InvalidRigidBodyMode(u8),

    #[error("invalid joint kind: {0}")]
    InvalidJointKind(u8),

    #[error("reference out of range: {field} index {index} >= len {len}")]
    ReferenceOutOfRange {
        field: &'static str,
        index: usize,
        len: usize,
    },
}

/// Text encoding for all length-prefixed strings inside the PMX file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextEncoding {
    Utf16Le,
    Utf8,
}

/// Parsed PMX header globals (minimum 8 bytes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmxGlobals {
    pub encoding: TextEncoding,
    pub additional_vec4_count: u8,
    pub vertex_index_size: u8,
    pub texture_index_size: u8,
    pub material_index_size: u8,
    pub bone_index_size: u8,
    pub morph_index_size: u8,
    pub rigid_body_index_size: u8,
    pub extra_bytes: Vec<u8>,
}

/// PMX file header.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PmxHeader {
    pub version: f32,
    pub globals: PmxGlobals,
}

impl PmxHeader {
    /// Returns `true` when the header declares PMX version `2.1`.
    #[must_use]
    pub fn is_v2_1(&self) -> bool {
        (self.version - 2.1).abs() < 1e-3
    }
}

/// Vertex skinning weight representation across PMX 2.0 and 2.1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WeightDeform {
    Bdef1 {
        bone0: Option<u32>,
    },
    Bdef2 {
        bone0: Option<u32>,
        bone1: Option<u32>,
        weight0: f32,
    },
    Bdef4 {
        bones: [Option<u32>; 4],
        weights: [f32; 4],
    },
    Sdef {
        bone0: Option<u32>,
        bone1: Option<u32>,
        weight0: f32,
        c: [f32; 3],
        r0: [f32; 3],
        r1: [f32; 3],
    },
    Qdef {
        bones: [Option<u32>; 4],
        weights: [f32; 4],
    },
}

/// Single PMX mesh vertex.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub additional_uvs: Vec<[f32; 4]>,
    pub weight_deform: WeightDeform,
    pub edge_scale: f32,
}

/// Bitflag wrapper for PMX material draw flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DrawFlags(pub u8);

impl DrawFlags {
    pub const NO_CULL: u8 = 0x01;
    pub const GROUND_SHADOW: u8 = 0x02;
    pub const SELF_SHADOW_MAP: u8 = 0x04;
    pub const SELF_SHADOW: u8 = 0x08;
    pub const DRAW_EDGE: u8 = 0x10;
    pub const VERTEX_COLOR: u8 = 0x20;
    pub const POINT_DRAW: u8 = 0x40;
    pub const LINE_DRAW: u8 = 0x80;

    #[must_use]
    pub const fn contains(self, flag: u8) -> bool {
        (self.0 & flag) != 0
    }

    #[must_use]
    pub const fn no_cull(self) -> bool {
        self.contains(Self::NO_CULL)
    }

    #[must_use]
    pub const fn draw_edge(self) -> bool {
        self.contains(Self::DRAW_EDGE)
    }
}

/// Sphere map blending mode for a PMX material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SphereMode {
    Disabled,
    Multiply,
    Add,
    SubTexture,
}

/// Toon texture reference mode for a PMX material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToonMode {
    SharedTexture(Option<u32>),
    InternalToon(u8),
}

/// PMX material entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    pub name_en: String,
    pub diffuse: [f32; 4],
    pub specular: [f32; 3],
    pub specularity: f32,
    pub ambient: [f32; 3],
    pub draw_flags: DrawFlags,
    pub edge_color: [f32; 4],
    pub edge_scale: f32,
    pub texture_index: Option<u32>,
    pub sphere_texture_index: Option<u32>,
    pub sphere_mode: SphereMode,
    pub toon_mode: ToonMode,
    pub memo: String,
    pub surface_count: u32,
}

/// Bitflag wrapper for PMX bone flags (`u16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BoneFlags(pub u16);

impl BoneFlags {
    pub const TAIL_IS_BONE: u16 = 0x0001;
    pub const ROTATABLE: u16 = 0x0002;
    pub const TRANSLATABLE: u16 = 0x0004;
    pub const VISIBLE: u16 = 0x0008;
    pub const ENABLED: u16 = 0x0010;
    pub const IK: u16 = 0x0020;
    pub const INHERIT_LOCAL: u16 = 0x0080;
    pub const INHERIT_ROTATION: u16 = 0x0100;
    pub const INHERIT_TRANSLATION: u16 = 0x0200;
    pub const FIXED_AXIS: u16 = 0x0400;
    pub const LOCAL_AXIS: u16 = 0x0800;
    pub const PHYSICS_AFTER_DEFORM: u16 = 0x1000;
    pub const EXTERNAL_PARENT: u16 = 0x2000;

    #[must_use]
    pub const fn contains(self, flag: u16) -> bool {
        (self.0 & flag) != 0
    }
}

/// Bone tail/connection target.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum BoneTail {
    Offset([f32; 3]),
    Bone(Option<u32>),
}

/// Bone rotation/translation inheritance config.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoneInherit {
    pub parent_index: Option<u32>,
    pub ratio: f32,
}

/// Local coordinate basis axes for a bone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LocalAxis {
    pub x_axis: [f32; 3],
    pub z_axis: [f32; 3],
}

/// Euler angle limits for an IK chain link (radians).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AngleLimits {
    pub lower: [f32; 3],
    pub upper: [f32; 3],
}

/// Single IK chain link.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IkLink {
    pub bone_index: Option<u32>,
    pub limits: Option<AngleLimits>,
}

/// Bone IK solver configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneIk {
    pub target_index: Option<u32>,
    pub loop_count: i32,
    pub limit_radian: f32,
    pub links: Vec<IkLink>,
}

/// PMX skeleton bone definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bone {
    pub name: String,
    pub name_en: String,
    pub position: [f32; 3],
    pub parent_index: Option<u32>,
    pub transform_level: i32,
    pub flags: BoneFlags,
    pub tail: BoneTail,
    pub inherit: Option<BoneInherit>,
    pub fixed_axis: Option<[f32; 3]>,
    pub local_axis: Option<LocalAxis>,
    pub external_parent_key: Option<i32>,
    pub ik: Option<BoneIk>,
}

/// UI panel category for a PMX morph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MorphPanel {
    Base,
    Eyebrow,
    Eye,
    Mouth,
    Other,
    Unknown(u8),
}

impl MorphPanel {
    #[must_use]
    pub const fn from_raw(raw: u8) -> Self {
        match raw {
            0 => Self::Base,
            1 => Self::Eyebrow,
            2 => Self::Eye,
            3 => Self::Mouth,
            4 => Self::Other,
            other => Self::Unknown(other),
        }
    }
}

/// Material morph payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialMorphOffset {
    pub material_index: Option<u32>,
    pub operation: u8,
    pub diffuse: [f32; 4],
    pub specular: [f32; 3],
    pub specularity: f32,
    pub ambient: [f32; 3],
    pub edge_color: [f32; 4],
    pub edge_size: f32,
    pub texture_tint: [f32; 4],
    pub sphere_tint: [f32; 4],
    pub toon_tint: [f32; 4],
}

/// Morph offset payload across PMX 2.0 and PMX 2.1 morph kinds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MorphOffset {
    Group {
        morph_index: Option<u32>,
        rate: f32,
    },
    Vertex {
        vertex_index: u32,
        offset: [f32; 3],
    },
    Bone {
        bone_index: Option<u32>,
        translation: [f32; 3],
        rotation: [f32; 4],
    },
    Uv {
        slot: u8,
        vertex_index: u32,
        offset: [f32; 4],
    },
    Material(Box<MaterialMorphOffset>),
    Flip {
        morph_index: Option<u32>,
        rate: f32,
    },
    Impulse {
        rigid_body_index: Option<u32>,
        local_flag: u8,
        velocity: [f32; 3],
        torque: [f32; 3],
    },
}

/// PMX morph definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Morph {
    pub name: String,
    pub name_en: String,
    pub panel: MorphPanel,
    pub kind_id: u8,
    pub offsets: Vec<MorphOffset>,
}

/// Item contained in a PMX display frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayFrameItem {
    Bone(Option<u32>),
    Morph(Option<u32>),
}

/// PMX display frame grouping bones or morphs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayFrame {
    pub name: String,
    pub name_en: String,
    pub is_special: bool,
    pub items: Vec<DisplayFrameItem>,
}

/// Collision shape of an MMD rigid body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RigidBodyShape {
    Sphere,
    Box,
    Capsule,
}

/// Physics simulation mode of an MMD rigid body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RigidBodyMode {
    /// Follows its parent bone strictly (kinematic collider).
    Static,
    /// Simulated freely by physics.
    Dynamic,
    /// Simulated by physics with position aligned back to its parent bone.
    BoneAligned,
}

/// MMD rigid body definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigidBody {
    pub name: String,
    pub name_en: String,
    pub bone_index: Option<u32>,
    pub group: u8,
    pub non_collision_mask: u16,
    pub shape: RigidBodyShape,
    pub size: [f32; 3],
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub mass: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub restitution: f32,
    pub friction: f32,
    pub mode: RigidBodyMode,
}

/// Joint kind across PMX 2.0 (`Spring6Dof`) and PMX 2.1 extended joints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JointKind {
    Spring6Dof,
    Basic6Dof,
    PointToPoint,
    ConeTwist,
    Slider,
    Hinge,
}

/// MMD 6-DOF spring joint (or PMX 2.1 extended joint) connecting two rigid bodies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    pub name_en: String,
    pub kind: JointKind,
    pub rigid_body_a: Option<u32>,
    pub rigid_body_b: Option<u32>,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub translation_lower: [f32; 3],
    pub translation_upper: [f32; 3],
    pub rotation_lower: [f32; 3],
    pub rotation_upper: [f32; 3],
    pub spring_translation: [f32; 3],
    pub spring_rotation: [f32; 3],
}

/// Compact summary counts for a parsed PMX model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PmxSummary {
    pub version: f32,
    pub name: String,
    pub name_en: String,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub texture_count: usize,
    pub material_count: usize,
    pub bone_count: usize,
    pub morph_count: usize,
    pub display_frame_count: usize,
    pub rigid_body_count: usize,
    pub joint_count: usize,
    pub trailing_bytes: usize,
}

/// Complete parsed PMX 2.0 / 2.1 model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PmxModel {
    pub header: PmxHeader,
    pub name: String,
    pub name_en: String,
    pub comment: String,
    pub comment_en: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub textures: Vec<String>,
    pub materials: Vec<Material>,
    pub bones: Vec<Bone>,
    pub morphs: Vec<Morph>,
    pub display_frames: Vec<DisplayFrame>,
    pub rigid_bodies: Vec<RigidBody>,
    pub joints: Vec<Joint>,
    pub trailing_bytes: usize,
}

impl PmxModel {
    /// Returns a compact summary suitable for logging or catalog indexing.
    #[must_use]
    pub fn summary(&self) -> PmxSummary {
        PmxSummary {
            version: self.header.version,
            name: self.name.clone(),
            name_en: self.name_en.clone(),
            vertex_count: self.vertices.len(),
            triangle_count: self.indices.len() / 3,
            texture_count: self.textures.len(),
            material_count: self.materials.len(),
            bone_count: self.bones.len(),
            morph_count: self.morphs.len(),
            display_frame_count: self.display_frames.len(),
            rigid_body_count: self.rigid_bodies.len(),
            joint_count: self.joints.len(),
            trailing_bytes: self.trailing_bytes,
        }
    }

    /// Validates all non-null table references across indices, materials, bones,
    /// morphs, display frames, rigid bodies, and joints.
    pub fn validate_references(&self) -> Result<(), PmxError> {
        let check_opt =
            |field: &'static str, idx: Option<u32>, len: usize| -> Result<(), PmxError> {
                if let Some(i) = idx {
                    let i = i as usize;
                    if i >= len {
                        return Err(PmxError::ReferenceOutOfRange {
                            field,
                            index: i,
                            len,
                        });
                    }
                }
                Ok(())
            };

        let vlen = self.vertices.len();
        let tlen = self.textures.len();
        let mlen = self.materials.len();
        let blen = self.bones.len();
        let rlen = self.rigid_bodies.len();
        let morph_len = self.morphs.len();

        for &idx in &self.indices {
            if (idx as usize) >= vlen {
                return Err(PmxError::ReferenceOutOfRange {
                    field: "triangle_index",
                    index: idx as usize,
                    len: vlen,
                });
            }
        }

        for mat in &self.materials {
            check_opt("material.texture_index", mat.texture_index, tlen)?;
            check_opt(
                "material.sphere_texture_index",
                mat.sphere_texture_index,
                tlen,
            )?;
            if let ToonMode::SharedTexture(idx) = mat.toon_mode {
                check_opt("material.toon_texture_index", idx, tlen)?;
            }
        }

        for v in &self.vertices {
            match &v.weight_deform {
                WeightDeform::Bdef1 { bone0 } => {
                    check_opt("vertex.bdef1.bone0", *bone0, blen)?;
                }
                WeightDeform::Bdef2 { bone0, bone1, .. }
                | WeightDeform::Sdef { bone0, bone1, .. } => {
                    check_opt("vertex.bone0", *bone0, blen)?;
                    check_opt("vertex.bone1", *bone1, blen)?;
                }
                WeightDeform::Bdef4 { bones, .. } | WeightDeform::Qdef { bones, .. } => {
                    for bone in bones {
                        check_opt("vertex.bone", *bone, blen)?;
                    }
                }
            }
        }

        for bone in &self.bones {
            check_opt("bone.parent_index", bone.parent_index, blen)?;
            if let BoneTail::Bone(idx) = bone.tail {
                check_opt("bone.tail", idx, blen)?;
            }
            if let Some(inherit) = bone.inherit {
                check_opt("bone.inherit.parent_index", inherit.parent_index, blen)?;
            }
            if let Some(ik) = &bone.ik {
                check_opt("bone.ik.target_index", ik.target_index, blen)?;
                for link in &ik.links {
                    check_opt("bone.ik.link.bone_index", link.bone_index, blen)?;
                }
            }
        }

        for morph in &self.morphs {
            for offset in &morph.offsets {
                match offset {
                    MorphOffset::Group { morph_index, .. }
                    | MorphOffset::Flip { morph_index, .. } => {
                        check_opt("morph.group.morph_index", *morph_index, morph_len)?;
                    }
                    MorphOffset::Vertex { vertex_index, .. }
                    | MorphOffset::Uv { vertex_index, .. } => {
                        if (*vertex_index as usize) >= vlen {
                            return Err(PmxError::ReferenceOutOfRange {
                                field: "morph.vertex_index",
                                index: *vertex_index as usize,
                                len: vlen,
                            });
                        }
                    }
                    MorphOffset::Bone { bone_index, .. } => {
                        check_opt("morph.bone_index", *bone_index, blen)?;
                    }
                    MorphOffset::Material(m) => {
                        check_opt("morph.material_index", m.material_index, mlen)?;
                    }
                    MorphOffset::Impulse {
                        rigid_body_index, ..
                    } => {
                        check_opt("morph.rigid_body_index", *rigid_body_index, rlen)?;
                    }
                }
            }
        }

        for frame in &self.display_frames {
            for item in &frame.items {
                match *item {
                    DisplayFrameItem::Bone(idx) => {
                        check_opt("display_frame.bone_index", idx, blen)?;
                    }
                    DisplayFrameItem::Morph(idx) => {
                        check_opt("display_frame.morph_index", idx, morph_len)?;
                    }
                }
            }
        }

        for body in &self.rigid_bodies {
            check_opt("rigid_body.bone_index", body.bone_index, blen)?;
        }

        for joint in &self.joints {
            check_opt("joint.rigid_body_a", joint.rigid_body_a, rlen)?;
            check_opt("joint.rigid_body_b", joint.rigid_body_b, rlen)?;
        }

        Ok(())
    }
}

/// Parses a PMX 2.0 or 2.1 binary buffer using [`PmxLimits::default`].
pub fn parse_pmx(bytes: &[u8]) -> Result<PmxModel, PmxError> {
    parse_pmx_with_limits(bytes, PmxLimits::default())
}

/// Parses a PMX 2.0 or 2.1 binary buffer with caller-supplied safety limits.
pub fn parse_pmx_with_limits(bytes: &[u8], limits: PmxLimits) -> Result<PmxModel, PmxError> {
    if bytes.len() > limits.max_file_bytes {
        return Err(PmxError::InputTooLarge {
            actual: bytes.len(),
            limit: limits.max_file_bytes,
        });
    }

    let mut cur = Cursor::new(bytes);
    let header = parse_header(&mut cur)?;
    let globals = &header.globals;

    let name = cur.read_text(globals.encoding, limits.max_text_bytes)?;
    let name_en = cur.read_text(globals.encoding, limits.max_text_bytes)?;
    let comment = cur.read_text(globals.encoding, limits.max_text_bytes)?;
    let comment_en = cur.read_text(globals.encoding, limits.max_text_bytes)?;

    let vertices = parse_vertices(&mut cur, globals, limits)?;
    let indices = parse_indices(&mut cur, globals, limits)?;
    let textures = parse_textures(&mut cur, globals, limits)?;
    let materials = parse_materials(&mut cur, globals, limits)?;
    let bones = parse_bones(&mut cur, globals, limits)?;
    let morphs = parse_morphs(&mut cur, globals, limits)?;
    let display_frames = parse_display_frames(&mut cur, globals, limits)?;
    let rigid_bodies = parse_rigid_bodies(&mut cur, globals, limits)?;
    let joints = parse_joints(&mut cur, globals, limits)?;

    Ok(PmxModel {
        header,
        name,
        name_en,
        comment,
        comment_en,
        vertices,
        indices,
        textures,
        materials,
        bones,
        morphs,
        display_frames,
        rigid_bodies,
        joints,
        trailing_bytes: cur.remaining(),
    })
}

fn validate_index_size(field: &'static str, size: u8) -> Result<u8, PmxError> {
    match size {
        1 | 2 | 4 => Ok(size),
        _ => Err(PmxError::InvalidIndexSize { field, size }),
    }
}

fn parse_header(cur: &mut Cursor<'_>) -> Result<PmxHeader, PmxError> {
    let magic = cur.read_array::<4>()?;
    if magic != PMX_MAGIC {
        return Err(PmxError::InvalidMagic(magic));
    }

    let version = cur.read_f32()?;
    let is_2_0 = (version - 2.0).abs() < 1e-3;
    let is_2_1 = (version - 2.1).abs() < 1e-3;
    if !version.is_finite() || (!is_2_0 && !is_2_1) {
        return Err(PmxError::UnsupportedVersion(version));
    }

    let globals_len = cur.read_u8()?;
    if globals_len < 8 {
        return Err(PmxError::InvalidGlobalsLength(globals_len));
    }
    let globals_bytes = cur.read_bytes(globals_len as usize)?;

    let encoding = match globals_bytes[0] {
        0 => TextEncoding::Utf16Le,
        1 => TextEncoding::Utf8,
        other => return Err(PmxError::InvalidTextEncoding(other)),
    };

    let additional_vec4_count = globals_bytes[1];
    if additional_vec4_count > 4 {
        return Err(PmxError::InvalidAddVec4Count(additional_vec4_count));
    }

    let globals = PmxGlobals {
        encoding,
        additional_vec4_count,
        vertex_index_size: validate_index_size("vertex", globals_bytes[2])?,
        texture_index_size: validate_index_size("texture", globals_bytes[3])?,
        material_index_size: validate_index_size("material", globals_bytes[4])?,
        bone_index_size: validate_index_size("bone", globals_bytes[5])?,
        morph_index_size: validate_index_size("morph", globals_bytes[6])?,
        rigid_body_index_size: validate_index_size("rigid_body", globals_bytes[7])?,
        extra_bytes: globals_bytes[8..].to_vec(),
    };

    Ok(PmxHeader { version, globals })
}

fn parse_count(cur: &mut Cursor<'_>, field: &'static str, limit: usize) -> Result<usize, PmxError> {
    let raw = cur.read_i32()?;
    if raw < 0 {
        return Err(PmxError::NegativeCount { field, count: raw });
    }
    let count = raw.unsigned_abs() as usize;
    if count > limit {
        return Err(PmxError::LimitExceeded {
            field,
            count,
            limit,
        });
    }
    Ok(count)
}

fn parse_vertices(
    cur: &mut Cursor<'_>,
    globals: &PmxGlobals,
    limits: PmxLimits,
) -> Result<Vec<Vertex>, PmxError> {
    let count = parse_count(cur, "vertices", limits.max_vertices)?;
    let add_uvs_len = globals.additional_vec4_count as usize;
    // Minimum per-vertex byte size: pos(12)+norm(12)+uv(8)+deform(1)+edge(4)=37 bytes.
    let min_bytes = count.saturating_mul(37);
    if min_bytes > cur.remaining() {
        return Err(PmxError::UnexpectedEof {
            offset: cur.pos,
            needed: min_bytes,
            remaining: cur.remaining(),
        });
    }

    let mut vertices = Vec::with_capacity(count);
    for _ in 0..count {
        let position = cur.read_vec3()?;
        let normal = cur.read_vec3()?;
        let uv = cur.read_vec2()?;
        let mut additional_uvs = Vec::with_capacity(add_uvs_len);
        for _ in 0..add_uvs_len {
            additional_uvs.push(cur.read_vec4()?);
        }
        let weight_kind = cur.read_u8()?;
        let weight_deform = match weight_kind {
            0 => WeightDeform::Bdef1 {
                bone0: cur.read_signed_index(globals.bone_index_size)?,
            },
            1 => WeightDeform::Bdef2 {
                bone0: cur.read_signed_index(globals.bone_index_size)?,
                bone1: cur.read_signed_index(globals.bone_index_size)?,
                weight0: cur.read_f32()?,
            },
            2 => WeightDeform::Bdef4 {
                bones: [
                    cur.read_signed_index(globals.bone_index_size)?,
                    cur.read_signed_index(globals.bone_index_size)?,
                    cur.read_signed_index(globals.bone_index_size)?,
                    cur.read_signed_index(globals.bone_index_size)?,
                ],
                weights: cur.read_vec4()?,
            },
            3 => WeightDeform::Sdef {
                bone0: cur.read_signed_index(globals.bone_index_size)?,
                bone1: cur.read_signed_index(globals.bone_index_size)?,
                weight0: cur.read_f32()?,
                c: cur.read_vec3()?,
                r0: cur.read_vec3()?,
                r1: cur.read_vec3()?,
            },
            4 => WeightDeform::Qdef {
                bones: [
                    cur.read_signed_index(globals.bone_index_size)?,
                    cur.read_signed_index(globals.bone_index_size)?,
                    cur.read_signed_index(globals.bone_index_size)?,
                    cur.read_signed_index(globals.bone_index_size)?,
                ],
                weights: cur.read_vec4()?,
            },
            other => return Err(PmxError::InvalidWeightDeformType(other)),
        };
        let edge_scale = cur.read_f32()?;
        vertices.push(Vertex {
            position,
            normal,
            uv,
            additional_uvs,
            weight_deform,
            edge_scale,
        });
    }
    Ok(vertices)
}

fn parse_indices(
    cur: &mut Cursor<'_>,
    globals: &PmxGlobals,
    limits: PmxLimits,
) -> Result<Vec<u32>, PmxError> {
    let count = parse_count(cur, "indices", limits.max_indices)?;
    if count % 3 != 0 {
        return Err(PmxError::IndexCountNotTriangleMultiple(count));
    }
    let byte_len = count
        .checked_mul(globals.vertex_index_size as usize)
        .ok_or(PmxError::LimitExceeded {
            field: "indices_bytes",
            count: usize::MAX,
            limit: cur.remaining(),
        })?;
    if byte_len > cur.remaining() {
        return Err(PmxError::UnexpectedEof {
            offset: cur.pos,
            needed: byte_len,
            remaining: cur.remaining(),
        });
    }

    let mut indices = Vec::with_capacity(count);
    for _ in 0..count {
        indices.push(cur.read_vertex_index("triangle_indices", globals.vertex_index_size)?);
    }
    Ok(indices)
}

fn parse_textures(
    cur: &mut Cursor<'_>,
    globals: &PmxGlobals,
    limits: PmxLimits,
) -> Result<Vec<String>, PmxError> {
    let count = parse_count(cur, "textures", limits.max_textures)?;
    let mut textures = Vec::with_capacity(count.min(cur.remaining() / 4));
    for _ in 0..count {
        textures.push(cur.read_text(globals.encoding, limits.max_text_bytes)?);
    }
    Ok(textures)
}

fn parse_materials(
    cur: &mut Cursor<'_>,
    globals: &PmxGlobals,
    limits: PmxLimits,
) -> Result<Vec<Material>, PmxError> {
    let count = parse_count(cur, "materials", limits.max_materials)?;
    let mut materials = Vec::with_capacity(count.min(cur.remaining() / 64));
    for _ in 0..count {
        let name = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let name_en = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let diffuse = cur.read_vec4()?;
        let specular = cur.read_vec3()?;
        let specularity = cur.read_f32()?;
        let ambient = cur.read_vec3()?;
        let draw_flags = DrawFlags(cur.read_u8()?);
        let edge_color = cur.read_vec4()?;
        let edge_scale = cur.read_f32()?;
        let texture_index = cur.read_signed_index(globals.texture_index_size)?;
        let sphere_texture_index = cur.read_signed_index(globals.texture_index_size)?;
        let sphere_mode = match cur.read_u8()? {
            0 => SphereMode::Disabled,
            1 => SphereMode::Multiply,
            2 => SphereMode::Add,
            3 => SphereMode::SubTexture,
            other => return Err(PmxError::InvalidSphereMode(other)),
        };
        let toon_mode = match cur.read_u8()? {
            0 => ToonMode::SharedTexture(cur.read_signed_index(globals.texture_index_size)?),
            1 => ToonMode::InternalToon(cur.read_u8()?),
            other => return Err(PmxError::InvalidToonMode(other)),
        };
        let memo = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let raw_surface = cur.read_i32()?;
        if raw_surface < 0 {
            return Err(PmxError::NegativeCount {
                field: "material.surface_count",
                count: raw_surface,
            });
        }
        let surface_count = raw_surface.unsigned_abs();
        materials.push(Material {
            name,
            name_en,
            diffuse,
            specular,
            specularity,
            ambient,
            draw_flags,
            edge_color,
            edge_scale,
            texture_index,
            sphere_texture_index,
            sphere_mode,
            toon_mode,
            memo,
            surface_count,
        });
    }
    Ok(materials)
}

fn parse_bones(
    cur: &mut Cursor<'_>,
    globals: &PmxGlobals,
    limits: PmxLimits,
) -> Result<Vec<Bone>, PmxError> {
    let count = parse_count(cur, "bones", limits.max_bones)?;
    let mut bones = Vec::with_capacity(count.min(cur.remaining() / 24));
    for _ in 0..count {
        let name = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let name_en = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let position = cur.read_vec3()?;
        let parent_index = cur.read_signed_index(globals.bone_index_size)?;
        let transform_level = cur.read_i32()?;
        let flags = BoneFlags(cur.read_u16()?);

        let tail = if flags.contains(BoneFlags::TAIL_IS_BONE) {
            BoneTail::Bone(cur.read_signed_index(globals.bone_index_size)?)
        } else {
            BoneTail::Offset(cur.read_vec3()?)
        };

        let inherit = if flags.contains(BoneFlags::INHERIT_ROTATION)
            || flags.contains(BoneFlags::INHERIT_TRANSLATION)
        {
            Some(BoneInherit {
                parent_index: cur.read_signed_index(globals.bone_index_size)?,
                ratio: cur.read_f32()?,
            })
        } else {
            None
        };

        let fixed_axis = if flags.contains(BoneFlags::FIXED_AXIS) {
            Some(cur.read_vec3()?)
        } else {
            None
        };

        let local_axis = if flags.contains(BoneFlags::LOCAL_AXIS) {
            Some(LocalAxis {
                x_axis: cur.read_vec3()?,
                z_axis: cur.read_vec3()?,
            })
        } else {
            None
        };

        let external_parent_key = if flags.contains(BoneFlags::EXTERNAL_PARENT) {
            Some(cur.read_i32()?)
        } else {
            None
        };

        let ik = if flags.contains(BoneFlags::IK) {
            let target_index = cur.read_signed_index(globals.bone_index_size)?;
            let loop_count = cur.read_i32()?;
            let limit_radian = cur.read_f32()?;
            let link_count = parse_count(cur, "bone.ik.links", limits.max_ik_links)?;
            let mut links = Vec::with_capacity(link_count);
            for _ in 0..link_count {
                let bone_index = cur.read_signed_index(globals.bone_index_size)?;
                let has_limit = cur.read_u8()?;
                let limits_pair = if has_limit != 0 {
                    Some(AngleLimits {
                        lower: cur.read_vec3()?,
                        upper: cur.read_vec3()?,
                    })
                } else {
                    None
                };
                links.push(IkLink {
                    bone_index,
                    limits: limits_pair,
                });
            }
            Some(BoneIk {
                target_index,
                loop_count,
                limit_radian,
                links,
            })
        } else {
            None
        };

        bones.push(Bone {
            name,
            name_en,
            position,
            parent_index,
            transform_level,
            flags,
            tail,
            inherit,
            fixed_axis,
            local_axis,
            external_parent_key,
            ik,
        });
    }
    Ok(bones)
}

fn parse_morphs(
    cur: &mut Cursor<'_>,
    globals: &PmxGlobals,
    limits: PmxLimits,
) -> Result<Vec<Morph>, PmxError> {
    let count = parse_count(cur, "morphs", limits.max_morphs)?;
    let mut morphs = Vec::with_capacity(count.min(cur.remaining() / 16));
    let mut total_offsets: usize = 0;

    for _ in 0..count {
        let name = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let name_en = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let panel = MorphPanel::from_raw(cur.read_u8()?);
        let kind_id = cur.read_u8()?;
        let offset_count = parse_count(cur, "morph.offsets", limits.max_morph_offsets)?;

        total_offsets = total_offsets
            .checked_add(offset_count)
            .ok_or(PmxError::LimitExceeded {
                field: "morph.total_offsets",
                count: usize::MAX,
                limit: limits.max_morph_offsets,
            })?;
        if total_offsets > limits.max_morph_offsets {
            return Err(PmxError::LimitExceeded {
                field: "morph.total_offsets",
                count: total_offsets,
                limit: limits.max_morph_offsets,
            });
        }

        let min_stride = match kind_id {
            0 | 9 => globals.morph_index_size as usize + 4,
            1 => globals.vertex_index_size as usize + 12,
            2 => globals.bone_index_size as usize + 28,
            3..=7 => globals.vertex_index_size as usize + 16,
            8 => globals.material_index_size as usize + 113,
            10 => globals.rigid_body_index_size as usize + 25,
            other => return Err(PmxError::InvalidMorphKind(other)),
        };
        let min_bytes = offset_count
            .checked_mul(min_stride)
            .ok_or(PmxError::LimitExceeded {
                field: "morph.offsets_bytes",
                count: usize::MAX,
                limit: cur.remaining(),
            })?;
        if min_bytes > cur.remaining() {
            return Err(PmxError::UnexpectedEof {
                offset: cur.pos,
                needed: min_bytes,
                remaining: cur.remaining(),
            });
        }

        let mut offsets = Vec::with_capacity(offset_count);
        for _ in 0..offset_count {
            let offset = match kind_id {
                0 => MorphOffset::Group {
                    morph_index: cur.read_signed_index(globals.morph_index_size)?,
                    rate: cur.read_f32()?,
                },
                1 => MorphOffset::Vertex {
                    vertex_index: cur
                        .read_vertex_index("morph.vertex_index", globals.vertex_index_size)?,
                    offset: cur.read_vec3()?,
                },
                2 => MorphOffset::Bone {
                    bone_index: cur.read_signed_index(globals.bone_index_size)?,
                    translation: cur.read_vec3()?,
                    rotation: cur.read_vec4()?,
                },
                3..=7 => MorphOffset::Uv {
                    slot: kind_id - 3,
                    vertex_index: cur
                        .read_vertex_index("morph.uv.vertex_index", globals.vertex_index_size)?,
                    offset: cur.read_vec4()?,
                },
                8 => MorphOffset::Material(Box::new(MaterialMorphOffset {
                    material_index: cur.read_signed_index(globals.material_index_size)?,
                    operation: cur.read_u8()?,
                    diffuse: cur.read_vec4()?,
                    specular: cur.read_vec3()?,
                    specularity: cur.read_f32()?,
                    ambient: cur.read_vec3()?,
                    edge_color: cur.read_vec4()?,
                    edge_size: cur.read_f32()?,
                    texture_tint: cur.read_vec4()?,
                    sphere_tint: cur.read_vec4()?,
                    toon_tint: cur.read_vec4()?,
                })),
                9 => MorphOffset::Flip {
                    morph_index: cur.read_signed_index(globals.morph_index_size)?,
                    rate: cur.read_f32()?,
                },
                10 => MorphOffset::Impulse {
                    rigid_body_index: cur.read_signed_index(globals.rigid_body_index_size)?,
                    local_flag: cur.read_u8()?,
                    velocity: cur.read_vec3()?,
                    torque: cur.read_vec3()?,
                },
                other => return Err(PmxError::InvalidMorphKind(other)),
            };
            offsets.push(offset);
        }

        morphs.push(Morph {
            name,
            name_en,
            panel,
            kind_id,
            offsets,
        });
    }

    Ok(morphs)
}

fn parse_display_frames(
    cur: &mut Cursor<'_>,
    globals: &PmxGlobals,
    limits: PmxLimits,
) -> Result<Vec<DisplayFrame>, PmxError> {
    let count = parse_count(cur, "display_frames", limits.max_display_frames)?;
    let mut frames = Vec::with_capacity(count.min(cur.remaining() / 16));
    let mut total_items: usize = 0;

    for _ in 0..count {
        let name = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let name_en = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let is_special = cur.read_u8()? != 0;
        let item_count = parse_count(cur, "display_frame.items", limits.max_display_frame_items)?;
        total_items = total_items
            .checked_add(item_count)
            .ok_or(PmxError::LimitExceeded {
                field: "display_frame.total_items",
                count: usize::MAX,
                limit: limits.max_display_frame_items,
            })?;
        if total_items > limits.max_display_frame_items {
            return Err(PmxError::LimitExceeded {
                field: "display_frame.total_items",
                count: total_items,
                limit: limits.max_display_frame_items,
            });
        }

        let mut items = Vec::with_capacity(item_count.min(cur.remaining() / 2));
        for _ in 0..item_count {
            let item = match cur.read_u8()? {
                0 => DisplayFrameItem::Bone(cur.read_signed_index(globals.bone_index_size)?),
                1 => DisplayFrameItem::Morph(cur.read_signed_index(globals.morph_index_size)?),
                other => return Err(PmxError::InvalidDisplayFrameItemKind(other)),
            };
            items.push(item);
        }

        frames.push(DisplayFrame {
            name,
            name_en,
            is_special,
            items,
        });
    }

    Ok(frames)
}

fn parse_rigid_bodies(
    cur: &mut Cursor<'_>,
    globals: &PmxGlobals,
    limits: PmxLimits,
) -> Result<Vec<RigidBody>, PmxError> {
    let count = parse_count(cur, "rigid_bodies", limits.max_rigid_bodies)?;
    let mut bodies = Vec::with_capacity(count.min(cur.remaining() / 64));

    for _ in 0..count {
        let name = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let name_en = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let bone_index = cur.read_signed_index(globals.bone_index_size)?;
        let group = cur.read_u8()?;
        let non_collision_mask = cur.read_u16()?;
        let shape = match cur.read_u8()? {
            0 => RigidBodyShape::Sphere,
            1 => RigidBodyShape::Box,
            2 => RigidBodyShape::Capsule,
            other => return Err(PmxError::InvalidRigidBodyShape(other)),
        };
        let size = cur.read_vec3()?;
        let position = cur.read_vec3()?;
        let rotation = cur.read_vec3()?;
        let mass = cur.read_f32()?;
        let linear_damping = cur.read_f32()?;
        let angular_damping = cur.read_f32()?;
        let restitution = cur.read_f32()?;
        let friction = cur.read_f32()?;
        let mode = match cur.read_u8()? {
            0 => RigidBodyMode::Static,
            1 => RigidBodyMode::Dynamic,
            2 => RigidBodyMode::BoneAligned,
            other => return Err(PmxError::InvalidRigidBodyMode(other)),
        };

        bodies.push(RigidBody {
            name,
            name_en,
            bone_index,
            group,
            non_collision_mask,
            shape,
            size,
            position,
            rotation,
            mass,
            linear_damping,
            angular_damping,
            restitution,
            friction,
            mode,
        });
    }

    Ok(bodies)
}

fn parse_joints(
    cur: &mut Cursor<'_>,
    globals: &PmxGlobals,
    limits: PmxLimits,
) -> Result<Vec<Joint>, PmxError> {
    let count = parse_count(cur, "joints", limits.max_joints)?;
    let mut joints = Vec::with_capacity(count.min(cur.remaining() / 80));

    for _ in 0..count {
        let name = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let name_en = cur.read_text(globals.encoding, limits.max_text_bytes)?;
        let kind = match cur.read_u8()? {
            0 => JointKind::Spring6Dof,
            1 => JointKind::Basic6Dof,
            2 => JointKind::PointToPoint,
            3 => JointKind::ConeTwist,
            4 => JointKind::Slider,
            5 => JointKind::Hinge,
            other => return Err(PmxError::InvalidJointKind(other)),
        };
        let rigid_body_a = cur.read_signed_index(globals.rigid_body_index_size)?;
        let rigid_body_b = cur.read_signed_index(globals.rigid_body_index_size)?;
        let position = cur.read_vec3()?;
        let rotation = cur.read_vec3()?;
        let translation_lower = cur.read_vec3()?;
        let translation_upper = cur.read_vec3()?;
        let rotation_lower = cur.read_vec3()?;
        let rotation_upper = cur.read_vec3()?;
        let spring_translation = cur.read_vec3()?;
        let spring_rotation = cur.read_vec3()?;

        joints.push(Joint {
            name,
            name_en,
            kind,
            rigid_body_a,
            rigid_body_b,
            position,
            rotation,
            translation_lower,
            translation_upper,
            rotation_lower,
            rotation_upper,
            spring_translation,
            spring_rotation,
        });
    }

    Ok(joints)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    const fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], PmxError> {
        let end = self.pos.checked_add(len).ok_or(PmxError::UnexpectedEof {
            offset: self.pos,
            needed: len,
            remaining: self.remaining(),
        })?;
        if end > self.bytes.len() {
            return Err(PmxError::UnexpectedEof {
                offset: self.pos,
                needed: len,
                remaining: self.remaining(),
            });
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], PmxError> {
        let slice = self.read_bytes(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    fn read_u8(&mut self) -> Result<u8, PmxError> {
        Ok(self.read_array::<1>()?[0])
    }

    fn read_i8(&mut self) -> Result<i8, PmxError> {
        Ok(i8::from_le_bytes(self.read_array::<1>()?))
    }

    fn read_u16(&mut self) -> Result<u16, PmxError> {
        Ok(u16::from_le_bytes(self.read_array::<2>()?))
    }

    fn read_i16(&mut self) -> Result<i16, PmxError> {
        Ok(i16::from_le_bytes(self.read_array::<2>()?))
    }

    fn read_i32(&mut self) -> Result<i32, PmxError> {
        Ok(i32::from_le_bytes(self.read_array::<4>()?))
    }

    fn read_f32(&mut self) -> Result<f32, PmxError> {
        Ok(f32::from_le_bytes(self.read_array::<4>()?))
    }

    fn read_vec2(&mut self) -> Result<[f32; 2], PmxError> {
        Ok([self.read_f32()?, self.read_f32()?])
    }

    fn read_vec3(&mut self) -> Result<[f32; 3], PmxError> {
        Ok([self.read_f32()?, self.read_f32()?, self.read_f32()?])
    }

    fn read_vec4(&mut self) -> Result<[f32; 4], PmxError> {
        Ok([
            self.read_f32()?,
            self.read_f32()?,
            self.read_f32()?,
            self.read_f32()?,
        ])
    }

    fn read_vertex_index(&mut self, field: &'static str, size: u8) -> Result<u32, PmxError> {
        match size {
            1 => Ok(u32::from(self.read_u8()?)),
            2 => Ok(u32::from(self.read_u16()?)),
            4 => {
                let raw = self.read_i32()?;
                if raw < 0 {
                    return Err(PmxError::NegativeVertexIndex { field, value: raw });
                }
                Ok(raw.unsigned_abs())
            }
            _ => Err(PmxError::InvalidIndexSize { field, size }),
        }
    }

    fn read_signed_index(&mut self, size: u8) -> Result<Option<u32>, PmxError> {
        let raw = match size {
            1 => i32::from(self.read_i8()?),
            2 => i32::from(self.read_i16()?),
            4 => self.read_i32()?,
            _ => {
                return Err(PmxError::InvalidIndexSize {
                    field: "signed",
                    size,
                });
            }
        };
        if raw < 0 {
            Ok(None)
        } else {
            Ok(u32::try_from(raw).ok())
        }
    }

    fn read_text(&mut self, encoding: TextEncoding, max_bytes: usize) -> Result<String, PmxError> {
        let start = self.pos;
        let len = parse_count(self, "text_bytes", max_bytes)?;
        let raw = self.read_bytes(len)?;
        match encoding {
            TextEncoding::Utf8 => {
                std::str::from_utf8(raw)
                    .map(str::to_owned)
                    .map_err(|err| PmxError::InvalidUtf8 {
                        offset: start,
                        detail: err.to_string(),
                    })
            }
            TextEncoding::Utf16Le => {
                if !raw.len().is_multiple_of(2) {
                    return Err(PmxError::InvalidUtf16 {
                        offset: start,
                        detail: format!("odd byte length {}", raw.len()),
                    });
                }
                let units: Vec<u16> = raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&pair| u16::from_le_bytes(pair))
                    .collect();
                String::from_utf16(&units).map_err(|err| PmxError::InvalidUtf16 {
                    offset: start,
                    detail: err.to_string(),
                })
            }
        }
    }
}

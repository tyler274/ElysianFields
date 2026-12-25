//! Declarative Scene Studio document model, structural validator, and deterministic digest.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::scripting::{SceneScriptGraph, ScriptValidationReport, validate_script_graph};

/// Current supported schema version for [`EfSceneDoc`].
pub const SCENE_DOC_SCHEMA_VERSION: u32 = 1;

/// Maximum allowed deviation of a quaternion's Euclidean norm from `1.0`.
pub const QUAT_NORM_EPSILON: f32 = 1e-3;

/// Deterministic 3D transform with explicit XYZW quaternion rotation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform3D {
    /// Local translation `[x, y, z]`.
    pub translation: [f32; 3],
    /// Local unit quaternion rotation `[x, y, z, w]`.
    pub rotation_xyzw: [f32; 4],
    /// Local positive scale `[sx, sy, sz]`.
    pub scale: [f32; 3],
}

impl Transform3D {
    /// Returns the identity transform at the origin with unit scale.
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            translation: [0.0, 0.0, 0.0],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        }
    }

    /// Validates that all components are finite, scale is strictly positive,
    /// and the quaternion norm is within `1.0 ± QUAT_NORM_EPSILON`.
    pub fn validate(&self) -> Result<(), String> {
        if !self.translation.iter().all(|v| v.is_finite()) {
            return Err("translation contains non-finite component".to_owned());
        }
        if !self.rotation_xyzw.iter().all(|v| v.is_finite()) {
            return Err("rotation_xyzw contains non-finite component".to_owned());
        }
        if !self.scale.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err("scale must contain finite strictly positive components".to_owned());
        }
        let norm_sq: f32 = self.rotation_xyzw.iter().map(|v| v * v).sum();
        let norm = norm_sq.sqrt();
        if (norm - 1.0).abs() > QUAT_NORM_EPSILON {
            return Err(format!(
                "rotation_xyzw norm {norm:.6} is outside 1.0 +/- {QUAT_NORM_EPSILON}"
            ));
        }
        Ok(())
    }
}

impl Default for Transform3D {
    fn default() -> Self {
        Self::identity()
    }
}

/// Semantic category of a node in an [`EfSceneDoc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum NodeKind {
    /// Root container for a stage or arena.
    StageRoot,
    /// Static or interactive tabletop prop.
    TabletopProp,
    /// Animated or posed character actor.
    CharacterActor,
    /// Camera rail or framing rig.
    CameraRig,
    /// Light source fixture.
    LightFixture,
    /// Anchor point for spawned visual effects.
    VfxAnchor,
    /// Spatial or non-spatial audio emitter.
    AudioEmitter,
    /// Invisible spatial trigger volume.
    TriggerVolume,
}

/// Visibility policy for a [`SceneNode`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum VisibilityMode {
    /// Visible in runtime and studio previews.
    #[default]
    Visible,
    /// Hidden in both runtime and studio previews.
    Hidden,
    /// Visible only inside authoring tools.
    EditorOnly,
}

/// Typed property value attached to a [`SceneNode`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PropertyValue {
    /// Boolean flag value.
    Bool(bool),
    /// Signed 64-bit integer value.
    Int(i64),
    /// Floating-point scalar value.
    Float(f64),
    /// UTF-8 text value.
    Text(String),
    /// Three-component vector value.
    Vec3([f32; 3]),
    /// Four-component linear RGBA color value.
    ColorRgba([f32; 4]),
}

/// Single node in a declarative scene hierarchy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneNode {
    /// Unique identifier within its parent [`EfSceneDoc`].
    pub id: String,
    /// Human-readable display label.
    pub name: String,
    /// Optional parent node identifier.
    pub parent_id: Option<String>,
    /// Semantic kind of this node.
    pub kind: NodeKind,
    /// Local transform relative to parent (or world origin when unparented).
    pub transform: Transform3D,
    /// Optional logical asset reference key.
    pub asset_ref: Option<String>,
    /// Free-form classification tags.
    pub tags: Vec<String>,
    /// Deterministic key-value metadata map.
    pub properties: BTreeMap<String, PropertyValue>,
    /// Visibility setting for this node.
    pub visibility: VisibilityMode,
}

impl SceneNode {
    /// Constructs a new node with identity transform, empty metadata, and [`VisibilityMode::Visible`].
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: NodeKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            parent_id: None,
            kind,
            transform: Transform3D::identity(),
            asset_ref: None,
            tags: Vec::new(),
            properties: BTreeMap::new(),
            visibility: VisibilityMode::Visible,
        }
    }
}

/// Complete declarative Scene Studio document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EfSceneDoc {
    /// Document schema version.
    pub schema_version: u32,
    /// Stable identifier for this scene.
    pub scene_id: String,
    /// Display title of this scene.
    pub title: String,
    /// Ordered list of nodes in this scene.
    pub nodes: Vec<SceneNode>,
    /// Optional typed script graph attached to this scene.
    pub script_graph: Option<SceneScriptGraph>,
}

impl EfSceneDoc {
    /// Constructs a new empty scene document at [`SCENE_DOC_SCHEMA_VERSION`].
    #[must_use]
    pub fn new(scene_id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            schema_version: SCENE_DOC_SCHEMA_VERSION,
            scene_id: scene_id.into(),
            title: title.into(),
            nodes: Vec::new(),
            script_graph: None,
        }
    }

    /// Finds a node by ID.
    #[must_use]
    pub fn find_node(&self, node_id: &str) -> Option<&SceneNode> {
        self.nodes.iter().find(|n| n.id == node_id)
    }

    /// Finds a mutable node by ID.
    pub fn find_node_mut(&mut self, node_id: &str) -> Option<&mut SceneNode> {
        self.nodes.iter_mut().find(|n| n.id == node_id)
    }
}

impl Default for EfSceneDoc {
    fn default() -> Self {
        Self::new("untitled-scene", "Untitled Scene")
    }
}

/// Individual validation finding emitted by [`validate_scene_doc`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneValidationIssue {
    /// Stable machine-readable issue code.
    pub code: String,
    /// Optional node ID associated with the issue.
    pub node_id: Option<String>,
    /// Human-readable description.
    pub message: String,
}

impl SceneValidationIssue {
    fn new(code: &str, node_id: Option<&str>, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            node_id: node_id.map(str::to_owned),
            message: message.into(),
        }
    }
}

/// Outcome of validating an [`EfSceneDoc`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneValidationReport {
    /// `true` when zero scene issues were found and any embedded script graph is valid.
    pub valid: bool,
    /// Structural scene document issues.
    pub issues: Vec<SceneValidationIssue>,
    /// Embedded script graph report when `script_graph` is `Some`.
    pub script_report: Option<ScriptValidationReport>,
}

impl SceneValidationReport {
    /// Returns `true` when the document and embedded script graph passed validation.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.valid
    }
}

/// Validates node IDs, parent references, parent cycles, transforms, and optional script graph.
#[must_use]
pub fn validate_scene_doc(doc: &EfSceneDoc) -> SceneValidationReport {
    let mut issues = Vec::new();
    let mut by_id: BTreeMap<&str, &SceneNode> = BTreeMap::new();

    if doc.scene_id.trim().is_empty() {
        issues.push(SceneValidationIssue::new(
            "empty_scene_id",
            None,
            "scene_id must not be empty",
        ));
    }

    for node in &doc.nodes {
        if node.id.trim().is_empty() {
            issues.push(SceneValidationIssue::new(
                "empty_node_id",
                None,
                "node id must not be empty",
            ));
            continue;
        }
        if by_id.insert(node.id.as_str(), node).is_some() {
            issues.push(SceneValidationIssue::new(
                "duplicate_node_id",
                Some(&node.id),
                format!("duplicate node id '{}'", node.id),
            ));
        }
        if let Err(reason) = node.transform.validate() {
            issues.push(SceneValidationIssue::new(
                "invalid_transform",
                Some(&node.id),
                format!("node '{}' has invalid transform: {reason}", node.id),
            ));
        }
    }

    // Dangling parent references.
    for node in &doc.nodes {
        if let Some(parent_id) = &node.parent_id {
            if parent_id == &node.id {
                issues.push(SceneValidationIssue::new(
                    "parent_cycle",
                    Some(&node.id),
                    format!("node '{}' cannot be its own parent", node.id),
                ));
            } else if !by_id.contains_key(parent_id.as_str()) {
                issues.push(SceneValidationIssue::new(
                    "dangling_parent",
                    Some(&node.id),
                    format!(
                        "node '{}' references missing parent '{}'",
                        node.id, parent_id
                    ),
                ));
            }
        }
    }

    // Parent hierarchy cycle detection (deterministic sorted node order).
    let mut reported_cycle_nodes: BTreeSet<String> = BTreeSet::new();
    for &start_id in by_id.keys() {
        if reported_cycle_nodes.contains(start_id) {
            continue;
        }
        let mut path: Vec<&str> = Vec::new();
        let mut on_path: BTreeMap<&str, usize> = BTreeMap::new();
        let mut cursor = Some(start_id);

        while let Some(current) = cursor {
            if let Some(&cycle_start) = on_path.get(current) {
                let cycle_members: Vec<&str> = path[cycle_start..].to_vec();
                let mut newly_reported = false;
                for member in &cycle_members {
                    if reported_cycle_nodes.insert((*member).to_owned()) {
                        newly_reported = true;
                    }
                }
                if newly_reported && !(cycle_members.len() == 1 && cycle_members[0] == current) {
                    issues.push(SceneValidationIssue::new(
                        "parent_cycle",
                        Some(current),
                        format!(
                            "parent hierarchy cycle detected: {}",
                            cycle_members.join(" -> ")
                        ),
                    ));
                }
                break;
            }
            if reported_cycle_nodes.contains(current) {
                break;
            }
            on_path.insert(current, path.len());
            path.push(current);
            cursor = by_id
                .get(current)
                .and_then(|node| node.parent_id.as_deref())
                .filter(|parent| *parent != current && by_id.contains_key(parent));
        }
    }

    let script_report = doc.script_graph.as_ref().map(validate_script_graph);
    let script_valid = script_report.as_ref().is_none_or(|r| r.valid);
    let valid = issues.is_empty() && script_valid;

    SceneValidationReport {
        valid,
        issues,
        script_report,
    }
}

/// Computes a deterministic 64-bit FNV-1a digest over the canonical serialized JSON of `doc`.
#[must_use]
pub fn compute_scene_digest(doc: &EfSceneDoc) -> u64 {
    match serde_json::to_vec(doc) {
        Ok(bytes) => fnv1a_64(&bytes),
        Err(err) => fnv1a_64(format!("non-serializable:{err}").as_bytes()),
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    let mut hash = OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

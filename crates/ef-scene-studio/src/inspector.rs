//! Deterministic hierarchy inspector snapshot with validation diagnostics and scene digest.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::scene_doc::{
    EfSceneDoc, NodeKind, PropertyValue, SceneNode, SceneValidationReport, Transform3D,
    VisibilityMode, compute_scene_digest, validate_scene_doc,
};

/// Single flattened row in a deterministic DFS scene hierarchy listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HierarchyRow {
    /// Node identifier.
    pub node_id: String,
    /// Human-readable node label.
    pub name: String,
    /// Optional parent node identifier.
    pub parent_id: Option<String>,
    /// Hierarchy nesting depth (`0` for root and orphaned nodes).
    pub depth: usize,
    /// Semantic kind of this node.
    pub kind: NodeKind,
    /// Visibility setting for this node.
    pub visibility: VisibilityMode,
    /// Optional logical asset reference key.
    pub asset_ref: Option<String>,
    /// Number of tags attached to this node.
    pub tag_count: usize,
    /// Number of typed properties attached to this node.
    pub property_count: usize,
}

/// Read-only display summary of a single node property entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropertySummary {
    /// Property key name.
    pub key: String,
    /// Stable type tag (`bool`, `int`, `float`, `text`, `vec3`, `color_rgba`).
    pub value_type: String,
    /// Formatted human-readable value string.
    pub display_value: String,
}

/// Detailed inspector payload for the currently selected [`SceneNode`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SelectedNodeDetail {
    /// Node identifier.
    pub id: String,
    /// Human-readable node label.
    pub name: String,
    /// Optional parent node identifier.
    pub parent_id: Option<String>,
    /// Semantic kind of this node.
    pub kind: NodeKind,
    /// Current local transform.
    pub transform: Transform3D,
    /// Optional logical asset reference key.
    pub asset_ref: Option<String>,
    /// Free-form classification tags.
    pub tags: Vec<String>,
    /// Sorted property summaries.
    pub properties: Vec<PropertySummary>,
    /// Visibility setting for this node.
    pub visibility: VisibilityMode,
}

/// Complete deterministic inspector snapshot for an [`EfSceneDoc`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityInspectorSnapshot {
    /// Stable scene identifier.
    pub scene_id: String,
    /// Display scene title.
    pub title: String,
    /// Total node count in the document.
    pub node_count: usize,
    /// Deterministic 64-bit FNV-1a scene document digest.
    pub scene_digest: u64,
    /// Flattened hierarchy rows in deterministic sorted DFS order.
    pub hierarchy: Vec<HierarchyRow>,
    /// Detailed view of `selected_id`, if present in `doc`.
    pub selected: Option<SelectedNodeDetail>,
    /// Live validation report for `doc`.
    pub validation: SceneValidationReport,
}

/// Produces a deterministic DFS hierarchy snapshot, selected node detail, validation report,
/// and FNV-1a digest for `doc`.
#[must_use]
pub fn inspect_scene_hierarchy(
    doc: &EfSceneDoc,
    selected_id: Option<&str>,
) -> EntityInspectorSnapshot {
    let mut first_index_by_id: BTreeMap<&str, usize> = BTreeMap::new();
    for (idx, node) in doc.nodes.iter().enumerate() {
        let _existing = first_index_by_id.entry(node.id.as_str()).or_insert(idx);
    }

    let mut roots: Vec<usize> = Vec::new();
    let mut children_by_parent: BTreeMap<usize, Vec<usize>> = BTreeMap::new();

    for (idx, node) in doc.nodes.iter().enumerate() {
        let parent_idx = node
            .parent_id
            .as_deref()
            .filter(|pid| *pid != node.id.as_str())
            .and_then(|pid| first_index_by_id.get(pid).copied())
            .filter(|&pidx| pidx != idx);

        if let Some(pidx) = parent_idx {
            children_by_parent.entry(pidx).or_default().push(idx);
        } else {
            roots.push(idx);
        }
    }

    let sort_key = |idx: usize| {
        let node = &doc.nodes[idx];
        (node.id.as_str(), node.name.as_str(), idx)
    };
    roots.sort_by_key(|&idx| sort_key(idx));
    for children in children_by_parent.values_mut() {
        children.sort_by_key(|&idx| sort_key(idx));
    }

    let mut hierarchy = Vec::with_capacity(doc.nodes.len());
    let mut visited = vec![false; doc.nodes.len()];

    for root_idx in roots {
        visit_dfs(
            doc,
            root_idx,
            0,
            &children_by_parent,
            &mut visited,
            &mut hierarchy,
        );
    }

    // Ensure nodes trapped in pure multi-node parent cycles are still emitted deterministically.
    let mut remaining: Vec<usize> = visited
        .iter()
        .enumerate()
        .filter_map(|(idx, &seen)| (!seen).then_some(idx))
        .collect();
    remaining.sort_by_key(|&idx| sort_key(idx));
    for idx in remaining {
        if !visited[idx] {
            visit_dfs(
                doc,
                idx,
                0,
                &children_by_parent,
                &mut visited,
                &mut hierarchy,
            );
        }
    }

    let selected = selected_id
        .and_then(|id| doc.find_node(id))
        .map(build_selected_detail);

    EntityInspectorSnapshot {
        scene_id: doc.scene_id.clone(),
        title: doc.title.clone(),
        node_count: doc.nodes.len(),
        scene_digest: compute_scene_digest(doc),
        hierarchy,
        selected,
        validation: validate_scene_doc(doc),
    }
}

fn visit_dfs(
    doc: &EfSceneDoc,
    start_idx: usize,
    start_depth: usize,
    children_by_parent: &BTreeMap<usize, Vec<usize>>,
    visited: &mut [bool],
    out: &mut Vec<HierarchyRow>,
) {
    let mut stack: Vec<(usize, usize)> = vec![(start_idx, start_depth)];
    while let Some((idx, depth)) = stack.pop() {
        if visited.get(idx).copied().unwrap_or(true) {
            continue;
        }
        let Some(node) = doc.nodes.get(idx) else {
            continue;
        };
        visited[idx] = true;

        out.push(HierarchyRow {
            node_id: node.id.clone(),
            name: node.name.clone(),
            parent_id: node.parent_id.clone(),
            depth,
            kind: node.kind,
            visibility: node.visibility,
            asset_ref: node.asset_ref.clone(),
            tag_count: node.tags.len(),
            property_count: node.properties.len(),
        });

        if let Some(children) = children_by_parent.get(&idx) {
            let next_depth = depth.saturating_add(1);
            for &child_idx in children.iter().rev() {
                stack.push((child_idx, next_depth));
            }
        }
    }
}

fn build_selected_detail(node: &SceneNode) -> SelectedNodeDetail {
    let properties = node
        .properties
        .iter()
        .map(|(key, value)| summarize_property(key, value))
        .collect();

    SelectedNodeDetail {
        id: node.id.clone(),
        name: node.name.clone(),
        parent_id: node.parent_id.clone(),
        kind: node.kind,
        transform: node.transform,
        asset_ref: node.asset_ref.clone(),
        tags: node.tags.clone(),
        properties,
        visibility: node.visibility,
    }
}

fn summarize_property(key: &str, value: &PropertyValue) -> PropertySummary {
    let (value_type, display_value) = match value {
        PropertyValue::Bool(v) => ("bool", v.to_string()),
        PropertyValue::Int(v) => ("int", v.to_string()),
        PropertyValue::Float(v) => ("float", format!("{v}")),
        PropertyValue::Text(v) => ("text", v.clone()),
        PropertyValue::Vec3([x, y, z]) => ("vec3", format!("[{x}, {y}, {z}]")),
        PropertyValue::ColorRgba([r, g, b, a]) => {
            ("color_rgba", format!("rgba({r}, {g}, {b}, {a})"))
        }
    };
    PropertySummary {
        key: key.to_owned(),
        value_type: value_type.to_owned(),
        display_value,
    }
}

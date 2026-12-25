//! Deterministic asset snapshot reconciliation for Scene Studio hot-reload workflows.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::scene_doc::EfSceneDoc;

/// Content-addressed snapshot of a logical asset tracked for hot reload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetFileSnapshot {
    /// Logical asset path matching `SceneNode::asset_ref`.
    pub logical_path: String,
    /// Deterministic 64-bit FNV-1a content hash.
    pub content_hash_fnv1a: u64,
    /// File payload size in bytes.
    pub size_bytes: u64,
}

/// Change classification emitted when reconciling asset snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HotReloadEventKind {
    /// Logical path was not previously present in the tracker.
    Added,
    /// Logical path existed previously with a different hash or byte size.
    Modified,
    /// Logical path was previously tracked but is absent in the new snapshot list.
    Removed,
}

/// Single asset hot-reload event affecting zero or more scene nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotReloadEvent {
    /// Logical asset path that changed.
    pub logical_path: String,
    /// Kind of change detected.
    pub kind: HotReloadEventKind,
    /// Sorted node IDs whose `asset_ref` matches `logical_path`.
    pub affected_node_ids: Vec<String>,
    /// Monotonic tracker revision assigned to this change batch.
    pub revision: u64,
    /// Updated FNV-1a hash, or `None` when [`HotReloadEventKind::Removed`].
    pub new_hash: Option<u64>,
}

/// Stateful snapshot tracker driving monotonic revision bumps on real asset diffs.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HotReloadTracker {
    /// Monotonic counter incremented only when a reconciliation emits at least one event.
    pub revision: u64,
    /// Last reconciled snapshots keyed by logical path.
    pub snapshots: BTreeMap<String, AssetFileSnapshot>,
}

impl HotReloadTracker {
    /// Creates an empty tracker starting at revision `0`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            revision: 0,
            snapshots: BTreeMap::new(),
        }
    }
}

/// Diffs `snapshots` against `tracker`, bumps `tracker.revision` only when changes exist,
/// updates `tracker.snapshots`, and returns events sorted deterministically by `logical_path`.
pub fn reconcile_asset_snapshots(
    tracker: &mut HotReloadTracker,
    doc: &EfSceneDoc,
    snapshots: &[AssetFileSnapshot],
) -> Vec<HotReloadEvent> {
    let mut next_snapshots: BTreeMap<String, AssetFileSnapshot> = BTreeMap::new();
    for snapshot in snapshots {
        let _replaced = next_snapshots.insert(snapshot.logical_path.clone(), snapshot.clone());
    }

    let mut nodes_by_asset: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for node in &doc.nodes {
        if let Some(asset_ref) = node.asset_ref.as_deref() {
            nodes_by_asset
                .entry(asset_ref)
                .or_default()
                .push(node.id.clone());
        }
    }
    for ids in nodes_by_asset.values_mut() {
        ids.sort();
        ids.dedup();
    }

    let mut pending: Vec<(String, HotReloadEventKind, Option<u64>)> = Vec::new();

    for path in tracker.snapshots.keys() {
        if !next_snapshots.contains_key(path) {
            pending.push((path.clone(), HotReloadEventKind::Removed, None));
        }
    }

    for (path, next) in &next_snapshots {
        match tracker.snapshots.get(path) {
            None => {
                pending.push((
                    path.clone(),
                    HotReloadEventKind::Added,
                    Some(next.content_hash_fnv1a),
                ));
            }
            Some(prev)
                if prev.content_hash_fnv1a != next.content_hash_fnv1a
                    || prev.size_bytes != next.size_bytes =>
            {
                pending.push((
                    path.clone(),
                    HotReloadEventKind::Modified,
                    Some(next.content_hash_fnv1a),
                ));
            }
            Some(_) => {}
        }
    }

    if pending.is_empty() {
        return Vec::new();
    }

    pending.sort_by(|a, b| a.0.cmp(&b.0));
    tracker.revision = tracker.revision.saturating_add(1);
    let revision = tracker.revision;
    tracker.snapshots = next_snapshots;

    pending
        .into_iter()
        .map(|(logical_path, kind, new_hash)| {
            let affected_node_ids = nodes_by_asset
                .get(logical_path.as_str())
                .cloned()
                .unwrap_or_default();
            HotReloadEvent {
                logical_path,
                kind,
                affected_node_ids,
                revision,
                new_hash,
            }
        })
        .collect()
}

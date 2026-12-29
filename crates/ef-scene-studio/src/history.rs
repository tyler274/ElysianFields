//! Reversible declarative edit commands and bounded Undo/Redo history stack.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::SceneStudioError;
use crate::scene_doc::{
    EfSceneDoc, PropertyValue, SceneNode, Transform3D, VisibilityMode, compute_scene_digest,
};

/// Default maximum number of undo entries retained by [`SceneHistoryStack`].
pub const DEFAULT_MAX_HISTORY_DEPTH: usize = 128;

/// Declarative, serializable, reversible edit operation on an [`EfSceneDoc`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SceneEditCommand {
    /// Inserts a node at `index` (or appends when `index` is `None`).
    AddNode {
        /// Node definition to insert.
        node: SceneNode,
        /// Optional insertion index in `doc.nodes`.
        index: Option<usize>,
    },
    /// Removes an existing node that has no child references.
    RemoveNode {
        /// Identifier of the node to remove.
        node_id: String,
    },
    /// Replaces a node's local transform.
    SetTransform {
        /// Identifier of the target node.
        node_id: String,
        /// New validated local transform.
        transform: Transform3D,
    },
    /// Updates a node's display name.
    RenameNode {
        /// Identifier of the target node.
        node_id: String,
        /// New non-empty display name.
        name: String,
    },
    /// Sets or removes (`None`) a typed property on a node.
    SetProperty {
        /// Identifier of the target node.
        node_id: String,
        /// Non-empty property key.
        key: String,
        /// New value, or `None` to remove the key.
        value: Option<PropertyValue>,
    },
    /// Changes a node's parent reference while preventing dangling links and cycles.
    ReparentNode {
        /// Identifier of the target node.
        node_id: String,
        /// New parent node ID, or `None` to detach to root.
        parent_id: Option<String>,
    },
    /// Changes a node's visibility mode.
    SetVisibility {
        /// Identifier of the target node.
        node_id: String,
        /// New visibility mode.
        visibility: VisibilityMode,
    },
}

/// Paired forward and inverse commands recorded in [`SceneHistoryStack`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Forward command as originally executed.
    pub forward: SceneEditCommand,
    /// Exact inverse command restoring the prior document state.
    pub inverse: SceneEditCommand,
    /// Digest before `forward` executed.
    pub digest_before: u64,
    /// Digest after `forward` executed.
    pub digest_after: u64,
}

/// Outcome returned by [`apply_edit`], [`undo`], and [`redo`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditOutcome {
    /// Command that was applied to the document.
    pub applied_command: SceneEditCommand,
    /// Document digest prior to applying the command.
    pub digest_before: u64,
    /// Document digest after applying the command.
    pub digest_after: u64,
    /// Current undo stack depth after the operation.
    pub undo_depth: usize,
    /// Current redo stack depth after the operation.
    pub redo_depth: usize,
}

/// Bounded undo/redo stack for [`EfSceneDoc`] mutations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneHistoryStack {
    /// Recorded edits available to undo (oldest at front, newest at back).
    pub undo_stack: VecDeque<HistoryEntry>,
    /// Undone edits available to redo (most recently undone at back).
    pub redo_stack: Vec<HistoryEntry>,
    /// Maximum number of entries retained in `undo_stack`.
    pub max_depth: usize,
}

impl SceneHistoryStack {
    /// Creates an empty history stack bounded to `max_depth` undo entries.
    #[must_use]
    pub const fn new(max_depth: usize) -> Self {
        Self {
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            max_depth,
        }
    }

    /// Returns `true` when at least one undo entry is available.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Returns `true` when at least one redo entry is available.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Number of recorded undo entries.
    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    /// Number of recorded redo entries.
    #[must_use]
    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    /// Clears both undo and redo stacks.
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    fn push_undo(&mut self, entry: HistoryEntry) {
        if self.max_depth == 0 {
            return;
        }
        self.undo_stack.push_back(entry);
        while self.undo_stack.len() > self.max_depth {
            self.undo_stack.pop_front();
        }
    }
}

impl Default for SceneHistoryStack {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_HISTORY_DEPTH)
    }
}

/// Validates and applies `cmd` to `doc`, clears `redo_stack`, and pushes the reversible entry.
pub fn apply_edit(
    doc: &mut EfSceneDoc,
    history: &mut SceneHistoryStack,
    cmd: SceneEditCommand,
) -> Result<EditOutcome, SceneStudioError> {
    let digest_before = compute_scene_digest(doc);
    let inverse = execute_command(doc, &cmd)?;
    let digest_after = compute_scene_digest(doc);

    history.redo_stack.clear();
    history.push_undo(HistoryEntry {
        forward: cmd.clone(),
        inverse,
        digest_before,
        digest_after,
    });

    Ok(EditOutcome {
        applied_command: cmd,
        digest_before,
        digest_after,
        undo_depth: history.undo_len(),
        redo_depth: history.redo_len(),
    })
}

/// Undoes the most recent edit on `history` and pushes it onto `redo_stack`.
pub fn undo(
    doc: &mut EfSceneDoc,
    history: &mut SceneHistoryStack,
) -> Result<EditOutcome, SceneStudioError> {
    let Some(entry) = history.undo_stack.back().cloned() else {
        return Err(SceneStudioError::NothingToUndo);
    };
    let digest_before = compute_scene_digest(doc);
    // Validate and execute inverse before mutating the history stack.
    let _recomputed_forward = execute_command(doc, &entry.inverse)?;
    let digest_after = compute_scene_digest(doc);

    let popped = history.undo_stack.pop_back();
    if let Some(record) = popped {
        history.redo_stack.push(record);
    }

    Ok(EditOutcome {
        applied_command: entry.inverse,
        digest_before,
        digest_after,
        undo_depth: history.undo_len(),
        redo_depth: history.redo_len(),
    })
}

/// Re-applies the most recently undone edit on `history` and restores it onto `undo_stack`.
pub fn redo(
    doc: &mut EfSceneDoc,
    history: &mut SceneHistoryStack,
) -> Result<EditOutcome, SceneStudioError> {
    let Some(entry) = history.redo_stack.last().cloned() else {
        return Err(SceneStudioError::NothingToRedo);
    };
    let digest_before = compute_scene_digest(doc);
    // Validate and execute forward command before mutating the history stack.
    let _recomputed_inverse = execute_command(doc, &entry.forward)?;
    let digest_after = compute_scene_digest(doc);

    let popped = history.redo_stack.pop();
    if let Some(record) = popped {
        history.push_undo(record);
    }

    Ok(EditOutcome {
        applied_command: entry.forward,
        digest_before,
        digest_after,
        undo_depth: history.undo_len(),
        redo_depth: history.redo_len(),
    })
}

fn execute_command(
    doc: &mut EfSceneDoc,
    cmd: &SceneEditCommand,
) -> Result<SceneEditCommand, SceneStudioError> {
    match cmd {
        SceneEditCommand::AddNode { node, index } => {
            if node.id.trim().is_empty() {
                return Err(SceneStudioError::InvalidEdit {
                    reason: "node id must not be empty".to_owned(),
                });
            }
            if doc.find_node(&node.id).is_some() {
                return Err(SceneStudioError::DuplicateNodeId {
                    node_id: node.id.clone(),
                });
            }
            if let Some(parent_id) = &node.parent_id {
                if parent_id == &node.id {
                    return Err(SceneStudioError::ParentCycle {
                        node_id: node.id.clone(),
                        parent_id: parent_id.clone(),
                    });
                }
                if doc.find_node(parent_id).is_none() {
                    return Err(SceneStudioError::NodeNotFound {
                        node_id: parent_id.clone(),
                    });
                }
            }
            node.transform
                .validate()
                .map_err(|reason| SceneStudioError::InvalidTransform {
                    node_id: node.id.clone(),
                    reason,
                })?;

            let insert_at = match index {
                Some(idx) if *idx <= doc.nodes.len() => *idx,
                Some(idx) => {
                    return Err(SceneStudioError::InvalidEdit {
                        reason: format!(
                            "insert index {idx} out of bounds for {} nodes",
                            doc.nodes.len()
                        ),
                    });
                }
                None => doc.nodes.len(),
            };
            let removed_id = node.id.clone();
            doc.nodes.insert(insert_at, node.clone());
            Ok(SceneEditCommand::RemoveNode {
                node_id: removed_id,
            })
        }
        SceneEditCommand::RemoveNode { node_id } => {
            let Some(idx) = doc.nodes.iter().position(|n| n.id == *node_id) else {
                return Err(SceneStudioError::NodeNotFound {
                    node_id: node_id.clone(),
                });
            };
            if let Some(child) = doc
                .nodes
                .iter()
                .find(|n| n.parent_id.as_deref() == Some(node_id.as_str()))
            {
                return Err(SceneStudioError::InvalidEdit {
                    reason: format!(
                        "cannot remove node '{node_id}' while child '{}' references it",
                        child.id
                    ),
                });
            }
            let removed = doc.nodes.remove(idx);
            Ok(SceneEditCommand::AddNode {
                node: removed,
                index: Some(idx),
            })
        }
        SceneEditCommand::SetTransform { node_id, transform } => {
            transform
                .validate()
                .map_err(|reason| SceneStudioError::InvalidTransform {
                    node_id: node_id.clone(),
                    reason,
                })?;
            let Some(node) = doc.find_node_mut(node_id) else {
                return Err(SceneStudioError::NodeNotFound {
                    node_id: node_id.clone(),
                });
            };
            let previous = node.transform;
            node.transform = *transform;
            Ok(SceneEditCommand::SetTransform {
                node_id: node_id.clone(),
                transform: previous,
            })
        }
        SceneEditCommand::RenameNode { node_id, name } => {
            if name.trim().is_empty() {
                return Err(SceneStudioError::InvalidEdit {
                    reason: "node name must not be empty".to_owned(),
                });
            }
            let Some(node) = doc.find_node_mut(node_id) else {
                return Err(SceneStudioError::NodeNotFound {
                    node_id: node_id.clone(),
                });
            };
            let previous = std::mem::replace(&mut node.name, name.clone());
            Ok(SceneEditCommand::RenameNode {
                node_id: node_id.clone(),
                name: previous,
            })
        }
        SceneEditCommand::SetProperty {
            node_id,
            key,
            value,
        } => {
            if key.trim().is_empty() {
                return Err(SceneStudioError::InvalidEdit {
                    reason: "property key must not be empty".to_owned(),
                });
            }
            let Some(node) = doc.find_node_mut(node_id) else {
                return Err(SceneStudioError::NodeNotFound {
                    node_id: node_id.clone(),
                });
            };
            let previous = match value {
                Some(val) => node.properties.insert(key.clone(), val.clone()),
                None => node.properties.remove(key),
            };
            Ok(SceneEditCommand::SetProperty {
                node_id: node_id.clone(),
                key: key.clone(),
                value: previous,
            })
        }
        SceneEditCommand::ReparentNode { node_id, parent_id } => {
            if doc.find_node(node_id).is_none() {
                return Err(SceneStudioError::NodeNotFound {
                    node_id: node_id.clone(),
                });
            }
            if let Some(new_parent) = parent_id {
                if new_parent == node_id {
                    return Err(SceneStudioError::ParentCycle {
                        node_id: node_id.clone(),
                        parent_id: new_parent.clone(),
                    });
                }
                if doc.find_node(new_parent).is_none() {
                    return Err(SceneStudioError::NodeNotFound {
                        node_id: new_parent.clone(),
                    });
                }
                if creates_parent_cycle(doc, node_id, new_parent) {
                    return Err(SceneStudioError::ParentCycle {
                        node_id: node_id.clone(),
                        parent_id: new_parent.clone(),
                    });
                }
            }
            let Some(node) = doc.find_node_mut(node_id) else {
                return Err(SceneStudioError::NodeNotFound {
                    node_id: node_id.clone(),
                });
            };
            let previous = std::mem::replace(&mut node.parent_id, parent_id.clone());
            Ok(SceneEditCommand::ReparentNode {
                node_id: node_id.clone(),
                parent_id: previous,
            })
        }
        SceneEditCommand::SetVisibility {
            node_id,
            visibility,
        } => {
            let Some(node) = doc.find_node_mut(node_id) else {
                return Err(SceneStudioError::NodeNotFound {
                    node_id: node_id.clone(),
                });
            };
            let previous = std::mem::replace(&mut node.visibility, *visibility);
            Ok(SceneEditCommand::SetVisibility {
                node_id: node_id.clone(),
                visibility: previous,
            })
        }
    }
}

fn creates_parent_cycle(doc: &EfSceneDoc, node_id: &str, candidate_parent: &str) -> bool {
    let mut cursor = Some(candidate_parent);
    let mut visited = 0usize;
    let limit = doc.nodes.len().saturating_add(1);

    while let Some(current) = cursor {
        if current == node_id {
            return true;
        }
        visited = visited.saturating_add(1);
        if visited > limit {
            return true;
        }
        cursor = doc
            .find_node(current)
            .and_then(|node| node.parent_id.as_deref());
    }
    false
}

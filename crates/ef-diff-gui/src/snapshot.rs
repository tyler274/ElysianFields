//! Headless Bevy GUI and AccessKit tree snapshot capture and structural diffing.

use std::collections::{BTreeMap, BTreeSet};

use accesskit::Role;
use bevy::a11y::AccessibilityNode;
use bevy::prelude::{App, Entity, Name, State};
use ef_arena_ux::build_action_tooltip;
use ef_game_shell::{ActiveModeSummary, GameModeState, ShellRootNode};
use ef_mtg_rules::ActionLegality;
use ef_mtg_tutorial::GuidanceLevel;
use serde::{Deserialize, Serialize};

/// Deterministic 64-bit FNV-1a hash helper re-exported from `ef_core::digest`.
pub(crate) use ef_core::digest::fnv1a_64;

/// Canonical snapshot of a single accessible GUI node captured from a headless Bevy world.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiNodeSnapshot {
    /// Stable node identifier within the snapshot tree.
    pub node_id: String,
    /// Debug-formatted AccessKit role name (for example, `"Region"` or `"Status"`).
    pub role: String,
    /// Primary accessible label exposed to assistive technologies.
    pub label: String,
    /// Active shell mode state when this node was captured.
    pub mode_state: String,
    /// Whether this node is treated as keyboard-focusable for interaction auditing.
    pub focusable: bool,
    /// Optional contextual description, status, or guidance tooltip text.
    pub tooltip_text: Option<String>,
}

/// Deterministic snapshot of the active headless Bevy shell and AccessKit node tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiTreeSnapshot {
    /// Zero-based capture frame index within a replay trace.
    pub frame_index: usize,
    /// Active top-level shell mode name.
    pub active_mode: String,
    /// Active adaptive tutorial guidance tier name.
    pub guidance_level: String,
    /// Histogram of AccessKit roles across `nodes`.
    pub accesskit_role_counts: BTreeMap<String, usize>,
    /// Snapshot nodes sorted deterministically by `(node_id, role, label)`.
    pub nodes: Vec<GuiNodeSnapshot>,
    /// Deterministic 64-bit FNV-1a hash over the snapshot contents.
    pub tree_hash: u64,
}

/// Classification of a single difference discovered between two GUI snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuiDiffKind {
    /// Node exists only in the candidate snapshot.
    Added,
    /// Node exists only in the baseline snapshot.
    Removed,
    /// Node exists in both snapshots, but one or more fields changed.
    Changed,
}

/// Individual structural or field-level delta between a baseline and candidate GUI snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiDiffEntry {
    /// Identifier of the affected GUI node.
    pub node_id: String,
    /// Affected field name (or `"node"` for added/removed entries).
    pub field: String,
    /// Kind of structural delta.
    pub kind: GuiDiffKind,
    /// Value present in the baseline snapshot, if any.
    pub before: Option<String>,
    /// Value present in the candidate snapshot, if any.
    pub after: Option<String>,
}

/// Aggregated diff report comparing two [`GuiTreeSnapshot`] values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiDiffReport {
    /// `true` when zero structural or field-level differences were detected.
    pub identical: bool,
    /// Ordered list of detected differences.
    pub entries: Vec<GuiDiffEntry>,
    /// FNV-1a hash of the baseline snapshot.
    pub baseline_hash: u64,
    /// FNV-1a hash of the candidate snapshot.
    pub candidate_hash: u64,
}

pub(crate) fn push_len_prefixed(buf: &mut String, value: &str) {
    buf.push_str(&value.len().to_string());
    buf.push(':');
    buf.push_str(value);
}

/// Computes the deterministic FNV-1a digest for a snapshot's metadata, role histogram, and nodes.
#[must_use]
pub fn compute_tree_hash(
    frame_index: usize,
    active_mode: &str,
    guidance_level: &str,
    accesskit_role_counts: &BTreeMap<String, usize>,
    nodes: &[GuiNodeSnapshot],
) -> u64 {
    let mut buf = String::new();
    buf.push_str(&frame_index.to_string());
    buf.push('|');
    push_len_prefixed(&mut buf, active_mode);
    buf.push('|');
    push_len_prefixed(&mut buf, guidance_level);
    for (role, count) in accesskit_role_counts {
        buf.push('|');
        push_len_prefixed(&mut buf, role);
        buf.push('=');
        buf.push_str(&count.to_string());
    }
    for node in nodes {
        buf.push('\n');
        push_len_prefixed(&mut buf, &node.node_id);
        buf.push('|');
        push_len_prefixed(&mut buf, &node.role);
        buf.push('|');
        push_len_prefixed(&mut buf, &node.label);
        buf.push('|');
        push_len_prefixed(&mut buf, &node.mode_state);
        buf.push('|');
        buf.push_str(if node.focusable { "1" } else { "0" });
        buf.push('|');
        if let Some(tooltip) = &node.tooltip_text {
            buf.push('1');
            push_len_prefixed(&mut buf, tooltip);
        } else {
            buf.push('0');
        }
    }
    fnv1a_64(buf.as_bytes())
}

/// Builds a concise, tier-differentiated tooltip string for the given [`GuidanceLevel`].
#[must_use]
pub(crate) fn format_guidance_tooltip(guidance: GuidanceLevel) -> String {
    let card = build_action_tooltip("Cast Spell", &ActionLegality::Legal, guidance);
    if card.body.is_empty() {
        format!("[{}] {}", guidance.label(), card.headline)
    } else {
        format!("[{}] {} - {}", guidance.label(), card.headline, card.body)
    }
}

fn is_role_focusable(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::ComboBox
            | Role::Link
            | Role::ListItem
            | Role::MenuItem
            | Role::RadioButton
            | Role::Slider
            | Role::Switch
            | Role::Tab
            | Role::TextInput
            | Role::TreeItem
    )
}

/// Captures a deterministic [`GuiTreeSnapshot`] from a headless Bevy `0.20.1` shell app.
///
/// Queries `AccessibilityNode`, `ShellRootNode`, `ActiveModeSummary`, and `GameModeState`,
/// sorting nodes deterministically by `(node_id, role, label)`.
#[must_use]
pub fn capture_shell_gui_snapshot(
    app: &mut App,
    frame_index: usize,
    guidance: GuidanceLevel,
) -> GuiTreeSnapshot {
    let active_mode_enum = app
        .world()
        .get_resource::<State<GameModeState>>()
        .map(|state| *state.get())
        .or_else(|| {
            app.world()
                .get_resource::<ActiveModeSummary>()
                .map(|summary| summary.mode)
        })
        .unwrap_or_default();
    let active_mode = format!("{active_mode_enum:?}");
    let guidance_level = format!("{guidance:?}");
    let guidance_tooltip = format_guidance_tooltip(guidance);

    let summary_tooltip = app
        .world()
        .get_resource::<ActiveModeSummary>()
        .map(|summary| {
            format!(
                "{} | {}",
                summary.accessible_description, summary.status_note
            )
        });

    let mut nodes: Vec<GuiNodeSnapshot> = Vec::new();
    let mut query = app.world_mut().query::<(
        Entity,
        &AccessibilityNode,
        Option<&ShellRootNode>,
        Option<&Name>,
    )>();

    for (entity, a11y, is_root, maybe_name) in query.iter(app.world()) {
        let role_enum = a11y.0.role();
        let node_id = if is_root.is_some() {
            "shell.root".to_owned()
        } else if let Some(name) = maybe_name {
            name.as_str().to_owned()
        } else {
            format!("a11y.entity.{}", entity.to_bits())
        };

        let tooltip_text = if is_root.is_some() {
            let base = a11y
                .0
                .description()
                .map(str::to_owned)
                .or_else(|| summary_tooltip.clone())
                .unwrap_or_default();
            Some(if base.is_empty() {
                guidance_tooltip.clone()
            } else {
                format!("{base} | {guidance_tooltip}")
            })
        } else {
            match (a11y.0.description(), a11y.0.value()) {
                (Some(desc), Some(val)) if !val.is_empty() => Some(format!("{desc} | {val}")),
                (Some(desc), _) => Some(desc.to_owned()),
                (None, Some(val)) if !val.is_empty() => Some(val.to_owned()),
                _ => None,
            }
        };

        nodes.push(GuiNodeSnapshot {
            node_id,
            role: format!("{role_enum:?}"),
            label: a11y.0.label().unwrap_or_default().to_owned(),
            mode_state: active_mode.clone(),
            focusable: is_role_focusable(role_enum),
            tooltip_text,
        });
    }

    // Surface a dedicated deterministic guidance banner node so tier switches are always
    // represented explicitly in the snapshot tree and diff output.
    nodes.push(GuiNodeSnapshot {
        node_id: "shell.guidance_banner".to_owned(),
        role: "Status".to_owned(),
        label: format!("Guidance: {}", guidance.label()),
        mode_state: active_mode.clone(),
        focusable: false,
        tooltip_text: Some(format!("{} | {guidance_tooltip}", guidance.description())),
    });

    nodes.sort_by(|a, b| {
        a.node_id
            .cmp(&b.node_id)
            .then_with(|| a.role.cmp(&b.role))
            .then_with(|| a.label.cmp(&b.label))
    });

    let mut accesskit_role_counts: BTreeMap<String, usize> = BTreeMap::new();
    for node in &nodes {
        *accesskit_role_counts.entry(node.role.clone()).or_insert(0) += 1;
    }

    let tree_hash = compute_tree_hash(
        frame_index,
        &active_mode,
        &guidance_level,
        &accesskit_role_counts,
        &nodes,
    );

    GuiTreeSnapshot {
        frame_index,
        active_mode,
        guidance_level,
        accesskit_role_counts,
        nodes,
        tree_hash,
    }
}

/// Computes a deterministic structural and field-level diff between two GUI snapshots.
#[must_use]
pub fn diff_gui_snapshots(
    baseline: &GuiTreeSnapshot,
    candidate: &GuiTreeSnapshot,
) -> GuiDiffReport {
    let mut entries = Vec::new();
    compare_field(
        &mut entries,
        "<tree>",
        "active_mode",
        &baseline.active_mode,
        &candidate.active_mode,
    );
    compare_field(
        &mut entries,
        "<tree>",
        "guidance_level",
        &baseline.guidance_level,
        &candidate.guidance_level,
    );

    let mut base_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut base_map: BTreeMap<(&str, usize), &GuiNodeSnapshot> = BTreeMap::new();
    for node in &baseline.nodes {
        let occ = base_counts.entry(node.node_id.as_str()).or_insert(0);
        let _ = base_map.insert((node.node_id.as_str(), *occ), node);
        *occ = occ.saturating_add(1);
    }

    let mut cand_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut cand_map: BTreeMap<(&str, usize), &GuiNodeSnapshot> = BTreeMap::new();
    for node in &candidate.nodes {
        let occ = cand_counts.entry(node.node_id.as_str()).or_insert(0);
        let _ = cand_map.insert((node.node_id.as_str(), *occ), node);
        *occ = occ.saturating_add(1);
    }

    let mut all_keys: BTreeSet<(&str, usize)> = BTreeSet::new();
    all_keys.extend(base_map.keys().copied());
    all_keys.extend(cand_map.keys().copied());

    for key @ (node_id, _) in all_keys {
        match (base_map.get(&key), cand_map.get(&key)) {
            (None, Some(after)) => {
                entries.push(GuiDiffEntry {
                    node_id: node_id.to_owned(),
                    field: "node".to_owned(),
                    kind: GuiDiffKind::Added,
                    before: None,
                    after: Some(format!("{}:{}", after.role, after.label)),
                });
            }
            (Some(before), None) => {
                entries.push(GuiDiffEntry {
                    node_id: node_id.to_owned(),
                    field: "node".to_owned(),
                    kind: GuiDiffKind::Removed,
                    before: Some(format!("{}:{}", before.role, before.label)),
                    after: None,
                });
            }
            (Some(before), Some(after)) => {
                compare_field(&mut entries, node_id, "role", &before.role, &after.role);
                compare_field(&mut entries, node_id, "label", &before.label, &after.label);
                compare_field(
                    &mut entries,
                    node_id,
                    "mode_state",
                    &before.mode_state,
                    &after.mode_state,
                );
                if before.focusable != after.focusable {
                    entries.push(GuiDiffEntry {
                        node_id: node_id.to_owned(),
                        field: "focusable".to_owned(),
                        kind: GuiDiffKind::Changed,
                        before: Some(before.focusable.to_string()),
                        after: Some(after.focusable.to_string()),
                    });
                }
                if before.tooltip_text != after.tooltip_text {
                    entries.push(GuiDiffEntry {
                        node_id: node_id.to_owned(),
                        field: "tooltip_text".to_owned(),
                        kind: GuiDiffKind::Changed,
                        before: before.tooltip_text.clone(),
                        after: after.tooltip_text.clone(),
                    });
                }
            }
            (None, None) => {}
        }
    }

    GuiDiffReport {
        identical: entries.is_empty(),
        entries,
        baseline_hash: baseline.tree_hash,
        candidate_hash: candidate.tree_hash,
    }
}

fn compare_field(
    entries: &mut Vec<GuiDiffEntry>,
    node_id: &str,
    field: &str,
    before: &str,
    after: &str,
) {
    if before != after {
        entries.push(GuiDiffEntry {
            node_id: node_id.to_owned(),
            field: field.to_owned(),
            kind: GuiDiffKind::Changed,
            before: Some(before.to_owned()),
            after: Some(after.to_owned()),
        });
    }
}

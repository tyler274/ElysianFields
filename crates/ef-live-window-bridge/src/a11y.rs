#![forbid(unsafe_code)]
//! AccessKit `0.24.1` HUD tree snapshot builder reflecting active mode, turn/phase,
//! legal-action labels, active focus ID, `0 ms` instant skip status, and WCAG
//! color-vision contrast profiles from `ef-playable-shell`.

use accesskit::{Action, Live, Node, NodeId, Role, Tree, TreeId, TreeUpdate};
use bevy::prelude::Resource;
use ef_playable_shell::ColorVisionPreference;
use serde::{Deserialize, Serialize};

use crate::dto::BridgeFrameState;

/// Stable AccessKit node ID for the HUD root window container.
pub const HUD_ROOT_NODE_ID: NodeId = NodeId(1_000);
/// Stable AccessKit node ID for the turn/phase/life status banner.
pub const HUD_STATUS_NODE_ID: NodeId = NodeId(1_001);
/// Stable AccessKit node ID for the WCAG contrast profile readout.
pub const HUD_WCAG_NODE_ID: NodeId = NodeId(1_002);
/// Stable AccessKit node ID for the `0 ms` instant-skip/guidance/pause state node.
pub const HUD_SKIP_NODE_ID: NodeId = NodeId(1_003);
/// Stable AccessKit node ID for the legal actions list container.
pub const HUD_LIST_NODE_ID: NodeId = NodeId(1_004);
/// Base AccessKit node ID assigned to individual legal action buttons (`base + index`).
pub const HUD_ACTION_NODE_BASE: u64 = 2_000;

/// Returns the deterministic AccessKit [`NodeId`] for legal action `index`.
#[must_use]
pub const fn action_node_id(index: usize) -> NodeId {
    NodeId(HUD_ACTION_NODE_BASE.saturating_add(index as u64))
}

/// WCAG contrast metadata corresponding to an `ef-playable-shell` [`ColorVisionPreference`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WcagContrastProfileSpec {
    /// Active profile enum variant.
    pub profile: ColorVisionPreference,
    /// Human-readable profile label.
    pub label: String,
    /// WCAG conformance tier label (`"AA"` or `"AAA"`).
    pub wcag_level: String,
    /// Minimum foreground/background contrast ratio scaled by 100 (e.g. `450` = `4.5:1`).
    pub min_contrast_ratio_x100: u32,
    /// Whether redundant non-color shape glyphs are active.
    pub shape_glyphs_enabled: bool,
}

impl WcagContrastProfileSpec {
    /// Resolves the WCAG contrast profile metadata for `preference`.
    #[must_use]
    pub fn from_preference(preference: ColorVisionPreference) -> Self {
        match preference {
            ColorVisionPreference::Standard => Self {
                profile: preference,
                label: "Standard Full-Spectrum".to_owned(),
                wcag_level: "AA".to_owned(),
                min_contrast_ratio_x100: 450,
                shape_glyphs_enabled: true,
            },
            ColorVisionPreference::Protanopia => Self {
                profile: preference,
                label: "Protanopia-Safe (Red-Deficient)".to_owned(),
                wcag_level: "AA".to_owned(),
                min_contrast_ratio_x100: 520,
                shape_glyphs_enabled: true,
            },
            ColorVisionPreference::Deuteranopia => Self {
                profile: preference,
                label: "Deuteranopia-Safe (Green-Deficient)".to_owned(),
                wcag_level: "AA".to_owned(),
                min_contrast_ratio_x100: 520,
                shape_glyphs_enabled: true,
            },
            ColorVisionPreference::Tritanopia => Self {
                profile: preference,
                label: "Tritanopia-Safe (Blue-Deficient)".to_owned(),
                wcag_level: "AA".to_owned(),
                min_contrast_ratio_x100: 500,
                shape_glyphs_enabled: true,
            },
            ColorVisionPreference::HighContrast => Self {
                profile: preference,
                label: "High-Contrast Monochrome/Accent".to_owned(),
                wcag_level: "AAA".to_owned(),
                min_contrast_ratio_x100: 710,
                shape_glyphs_enabled: true,
            },
        }
    }
}

/// Serializable mirror of one node inside the rebuilt AccessKit HUD tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessKitHudNodeSummary {
    /// Numeric value matching `accesskit::NodeId.0`.
    pub node_id: u64,
    /// Debug role label (e.g. `"Window"`, `"Status"`, `"Button"`).
    pub role: String,
    /// Primary accessible name/label.
    pub label: String,
    /// Optional value or live readout string.
    pub value: Option<String>,
    /// Optional action ID when this node represents a legal action.
    pub action_id: Option<String>,
    /// Whether this node is disabled.
    pub disabled: bool,
}

/// Serializable summary of an [`AccessKitHudSnapshot`] suitable for JSON reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessKitHudSummary {
    /// Active play mode label.
    pub mode_label: String,
    /// Turn counter reflected in the status node.
    pub turn: u32,
    /// Phase label reflected in the status node.
    pub phase_label: String,
    /// Active focused `NodeId` raw integer.
    pub focus_node_id: u64,
    /// Label of the currently focused node.
    pub focused_label: String,
    /// Total legal-action button nodes emitted.
    pub legal_action_count: usize,
    /// Active WCAG contrast profile specification.
    pub wcag_profile: WcagContrastProfileSpec,
    /// Total nodes present in the AccessKit `TreeUpdate`.
    pub total_nodes: usize,
    /// Monotonic snapshot revision counter.
    pub revision: u64,
}

/// Bevy `Resource` holding the latest AccessKit `0.24.1` `TreeUpdate` and summary.
#[derive(Resource, Debug, Clone)]
pub struct AccessKitHudSnapshot {
    /// Raw AccessKit `0.24.1` tree update ready for platform adapters (`accesskit_unix`,
    /// `accesskit_macos`, `accesskit_windows`, or `web/elysianfields/a11y-bridge.js`).
    pub tree_update: TreeUpdate,
    /// Serializable flat list of HUD node summaries matching `tree_update.nodes`.
    pub node_summaries: Vec<AccessKitHudNodeSummary>,
    /// Active WCAG contrast profile metadata.
    pub wcag_profile: WcagContrastProfileSpec,
    /// Compact serializable snapshot summary.
    pub summary: AccessKitHudSummary,
}

impl Default for AccessKitHudSnapshot {
    fn default() -> Self {
        build_accesskit_hud_snapshot(&BridgeFrameState::default(), 0)
    }
}

impl AccessKitHudSnapshot {
    /// Finds a node inside the raw `accesskit::TreeUpdate` by its [`NodeId`].
    #[must_use]
    pub fn find_node(&self, id: NodeId) -> Option<&Node> {
        self.tree_update
            .nodes
            .iter()
            .find_map(|(node_id, node)| (*node_id == id).then_some(node))
    }

    /// Rebuilds the snapshot in place from `frame` and increments `revision`.
    pub fn rebuild_from(&mut self, frame: &BridgeFrameState) {
        let next_rev = self.summary.revision.saturating_add(1);
        *self = build_accesskit_hud_snapshot(frame, next_rev);
    }
}

/// Constructs a complete, valid AccessKit `0.24.1` HUD [`TreeUpdate`] from `frame`.
#[must_use]
pub fn build_accesskit_hud_snapshot(
    frame: &BridgeFrameState,
    revision: u64,
) -> AccessKitHudSnapshot {
    let wcag_profile = WcagContrastProfileSpec::from_preference(frame.color_vision);
    let clarity_label = if frame.flags.flat_tactical_clarity {
        "Flat Tactical Clarity"
    } else {
        "3D Cinematic"
    };

    let life_summary = if frame.life_totals.is_empty() {
        "no players".to_owned()
    } else {
        frame
            .life_totals
            .iter()
            .map(|(name, life)| format!("{name}: {life}"))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let status_text = format!(
        "Turn {} - {} - Active: {} - Stack: {} - Life: [{}] - {}",
        frame.turn,
        frame.phase_label,
        frame.active_player_label,
        frame.stack_depth,
        life_summary,
        frame.status_message
    );

    let mut status_node = Node::new(Role::Status);
    status_node.set_label(format!("{} Status", frame.mode.label()));
    status_node.set_value(status_text.clone());
    status_node.set_live(Live::Polite);

    let wcag_text = format!(
        "{} (WCAG {}, min {:.2}:1, shapes: {}, view: {})",
        wcag_profile.label,
        wcag_profile.wcag_level,
        (wcag_profile.min_contrast_ratio_x100 as f32) / 100.0,
        if wcag_profile.shape_glyphs_enabled {
            "on"
        } else {
            "off"
        },
        clarity_label
    );
    let mut wcag_node = Node::new(Role::Label);
    wcag_node.set_label("WCAG Contrast Profile");
    wcag_node.set_value(wcag_text.clone());

    let skip_state_text = match (
        frame.flags.paused,
        frame.flags.cutscene_active,
        frame.last_skip_latency_ms,
    ) {
        (true, _, _) => "Paused (Press Escape or Start to resume)".to_owned(),
        (false, true, Some(lat)) => {
            format!("Cutscene active - 0 ms instant skip ready (last skip: {lat} ms)")
        }
        (false, true, None) => {
            "Cutscene active - 0 ms instant skip ready (S / West / DoubleTap)".to_owned()
        }
        (false, false, Some(lat)) => format!("Interactive - last skip latency: {lat} ms"),
        (false, false, None) => {
            if frame.flags.tutorial_guidance_enabled {
                "Interactive - Tutorial guidance enabled".to_owned()
            } else {
                "Interactive - Free play".to_owned()
            }
        }
    };
    let mut skip_node = Node::new(Role::Label);
    skip_node.set_label("Session & Instant Skip Status");
    skip_node.set_value(skip_state_text.clone());

    let mut action_nodes = Vec::with_capacity(frame.legal_actions.len());
    let mut list_node = Node::new(Role::List);
    list_node.set_label("Legal Actions");

    let mut node_summaries = Vec::with_capacity(5_usize.saturating_add(frame.legal_actions.len()));
    for (idx, action) in frame.legal_actions.iter().enumerate() {
        let id = action_node_id(idx);
        list_node.push_child(id);

        let mut btn = Node::new(Role::Button);
        let display_label = match &action.shortcut_hint {
            Some(hint) => format!("{} [{}]", action.label, hint),
            None => action.label.clone(),
        };
        btn.set_label(display_label.clone());
        btn.set_value(action.category.clone());
        if let Some(detail) = &action.detail {
            btn.set_description(detail.clone());
        }
        btn.add_action(Action::Focus);
        if action.enabled {
            btn.add_action(Action::Click);
        } else {
            btn.set_disabled();
        }
        action_nodes.push((id, btn));
        node_summaries.push(AccessKitHudNodeSummary {
            node_id: id.0,
            role: "Button".to_owned(),
            label: display_label,
            value: Some(action.category.clone()),
            action_id: Some(action.action_id.clone()),
            disabled: !action.enabled,
        });
    }

    let mut root_node = Node::new(Role::Window);
    root_node.set_label(format!(
        "Elysian Fields - {} - Turn {} ({})",
        frame.mode.label(),
        frame.turn,
        frame.phase_label
    ));
    root_node.push_child(HUD_STATUS_NODE_ID);
    root_node.push_child(HUD_WCAG_NODE_ID);
    root_node.push_child(HUD_SKIP_NODE_ID);
    root_node.push_child(HUD_LIST_NODE_ID);

    let (focus_id, focused_label) = if let Some(focused) = frame
        .legal_actions
        .get(frame.focused_action_index)
        .or_else(|| frame.legal_actions.first())
    {
        let idx = frame
            .focused_action_index
            .min(frame.legal_actions.len().saturating_sub(1));
        (action_node_id(idx), focused.label.clone())
    } else {
        (HUD_STATUS_NODE_ID, format!("{} Status", frame.mode.label()))
    };

    let mut ordered_summaries = vec![
        AccessKitHudNodeSummary {
            node_id: HUD_ROOT_NODE_ID.0,
            role: "Window".to_owned(),
            label: format!(
                "Elysian Fields - {} - Turn {} ({})",
                frame.mode.label(),
                frame.turn,
                frame.phase_label
            ),
            value: None,
            action_id: None,
            disabled: false,
        },
        AccessKitHudNodeSummary {
            node_id: HUD_STATUS_NODE_ID.0,
            role: "Status".to_owned(),
            label: format!("{} Status", frame.mode.label()),
            value: Some(status_text),
            action_id: None,
            disabled: false,
        },
        AccessKitHudNodeSummary {
            node_id: HUD_WCAG_NODE_ID.0,
            role: "Label".to_owned(),
            label: "WCAG Contrast Profile".to_owned(),
            value: Some(wcag_text),
            action_id: None,
            disabled: false,
        },
        AccessKitHudNodeSummary {
            node_id: HUD_SKIP_NODE_ID.0,
            role: "Label".to_owned(),
            label: "Session & Instant Skip Status".to_owned(),
            value: Some(skip_state_text),
            action_id: None,
            disabled: false,
        },
        AccessKitHudNodeSummary {
            node_id: HUD_LIST_NODE_ID.0,
            role: "List".to_owned(),
            label: "Legal Actions".to_owned(),
            value: Some(format!("{} available", frame.legal_actions.len())),
            action_id: None,
            disabled: false,
        },
    ];
    ordered_summaries.extend(node_summaries);

    let mut nodes = Vec::with_capacity(5_usize.saturating_add(action_nodes.len()));
    nodes.push((HUD_ROOT_NODE_ID, root_node));
    nodes.push((HUD_STATUS_NODE_ID, status_node));
    nodes.push((HUD_WCAG_NODE_ID, wcag_node));
    nodes.push((HUD_SKIP_NODE_ID, skip_node));
    nodes.push((HUD_LIST_NODE_ID, list_node));
    nodes.extend(action_nodes);

    let total_nodes = nodes.len();
    let tree_update = TreeUpdate {
        nodes,
        tree: Some(Tree::new(HUD_ROOT_NODE_ID)),
        tree_id: TreeId::ROOT,
        focus: focus_id,
    };

    let summary = AccessKitHudSummary {
        mode_label: frame.mode.label().to_owned(),
        turn: frame.turn,
        phase_label: frame.phase_label.clone(),
        focus_node_id: focus_id.0,
        focused_label,
        legal_action_count: frame.legal_actions.len(),
        wcag_profile: wcag_profile.clone(),
        total_nodes,
        revision,
    };

    AccessKitHudSnapshot {
        tree_update,
        node_summaries: ordered_summaries,
        wcag_profile,
        summary,
    }
}

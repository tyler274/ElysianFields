//! Accessibility and clinic-isolation invariant auditing for [`GuiTreeSnapshot`] trees.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::snapshot::GuiTreeSnapshot;

/// AccessKit roles treated as valid landmark or region containers.
const LANDMARK_ROLES: &[&str] = &[
    "Region",
    "Main",
    "Navigation",
    "Banner",
    "ContentInfo",
    "Complementary",
    "Form",
    "Search",
    "Dialog",
    "AlertDialog",
    "Application",
    "Document",
];

/// Case-insensitive tokens forbidden outside the dormant clinic cartridge mode.
const CLINIC_LEAK_TOKENS: &[&str] = &[
    "dormantclinic",
    "dormant_clinic",
    "dormant clinic",
    "clinic_workflow",
    "clinic-workflow",
    "clinic workflow",
    "clinical_domain",
    "clinical domain",
];

/// Single accessibility or isolation invariant violation detected on a GUI snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct A11yViolation {
    /// Identifier of the offending node (or `"<tree>"` for whole-tree rules).
    pub node_id: String,
    /// Stable rule identifier (`empty_label`, `duplicate_node_id`, `missing_landmark_role`, `dormant_clinic_leak`).
    pub rule: String,
    /// Plain-language diagnostic detail describing the violation.
    pub detail: String,
}

/// Audits a [`GuiTreeSnapshot`] for AccessKit invariants and dormant-clinic isolation.
#[must_use]
pub fn audit_gui_snapshot_a11y(snapshot: &GuiTreeSnapshot) -> Vec<A11yViolation> {
    let mut violations = Vec::new();
    let mut seen_ids: BTreeSet<&str> = BTreeSet::new();
    let mut has_landmark = false;
    let is_clinic_mode = matches!(
        snapshot.active_mode.as_str(),
        "DormantClinicCartridge" | "dormant_clinic_cartridge"
    );

    for node in &snapshot.nodes {
        if node.label.trim().is_empty() {
            violations.push(A11yViolation {
                node_id: node.node_id.clone(),
                rule: "empty_label".to_owned(),
                detail: format!("node `{}` has an empty accessible label", node.node_id),
            });
        }

        if !seen_ids.insert(node.node_id.as_str()) {
            violations.push(A11yViolation {
                node_id: node.node_id.clone(),
                rule: "duplicate_node_id".to_owned(),
                detail: format!("duplicate node_id `{}` detected in snapshot", node.node_id),
            });
        }

        if LANDMARK_ROLES.contains(&node.role.as_str()) {
            has_landmark = true;
        }

        if !is_clinic_mode {
            let fields = [
                ("node_id", node.node_id.as_str()),
                ("role", node.role.as_str()),
                ("label", node.label.as_str()),
                ("mode_state", node.mode_state.as_str()),
                (
                    "tooltip_text",
                    node.tooltip_text.as_deref().unwrap_or_default(),
                ),
            ];
            for (field_name, value) in fields {
                let normalized: String = value
                    .chars()
                    .filter(|ch| !ef_core::spoiler_norm::is_control_or_invisible_char(*ch))
                    .map(|ch| ch.to_ascii_lowercase())
                    .collect();
                if let Some(token) = CLINIC_LEAK_TOKENS
                    .iter()
                    .find(|token| normalized.contains(**token))
                {
                    violations.push(A11yViolation {
                        node_id: node.node_id.clone(),
                        rule: "dormant_clinic_leak".to_owned(),
                        detail: format!(
                            "non-clinic mode `{}` leaked `{token}` inside `{field_name}`",
                            snapshot.active_mode
                        ),
                    });
                    break;
                }
            }
        }
    }

    if !has_landmark {
        violations.push(A11yViolation {
            node_id: "<tree>".to_owned(),
            rule: "missing_landmark_role".to_owned(),
            detail: "snapshot contains zero AccessKit landmark/region roles".to_owned(),
        });
    }

    violations
}

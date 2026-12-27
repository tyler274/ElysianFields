//! Bounded nested tooltip recursion depth (`max_depth <= 3`, cycle-proof),
//! `ExplainDepth` verbosity tier selection, deterministic Comprehensive Rules
//! citation formatting, and pure-ASCII truncation bounds.
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`HashSet`, zero wall-clock/RNG access, `wasm32`-clean, and
//! strictly pure ASCII. Reuses `crate::types::ExplainDepth` and `crate::fnv1a_64`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fnv1a_64;
use crate::types::ExplainDepth;

/// Hard maximum nested tooltip recursion depth.
pub const MAX_TOOLTIP_RECURSION_DEPTH: u8 = 3;

/// Hard ceiling on expanded tooltip items emitted in one stack.
pub const MAX_TOOLTIP_NODES_PER_STACK: usize = 16;

/// Maximum formatted length of a Comprehensive Rules citation string.
pub const MAX_CR_CITATION_CHARS: usize = 32;

/// Hard ceiling on truncated tooltip summary length in ASCII bytes.
pub const MAX_TRUNCATED_SUMMARY_CHARS: usize = 240;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const EXPLAINER_DEPTH_KANI_HARNESS_COUNT: usize = 2;

/// Pure depth-cap kernel shared with Kani proofs.
#[must_use]
pub const fn effective_tooltip_depth_cap_pure(requested: u8) -> u8 {
    if requested > MAX_TOOLTIP_RECURSION_DEPTH {
        MAX_TOOLTIP_RECURSION_DEPTH
    } else {
        requested
    }
}

/// Pure depth validity predicate shared with Kani proofs.
#[must_use]
pub const fn is_valid_tooltip_depth_pure(depth: u8, max_depth: u8) -> bool {
    depth <= effective_tooltip_depth_cap_pure(max_depth)
}

/// Pure Comprehensive Rules number validator shared with Kani proofs.
#[must_use]
pub const fn is_valid_cr_rule_pure(major: u16, minor: u16, has_sub: bool, sub_byte: u8) -> bool {
    major >= 100
        && major <= 999
        && minor <= 999
        && (!has_sub || (sub_byte >= b'a' && sub_byte <= b'z'))
}

/// Structured Comprehensive Rules citation identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CrRuleNumber {
    pub major: u16,
    pub minor: u16,
    pub sub_letter: Option<char>,
}

/// Errors returned by tooltip expansion and CR citation validation.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum TooltipBoundsError {
    #[error("tooltip max_depth {requested} exceeds ceiling {max}")]
    DepthLimitExceeded { requested: u8, max: u8 },
    #[error("tooltip expansion cycle detected at node {node_id}")]
    CycleDetected { node_id: u32 },
    #[error("tooltip stack exceeded node budget {max}")]
    NodeBudgetExceeded { max: usize },
    #[error("unknown tooltip node id {node_id}")]
    UnknownNodeId { node_id: u32 },
    #[error("invalid CR rule number {major}.{minor}")]
    InvalidCrNumber { major: u16, minor: u16 },
}

/// Formats a validated [`CrRuleNumber`] into canonical pure-ASCII notation.
///
/// # Errors
///
/// Returns [`TooltipBoundsError::InvalidCrNumber`] if any component is out of bounds.
pub fn format_cr_citation(rule: CrRuleNumber) -> Result<String, TooltipBoundsError> {
    let (has_sub, sub_byte) = match rule.sub_letter {
        Some(ch) if ch.is_ascii() => (true, ch as u8),
        Some(_) => {
            return Err(TooltipBoundsError::InvalidCrNumber {
                major: rule.major,
                minor: rule.minor,
            });
        }
        None => (false, 0),
    };
    if !is_valid_cr_rule_pure(rule.major, rule.minor, has_sub, sub_byte) {
        return Err(TooltipBoundsError::InvalidCrNumber {
            major: rule.major,
            minor: rule.minor,
        });
    }
    let mut out = String::with_capacity(MAX_CR_CITATION_CHARS);
    if rule.minor == 0 && rule.sub_letter.is_none() {
        let _ = write!(out, "CR {}", rule.major);
    } else if let Some(ch) = rule.sub_letter {
        let _ = write!(out, "CR {}{ch}", format_major_minor(rule.major, rule.minor));
    } else {
        let _ = write!(out, "CR {}", format_major_minor(rule.major, rule.minor));
    }
    Ok(out)
}

fn format_major_minor(major: u16, minor: u16) -> String {
    format!("{major}.{minor}")
}

/// Normalizes text to printable pure ASCII and truncates safely within bounds.
#[must_use]
pub fn truncate_ascii_bounded(text: &str, max_chars: usize) -> (String, bool) {
    let cap = max_chars.min(MAX_TRUNCATED_SUMMARY_CHARS);
    let clean: String = text
        .chars()
        .map(|ch| {
            if ch.is_ascii() && (0x20..=0x7e).contains(&(ch as u8)) {
                ch
            } else {
                ' '
            }
        })
        .collect();
    if clean.len() <= cap {
        return (clean, false);
    }
    if cap >= 3 {
        let mut out = String::with_capacity(cap);
        out.push_str(&clean[..cap - 3]);
        out.push_str("...");
        (out, true)
    } else {
        (clean[..cap].to_owned(), true)
    }
}

/// Input node in a nested mechanic tooltip graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TooltipGraphNode {
    pub node_id: u32,
    pub title: String,
    pub beginner_text: String,
    pub standard_text: String,
    pub cr_text: String,
    pub cr_ref: Option<CrRuleNumber>,
    pub child_ids: Vec<u32>,
}

/// Single rendered tooltip item emitted by [`expand_tooltip_stack_bounded`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpandedTooltipItem {
    pub node_id: u32,
    pub depth: u8,
    pub title: String,
    pub body: String,
    pub cr_citation: Option<String>,
    pub truncated: bool,
}

/// Deterministic output returned by [`expand_tooltip_stack_bounded`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpandedTooltipResult {
    pub verbosity: ExplainDepth,
    pub max_depth_reached: u8,
    pub items: Vec<ExpandedTooltipItem>,
    pub digest_hex: String,
}

fn select_node_text(node: &TooltipGraphNode, verbosity: ExplainDepth) -> &str {
    match verbosity {
        ExplainDepth::Beginner => &node.beginner_text,
        ExplainDepth::Standard => &node.standard_text,
        ExplainDepth::ComprehensiveRules => &node.cr_text,
    }
}

#[expect(clippy::too_many_arguments)]
fn dfs_expand(
    node_id: u32,
    depth: u8,
    max_depth: u8,
    verbosity: ExplainDepth,
    max_body_chars: usize,
    node_map: &BTreeMap<u32, &TooltipGraphNode>,
    on_path: &mut BTreeSet<u32>,
    out: &mut Vec<ExpandedTooltipItem>,
) -> Result<(), TooltipBoundsError> {
    if on_path.contains(&node_id) {
        return Err(TooltipBoundsError::CycleDetected { node_id });
    }
    if out.len() >= MAX_TOOLTIP_NODES_PER_STACK {
        return Err(TooltipBoundsError::NodeBudgetExceeded {
            max: MAX_TOOLTIP_NODES_PER_STACK,
        });
    }
    let node = node_map
        .get(&node_id)
        .copied()
        .ok_or(TooltipBoundsError::UnknownNodeId { node_id })?;

    let (title, _) = truncate_ascii_bounded(&node.title, 64);
    let (body, truncated) =
        truncate_ascii_bounded(select_node_text(node, verbosity), max_body_chars);
    let cr_citation = match node.cr_ref {
        Some(rule) => Some(format_cr_citation(rule)?),
        None => None,
    };

    out.push(ExpandedTooltipItem {
        node_id,
        depth,
        title,
        body,
        cr_citation,
        truncated,
    });

    if depth >= max_depth {
        return Ok(());
    }

    on_path.insert(node_id);
    for &child_id in &node.child_ids {
        dfs_expand(
            child_id,
            depth + 1,
            max_depth,
            verbosity,
            max_body_chars,
            node_map,
            on_path,
            out,
        )?;
    }
    on_path.remove(&node_id);
    Ok(())
}

/// Expands nested tooltip definitions from `root_id` enforcing `max_depth <= 3`,
/// cycle rejection, node budget caps, verbosity selection, and pure-ASCII
/// truncation bounds.
///
/// # Errors
///
/// Returns [`TooltipBoundsError`] on invalid depth, cycles, budget overflow,
/// unknown nodes, or invalid CR citations.
pub fn expand_tooltip_stack_bounded(
    nodes: &[TooltipGraphNode],
    root_id: u32,
    max_depth: u8,
    verbosity: ExplainDepth,
    max_body_chars: usize,
) -> Result<ExpandedTooltipResult, TooltipBoundsError> {
    if max_depth > MAX_TOOLTIP_RECURSION_DEPTH {
        return Err(TooltipBoundsError::DepthLimitExceeded {
            requested: max_depth,
            max: MAX_TOOLTIP_RECURSION_DEPTH,
        });
    }

    let mut node_map: BTreeMap<u32, &TooltipGraphNode> = BTreeMap::new();
    for node in nodes {
        node_map.insert(node.node_id, node);
    }

    let mut on_path: BTreeSet<u32> = BTreeSet::new();
    let mut items: Vec<ExpandedTooltipItem> = Vec::new();
    dfs_expand(
        root_id,
        0,
        max_depth,
        verbosity,
        max_body_chars,
        &node_map,
        &mut on_path,
        &mut items,
    )?;

    let max_depth_reached = items.iter().map(|i| i.depth).max().unwrap_or(0);
    let mut digest_buf = format!("TOOLTIP-DEPTH-V1|{verbosity:?}|{max_depth_reached}|");
    for item in &items {
        let _ = write!(
            digest_buf,
            "{}:{}:{}:{};",
            item.node_id,
            item.depth,
            item.cr_citation.as_deref().unwrap_or("none"),
            item.body
        );
    }
    let digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));

    Ok(ExpandedTooltipResult {
        verbosity,
        max_depth_reached,
        items,
        digest_hex,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// tooltip recursion depth ceiling never exceeds `3` or the requested depth.
    #[kani::proof]
    fn proof_tooltip_depth_cap_never_exceeds_three() {
        let requested: u8 = kani::any();
        let depth: u8 = kani::any();
        let eff = effective_tooltip_depth_cap_pure(requested);
        assert!(eff <= MAX_TOOLTIP_RECURSION_DEPTH);
        assert!(eff <= requested);
        assert!(is_valid_tooltip_depth_pure(depth, requested) == (depth <= eff));
    }

    /// Unconditional proof (zero assumption escapes):
    /// CR rule validator accepts strictly `100..=999`, `minor <= 999`, and
    /// lowercase ASCII sub-letters `a..=z`.
    #[kani::proof]
    fn proof_cr_rule_validation_rejects_out_of_range() {
        let major: u16 = kani::any();
        let minor: u16 = kani::any();
        let has_sub: bool = kani::any();
        let sub_byte: u8 = kani::any();
        let ok = is_valid_cr_rule_pure(major, minor, has_sub, sub_byte);
        let expected = major >= 100
            && major <= 999
            && minor <= 999
            && (!has_sub || (sub_byte >= b'a' && sub_byte <= b'z'));
        assert!(ok == expected);
    }
}

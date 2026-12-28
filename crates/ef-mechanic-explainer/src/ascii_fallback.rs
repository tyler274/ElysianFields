#![forbid(unsafe_code)]
//! Pure-ASCII fallback helpers and deterministic tooltip / "Why can't I play this?" coach
//! snapshots for Bevy's embedded ASCII `default_font` (zero non-ASCII tofu boxes).

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::explainer::MechanicExplainer;
use crate::rejections::explain_rejection_code;
use crate::types::{
    CardTooltipStack, ExplainDepth, ExplainerError, HoverTooltipCard, InteractionKind,
    InteractionTip, RejectionCode, RejectionExplanation, TooltipSource, fnv1a_64,
};

/// Returns `true` when `input` contains zero non-ASCII bytes.
#[must_use]
pub const fn is_pure_ascii(input: &str) -> bool {
    input.is_ascii()
}

/// Sanitizes explainer/coach text into pure ASCII and converts inline `{TOKEN}` mana symbols
/// (e.g. `{T}`, `{Q}`, `{W}`, `{2}{U}{U}`) into bracketed `[TOKEN]` badges.
#[must_use]
pub fn sanitize_explainer_text_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;
    let mut plain_start = 0;

    while idx < input.len() {
        let slice = &input[idx..];
        if slice.starts_with('{')
            && let Some(rel_close) = slice.find('}')
        {
            let inner = &slice[1..rel_close];
            if !inner.is_empty() && !inner.contains('{') && !inner.contains('\n') {
                if idx > plain_start {
                    push_sanitized_ascii(&input[plain_start..idx], &mut out);
                }
                let mut badge = String::new();
                push_sanitized_ascii(inner.trim(), &mut badge);
                let _ = write!(out, "[{}]", badge.to_ascii_uppercase());
                idx += rel_close + 1;
                plain_start = idx;
                continue;
            }
        }
        if let Some(ch) = slice.chars().next() {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }

    if plain_start < input.len() {
        push_sanitized_ascii(&input[plain_start..], &mut out);
    }
    out
}

fn push_sanitized_ascii(input: &str, out: &mut String) {
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_ascii() {
            let b = ch as u8;
            if b == b'\n' || b == b'\t' || (0x20..=0x7E).contains(&b) {
                out.push(ch);
            }
            continue;
        }
        match ch {
            '\u{2014}' => out.push_str("--"),
            '\u{2013}' | '\u{2012}' | '\u{2010}' | '\u{2011}' | '\u{2212}' => out.push('-'),
            '\u{2022}' | '\u{25CF}' | '\u{25E6}' | '\u{2023}' => out.push('*'),
            '\u{00B7}' | '\u{22C5}' => out.push('|'),
            '\u{00D7}' => out.push('x'),
            '\u{00A7}' => {
                if chars.peek().is_some_and(|c| c.is_whitespace()) {
                    out.push_str("Sec.");
                } else {
                    out.push_str("Sec. ");
                }
            }
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => out.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            '\u{00A0}' | '\u{2002}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => {
                out.push(' ');
            }
            ch if ef_core::spoiler_norm::is_invisible_format_char(ch) => {}
            '\u{2192}' => out.push_str("->"),
            '\u{2190}' => out.push_str("<-"),
            '\u{2194}' => out.push_str("<->"),
            '\u{2264}' => out.push_str("<="),
            '\u{2265}' => out.push_str(">="),
            '\u{2260}' => out.push_str("!="),
            '\u{00B1}' => out.push_str("+/-"),
            '\u{00B0}' => out.push_str(" deg"),
            _ => out.push('?'),
        }
    }
}

/// Pure-ASCII tooltip entry safe for Bevy default-font rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsciiTooltipCard {
    pub mechanic_id: String,
    pub title: String,
    pub category_label: String,
    pub depth_label: String,
    pub cr_citation: String,
    pub body: String,
    pub source: TooltipSource,
}

impl AsciiTooltipCard {
    /// Returns `true` when every rendered string field is pure ASCII.
    #[must_use]
    pub fn is_pure_ascii(&self) -> bool {
        self.mechanic_id.is_ascii()
            && self.title.is_ascii()
            && self.category_label.is_ascii()
            && self.depth_label.is_ascii()
            && self.cr_citation.is_ascii()
            && self.body.is_ascii()
    }
}

/// Pure-ASCII synergy or rules interaction tip safe for Bevy default-font rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsciiInteractionTip {
    pub id: String,
    pub title: String,
    pub kind: InteractionKind,
    pub cr_citation: String,
    pub summary: String,
    pub example: String,
}

impl AsciiInteractionTip {
    /// Returns `true` when every rendered string field is pure ASCII.
    #[must_use]
    pub fn is_pure_ascii(&self) -> bool {
        self.id.is_ascii()
            && self.title.is_ascii()
            && self.cr_citation.is_ascii()
            && self.summary.is_ascii()
            && self.example.is_ascii()
    }
}

/// Deterministic pure-ASCII hover tooltip stack snapshot ready for `ef-arena-bevy-gui`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsciiTooltipStackSnapshot {
    pub card_name: String,
    pub depth_label: String,
    pub tooltips: Vec<AsciiTooltipCard>,
    pub omitted_count: usize,
    pub interaction_tips: Vec<AsciiInteractionTip>,
    pub digest: u64,
}

impl AsciiTooltipStackSnapshot {
    /// Returns `true` when every rendered string field across the entire stack is pure ASCII.
    #[must_use]
    pub fn is_pure_ascii(&self) -> bool {
        self.card_name.is_ascii()
            && self.depth_label.is_ascii()
            && self.tooltips.iter().all(AsciiTooltipCard::is_pure_ascii)
            && self
                .interaction_tips
                .iter()
                .all(AsciiInteractionTip::is_pure_ascii)
    }

    /// Renders the tooltip stack as deterministic multi-line pure ASCII.
    #[must_use]
    pub fn render_plain_text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "{} ({})", self.card_name, self.depth_label);
        for tt in &self.tooltips {
            let _ = writeln!(out, "* {} [{}]: {}", tt.title, tt.cr_citation, tt.body);
        }
        if self.omitted_count > 0 {
            let _ = writeln!(out, "(+{} more mechanics omitted)", self.omitted_count);
        }
        for tip in &self.interaction_tips {
            let _ = writeln!(
                out,
                "TIP {} [{}]: {}",
                tip.title, tip.cr_citation, tip.summary
            );
        }
        out.trim_end().to_owned()
    }

    /// Serializes this snapshot to pretty JSON.
    ///
    /// # Errors
    /// Returns [`ExplainerError::Json`] only if `serde_json` fails.
    pub fn to_json_pretty(&self) -> Result<String, ExplainerError> {
        MechanicExplainer::to_json_pretty(self)
    }
}

/// Deterministic pure-ASCII "Why Can't I Play This?" rejection coach snapshot ready for
/// `ef-arena-bevy-gui` mounting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsciiRejectionCoachSnapshot {
    pub code: RejectionCode,
    pub title: String,
    pub summary: String,
    pub cr_citation: String,
    pub actionable_next_step: String,
    pub related_mechanic_ids: Vec<String>,
    pub related_mechanics: Vec<AsciiTooltipCard>,
    pub digest: u64,
}

impl AsciiRejectionCoachSnapshot {
    /// Returns `true` when every rendered string field in this coach snapshot is pure ASCII.
    #[must_use]
    pub fn is_pure_ascii(&self) -> bool {
        self.title.is_ascii()
            && self.summary.is_ascii()
            && self.cr_citation.is_ascii()
            && self.actionable_next_step.is_ascii()
            && self.related_mechanic_ids.iter().all(|s| s.is_ascii())
            && self
                .related_mechanics
                .iter()
                .all(AsciiTooltipCard::is_pure_ascii)
    }

    /// Renders this rejection coach snapshot as deterministic multi-line pure ASCII.
    #[must_use]
    pub fn render_plain_text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Why can't I play this? {} [{}]",
            self.title, self.cr_citation
        );
        let _ = writeln!(out, "Reason: {}", self.summary);
        let _ = write!(out, "Next step: {}", self.actionable_next_step);
        if !self.related_mechanics.is_empty() {
            out.push_str("\nRelated mechanics:");
            for mech in &self.related_mechanics {
                let _ = write!(
                    out,
                    "\n* {} [{}]: {}",
                    mech.title, mech.cr_citation, mech.body
                );
            }
        }
        out
    }

    /// Serializes this snapshot to pretty JSON.
    ///
    /// # Errors
    /// Returns [`ExplainerError::Json`] only if `serde_json` fails.
    pub fn to_json_pretty(&self) -> Result<String, ExplainerError> {
        MechanicExplainer::to_json_pretty(self)
    }
}

/// Converts a [`HoverTooltipCard`] into a pure-ASCII [`AsciiTooltipCard`].
#[must_use]
pub fn to_ascii_tooltip_card(card: &HoverTooltipCard) -> AsciiTooltipCard {
    AsciiTooltipCard {
        mechanic_id: sanitize_explainer_text_ascii(&card.mechanic_id),
        title: sanitize_explainer_text_ascii(&card.title),
        category_label: sanitize_explainer_text_ascii(card.category.label()),
        depth_label: sanitize_explainer_text_ascii(card.depth.label()),
        cr_citation: sanitize_explainer_text_ascii(&card.cr_citation),
        body: sanitize_explainer_text_ascii(&card.body),
        source: card.source,
    }
}

/// Converts an [`InteractionTip`] into a pure-ASCII [`AsciiInteractionTip`].
#[must_use]
pub fn to_ascii_interaction_tip(tip: &InteractionTip) -> AsciiInteractionTip {
    AsciiInteractionTip {
        id: sanitize_explainer_text_ascii(&tip.id),
        title: sanitize_explainer_text_ascii(&tip.title),
        kind: tip.kind,
        cr_citation: sanitize_explainer_text_ascii(&tip.cr_citation),
        summary: sanitize_explainer_text_ascii(&tip.summary),
        example: sanitize_explainer_text_ascii(&tip.example),
    }
}

/// Converts a [`CardTooltipStack`] into a deterministic pure-ASCII [`AsciiTooltipStackSnapshot`].
#[must_use]
pub fn to_ascii_tooltip_stack(stack: &CardTooltipStack) -> AsciiTooltipStackSnapshot {
    let card_name = sanitize_explainer_text_ascii(&stack.card_name);
    let depth_label = sanitize_explainer_text_ascii(stack.depth.label());
    let tooltips: Vec<AsciiTooltipCard> =
        stack.tooltips.iter().map(to_ascii_tooltip_card).collect();
    let interaction_tips: Vec<AsciiInteractionTip> = stack
        .interaction_tips
        .iter()
        .map(to_ascii_interaction_tip)
        .collect();
    let mut snapshot = AsciiTooltipStackSnapshot {
        card_name,
        depth_label,
        tooltips,
        omitted_count: stack.omitted_count,
        interaction_tips,
        digest: 0,
    };
    snapshot.digest = compute_ascii_stack_digest(&snapshot);
    snapshot
}

/// Converts a [`RejectionExplanation`] into a pure-ASCII [`AsciiRejectionCoachSnapshot`]
/// without hydrating related mechanic definitions.
#[must_use]
pub fn to_ascii_rejection_coach(explanation: &RejectionExplanation) -> AsciiRejectionCoachSnapshot {
    let mut snapshot = AsciiRejectionCoachSnapshot {
        code: explanation.code,
        title: sanitize_explainer_text_ascii(&explanation.title),
        summary: sanitize_explainer_text_ascii(&explanation.summary),
        cr_citation: sanitize_explainer_text_ascii(&explanation.cr_citation),
        actionable_next_step: sanitize_explainer_text_ascii(&explanation.actionable_next_step),
        related_mechanic_ids: explanation
            .related_mechanic_ids
            .iter()
            .map(|id| sanitize_explainer_text_ascii(id))
            .collect(),
        related_mechanics: Vec::new(),
        digest: 0,
    };
    snapshot.digest = compute_coach_digest(&snapshot);
    snapshot
}

/// Builds a pure-ASCII [`AsciiRejectionCoachSnapshot`] for `code` with optional context
/// and hydrated related mechanic tooltips at [`ExplainDepth::Standard`].
#[must_use]
pub fn explain_rejection_coach_ascii(
    code: RejectionCode,
    context: Option<&str>,
) -> AsciiRejectionCoachSnapshot {
    let explainer = MechanicExplainer::new();
    explainer.explain_rejection_coach_snapshot(code, context)
}

/// Helper used by [`MechanicExplainer::explain_rejection_coach_snapshot`] to hydrate related mechanics.
pub(crate) fn build_coach_snapshot_with_explainer(
    explainer: &MechanicExplainer,
    code: RejectionCode,
    context: Option<&str>,
) -> AsciiRejectionCoachSnapshot {
    let explanation = explain_rejection_code(code, context);
    let mut snapshot = to_ascii_rejection_coach(&explanation);
    for id in &explanation.related_mechanic_ids {
        if let Some(card) = explainer.explain(id, ExplainDepth::Standard) {
            snapshot
                .related_mechanics
                .push(to_ascii_tooltip_card(&card));
        }
    }
    snapshot.digest = compute_coach_digest(&snapshot);
    snapshot
}

fn compute_ascii_stack_digest(s: &AsciiTooltipStackSnapshot) -> u64 {
    let mut buf = format!(
        "STACK|{}|{}|{}\n",
        s.card_name, s.depth_label, s.omitted_count
    );
    for tt in &s.tooltips {
        let _ = writeln!(buf, "TT|{}|{}|{}", tt.mechanic_id, tt.cr_citation, tt.body);
    }
    for tip in &s.interaction_tips {
        let _ = writeln!(buf, "TIP|{}|{}|{}", tip.id, tip.cr_citation, tip.summary);
    }
    fnv1a_64(buf.as_bytes())
}

fn compute_coach_digest(s: &AsciiRejectionCoachSnapshot) -> u64 {
    let mut buf = format!(
        "COACH|{:?}|{}|{}|{}|{}\n",
        s.code, s.title, s.cr_citation, s.summary, s.actionable_next_step
    );
    for rel in &s.related_mechanic_ids {
        let _ = writeln!(buf, "REL:{rel}");
    }
    for mech in &s.related_mechanics {
        let _ = writeln!(buf, "DEF:{}|{}", mech.mechanic_id, mech.body);
    }
    fnv1a_64(buf.as_bytes())
}

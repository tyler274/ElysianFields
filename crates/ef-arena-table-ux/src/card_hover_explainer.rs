//! Live MTG Arena card hover explanation, colorblind-safe mana pip badges,
//! balanced reminder-text folding, and bounded keyword-chain tooltips.
//!
//! Pure-Rust, zero-Bevy, zero-float, `wasm32`-clean, and deterministic.
//! Reuses [`ef_arena_ux`] mana tokenization, oracle text fitting, and bounded
//! mechanics explainer stacks while preserving all existing APIs.

use ef_arena_ux::{
    MAX_EXPLAINER_CARDS, MAX_EXPLAINER_DEPTH, ManaGlyphSpec, ManaPipColor, ManaTokenKind,
    MechanicExplainerCard, MechanicKind, OracleTextBoxParams, OracleTextFit,
    build_explainer_stack_bounded, extract_mechanics_from_text, fit_oracle_text,
    tokenize_inline_text, tokenize_mana_cost,
};
use ef_mtg_rules::KeywordAbility;
use serde::{Deserialize, Serialize};

/// Colorblind-accessible mana or action pip badge pairing an ASCII code with a
/// distinct shape and hatching pattern tag so color is never the sole cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorblindPipBadge {
    /// Original braced token (for example `"{W/U}"`).
    pub raw_token: String,
    /// Short pure-ASCII display code (for example `"[W/U]"`).
    pub ascii_code: String,
    /// Distinct colorblind-safe silhouette identifier (for example `"SUN"` or `"SPLIT"`).
    pub shape_code: String,
    /// Secondary pattern hint for high-contrast or monochrome rendering.
    pub pattern_tag: String,
    /// Accessible plain-English label sourced from `ef-arena-ux`.
    pub accessible_label: String,
    /// Vector fallback glyph ID sourced from `ef-arena-ux`.
    pub vector_glyph_id: String,
}

/// Result of scanning and optionally folding parenthesized reminder text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderFoldResult {
    /// Oracle text ready for display (either folded or with reminders kept inline).
    pub display_text: String,
    /// Extracted balanced top-level reminder clauses (trimmed, without outer parens).
    pub folded_clauses: Vec<String>,
    /// Number of balanced top-level reminder clauses detected.
    pub folded_count: usize,
    /// Count of unmatched `'('` or `')'` characters left safely visible in `display_text`.
    pub unbalanced_paren_count: usize,
}

/// Inputs for building a deterministic live card hover explanation tooltip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardHoverExplainerInput {
    /// Card title shown in the hover header.
    pub title: String,
    /// Raw braced mana cost string (for example `"{1}{W}{U}"`).
    pub mana_cost: String,
    /// Full type line (for example `"Legendary Creature -- Explorer"`).
    pub type_line: String,
    /// Full oracle rules text (including any reminder clauses).
    pub oracle_text: String,
    /// Optional explicit mechanic tags attached by the rules engine or card DB.
    pub explicit_mechanics: Vec<MechanicKind>,
    /// Optional rule-engine keyword abilities present on the object.
    pub rule_keywords: Vec<KeywordAbility>,
    /// When `true`, balanced parenthesized reminder clauses are folded out of `oracle_display_text`.
    pub fold_reminders: bool,
    /// Maximum nesting depth for the keyword-chain explainer stack (clamped to `MAX_EXPLAINER_DEPTH`).
    pub max_explainer_depth: u8,
    /// Maximum total cards in the keyword-chain explainer stack (clamped to `MAX_EXPLAINER_CARDS`).
    pub max_explainer_cards: usize,
    /// Oracle text-box sizing parameters passed to `ef_arena_ux::fit_oracle_text`.
    pub text_box: OracleTextBoxParams,
}

impl Default for CardHoverExplainerInput {
    fn default() -> Self {
        Self {
            title: String::new(),
            mana_cost: String::new(),
            type_line: String::new(),
            oracle_text: String::new(),
            explicit_mechanics: Vec::new(),
            rule_keywords: Vec::new(),
            fold_reminders: true,
            max_explainer_depth: MAX_EXPLAINER_DEPTH,
            max_explainer_cards: MAX_EXPLAINER_CARDS,
            text_box: OracleTextBoxParams::default(),
        }
    }
}

/// Deterministic hover explanation tooltip ready for native or WASM rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardHoverExplainerTooltip {
    /// Card title.
    pub title: String,
    /// Type line.
    pub type_line: String,
    /// Colorblind-safe mana pip badges derived from `mana_cost`.
    pub pip_badges: Vec<ColorblindPipBadge>,
    /// Oracle text after applying the reminder-folding policy.
    pub oracle_display_text: String,
    /// Balanced reminder clauses extracted for expandable inspection.
    pub folded_reminders: Vec<String>,
    /// Count of unbalanced parentheses left visible to prevent losing rules text.
    pub unbalanced_paren_count: usize,
    /// Deterministic text-box fit result guaranteed not to exceed box height.
    pub text_fit: OracleTextFit,
    /// Bounded, duplicate-free keyword and mechanics explainer stack.
    pub keyword_chain: Vec<MechanicExplainerCard>,
    /// `true` if requested depth/card limits were clamped or the stack hit the card cap.
    pub chain_truncated_to_caps: bool,
    /// Deterministic 64-bit snapshot digest sensitive to visible tooltip fields.
    pub digest_u64: u64,
}

fn color_shape_and_pattern(color: ManaPipColor) -> (&'static str, &'static str) {
    match color {
        ManaPipColor::White => ("SUN", "SOLID_GOLD"),
        ManaPipColor::Blue => ("DROP", "WAVE"),
        ManaPipColor::Black => ("SKULL", "DOTS"),
        ManaPipColor::Red => ("FLAME", "DIAG_STRIPE"),
        ManaPipColor::Green => ("TREE", "CROSS"),
        ManaPipColor::Colorless => ("DIAMOND", "HOLLOW"),
    }
}

fn badge_from_glyph(spec: &ManaGlyphSpec) -> ColorblindPipBadge {
    let (shape_code, pattern_tag) = match spec.kind {
        ManaTokenKind::Mana(color) => color_shape_and_pattern(color),
        ManaTokenKind::Generic(_) => ("CIRCLE", "RING"),
        ManaTokenKind::VariableX => ("STAR", "CHECKER"),
        ManaTokenKind::Tap => ("TAP_ARROW", "CW_ARC"),
        ManaTokenKind::Untap => ("UNTAP_ARROW", "CCW_ARC"),
        ManaTokenKind::Hybrid(_, _) => ("SPLIT", "HALF_SPLIT"),
        ManaTokenKind::Twobrid(_) => ("TWOBRID", "RING_SPLIT"),
        ManaTokenKind::Phyrexian(_) => ("PHY", "SLASH"),
        ManaTokenKind::Snow => ("SNOW", "HEX"),
        ManaTokenKind::Energy => ("BOLT", "ZIGZAG"),
    };
    let bare = spec
        .raw_token
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(&spec.raw_token);
    ColorblindPipBadge {
        raw_token: spec.raw_token.clone(),
        ascii_code: format!("[{bare}]"),
        shape_code: shape_code.to_string(),
        pattern_tag: pattern_tag.to_string(),
        accessible_label: spec.accessible_label.clone(),
        vector_glyph_id: spec.vector_glyph_id.clone(),
    }
}

/// Converts a single mana/action symbol (braced like `"{W/U}"` or bare like `"W/U"`)
/// into a [`ColorblindPipBadge`]. Unknown symbols fall back to an explicit `"UNKNOWN"` badge.
#[must_use]
pub fn colorblind_pip_badge(symbol: &str) -> ColorblindPipBadge {
    let trimmed = symbol.trim();
    let braced = if trimmed.starts_with('{') && trimmed.ends_with('}') {
        trimmed.to_string()
    } else {
        format!("{{{trimmed}}}")
    };
    let specs = tokenize_mana_cost(&braced);
    if let Some(first) = specs.first() {
        return badge_from_glyph(first);
    }
    let bare = braced
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(trimmed);
    let ascii_code = format!("[{bare}]");
    let accessible_label = format!("Symbol {bare}");
    ColorblindPipBadge {
        raw_token: braced,
        ascii_code,
        shape_code: "UNKNOWN".to_string(),
        pattern_tag: "DASHED".to_string(),
        accessible_label,
        vector_glyph_id: "glyph_unknown".to_string(),
    }
}

/// Converts a full braced mana cost string into ordered [`ColorblindPipBadge`] entries.
#[must_use]
pub fn colorblind_pip_badges_for_cost(mana_cost: &str) -> Vec<ColorblindPipBadge> {
    tokenize_mana_cost(mana_cost)
        .iter()
        .map(badge_from_glyph)
        .collect()
}

fn collapse_horizontal_spaces(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for (line_idx, raw_line) in input.split('\n').enumerate() {
        if line_idx > 0 {
            out.push('\n');
        }
        let mut prev_space = false;
        let mut line_buf = String::with_capacity(raw_line.len());
        for ch in raw_line.chars() {
            if ch == ' ' || ch == '\t' {
                if !prev_space && !line_buf.is_empty() {
                    line_buf.push(' ');
                }
                prev_space = true;
            } else {
                prev_space = false;
                if matches!(ch, '.' | ',' | ';' | ':') && line_buf.ends_with(' ') {
                    line_buf.pop();
                }
                line_buf.push(ch);
            }
        }
        out.push_str(line_buf.trim_end());
    }
    out.trim().to_string()
}

/// Scans `oracle_text` for top-level balanced `(...)` reminder clauses.
///
/// Nested parentheses stay grouped inside their enclosing top-level clause.
/// Unclosed `'('` or stray `')'` characters are preserved verbatim in `display_text`
/// and counted in `unbalanced_paren_count` so rules text is never silently dropped.
#[must_use]
pub fn fold_reminder_clauses(oracle_text: &str, keep_inline: bool) -> ReminderFoldResult {
    let mut display = String::with_capacity(oracle_text.len());
    let mut folded_clauses = Vec::new();
    let mut current_clause = String::new();
    let mut depth = 0usize;
    let mut unbalanced_paren_count = 0usize;

    for ch in oracle_text.chars() {
        match ch {
            '(' => {
                if depth > 0 {
                    current_clause.push(ch);
                } else {
                    current_clause.clear();
                }
                depth += 1;
            }
            ')' => {
                if depth == 0 {
                    unbalanced_paren_count += 1;
                    display.push(ch);
                } else {
                    depth -= 1;
                    if depth == 0 {
                        let trimmed = current_clause.trim();
                        if !trimmed.is_empty() {
                            folded_clauses.push(trimmed.to_string());
                        }
                        if keep_inline {
                            display.push('(');
                            display.push_str(&current_clause);
                            display.push(')');
                        } else {
                            display.push(' ');
                        }
                        current_clause.clear();
                    } else {
                        current_clause.push(ch);
                    }
                }
            }
            _ => {
                if depth > 0 {
                    current_clause.push(ch);
                } else {
                    display.push(ch);
                }
            }
        }
    }

    if depth > 0 {
        unbalanced_paren_count += depth;
        for _ in 0..depth {
            display.push('(');
        }
        display.push_str(&current_clause);
    }

    let display_text = if keep_inline {
        oracle_text.trim().to_string()
    } else {
        collapse_horizontal_spaces(&display)
    };
    let folded_count = folded_clauses.len();

    ReminderFoldResult {
        display_text,
        folded_clauses,
        folded_count,
        unbalanced_paren_count,
    }
}

/// Small local 64-bit mixing digest (rotate-multiply) keeping `ef-arena-table-ux`
/// free of new crate dependencies while remaining deterministic across platforms.
fn hover_mix_bytes(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc ^= u64::from(b);
        acc = acc.rotate_left(13).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    acc ^= 0xff;
    acc.rotate_left(7).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

fn compute_hover_digest(tooltip: &CardHoverExplainerTooltip) -> u64 {
    let mut acc = 0x243f_6a88_85a3_08d3_u64;
    acc = hover_mix_bytes(acc, tooltip.title.as_bytes());
    acc = hover_mix_bytes(acc, tooltip.type_line.as_bytes());
    for badge in &tooltip.pip_badges {
        acc = hover_mix_bytes(acc, badge.ascii_code.as_bytes());
        acc = hover_mix_bytes(acc, badge.shape_code.as_bytes());
    }
    acc = hover_mix_bytes(acc, tooltip.oracle_display_text.as_bytes());
    for clause in &tooltip.folded_reminders {
        acc = hover_mix_bytes(acc, clause.as_bytes());
    }
    acc = hover_mix_bytes(acc, &tooltip.unbalanced_paren_count.to_le_bytes());
    acc = hover_mix_bytes(acc, &tooltip.text_fit.font_size_px.to_le_bytes());
    acc = hover_mix_bytes(acc, &[u8::from(tooltip.text_fit.overflows)]);
    acc = hover_mix_bytes(acc, &[u8::from(tooltip.chain_truncated_to_caps)]);
    for card in &tooltip.keyword_chain {
        acc = hover_mix_bytes(acc, card.title.as_bytes());
        acc = hover_mix_bytes(acc, &[card.depth]);
    }
    acc
}

/// Builds a live hover explanation tooltip combining colorblind pip badges,
/// optional reminder folding, dynamic oracle text fit, and a bounded keyword chain.
///
/// Mechanics are extracted from the **full** `input.oracle_text` so folding
/// reminder clauses never hides keyword explanations.
#[must_use]
pub fn build_card_hover_explainer(input: &CardHoverExplainerInput) -> CardHoverExplainerTooltip {
    let pip_badges = colorblind_pip_badges_for_cost(&input.mana_cost);
    let fold = fold_reminder_clauses(&input.oracle_text, !input.fold_reminders);

    let tokens = tokenize_inline_text(&fold.display_text);
    let text_fit = fit_oracle_text(&tokens, input.text_box);

    let roots = extract_mechanics_from_text(
        &input.explicit_mechanics,
        &input.rule_keywords,
        &input.oracle_text,
        &input.type_line,
    );

    let depth_cap = input.max_explainer_depth.min(MAX_EXPLAINER_DEPTH);
    let card_cap = input.max_explainer_cards.min(MAX_EXPLAINER_CARDS);
    let requested_clamped = input.max_explainer_depth > MAX_EXPLAINER_DEPTH
        || input.max_explainer_cards > MAX_EXPLAINER_CARDS;
    let keyword_chain = build_explainer_stack_bounded(&roots, depth_cap, card_cap);
    let chain_truncated_to_caps =
        requested_clamped || (card_cap > 0 && keyword_chain.len() >= card_cap);

    let mut tooltip = CardHoverExplainerTooltip {
        title: input.title.clone(),
        type_line: input.type_line.clone(),
        pip_badges,
        oracle_display_text: fold.display_text,
        folded_reminders: fold.folded_clauses,
        unbalanced_paren_count: fold.unbalanced_paren_count,
        text_fit,
        keyword_chain,
        chain_truncated_to_caps,
        digest_u64: 0,
    };
    tooltip.digest_u64 = compute_hover_digest(&tooltip);
    tooltip
}

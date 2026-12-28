//! Pure-ASCII hover card fit summaries combining canonical non-overlapping frame
//! bounds, colorblind-safe pip shape tags, and balanced reminder folding.
//!
//! Pure-Rust, zero-Bevy, zero-float, `wasm32`-clean, and deterministic.
//! Reuses [`crate::ascii_fallback`], [`crate::card_frame_layout_and_text_fit_bounds`],
//! [`crate::model::parse_mana_cost`], and [`crate::fnv1a_64`].

use serde::{Deserialize, Serialize};

use crate::ascii_fallback::{format_mana_pip_ascii, is_pure_ascii, sanitize_card_text_ascii};
use crate::card_frame_layout_and_text_fit_bounds::{
    CardFrameBoundsError, CardFrameLayoutReport, canonical_card_frame_boxes,
    compute_frame_layout_report,
};
use crate::fnv1a_64;
use crate::model::{ManaColor, ManaPip, parse_mana_cost};

/// Pure-ASCII mana pip descriptor paired with a distinct colorblind shape tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverPipBadgeAscii {
    /// Raw sanitized pip symbol (for example `"W/U"`).
    pub raw_symbol: String,
    /// Bracketed pure-ASCII pip badge (for example `"[W/U]"`).
    pub ascii_badge: String,
    /// Distinct colorblind-safe shape tag (for example `"SUN"`, `"DROP"`, `"SPLIT"`).
    pub shape_tag: String,
}

/// Pure-ASCII result of scanning and optionally folding parenthesized reminder text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverReminderFoldAscii {
    /// Pure-ASCII oracle text ready for layout fitting and display.
    pub display_text: String,
    /// Pure-ASCII balanced top-level reminder clauses extracted for expandable tooltips.
    pub folded_clauses: Vec<String>,
    /// Unmatched `'('` or `')'` count left safely visible in `display_text`.
    pub unbalanced_paren_count: usize,
}

/// Compact hover card fit report ready for desktop or WASM fallback tooltips.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverCardFitSummary {
    /// Pure-ASCII card title.
    pub title_ascii: String,
    /// Concatenated bracketed pure-ASCII mana pip cost.
    pub mana_cost_ascii: String,
    /// Individual pure-ASCII pip badges with colorblind shape tags.
    pub pip_badges: Vec<HoverPipBadgeAscii>,
    /// Pure-ASCII oracle text after applying the reminder-folding policy.
    pub oracle_display_ascii: String,
    /// Pure-ASCII extracted balanced reminder clauses.
    pub folded_reminders_ascii: Vec<String>,
    /// Count of unbalanced parentheses left visible in `oracle_display_ascii`.
    pub unbalanced_paren_count: usize,
    /// Verified non-overlapping canonical frame layout and oracle font step-down plan.
    pub layout_report: CardFrameLayoutReport,
    /// `true` when every emitted string field is guaranteed pure ASCII.
    pub all_pure_ascii: bool,
    /// Deterministic 64-bit FNV-1a digest over all visible summary fields.
    pub digest_u64: u64,
}

const fn mana_color_shape_tag(color: ManaColor) -> &'static str {
    match color {
        ManaColor::White => "SUN",
        ManaColor::Blue => "DROP",
        ManaColor::Black => "SKULL",
        ManaColor::Red => "FLAME",
        ManaColor::Green => "TREE",
        ManaColor::Colorless => "DIAMOND",
    }
}

/// Converts a parsed [`ManaPip`] into a pure-ASCII [`HoverPipBadgeAscii`].
#[must_use]
pub fn hover_pip_badge_ascii(pip: &ManaPip) -> HoverPipBadgeAscii {
    let shape_tag = match pip {
        ManaPip::Generic(_) => "CIRCLE",
        ManaPip::Variable(_) => "STAR",
        ManaPip::Colored(color) => mana_color_shape_tag(*color),
        ManaPip::Hybrid(_, _) => "SPLIT",
        ManaPip::Phyrexian(_) => "PHY",
        ManaPip::Snow => "SNOW",
        ManaPip::Raw(_) => "RAW",
    };
    HoverPipBadgeAscii {
        raw_symbol: sanitize_card_text_ascii(&pip.symbol()),
        ascii_badge: format_mana_pip_ascii(pip),
        shape_tag: shape_tag.to_string(),
    }
}

fn collapse_spaces_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for (idx, line) in input.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let mut prev_space = false;
        let mut buf = String::with_capacity(line.len());
        for ch in line.chars() {
            if ch == ' ' || ch == '\t' {
                if !prev_space && !buf.is_empty() {
                    buf.push(' ');
                }
                prev_space = true;
            } else {
                prev_space = false;
                if matches!(ch, '.' | ',' | ';' | ':') && buf.ends_with(' ') {
                    buf.pop();
                }
                buf.push(ch);
            }
        }
        out.push_str(buf.trim_end());
    }
    out.trim().to_string()
}

/// Sanitizes `oracle_text` to pure ASCII and optionally folds balanced top-level
/// `(...)` reminder clauses while keeping unclosed or stray parentheses visible.
#[must_use]
pub fn fold_hover_reminders_ascii(
    oracle_text: &str,
    fold_reminders: bool,
) -> HoverReminderFoldAscii {
    let clean = sanitize_card_text_ascii(oracle_text);
    let mut display = String::with_capacity(clean.len());
    let mut folded_clauses = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut unbalanced_paren_count = 0usize;

    for ch in clean.chars() {
        match ch {
            '(' => {
                if depth > 0 {
                    current.push(ch);
                } else {
                    current.clear();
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
                        let trimmed = current.trim();
                        if !trimmed.is_empty() {
                            folded_clauses.push(trimmed.to_string());
                        }
                        if fold_reminders {
                            display.push(' ');
                        } else {
                            display.push('(');
                            display.push_str(&current);
                            display.push(')');
                        }
                        current.clear();
                    } else {
                        current.push(ch);
                    }
                }
            }
            _ => {
                if depth > 0 {
                    current.push(ch);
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
        display.push_str(&current);
    }

    let display_text = if fold_reminders {
        collapse_spaces_ascii(&display)
    } else {
        clean.trim().to_string()
    };

    HoverReminderFoldAscii {
        display_text,
        folded_clauses,
        unbalanced_paren_count,
    }
}

fn push_field(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    buf.extend_from_slice(bytes);
}

/// Builds a pure-ASCII hover card fit summary against canonical non-overlapping
/// card frame bounds (`0..=10_000` bps).
///
/// # Errors
///
/// Propagates [`CardFrameBoundsError`] if frame box validation fails.
pub fn build_hover_card_fit_summary(
    title: &str,
    mana_cost: &str,
    oracle_text: &str,
    fold_reminders: bool,
) -> Result<HoverCardFitSummary, CardFrameBoundsError> {
    let title_ascii = sanitize_card_text_ascii(title.trim());
    let pips = parse_mana_cost(mana_cost);
    let pip_badges: Vec<HoverPipBadgeAscii> = pips.iter().map(hover_pip_badge_ascii).collect();
    let mut mana_cost_ascii = String::with_capacity(pip_badges.len() * 4);
    for badge in &pip_badges {
        mana_cost_ascii.push_str(&badge.ascii_badge);
    }

    let folded = fold_hover_reminders_ascii(oracle_text, fold_reminders);
    let layout_report =
        compute_frame_layout_report(canonical_card_frame_boxes(), &folded.display_text)?;

    let all_pure_ascii = is_pure_ascii(&title_ascii)
        && is_pure_ascii(&mana_cost_ascii)
        && is_pure_ascii(&folded.display_text)
        && pip_badges.iter().all(|b| {
            is_pure_ascii(&b.raw_symbol)
                && is_pure_ascii(&b.ascii_badge)
                && is_pure_ascii(&b.shape_tag)
        })
        && folded.folded_clauses.iter().all(|c| is_pure_ascii(c));

    let mut digest_buf = Vec::with_capacity(128);
    push_field(&mut digest_buf, title_ascii.as_bytes());
    push_field(&mut digest_buf, mana_cost_ascii.as_bytes());
    for badge in &pip_badges {
        push_field(&mut digest_buf, badge.shape_tag.as_bytes());
    }
    push_field(&mut digest_buf, folded.display_text.as_bytes());
    for clause in &folded.folded_clauses {
        push_field(&mut digest_buf, clause.as_bytes());
    }
    digest_buf.extend_from_slice(&folded.unbalanced_paren_count.to_le_bytes());
    digest_buf.extend_from_slice(&layout_report.digest_u64.to_le_bytes());
    digest_buf.push(u8::from(all_pure_ascii));

    Ok(HoverCardFitSummary {
        title_ascii,
        mana_cost_ascii,
        pip_badges,
        oracle_display_ascii: folded.display_text,
        folded_reminders_ascii: folded.folded_clauses,
        unbalanced_paren_count: folded.unbalanced_paren_count,
        layout_report,
        all_pure_ascii,
        digest_u64: fnv1a_64(&digest_buf),
    })
}

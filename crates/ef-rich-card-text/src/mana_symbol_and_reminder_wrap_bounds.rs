#![forbid(unsafe_code)]
//! Bounded pure-integer oracle line wrapping with inline mana-symbol run width
//! accounting and UTF-8-safe reminder-text folding/truncation caps.
//!
//! Zero-Bevy, zero-float, `wasm32`-clean, pure ASCII, and strictly free of
//! unordered maps, wall-clock reads, or PRNG state.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default maximum line count allowed inside a card oracle text box.
pub const MAX_WRAP_LINES_CAP: u16 = 32;

/// Default maximum consecutive inline mana-symbol pips in a single unbreakable run.
pub const MAX_INLINE_SYMBOL_RUN: u8 = 16;

/// Hard maximum reminder-text byte cap before folding/truncation.
pub const MAX_REMINDER_BYTES: usize = 240;

/// Minimum allowed line width in milli-pixels.
pub const MIN_WRAP_LINE_WIDTH_MILLI_PX: u32 = 1_000;

/// Maximum allowed line width in milli-pixels.
pub const MAX_WRAP_LINE_WIDTH_MILLI_PX: u32 = 400_000;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const RICH_TEXT_WRAP_KANI_HARNESS_COUNT: usize = 2;

/// Typed error returned when wrap constraints fall outside safe integer bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum WrapBoundsError {
    /// Line width fell outside `MIN_WRAP_LINE_WIDTH_MILLI_PX..=MAX_WRAP_LINE_WIDTH_MILLI_PX`.
    #[error("invalid wrap line width {width_milli_px} milli-px")]
    InvalidLineWidth { width_milli_px: u32 },
    /// Line count limit was zero or exceeded `MAX_WRAP_LINES_CAP`.
    #[error("invalid max_lines {max_lines} (expected 1..={MAX_WRAP_LINES_CAP})")]
    InvalidMaxLines { max_lines: u16 },
}

/// Pure-integer width of a consecutive inline mana-symbol run (`{W}{U}{B}...`).
///
/// Exact formula: `0` when `symbol_count == 0`, else
/// `symbol_count * pip_width_milli_px + (symbol_count - 1) * gap_milli_px`.
#[must_use]
pub const fn symbol_run_width_milli_px(
    symbol_count: u32,
    pip_width_milli_px: u32,
    gap_milli_px: u32,
) -> u64 {
    if symbol_count == 0 {
        return 0;
    }
    let pips = (symbol_count as u64) * (pip_width_milli_px as u64);
    let gaps = ((symbol_count - 1) as u64) * (gap_milli_px as u64);
    pips + gaps
}

/// Overflow-safe line-fit predicate for appending a token after `used_milli_px`.
#[must_use]
pub const fn can_fit_token_on_line(
    used_milli_px: u32,
    token_milli_px: u32,
    space_milli_px: u32,
    max_line_width_milli_px: u32,
) -> bool {
    let sep = if used_milli_px == 0 {
        0u64
    } else {
        space_milli_px as u64
    };
    let next = (used_milli_px as u64) + sep + (token_milli_px as u64);
    next <= max_line_width_milli_px as u64
}

/// Result of folding or capping an italic reminder-text segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoldedReminderResult {
    pub text: String,
    pub original_bytes: usize,
    pub emitted_bytes: usize,
    pub folded: bool,
    pub truncated: bool,
}

/// Folds or truncates reminder text strictly within `min(max_bytes, MAX_REMINDER_BYTES)`
/// on a valid UTF-8 character boundary.
#[must_use]
pub fn fold_reminder_text_bounded(
    reminder: &str,
    max_bytes: usize,
    show_reminders: bool,
) -> FoldedReminderResult {
    let original_bytes = reminder.len();
    if !show_reminders {
        return FoldedReminderResult {
            text: String::new(),
            original_bytes,
            emitted_bytes: 0,
            folded: true,
            truncated: false,
        };
    }
    let cap = if max_bytes < MAX_REMINDER_BYTES {
        max_bytes
    } else {
        MAX_REMINDER_BYTES
    };
    if original_bytes <= cap {
        return FoldedReminderResult {
            text: reminder.to_owned(),
            original_bytes,
            emitted_bytes: original_bytes,
            folded: false,
            truncated: false,
        };
    }
    if cap < 3 {
        return FoldedReminderResult {
            text: String::new(),
            original_bytes,
            emitted_bytes: 0,
            folded: true,
            truncated: true,
        };
    }
    let body_cap = cap - 3;
    let mut end = 0usize;
    for (idx, ch) in reminder.char_indices() {
        let next_end = idx + ch.len_utf8();
        if next_end > body_cap {
            break;
        }
        end = next_end;
    }
    let mut out = String::with_capacity(end + 3);
    out.push_str(&reminder[..end]);
    out.push_str("...");
    let emitted_bytes = out.len();
    FoldedReminderResult {
        text: out,
        original_bytes,
        emitted_bytes,
        folded: false,
        truncated: true,
    }
}

/// Single measurable oracle token participating in bounded line wrapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WrapToken {
    Word {
        text: String,
        width_milli_px: u32,
    },
    ManaSymbolRun {
        symbol_count: u8,
        pip_width_milli_px: u32,
        gap_milli_px: u32,
    },
    Reminder {
        text: String,
        width_milli_px: u32,
    },
}

impl WrapToken {
    /// Width of this token in milli-pixels (capped at `u32::MAX`).
    #[must_use]
    pub fn width_milli_px(&self) -> u32 {
        match self {
            Self::Word { width_milli_px, .. } | Self::Reminder { width_milli_px, .. } => {
                *width_milli_px
            }
            Self::ManaSymbolRun {
                symbol_count,
                pip_width_milli_px,
                gap_milli_px,
            } => {
                let w = symbol_run_width_milli_px(
                    u32::from(*symbol_count),
                    *pip_width_milli_px,
                    *gap_milli_px,
                );
                w.min(u64::from(u32::MAX)) as u32
            }
        }
    }
}

/// One laid-out wrapped line containing its exact integer width.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedWrapLine {
    pub line_index: u16,
    pub width_milli_px: u32,
    pub token_count: u16,
    pub symbol_count: u16,
}

/// Complete bounded wrapping result guaranteed never to exceed `max_lines`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrappedOracleResult {
    pub lines: Vec<BoundedWrapLine>,
    pub max_line_width_milli_px: u32,
    pub max_line_width_used_milli_px: u32,
    pub total_words: u32,
    pub total_symbols: u32,
    pub folded_reminders: u32,
    pub truncated_reminders: u32,
    pub truncated_lines: bool,
    pub single_token_overflow: bool,
}

/// Greedily wraps `tokens` into at most `max_lines` lines within `max_line_width_milli_px`.
pub fn wrap_tokens_bounded(
    tokens: &[WrapToken],
    max_line_width_milli_px: u32,
    max_lines: u16,
    space_width_milli_px: u32,
) -> Result<WrappedOracleResult, WrapBoundsError> {
    if !(MIN_WRAP_LINE_WIDTH_MILLI_PX..=MAX_WRAP_LINE_WIDTH_MILLI_PX)
        .contains(&max_line_width_milli_px)
    {
        return Err(WrapBoundsError::InvalidLineWidth {
            width_milli_px: max_line_width_milli_px,
        });
    }
    if max_lines == 0 || max_lines > MAX_WRAP_LINES_CAP {
        return Err(WrapBoundsError::InvalidMaxLines { max_lines });
    }

    let mut lines: Vec<BoundedWrapLine> = Vec::new();
    let mut cur_width: u32 = 0;
    let mut cur_tokens: u16 = 0;
    let mut cur_symbols: u16 = 0;
    let mut max_used: u32 = 0;
    let mut total_words: u32 = 0;
    let mut total_symbols: u32 = 0;
    let mut truncated_lines = false;
    let mut single_token_overflow = false;

    for tok in tokens {
        let tok_w = tok.width_milli_px();
        let tok_syms = match tok {
            WrapToken::ManaSymbolRun { symbol_count, .. } => u16::from(*symbol_count),
            WrapToken::Word { .. } | WrapToken::Reminder { .. } => 0,
        };
        if matches!(tok, WrapToken::Word { .. }) {
            total_words = total_words.saturating_add(1);
        }
        total_symbols = total_symbols.saturating_add(u32::from(tok_syms));

        if cur_tokens == 0 {
            if tok_w > max_line_width_milli_px {
                single_token_overflow = true;
            }
            cur_width = tok_w.min(max_line_width_milli_px);
            cur_tokens = 1;
            cur_symbols = tok_syms;
            if cur_width > max_used {
                max_used = cur_width;
            }
        } else if can_fit_token_on_line(
            cur_width,
            tok_w,
            space_width_milli_px,
            max_line_width_milli_px,
        ) {
            cur_width = cur_width
                .saturating_add(space_width_milli_px)
                .saturating_add(tok_w);
            cur_tokens = cur_tokens.saturating_add(1);
            cur_symbols = cur_symbols.saturating_add(tok_syms);
            if cur_width > max_used {
                max_used = cur_width;
            }
        } else {
            let next_idx = u16::try_from(lines.len()).unwrap_or(u16::MAX);
            lines.push(BoundedWrapLine {
                line_index: next_idx,
                width_milli_px: cur_width,
                token_count: cur_tokens,
                symbol_count: cur_symbols,
            });
            if lines.len() >= usize::from(max_lines) {
                truncated_lines = true;
                cur_tokens = 0;
                break;
            }
            if tok_w > max_line_width_milli_px {
                single_token_overflow = true;
            }
            cur_width = tok_w.min(max_line_width_milli_px);
            cur_tokens = 1;
            cur_symbols = tok_syms;
            if cur_width > max_used {
                max_used = cur_width;
            }
        }
    }

    if cur_tokens > 0 && lines.len() < usize::from(max_lines) {
        let idx = u16::try_from(lines.len()).unwrap_or(u16::MAX);
        lines.push(BoundedWrapLine {
            line_index: idx,
            width_milli_px: cur_width,
            token_count: cur_tokens,
            symbol_count: cur_symbols,
        });
    }

    Ok(WrappedOracleResult {
        lines,
        max_line_width_milli_px,
        max_line_width_used_milli_px: max_used,
        total_words,
        total_symbols,
        folded_reminders: 0,
        truncated_reminders: 0,
        truncated_lines,
        single_token_overflow,
    })
}

/// Tokenizes oracle text into words, inline `{...}` mana-symbol runs (capped at
/// `MAX_INLINE_SYMBOL_RUN`), and balanced `(...)` reminder segments, then wraps
/// strictly within `max_line_width_milli_px` and `max_lines`.
pub fn wrap_oracle_text_bounded(
    oracle_text: &str,
    max_line_width_milli_px: u32,
    max_lines: u16,
    char_width_milli_px: u32,
    pip_width_milli_px: u32,
    show_reminders: bool,
) -> Result<WrappedOracleResult, WrapBoundsError> {
    let gap_milli_px = (pip_width_milli_px / 8).max(200);
    let mut tokens: Vec<WrapToken> = Vec::new();
    let mut folded_reminders: u32 = 0;
    let mut truncated_reminders: u32 = 0;

    let chars: Vec<char> = oracle_text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '{' {
            let mut run_count: u8 = 0;
            while i < chars.len() && chars[i] == '{' {
                if let Some(rel_end) = chars[i..].iter().position(|&c| c == '}') {
                    run_count = run_count.saturating_add(1);
                    i += rel_end + 1;
                    if run_count == MAX_INLINE_SYMBOL_RUN {
                        tokens.push(WrapToken::ManaSymbolRun {
                            symbol_count: run_count,
                            pip_width_milli_px,
                            gap_milli_px,
                        });
                        run_count = 0;
                    }
                } else {
                    break;
                }
            }
            if run_count > 0 {
                tokens.push(WrapToken::ManaSymbolRun {
                    symbol_count: run_count,
                    pip_width_milli_px,
                    gap_milli_px,
                });
            }
            if i < chars.len() && chars[i] == '{' {
                i += 1;
            }
            continue;
        }
        if ch == '(' {
            let start = i;
            let mut depth = 0u32;
            while i < chars.len() {
                if chars[i] == '(' {
                    depth = depth.saturating_add(1);
                } else if chars[i] == ')' {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            let folded = fold_reminder_text_bounded(&raw, MAX_REMINDER_BYTES, show_reminders);
            if folded.folded {
                folded_reminders = folded_reminders.saturating_add(1);
            } else {
                if folded.truncated {
                    truncated_reminders = truncated_reminders.saturating_add(1);
                }
                let char_len = u32::try_from(folded.text.chars().count()).unwrap_or(u32::MAX);
                let width_milli_px = char_len.saturating_mul(char_width_milli_px);
                tokens.push(WrapToken::Reminder {
                    text: folded.text,
                    width_milli_px,
                });
            }
            continue;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '{' && chars[i] != '(' {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        let width_milli_px = u32::try_from(word.chars().count())
            .unwrap_or(u32::MAX)
            .saturating_mul(char_width_milli_px);
        tokens.push(WrapToken::Word {
            text: word,
            width_milli_px,
        });
    }

    let mut result = wrap_tokens_bounded(
        &tokens,
        max_line_width_milli_px,
        max_lines,
        char_width_milli_px,
    )?;
    result.folded_reminders = folded_reminders;
    result.truncated_reminders = truncated_reminders;
    Ok(result)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_symbol_run_width_monotone_and_exact() {
        let count: u8 = kani::any();
        let pip_w: u16 = kani::any();
        let gap: u16 = kani::any();
        let w = symbol_run_width_milli_px(u32::from(count), u32::from(pip_w), u32::from(gap));
        if count == 0 {
            assert!(w == 0);
        } else {
            let expected =
                (u64::from(count)) * (u64::from(pip_w)) + (u64::from(count - 1)) * (u64::from(gap));
            assert!(w == expected);
        }
        if count < u8::MAX {
            let w_next =
                symbol_run_width_milli_px(u32::from(count + 1), u32::from(pip_w), u32::from(gap));
            assert!(w_next >= w);
        }
    }

    #[kani::proof]
    fn proof_line_fit_predicate_never_overflows_or_exceeds_width() {
        let used: u32 = kani::any();
        let tok: u32 = kani::any();
        let space: u32 = kani::any();
        let max_w: u32 = kani::any();
        let fits = can_fit_token_on_line(used, tok, space, max_w);
        let sep = if used == 0 { 0u64 } else { u64::from(space) };
        let exact = u64::from(used) + sep + u64::from(tok);
        assert!(fits == (exact <= u64::from(max_w)));
    }
}

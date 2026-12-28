#![forbid(unsafe_code)]
//! Pure-ASCII fallback formatting helpers for Bevy's embedded ASCII `default_font`.
//!
//! When `mana.ttf` / custom Unicode fonts are not mounted (e.g. headless CI, first-frame
//! Bevy default font, or strict ASCII terminals), rendering non-ASCII punctuation
//! (`-`, `-`, `*`, `|`, `Sec.`, `-`, smart quotes) or PUA mana glyphs draws tofu boxes (`?`).
//!
//! Every helper in this module guarantees `output.is_ascii() == true` while leaving the
//! existing [`crate::render`] inline-SVG and [`crate::mana_font`] PUA/CSS modes untouched.

use crate::layout::LaidOutTextBox;
use crate::symbols::SymbolKind;
use crate::tokenizer::{LOYALTY_MINUS_X, LOYALTY_PLUS_X, RichTextSpan, tokenize_oracle_text};
use ef_crossplatform_perf_hud::ColorblindPalette;

/// ASCII divider emitted between oracle text and flavor text blocks.
pub const ASCII_FLAVOR_DIVIDER: &str = "---";

/// ASCII modal bullet prefix replacing Unicode `* `.
pub const ASCII_MODAL_BULLET: &str = "* ";

/// ASCII Saga chapter dash separator replacing Unicode ` -`.
pub const ASCII_SAGA_DASH: &str = " --";

/// Returns `true` when `input` contains zero non-ASCII bytes (safe for Bevy `default_font`).
#[must_use]
pub const fn is_pure_ascii(input: &str) -> bool {
    input.is_ascii()
}

/// Normalizes arbitrary text into printable pure ASCII (preserving `\n`, `\r`, `\t`).
///
/// Maps typographic punctuation, math operators, spaces, arrows, section signs, and
/// common Latin accents to readable ASCII equivalents, drops zero-width codepoints,
/// and replaces any remaining non-ASCII scalar (including PUA glyphs) with `'?'`.
#[must_use]
pub fn sanitize_to_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_ascii() {
            let b = ch as u8;
            if matches!(b, b'\n' | b'\r' | b'\t') || (0x20..=0x7E).contains(&b) {
                out.push(ch);
            }
            continue;
        }
        match ch {
            '\u{2014}' => out.push_str("--"), // em-dash
            '\u{2013}' | '\u{2012}' | '\u{2010}' | '\u{2011}' | '\u{2212}' => out.push('-'), // dashes / minus
            '\u{2022}' | '\u{25CF}' | '\u{25E6}' | '\u{2023}' => out.push('*'), // bullets
            '\u{00B7}' | '\u{22C5}' => out.push('|'),                           // middle dot
            '\u{00D7}' => out.push('x'), // multiplication sign
            '\u{00A7}' => {
                // Avoid double spacing when source already has "Sec. 3.1".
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
            '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}' => {} // drop invisible and bidi format chars
            '\u{2192}' => out.push_str("->"),
            '\u{2190}' => out.push_str("<-"),
            '\u{2194}' => out.push_str("<->"),
            '\u{2264}' => out.push_str("<="),
            '\u{2265}' => out.push_str(">="),
            '\u{2260}' => out.push_str("!="),
            '\u{00B1}' => out.push_str("+/-"),
            '\u{00B0}' => out.push_str(" deg"),
            '\u{00C0}'..='\u{00C5}' => out.push('A'),
            '\u{00E0}'..='\u{00E5}' => out.push('a'),
            '\u{00C6}' => out.push_str("AE"),
            '\u{00E6}' => out.push_str("ae"),
            '\u{00C7}' => out.push('C'),
            '\u{00E7}' => out.push('c'),
            '\u{00C8}'..='\u{00CB}' => out.push('E'),
            '\u{00E8}'..='\u{00EB}' => out.push('e'),
            '\u{00CC}'..='\u{00CF}' => out.push('I'),
            '\u{00EC}'..='\u{00EF}' => out.push('i'),
            '\u{00D1}' => out.push('N'),
            '\u{00F1}' => out.push('n'),
            '\u{00D2}'..='\u{00D6}' | '\u{00D8}' => out.push('O'),
            '\u{00F2}'..='\u{00F6}' | '\u{00F8}' => out.push('o'),
            '\u{00D9}'..='\u{00DC}' => out.push('U'),
            '\u{00F9}'..='\u{00FC}' => out.push('u'),
            '\u{00DD}' => out.push('Y'),
            '\u{00FD}' | '\u{00FF}' => out.push('y'),
            _ => out.push('?'),
        }
    }
    out
}

/// Formats a [`SymbolKind`] as a bracketed pure-ASCII pip token (e.g. `"{W}"` -> `"[W]"`).
#[must_use]
pub fn format_symbol_ascii(kind: &SymbolKind) -> String {
    match kind {
        SymbolKind::Mana(color) => format!("[{}]", color.letter()),
        SymbolKind::Generic(n) => format!("[{n}]"),
        SymbolKind::Variable(ch) => format!("[{}]", ch.to_ascii_uppercase()),
        SymbolKind::Hybrid(a, b) => format!("[{}/{}]", a.letter(), b.letter()),
        SymbolKind::Twobrid(color) => format!("[2/{}]", color.letter()),
        SymbolKind::Phyrexian(color) => format!("[{}/P]", color.letter()),
        SymbolKind::HybridPhyrexian(a, b) => format!("[{}/{}/P]", a.letter(), b.letter()),
        SymbolKind::Tap => "[T]".to_string(),
        SymbolKind::Untap => "[Q]".to_string(),
        SymbolKind::Energy => "[E]".to_string(),
        SymbolKind::Snow => "[S]".to_string(),
        SymbolKind::Chaos => "[CHAOS]".to_string(),
        SymbolKind::Planeswalk => "[P]".to_string(),
        SymbolKind::Acorn => "[A]".to_string(),
        SymbolKind::Unknown(raw) => format!("[{}]", sanitize_to_ascii(raw.trim())),
    }
}

/// Formats a planeswalker loyalty badge as guaranteed pure ASCII (`"[+1]"`, `"[0]"`, `"[-3]"`, `"[-X]"`).
#[must_use]
pub fn format_loyalty_badge_ascii(value: i16) -> String {
    match value {
        LOYALTY_MINUS_X => "[-X]".to_string(),
        LOYALTY_PLUS_X => "[+X]".to_string(),
        0 => "[0]".to_string(),
        v if v > 0 => format!("[+{v}]"),
        v => format!("[{v}]"),
    }
}

/// Formats a Saga chapter list as pure ASCII (e.g. `[1, 2]` -> `"I, II --"`).
#[must_use]
pub fn format_saga_chapters_ascii(chapters: &[u8]) -> String {
    let numerals: Vec<&'static str> = chapters
        .iter()
        .copied()
        .map(chapter_to_roman_ascii)
        .collect();
    format!("{}{ASCII_SAGA_DASH}", numerals.join(", "))
}

/// Returns the pure-ASCII modal spell bullet prefix (`"* "`).
#[must_use]
pub const fn format_modal_bullet_ascii() -> &'static str {
    ASCII_MODAL_BULLET
}

/// Replaces inline braced mana/action tokens (such as `{W}{U}{B}{R}{G}` or `{T}`) with
/// bracketed pure-ASCII badges (`[W][U][B][R][G]`, `[T]`) and sanitizes all surrounding text.
#[must_use]
pub fn replace_inline_symbols_ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut idx = 0;
    let mut plain_start = 0;

    while idx < text.len() {
        let slice = &text[idx..];
        if slice.starts_with('{')
            && let Some(rel_close) = slice.find('}')
        {
            let inner = &slice[1..rel_close];
            if !inner.is_empty() && !inner.contains('{') && !inner.contains('\n') {
                if idx > plain_start {
                    out.push_str(&sanitize_to_ascii(&text[plain_start..idx]));
                }
                let kind = crate::symbols::parse_inline_symbol_kind(&slice[..=rel_close]);
                out.push_str(&format_symbol_ascii(&kind));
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

    if plain_start < text.len() {
        out.push_str(&sanitize_to_ascii(&text[plain_start..]));
    }
    out
}

/// Renders a single [`RichTextSpan`] into pure ASCII suitable for Bevy default-font `TextSpan`.
#[must_use]
pub fn render_span_ascii(span: &RichTextSpan) -> String {
    match span {
        RichTextSpan::Plain(text) | RichTextSpan::ItalicFlavor(text) => sanitize_to_ascii(text),
        RichTextSpan::BoldKeyword { keyword, .. } => sanitize_to_ascii(keyword),
        RichTextSpan::ItalicReminder(text) => replace_inline_symbols_ascii(text),
        RichTextSpan::InlineSymbol(sym) => format_symbol_ascii(&sym.kind),
        RichTextSpan::LoyaltyBadge(value) => format_loyalty_badge_ascii(*value),
        RichTextSpan::SagaChapterBadge(chapters) => format_saga_chapters_ascii(chapters),
        RichTextSpan::ModalBullet => ASCII_MODAL_BULLET.to_string(),
        RichTextSpan::LineBreak => "\n".to_string(),
        RichTextSpan::ParagraphBreak => "\n\n".to_string(),
    }
}

/// Renders a slice of [`RichTextSpan`] values into a single pure-ASCII string.
#[must_use]
pub fn render_spans_ascii(spans: &[RichTextSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        out.push_str(&render_span_ascii(span));
    }
    out
}

/// Tokenizes oracle text (and optional flavor text) and renders it in pure ASCII
/// with zero non-ASCII bytes for Bevy's embedded ASCII `default_font`.
#[must_use]
pub fn render_rich_text_ascii(oracle_text: &str, flavor_text: Option<&str>) -> String {
    let oracle_spans = tokenize_oracle_text(oracle_text, ColorblindPalette::Normal);
    let mut out = render_spans_ascii(&oracle_spans);
    if let Some(flavor) = flavor_text {
        let trimmed = flavor.trim();
        if !trimmed.is_empty() {
            if !out.is_empty() {
                out.push('\n');
                out.push_str(ASCII_FLAVOR_DIVIDER);
                out.push('\n');
            }
            out.push_str(&sanitize_to_ascii(trimmed));
        }
    }
    out
}

/// Renders a pre-computed [`LaidOutTextBox`] into deterministic line-wrapped pure ASCII.
#[must_use]
pub fn render_laid_out_box_ascii(layout: &LaidOutTextBox) -> String {
    let mut out = String::new();
    let mut emitted_divider = false;
    for (line_idx, line) in layout.lines.iter().enumerate() {
        if line.is_flavor && !emitted_divider {
            if line_idx > 0 {
                out.push('\n');
            }
            out.push_str(ASCII_FLAVOR_DIVIDER);
            out.push('\n');
            emitted_divider = true;
        } else if line_idx > 0 {
            out.push('\n');
        }
        for token in &line.tokens {
            out.push_str(&render_span_ascii(&token.span));
        }
    }
    out
}

const fn chapter_to_roman_ascii(chapter: u8) -> &'static str {
    match chapter {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        6 => "VI",
        7 => "VII",
        8 => "VIII",
        9 => "IX",
        10 => "X",
        _ => "?",
    }
}

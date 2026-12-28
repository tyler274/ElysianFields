#![forbid(unsafe_code)]
//! Pure-integer dynamic box-fit typographic line wrapper and layout engine.
//!
//! All coordinates, dimensions, and font sizes use integer units (`milli_px`, `milli_pt`,
//! and basis points) so layout digests are bit-for-bit identical across Desktop, Server,
//! and Browser WASM targets.

use ef_crossplatform_perf_hud::ColorblindPalette;
use serde::{Deserialize, Serialize};

use crate::symbols::InlineSymbol;
use crate::tokenizer::{
    RichTextSpan, extract_hover_mechanics_from_spans, format_loyalty_badge, format_saga_chapters,
    tokenize_oracle_text,
};

/// Default maximum oracle font size (`14.0 pt`).
pub const DEFAULT_MAX_FONT_MILLI_PT: u32 = 14_000;

/// Default minimum oracle font size (`8.0 pt`).
pub const DEFAULT_MIN_FONT_MILLI_PT: u32 = 8_000;

/// Default decrement step between shrink-to-fit attempts (`0.5 pt`).
pub const DEFAULT_FONT_STEP_MILLI_PT: u32 = 500;

/// Default line-height multiplier in basis points (`1.26x`).
pub const DEFAULT_LINE_HEIGHT_BPS: u32 = 12_600;

/// Default extra gap after a paragraph break in basis points (`0.40x` font height).
pub const DEFAULT_PARAGRAPH_GAP_BPS: u32 = 4_000;

/// Default vertical space allocated to the flavor divider rule (`8 px`).
pub const DEFAULT_FLAVOR_DIVIDER_MILLI_PX: u32 = 8_000;

/// Integer bounding box and typographic shrink-to-fit parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextBoxConstraints {
    /// Total oracle box width in milli-pixels.
    pub width_milli_px: u32,
    /// Total oracle box height in milli-pixels.
    pub height_milli_px: u32,
    /// Horizontal inner padding on each side in milli-pixels.
    pub padding_x_milli_px: u32,
    /// Vertical inner padding on top and bottom in milli-pixels.
    pub padding_y_milli_px: u32,
    /// Starting (largest) font size in milli-points.
    pub max_font_milli_pt: u32,
    /// Floor (smallest) font size in milli-points.
    pub min_font_milli_pt: u32,
    /// Decrement step between shrink-to-fit passes in milli-points.
    pub font_step_milli_pt: u32,
    /// Line-height ratio in basis points (`10_000 == 1.0x`).
    pub line_height_bps: u32,
    /// Paragraph spacing ratio in basis points relative to font pixel size.
    pub paragraph_gap_bps: u32,
    /// Vertical clearance reserved for the horizontal divider before flavor text.
    pub flavor_divider_milli_px: u32,
}

impl TextBoxConstraints {
    /// Standard MTG/HSR full-inspect oracle text box (`320 px x 200 px`).
    #[must_use]
    pub const fn standard_card_oracle_box() -> Self {
        Self {
            width_milli_px: 320_000,
            height_milli_px: 200_000,
            padding_x_milli_px: 12_000,
            padding_y_milli_px: 10_000,
            max_font_milli_pt: DEFAULT_MAX_FONT_MILLI_PT,
            min_font_milli_pt: DEFAULT_MIN_FONT_MILLI_PT,
            font_step_milli_pt: DEFAULT_FONT_STEP_MILLI_PT,
            line_height_bps: DEFAULT_LINE_HEIGHT_BPS,
            paragraph_gap_bps: DEFAULT_PARAGRAPH_GAP_BPS,
            flavor_divider_milli_px: DEFAULT_FLAVOR_DIVIDER_MILLI_PX,
        }
    }

    /// Creates custom constraints for a given box size using default font stepping (`14pt -> 8pt`).
    #[must_use]
    pub const fn new(width_milli_px: u32, height_milli_px: u32) -> Self {
        Self {
            width_milli_px,
            height_milli_px,
            padding_x_milli_px: 10_000,
            padding_y_milli_px: 8_000,
            max_font_milli_pt: DEFAULT_MAX_FONT_MILLI_PT,
            min_font_milli_pt: DEFAULT_MIN_FONT_MILLI_PT,
            font_step_milli_pt: DEFAULT_FONT_STEP_MILLI_PT,
            line_height_bps: DEFAULT_LINE_HEIGHT_BPS,
            paragraph_gap_bps: DEFAULT_PARAGRAPH_GAP_BPS,
            flavor_divider_milli_px: DEFAULT_FLAVOR_DIVIDER_MILLI_PX,
        }
    }

    /// Returns the usable inner width in milli-pixels after subtracting horizontal padding.
    #[must_use]
    pub const fn inner_width_milli_px(&self) -> u32 {
        self.width_milli_px
            .saturating_sub(self.padding_x_milli_px.saturating_mul(2))
    }

    /// Returns the usable inner height in milli-pixels after subtracting vertical padding.
    #[must_use]
    pub const fn inner_height_milli_px(&self) -> u32 {
        self.height_milli_px
            .saturating_sub(self.padding_y_milli_px.saturating_mul(2))
    }
}

impl Default for TextBoxConstraints {
    fn default() -> Self {
        Self::standard_card_oracle_box()
    }
}

/// A single span positioned on a wrapped line in integer milli-pixels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionedToken {
    /// Left edge offset relative to the box left edge in milli-pixels.
    pub x_milli_px: u32,
    /// Horizontal advance width of this token in milli-pixels.
    pub width_milli_px: u32,
    /// Line height occupied by this token in milli-pixels.
    pub height_milli_px: u32,
    /// Styled span payload.
    pub span: RichTextSpan,
}

/// One wrapped horizontal line of positioned rich-text tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutLine {
    /// Top offset relative to the box top edge in milli-pixels.
    pub y_milli_px: u32,
    /// Height of this line in milli-pixels.
    pub height_milli_px: u32,
    /// Total width consumed by tokens on this line in milli-pixels.
    pub width_milli_px: u32,
    /// True when this line belongs to the flavor-text section.
    pub is_flavor: bool,
    /// Ordered positioned tokens on this line.
    pub tokens: Vec<PositionedToken>,
}

/// Complete deterministic layout output consumable by Bevy UI or Browser WASM HTML/SVG renderers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaidOutTextBox {
    /// Selected font size in milli-points (`14_000` down to `8_000`).
    pub font_milli_pt: u32,
    /// Derived CSS/logical font size in milli-pixels (`font_milli_pt * 4 / 3`).
    pub font_milli_px: u32,
    /// Single-line vertical advance in milli-pixels.
    pub line_height_milli_px: u32,
    /// Maximum wrapped line width (excluding outer padding) in milli-pixels.
    pub content_width_milli_px: u32,
    /// Total vertical content height (including padding and flavor divider) in milli-pixels.
    pub content_height_milli_px: u32,
    /// Outer target box width in milli-pixels.
    pub box_width_milli_px: u32,
    /// Outer target box height in milli-pixels.
    pub box_height_milli_px: u32,
    /// True when all lines fit within both box width and height without clipping.
    pub fits: bool,
    /// Vertical overflow beyond `box_height_milli_px` in milli-pixels (`0` when `fits`).
    pub overflow_milli_px: u32,
    /// Optional Y position of the horizontal divider rule separating oracle and flavor text.
    pub flavor_divider_y_milli_px: Option<u32>,
    /// Wrapped horizontal lines.
    pub lines: Vec<LayoutLine>,
    /// Deduplicated ordered mechanic IDs found inside the oracle text.
    pub hover_mechanics: Vec<String>,
    /// Colorblind palette applied to inline symbols.
    pub palette: ColorblindPalette,
    /// Deterministic FNV-1a 64-bit hex digest of the layout geometry and content.
    pub digest_hex: String,
}

/// Converts milli-points to integer milli-pixels (`1 pt = 4/3 px`).
#[must_use]
pub const fn milli_pt_to_milli_px(font_milli_pt: u32) -> u32 {
    font_milli_pt.saturating_mul(4) / 3
}

/// Fits oracle text (and optional flavor text) into `constraints` by stepping font size down
/// from `max_font_milli_pt` toward `min_font_milli_pt` until every line fits without clipping.
#[must_use]
pub fn fit_oracle_text_to_box(
    oracle_text: &str,
    flavor_text: Option<&str>,
    constraints: &TextBoxConstraints,
    palette: ColorblindPalette,
) -> LaidOutTextBox {
    let oracle_spans = tokenize_oracle_text(oracle_text, palette);
    let hover_mechanics = extract_hover_mechanics_from_spans(&oracle_spans);
    let trimmed_flavor = flavor_text.map(str::trim).filter(|s| !s.is_empty());

    let step = constraints.font_step_milli_pt.max(1);
    let min_pt = constraints.min_font_milli_pt.max(1);
    let max_pt = constraints.max_font_milli_pt.max(min_pt);

    let mut candidate_pt = max_pt;
    loop {
        let laid_out = layout_at_font_size(
            &oracle_spans,
            trimmed_flavor,
            &hover_mechanics,
            constraints,
            candidate_pt,
            palette,
        );
        if laid_out.fits || candidate_pt <= min_pt {
            return laid_out;
        }
        candidate_pt = candidate_pt.saturating_sub(step).max(min_pt);
    }
}

/// Measures the integer horizontal advance width of a span at `font_milli_px`.
#[must_use]
pub fn measure_span_width_milli_px(span: &RichTextSpan, font_milli_px: u32) -> u32 {
    match span {
        RichTextSpan::Plain(text) => measure_text_milli_px(text, font_milli_px, 1_000),
        RichTextSpan::BoldKeyword { keyword, .. } => {
            measure_text_milli_px(keyword, font_milli_px, 1_080)
        }
        RichTextSpan::ItalicReminder(text) => measure_reminder_milli_px(text, font_milli_px),
        RichTextSpan::ItalicFlavor(text) => measure_text_milli_px(text, font_milli_px, 960),
        RichTextSpan::InlineSymbol(sym) => measure_symbol_milli_px(sym, font_milli_px),
        RichTextSpan::LoyaltyBadge(value) => {
            let label = format_loyalty_badge(*value);
            measure_text_milli_px(&label, font_milli_px, 1_060)
                .saturating_add(font_milli_px / 3)
                .max(font_milli_px.saturating_mul(18) / 10)
        }
        RichTextSpan::SagaChapterBadge(chapters) => {
            let label = format_saga_chapters(chapters);
            measure_text_milli_px(&label, font_milli_px, 1_080).saturating_add(font_milli_px / 2)
        }
        RichTextSpan::ModalBullet => font_milli_px.saturating_mul(750) / 1_000,
        RichTextSpan::LineBreak | RichTextSpan::ParagraphBreak => 0,
    }
}

fn layout_at_font_size(
    oracle_spans: &[RichTextSpan],
    flavor_text: Option<&str>,
    hover_mechanics: &[String],
    constraints: &TextBoxConstraints,
    font_milli_pt: u32,
    palette: ColorblindPalette,
) -> LaidOutTextBox {
    let font_milli_px = milli_pt_to_milli_px(font_milli_pt);
    let line_height_milli_px = u32::try_from(
        u64::from(font_milli_px).saturating_mul(u64::from(constraints.line_height_bps)) / 10_000,
    )
    .unwrap_or(u32::MAX);
    let paragraph_gap_milli_px = u32::try_from(
        u64::from(font_milli_px).saturating_mul(u64::from(constraints.paragraph_gap_bps)) / 10_000,
    )
    .unwrap_or(u32::MAX);
    let inner_width = constraints.inner_width_milli_px();
    let pad_x = constraints.padding_x_milli_px;
    let pad_y = constraints.padding_y_milli_px;

    let mut lines: Vec<LayoutLine> = Vec::new();
    let mut cursor_y = pad_y;
    let mut max_line_width = 0_u32;

    let oracle_atoms = expand_spans_for_wrapping(oracle_spans);
    wrap_atoms(
        &oracle_atoms,
        false,
        inner_width,
        pad_x,
        line_height_milli_px,
        paragraph_gap_milli_px,
        font_milli_px,
        &mut cursor_y,
        &mut max_line_width,
        &mut lines,
    );

    let mut flavor_divider_y_milli_px = None;
    if let Some(flavor) = flavor_text {
        if !lines.is_empty() {
            let divider_gap = constraints.flavor_divider_milli_px;
            flavor_divider_y_milli_px = Some(cursor_y.saturating_add(divider_gap / 2));
            cursor_y = cursor_y.saturating_add(divider_gap);
        }
        let flavor_spans = [RichTextSpan::ItalicFlavor(flavor.to_string())];
        let flavor_atoms = expand_spans_for_wrapping(&flavor_spans);
        wrap_atoms(
            &flavor_atoms,
            true,
            inner_width,
            pad_x,
            line_height_milli_px,
            paragraph_gap_milli_px,
            font_milli_px,
            &mut cursor_y,
            &mut max_line_width,
            &mut lines,
        );
    }

    let content_height_milli_px = cursor_y.saturating_add(pad_y);
    let vertical_overflow = content_height_milli_px.saturating_sub(constraints.height_milli_px);
    let horizontal_overflow = max_line_width.saturating_sub(inner_width);
    let fits = vertical_overflow == 0 && horizontal_overflow == 0;

    let mut laid_out = LaidOutTextBox {
        font_milli_pt,
        font_milli_px,
        line_height_milli_px,
        content_width_milli_px: max_line_width,
        content_height_milli_px,
        box_width_milli_px: constraints.width_milli_px,
        box_height_milli_px: constraints.height_milli_px,
        fits,
        overflow_milli_px: vertical_overflow,
        flavor_divider_y_milli_px,
        lines,
        hover_mechanics: hover_mechanics.to_vec(),
        palette,
        digest_hex: String::new(),
    };
    laid_out.digest_hex = compute_layout_digest(&laid_out);
    laid_out
}

#[derive(Debug, Clone)]
enum WrapAtom {
    Break,
    ParagraphBreak,
    Token(RichTextSpan),
}

fn expand_spans_for_wrapping(spans: &[RichTextSpan]) -> Vec<WrapAtom> {
    let mut atoms = Vec::new();
    for span in spans {
        match span {
            RichTextSpan::LineBreak => atoms.push(WrapAtom::Break),
            RichTextSpan::ParagraphBreak => atoms.push(WrapAtom::ParagraphBreak),
            RichTextSpan::Plain(text) => {
                for piece in split_preserving_spaces(text) {
                    atoms.push(WrapAtom::Token(RichTextSpan::Plain(piece)));
                }
            }
            RichTextSpan::ItalicReminder(text) => {
                for piece in split_preserving_spaces(text) {
                    atoms.push(WrapAtom::Token(RichTextSpan::ItalicReminder(piece)));
                }
            }
            RichTextSpan::ItalicFlavor(text) => {
                for piece in split_preserving_spaces(text) {
                    atoms.push(WrapAtom::Token(RichTextSpan::ItalicFlavor(piece)));
                }
            }
            other => atoms.push(WrapAtom::Token(other.clone())),
        }
    }
    atoms
}

fn split_preserving_spaces(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut current_is_space = None;

    for ch in text.chars() {
        let is_space = ch.is_whitespace();
        match current_is_space {
            Some(prev) if prev == is_space => current.push(ch),
            Some(_) => {
                parts.push(std::mem::take(&mut current));
                current.push(ch);
                current_is_space = Some(is_space);
            }
            None => {
                current.push(ch);
                current_is_space = Some(is_space);
            }
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

#[allow(clippy::too_many_arguments)]
fn wrap_atoms(
    atoms: &[WrapAtom],
    is_flavor: bool,
    inner_width: u32,
    pad_x: u32,
    line_height_milli_px: u32,
    paragraph_gap_milli_px: u32,
    font_milli_px: u32,
    cursor_y: &mut u32,
    max_line_width: &mut u32,
    out_lines: &mut Vec<LayoutLine>,
) {
    let mut current_tokens: Vec<PositionedToken> = Vec::new();
    let mut current_x = 0_u32;

    let flush_line = |tokens: &mut Vec<PositionedToken>,
                      line_w: &mut u32,
                      y: &mut u32,
                      max_w: &mut u32,
                      lines: &mut Vec<LayoutLine>| {
        // Trim trailing whitespace-only token width.
        while let Some(last) = tokens.last() {
            if is_whitespace_span(&last.span) {
                *line_w = line_w.saturating_sub(last.width_milli_px);
                let _ = tokens.pop();
            } else {
                break;
            }
        }
        *max_w = (*max_w).max(*line_w);
        lines.push(LayoutLine {
            y_milli_px: *y,
            height_milli_px: line_height_milli_px,
            width_milli_px: *line_w,
            is_flavor,
            tokens: std::mem::take(tokens),
        });
        *y = y.saturating_add(line_height_milli_px);
        *line_w = 0;
    };

    for atom in atoms {
        match atom {
            WrapAtom::Break => {
                if !current_tokens.is_empty() {
                    flush_line(
                        &mut current_tokens,
                        &mut current_x,
                        cursor_y,
                        max_line_width,
                        out_lines,
                    );
                } else {
                    *cursor_y = cursor_y.saturating_add(line_height_milli_px);
                }
            }
            WrapAtom::ParagraphBreak => {
                if !current_tokens.is_empty() {
                    flush_line(
                        &mut current_tokens,
                        &mut current_x,
                        cursor_y,
                        max_line_width,
                        out_lines,
                    );
                }
                *cursor_y = cursor_y.saturating_add(paragraph_gap_milli_px);
            }
            WrapAtom::Token(span) => {
                let is_space = is_whitespace_span(span);
                if is_space && current_tokens.is_empty() {
                    continue;
                }
                let token_w = measure_span_width_milli_px(span, font_milli_px);
                if !current_tokens.is_empty()
                    && !is_space
                    && current_x.saturating_add(token_w) > inner_width
                {
                    flush_line(
                        &mut current_tokens,
                        &mut current_x,
                        cursor_y,
                        max_line_width,
                        out_lines,
                    );
                }
                if is_space && current_tokens.is_empty() {
                    continue;
                }
                let x_milli_px = pad_x.saturating_add(current_x);
                current_tokens.push(PositionedToken {
                    x_milli_px,
                    width_milli_px: token_w,
                    height_milli_px: line_height_milli_px,
                    span: span.clone(),
                });
                current_x = current_x.saturating_add(token_w);
            }
        }
    }

    if !current_tokens.is_empty() {
        flush_line(
            &mut current_tokens,
            &mut current_x,
            cursor_y,
            max_line_width,
            out_lines,
        );
    }
}

fn is_whitespace_span(span: &RichTextSpan) -> bool {
    match span {
        RichTextSpan::Plain(s)
        | RichTextSpan::ItalicReminder(s)
        | RichTextSpan::ItalicFlavor(s) => s.chars().all(char::is_whitespace),
        _ => false,
    }
}

fn measure_symbol_milli_px(symbol: &InlineSymbol, font_milli_px: u32) -> u32 {
    u32::try_from(
        u64::from(font_milli_px).saturating_mul(u64::from(symbol.width_milli_em())) / 1_000,
    )
    .unwrap_or(u32::MAX)
}

fn measure_reminder_milli_px(text: &str, font_milli_px: u32) -> u32 {
    let mut total = 0_u32;
    let mut idx = 0;
    while idx < text.len() {
        let slice = &text[idx..];
        if slice.starts_with('{')
            && let Some(rel_close) = slice.find('}')
        {
            let sym = InlineSymbol::parse(&slice[..=rel_close], ColorblindPalette::Normal);
            total = total.saturating_add(measure_symbol_milli_px(&sym, font_milli_px));
            idx += rel_close + 1;
            continue;
        }
        if let Some(ch) = slice.chars().next() {
            let cw = char_width_milli_em(ch);
            let px = u32::try_from(
                u64::from(font_milli_px)
                    .saturating_mul(u64::from(cw))
                    .saturating_mul(960)
                    / 1_000_000,
            )
            .unwrap_or(u32::MAX);
            total = total.saturating_add(px);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    total
}

fn measure_text_milli_px(text: &str, font_milli_px: u32, weight_milli: u32) -> u32 {
    let em_sum: u64 = text
        .chars()
        .map(|ch| u64::from(char_width_milli_em(ch)))
        .fold(0u64, u64::saturating_add);
    u32::try_from(
        em_sum
            .saturating_mul(u64::from(font_milli_px))
            .saturating_mul(u64::from(weight_milli))
            / 1_000_000,
    )
    .unwrap_or(u32::MAX)
}

const fn char_width_milli_em(ch: char) -> u32 {
    match ch {
        ' ' | '\t' => 260,
        'i' | 'l' | 't' | 'f' | 'j' | 'r' | 'I' | '.' | ',' | ':' | ';' | '!' | '|' | '\''
        | '(' | ')' | '[' | ']' => 320,
        'm' | 'w' | 'M' | 'W' | '\u{2014}' | '\u{2013}' | '\u{2022}' => 760,
        'A'..='Z' | '0'..='9' | '+' | '-' | '\u{2212}' | '/' | '=' => 590,
        _ => 490,
    }
}

/// Computes a deterministic 64-bit FNV-1a hex digest over the layout geometry and tokens.
#[must_use]
pub fn compute_layout_digest(layout: &LaidOutTextBox) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let feed = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };

    feed(&mut hash, &layout.font_milli_pt.to_le_bytes());
    feed(&mut hash, &layout.font_milli_px.to_le_bytes());
    feed(&mut hash, &layout.line_height_milli_px.to_le_bytes());
    feed(&mut hash, &layout.content_width_milli_px.to_le_bytes());
    feed(&mut hash, &layout.content_height_milli_px.to_le_bytes());
    feed(&mut hash, &[u8::from(layout.fits)]);
    feed(&mut hash, &layout.overflow_milli_px.to_le_bytes());
    feed(&mut hash, layout.palette.as_str().as_bytes());
    if let Some(div_y) = layout.flavor_divider_y_milli_px {
        feed(&mut hash, &div_y.to_le_bytes());
    }
    for line in &layout.lines {
        feed(&mut hash, &line.y_milli_px.to_le_bytes());
        feed(&mut hash, &line.width_milli_px.to_le_bytes());
        feed(&mut hash, &[u8::from(line.is_flavor)]);
        for token in &line.tokens {
            feed(&mut hash, &token.x_milli_px.to_le_bytes());
            feed(&mut hash, &token.width_milli_px.to_le_bytes());
            feed_span(&mut hash, &token.span);
        }
    }
    for id in &layout.hover_mechanics {
        feed(&mut hash, id.as_bytes());
        feed(&mut hash, b"\0");
    }

    format!("{hash:016x}")
}

fn feed_span(hash: &mut u64, span: &RichTextSpan) {
    let feed = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    match span {
        RichTextSpan::Plain(s) => {
            feed(hash, b"P:");
            feed(hash, s.as_bytes());
        }
        RichTextSpan::BoldKeyword {
            keyword,
            mechanic_id,
        } => {
            feed(hash, b"K:");
            feed(hash, keyword.as_bytes());
            feed(hash, b"=");
            feed(hash, mechanic_id.as_bytes());
        }
        RichTextSpan::ItalicReminder(s) => {
            feed(hash, b"R:");
            feed(hash, s.as_bytes());
        }
        RichTextSpan::ItalicFlavor(s) => {
            feed(hash, b"F:");
            feed(hash, s.as_bytes());
        }
        RichTextSpan::InlineSymbol(sym) => {
            feed(hash, b"S:");
            feed(hash, sym.raw_token.as_bytes());
            feed(hash, sym.foreground_hex.as_bytes());
        }
        RichTextSpan::LoyaltyBadge(v) => {
            feed(hash, b"L:");
            feed(hash, &v.to_le_bytes());
        }
        RichTextSpan::SagaChapterBadge(ch) => {
            feed(hash, b"G:");
            feed(hash, ch);
        }
        RichTextSpan::ModalBullet => feed(hash, b"B"),
        RichTextSpan::LineBreak => feed(hash, b"N"),
        RichTextSpan::ParagraphBreak => feed(hash, b"D"),
    }
}

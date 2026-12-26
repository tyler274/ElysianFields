#![forbid(unsafe_code)]
//! XML-escaped HTML + inline SVG renderer for Browser WASM and golden output testing.

use std::fmt::Write as _;

use ef_crossplatform_perf_hud::ColorblindPalette;

use crate::layout::LaidOutTextBox;
use crate::symbols::{InlineSymbol, SymbolKind};
use crate::tokenizer::{RichTextSpan, format_loyalty_badge, format_saga_chapters};

/// Escapes XML/HTML special characters (`&`, `<`, `>`, `"`, `'`).
#[must_use]
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Renders a single [`InlineSymbol`] as a crisp, accessible, self-contained inline `<svg>` badge.
#[must_use]
pub fn render_symbol_svg(symbol: &InlineSymbol, size_px: u32) -> String {
    let size = size_px.max(10);
    let width = if symbol.width_milli_em() > 1_150 {
        size.saturating_mul(symbol.width_milli_em()) / 1_000
    } else {
        size
    };
    let fg = escape_xml(&symbol.foreground_hex);
    let bg = escape_xml(&symbol.background_hex);
    let label = escape_xml(&symbol.accessible_label);
    let badge = escape_xml(&symbol.badge_text);
    let shape = escape_xml(&symbol.shape_name);

    let mut out = String::new();
    let _ = write!(
        out,
        r#"<svg class="ef-mana-pip" xmlns="http://www.w3.org/2000/svg" width="{width}" height="{size}" viewBox="0 0 24 24" role="img" aria-label="{label}" data-symbol="{}" data-shape="{shape}" data-contrast="{}" style="vertical-align:middle;display:inline-block">"#,
        escape_xml(&symbol.raw_token),
        symbol.contrast_ratio_x100,
    );
    let _ = write!(out, "<title>{label}</title>");

    match (&symbol.kind, &symbol.secondary_foreground_hex) {
        (SymbolKind::Hybrid(_, _), Some(sec_fg))
        | (SymbolKind::HybridPhyrexian(_, _), Some(sec_fg)) => {
            let sec = escape_xml(sec_fg);
            let _ = write!(
                out,
                r#"<circle cx="12" cy="12" r="10.5" fill="{bg}" stroke="{fg}" stroke-width="1.8"/><path d="M12,1.5 A10.5,10.5 0 0,1 12,22.5 Z" fill="{sec}" opacity="0.22"/><line x1="12" y1="2" x2="12" y2="22" stroke="{sec}" stroke-width="1.2" opacity="0.7"/>"#,
            );
        }
        (SymbolKind::Twobrid(_), _) => {
            let _ = write!(
                out,
                r#"<circle cx="12" cy="12" r="10.5" fill="{bg}" stroke="{fg}" stroke-width="1.8" stroke-dasharray="3 1.5"/>"#,
            );
        }
        (SymbolKind::Phyrexian(_), _) => {
            let _ = write!(
                out,
                r#"<circle cx="12" cy="12" r="10.5" fill="{bg}" stroke="{fg}" stroke-width="1.8"/><line x1="12" y1="3" x2="12" y2="21" stroke="{fg}" stroke-width="1.2" opacity="0.55"/>"#,
            );
        }
        _ => {
            let _ = write!(
                out,
                r#"<circle cx="12" cy="12" r="10.5" fill="{bg}" stroke="{fg}" stroke-width="1.6"/>"#,
            );
        }
    }

    let font_size = match symbol.badge_text.len() {
        1 => 13,
        2 => 10,
        3 => 8,
        _ => 6,
    };
    let _ = write!(
        out,
        r#"<text x="12" y="12.5" text-anchor="middle" dominant-baseline="central" font-family="ui-sans-serif,system-ui,sans-serif" font-weight="700" font-size="{font_size}" fill="{fg}">{badge}</text></svg>"#,
    );
    out
}

/// Renders tokenized rich-text spans (and optional flavor text) into XML-escaped HTML with inline SVG pips.
#[must_use]
pub fn render_rich_text_html_svg(
    spans: &[RichTextSpan],
    flavor_text: Option<&str>,
    palette: ColorblindPalette,
) -> String {
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<div class="ef-oracle-text" data-palette="{}">"#,
        escape_xml(palette.as_str()),
    );
    out.push_str("<p>");
    for span in spans {
        render_span_html(span, 14, palette, &mut out);
    }
    out.push_str("</p>");
    if let Some(flavor) = flavor_text {
        let trimmed = flavor.trim();
        if !trimmed.is_empty() {
            out.push_str(r#"<hr class="ef-flavor-divider"/>"#);
            let _ = write!(
                out,
                r#"<p class="ef-flavor-block"><em class="ef-flavor">{}</em></p>"#,
                escape_xml(trimmed),
            );
        }
    }
    out.push_str("</div>");
    out
}

/// Renders a pre-computed [`LaidOutTextBox`] into HTML/SVG preserving exact font size and line structure.
#[must_use]
pub fn render_laid_out_box_html_svg(layout: &LaidOutTextBox) -> String {
    let pip_px = (layout.font_milli_px / 1_000).max(10);
    let font_pt_whole = layout.font_milli_pt / 1_000;
    let font_pt_frac = (layout.font_milli_pt % 1_000) / 100;
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<div class="ef-oracle-box" data-digest="{}" data-fits="{}" data-palette="{}" style="font-size:{font_pt_whole}.{font_pt_frac}pt">"#,
        escape_xml(&layout.digest_hex),
        layout.fits,
        escape_xml(layout.palette.as_str()),
    );

    let mut emitted_divider = false;
    for line in &layout.lines {
        if line.is_flavor && !emitted_divider {
            out.push_str(r#"<hr class="ef-flavor-divider"/>"#);
            emitted_divider = true;
        }
        let cls = if line.is_flavor {
            "ef-line ef-line-flavor"
        } else {
            "ef-line"
        };
        let _ = write!(
            out,
            r#"<div class="{cls}" data-y-mpx="{}">"#,
            line.y_milli_px
        );
        for token in &line.tokens {
            render_span_html(&token.span, pip_px, layout.palette, &mut out);
        }
        out.push_str("</div>");
    }
    out.push_str("</div>");
    out
}

fn render_span_html(
    span: &RichTextSpan,
    pip_px: u32,
    palette: ColorblindPalette,
    out: &mut String,
) {
    match span {
        RichTextSpan::Plain(text) => out.push_str(&escape_xml(text)),
        RichTextSpan::BoldKeyword {
            keyword,
            mechanic_id,
        } => {
            let _ = write!(
                out,
                r#"<strong class="ef-kw" data-mechanic="{}">{}</strong>"#,
                escape_xml(mechanic_id),
                escape_xml(keyword),
            );
        }
        RichTextSpan::ItalicReminder(text) => {
            out.push_str(r#"<em class="ef-rem">"#);
            render_text_with_inline_symbols(text, pip_px, palette, out);
            out.push_str("</em>");
        }
        RichTextSpan::ItalicFlavor(text) => {
            let _ = write!(out, r#"<em class="ef-flavor">{}</em>"#, escape_xml(text));
        }
        RichTextSpan::InlineSymbol(sym) => out.push_str(&render_symbol_svg(sym, pip_px)),
        RichTextSpan::LoyaltyBadge(value) => {
            let badge = escape_xml(&format_loyalty_badge(*value));
            let _ = write!(
                out,
                r#"<span class="ef-loyalty" data-loyalty="{value}">{badge}</span>"#
            );
        }
        RichTextSpan::SagaChapterBadge(chapters) => {
            let label = escape_xml(&format_saga_chapters(chapters));
            let _ = write!(out, r#"<span class="ef-saga">{label}</span>"#);
        }
        RichTextSpan::ModalBullet => {
            out.push_str(r#"<span class="ef-bullet" aria-hidden="true">&#8226; </span>"#);
        }
        RichTextSpan::LineBreak => out.push_str("<br/>"),
        RichTextSpan::ParagraphBreak => out.push_str("</p><p>"),
    }
}

fn render_text_with_inline_symbols(
    text: &str,
    pip_px: u32,
    palette: ColorblindPalette,
    out: &mut String,
) {
    let mut idx = 0;
    let mut plain_start = 0;
    while idx < text.len() {
        let slice = &text[idx..];
        if slice.starts_with('{')
            && let Some(rel_close) = slice.find('}')
        {
            if idx > plain_start {
                out.push_str(&escape_xml(&text[plain_start..idx]));
            }
            let sym = InlineSymbol::parse(&slice[..=rel_close], palette);
            out.push_str(&render_symbol_svg(&sym, pip_px));
            idx += rel_close + 1;
            plain_start = idx;
            continue;
        }
        if let Some(ch) = slice.chars().next() {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    if plain_start < text.len() {
        out.push_str(&escape_xml(&text[plain_start..]));
    }
}

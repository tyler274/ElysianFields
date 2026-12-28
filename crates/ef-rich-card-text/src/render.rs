#![forbid(unsafe_code)]
//! XML-escaped HTML + inline SVG renderer for Browser WASM and golden output testing.

use std::fmt::Write as _;

use ef_crossplatform_perf_hud::ColorblindPalette;

use crate::layout::LaidOutTextBox;
use crate::symbols::{InlineSymbol, SymbolKind};
use crate::tokenizer::{RichTextSpan, format_loyalty_badge, format_saga_chapters};

/// Escapes XML/HTML special characters (`&`, `<`, `>`, `"`, `'`) while stripping
/// XML-invalid control characters (preserving `\n`, `\r`, `\t`) and invisible/bidi
/// format characters.
#[must_use]
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let code = ch as u32;
        if (code < 0x20 && !matches!(ch, '\n' | '\r' | '\t'))
            || matches!(
                code,
                0x7f..=0x9f
                    | 0x00AD
                    | 0x061C
                    | 0x180E
                    | 0x200B..=0x200F
                    | 0x202A..=0x202E
                    | 0x2060..=0x2069
                    | 0xFEFF
            )
        {
            continue;
        }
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

    let sec_bg = symbol
        .secondary_glyph
        .as_ref()
        .map(|g| g.background_hex.as_str());

    match (&symbol.kind, &symbol.secondary_foreground_hex) {
        (SymbolKind::Hybrid(_, _), Some(sec_fg)) => {
            let sec_fill = escape_xml(sec_bg.unwrap_or(sec_fg.as_str()));
            let sec = escape_xml(sec_fg);
            let _ = write!(
                out,
                r#"<circle cx="12" cy="12" r="10.5" fill="{bg}" stroke="{fg}" stroke-width="1.6"/><path d="M19.4,4.6 A10.5,10.5 0 0,1 4.6,19.4 Z" fill="{sec_fill}"/><path d="M19.4,4.6 A10.5,10.5 0 0,1 4.6,19.4" fill="none" stroke="{sec}" stroke-width="1.2"/><line x1="19.2" y1="4.8" x2="4.8" y2="19.2" stroke="{fg}" stroke-width="1.1" opacity="0.65"/><circle cx="12" cy="12" r="10.5" fill="none" stroke="{fg}" stroke-width="1.5"/>"#,
            );
        }
        (SymbolKind::HybridPhyrexian(_, _), Some(sec_fg)) => {
            let sec_fill = escape_xml(sec_bg.unwrap_or(sec_fg.as_str()));
            let sec = escape_xml(sec_fg);
            let _ = write!(
                out,
                r#"<circle cx="12" cy="12" r="10.5" fill="{bg}" stroke="{fg}" stroke-width="1.6"/><path d="M19.4,4.6 A10.5,10.5 0 0,1 4.6,19.4 Z" fill="{sec_fill}"/><path d="M19.4,4.6 A10.5,10.5 0 0,1 4.6,19.4" fill="none" stroke="{sec}" stroke-width="1.1"/><circle cx="12" cy="12" r="6.2" fill="none" stroke="{fg}" stroke-width="1.7"/><line x1="12" y1="2.2" x2="12" y2="21.8" stroke="{fg}" stroke-width="1.8" stroke-linecap="round"/>"#,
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
                r#"<circle cx="12" cy="12" r="10.5" fill="{bg}" stroke="{fg}" stroke-width="1.6"/><circle cx="12" cy="12" r="6.0" fill="none" stroke="{fg}" stroke-width="1.8"/><line x1="12" y1="2.2" x2="12" y2="21.8" stroke="{fg}" stroke-width="1.9" stroke-linecap="round"/>"#,
            );
        }
        _ => {
            let _ = write!(
                out,
                r#"<circle cx="12" cy="12" r="10.5" fill="{bg}" stroke="{fg}" stroke-width="1.6"/>"#,
            );
        }
    }

    if let Some(glyph_svg) = vector_mana_pip_inner_svg(&symbol.kind, &fg, &bg) {
        out.push_str(&glyph_svg);
        out.push_str("</svg>");
        return out;
    }

    if matches!(
        symbol.kind,
        SymbolKind::Phyrexian(_) | SymbolKind::HybridPhyrexian(_, _)
    ) {
        out.push_str("</svg>");
        return out;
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

/// Returns crisp self-contained vector geometry for iconic single-glyph pips.
fn vector_mana_pip_inner_svg(kind: &SymbolKind, fg: &str, bg: &str) -> Option<String> {
    use ef_crossplatform_perf_hud::ManaColor;
    let body = match kind {
        SymbolKind::Mana(ManaColor::White) => format!(
            r#"<polygon points="12,3.4 13.7,8.8 18.9,7.1 15.2,12 18.9,16.9 13.7,15.2 12,20.6 10.3,15.2 5.1,16.9 8.8,12 5.1,7.1 10.3,8.8" fill="{fg}"/><circle cx="12" cy="12" r="2.2" fill="{bg}"/>"#
        ),
        SymbolKind::Mana(ManaColor::Blue) => format!(
            r#"<path d="M12,3.8 C15.2,8.4 17.6,11.6 17.6,14.5 A5.6,5.6 0 1,1 6.4,14.5 C6.4,11.6 8.8,8.4 12,3.8 Z" fill="{fg}"/><path d="M9.6,14.4 A2.6,2.6 0 0,0 11.4,17.2" fill="none" stroke="{bg}" stroke-width="1.3" stroke-linecap="round"/>"#
        ),
        SymbolKind::Mana(ManaColor::Black) => format!(
            r#"<path d="M14.2,5.0 A7.0,7.0 0 1,0 14.2,19.0 A5.0,6.0 0 1,1 14.2,5.0 Z" fill="{fg}"/><rect x="14.4" y="4.8" width="1.9" height="14.4" rx="0.8" fill="{fg}"/>"#
        ),
        SymbolKind::Mana(ManaColor::Red) => format!(
            r#"<path d="M12,3.6 C14.6,6.8 17.4,9.8 17.4,13.8 A5.4,5.4 0 1,1 6.6,13.8 C6.6,11.1 7.9,9.3 9.2,7.8 C9.0,9.5 9.8,10.6 10.5,11.2 C10.4,8.6 11.1,6.2 12,3.6 Z" fill="{fg}"/><path d="M12,12.2 C13.6,14.0 14.2,15.6 13.6,17.2 A2.4,2.4 0 0,1 10.4,17.2 C9.9,15.8 10.6,14.0 12,12.2 Z" fill="{bg}"/>"#
        ),
        SymbolKind::Mana(ManaColor::Green) => format!(
            r#"<polygon points="12,4.0 18.0,7.8 18.0,14.2 12,18.0 6.0,14.2 6.0,7.8" fill="none" stroke="{fg}" stroke-width="1.7" stroke-linejoin="round"/><line x1="12" y1="4.6" x2="12" y2="20.2" stroke="{fg}" stroke-width="1.8" stroke-linecap="round"/><polyline points="7.5,11.8 12,8.4 16.5,11.8" fill="none" stroke="{fg}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#
        ),
        SymbolKind::Mana(ManaColor::Colorless) => format!(
            r#"<polygon points="12,3.8 19.2,12 12,20.2 4.8,12" fill="none" stroke="{fg}" stroke-width="1.8" stroke-linejoin="round"/><polygon points="12,8.0 15.2,12 12,16.0 8.8,12" fill="{fg}"/>"#
        ),
        SymbolKind::Tap => format!(
            r#"<path d="M7.2,14.2 A5.4,5.4 0 1,1 16.8,10.6" fill="none" stroke="{fg}" stroke-width="2.1" stroke-linecap="round"/><polygon points="18.2,13.4 13.6,10.6 18.6,8.8" fill="{fg}"/>"#
        ),
        SymbolKind::Untap => format!(
            r#"<path d="M16.8,14.2 A5.4,5.4 0 1,0 7.2,10.6" fill="none" stroke="{fg}" stroke-width="2.1" stroke-linecap="round"/><polygon points="5.8,13.4 10.4,10.6 5.4,8.8" fill="{fg}"/>"#
        ),
        SymbolKind::Snow => format!(
            r#"<line x1="12" y1="4.2" x2="12" y2="19.8" stroke="{fg}" stroke-width="1.5" stroke-linecap="round"/><line x1="5.2" y1="8.1" x2="18.8" y2="15.9" stroke="{fg}" stroke-width="1.5" stroke-linecap="round"/><line x1="18.8" y1="8.1" x2="5.2" y2="15.9" stroke="{fg}" stroke-width="1.5" stroke-linecap="round"/><circle cx="12" cy="12" r="2.1" fill="{bg}" stroke="{fg}" stroke-width="1.2"/>"#
        ),
        SymbolKind::Energy => format!(
            r#"<polygon points="13.8,3.6 6.8,13.0 11.4,13.0 9.8,20.4 17.2,10.8 12.6,10.8" fill="{fg}"/>"#
        ),
        _ => return None,
    };
    Some(body)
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

#![forbid(unsafe_code)]
//! Offline adapter for Andrew Gioia's `mana-font` (SIL OFL 1.1 font / MIT CSS).
//!
//! Maps every [`SymbolKind`], planeswalker loyalty badge, and Saga chapter emblem to:
//! - Exact Unicode Private Use Area (`U+E600`..=`U+E991`) codepoints for Desktop Bevy
//!   `TextFont` rendering with a locally hydrated `assets/fonts/mana/mana.ttf`.
//! - Exact `.ms` CSS class strings for Browser WASM rendering with a locally hydrated
//!   `assets/fonts/mana/mana.woff2` stylesheet.
//!
//! # Licensing & Offline Fail-Closed Guarantee
//!
//! Authentic `mana-font` glyphs are permitted **only** when both conditions hold:
//! 1. [`FontDistributionProfile::NonCommercial`] is active (Fan Content Policy).
//! 2. The local font asset is explicitly hydrated (`font_hydrated: true`).
//!
//! Under [`FontDistributionProfile::Commercial`] or when the local font asset is not
//! hydrated, rendering **always fails closed** to the built-in geometric/WCAG-AAA
//! colorblind inline SVG pips ([`render_symbol_svg`]) with zero broken glyph boxes
//! and zero network calls.

use std::fmt::Write as _;

use ef_crossplatform_perf_hud::{ColorblindPalette, ManaColor};
use serde::{Deserialize, Serialize};

use crate::render::{escape_xml, render_symbol_svg};
use crate::symbols::{InlineSymbol, SymbolKind, symbol_accessible_label};
use crate::tokenizer::{
    LOYALTY_MINUS_X, LOYALTY_PLUS_X, RichTextSpan, format_loyalty_badge, format_saga_chapters,
};

/// Repository-relative directory holding optionally hydrated `mana-font` assets.
pub const MANA_FONT_ASSET_DIR: &str = "assets/fonts/mana";
/// Repository-relative path to the hydrated desktop TrueType font.
pub const MANA_FONT_TTF_PATH: &str = "assets/fonts/mana/mana.ttf";
/// Repository-relative path to the hydrated browser WOFF2 font.
pub const MANA_FONT_WOFF2_PATH: &str = "assets/fonts/mana/mana.woff2";
/// Repository-relative path to the hydrated CSS stylesheet.
pub const MANA_FONT_CSS_PATH: &str = "assets/fonts/mana/mana.min.css";
/// Browser WASM mirror directory for locally hydrated font binaries.
pub const MANA_FONT_WEB_MIRROR_DIR: &str = "crates/ef-wasm-web-client/web/fonts";
/// CSS `@font-face` family name emitted by [`generate_local_mana_font_css`].
pub const MANA_FONT_FAMILY: &str = "Mana";
/// License summary for attribution notices.
pub const MANA_FONT_LICENSE: &str = "SIL OFL 1.1 (font) / MIT (CSS)";

// Exact Andrew Gioia `mana-font` Unicode Private Use Area codepoints.
/// PUA glyph for `{W}` mana.
pub const PUA_WHITE: char = '\u{e600}';
/// PUA glyph for `{U}` mana.
pub const PUA_BLUE: char = '\u{e601}';
/// PUA glyph for `{B}` mana.
pub const PUA_BLACK: char = '\u{e602}';
/// PUA glyph for `{R}` mana.
pub const PUA_RED: char = '\u{e603}';
/// PUA glyph for `{G}` mana.
pub const PUA_GREEN: char = '\u{e604}';
/// PUA glyph for `{0}` generic mana.
pub const PUA_GENERIC_0: char = '\u{e605}';
/// PUA glyph for `{2}` generic mana (also primary half of twobrid symbols).
pub const PUA_GENERIC_2: char = '\u{e607}';
/// PUA glyph for `{X}` variable mana.
pub const PUA_VARIABLE_X: char = '\u{e615}';
/// PUA glyph for `{Y}` variable mana.
pub const PUA_VARIABLE_Y: char = '\u{e616}';
/// PUA glyph for `{Z}` variable mana.
pub const PUA_VARIABLE_Z: char = '\u{e617}';
/// PUA glyph for Phyrexian `{P}` / `{C/P}` mana mark.
pub const PUA_PHYREXIAN: char = '\u{e618}';
/// PUA glyph for `{S}` snow mana.
pub const PUA_SNOW: char = '\u{e619}';
/// PUA glyph for `{T}` tap symbol.
pub const PUA_TAP: char = '\u{e61a}';
/// PUA glyph for `{Q}` untap symbol.
pub const PUA_UNTAP: char = '\u{e61b}';
/// PUA glyph for `{P}` planeswalk symbol.
pub const PUA_PLANESWALK: char = '\u{e61c}';
/// PUA glyph for `{CHAOS}` chaos symbol.
pub const PUA_CHAOS: char = '\u{e61d}';
/// PUA glyph for planeswalker loyalty up frame (`[+N]`).
pub const PUA_LOYALTY_UP: char = '\u{e623}';
/// PUA glyph for planeswalker loyalty zero frame (`[0]`).
pub const PUA_LOYALTY_ZERO: char = '\u{e624}';
/// PUA glyph for planeswalker loyalty down frame (`[-N]`).
pub const PUA_LOYALTY_DOWN: char = '\u{e625}';
/// PUA glyph for `{C}` colorless mana.
pub const PUA_COLORLESS: char = '\u{e904}';
/// PUA glyph for `{E}` energy counter symbol.
pub const PUA_ENERGY: char = '\u{e907}';
/// PUA glyph for Saga chapter hexagonal emblem.
pub const PUA_SAGA_EMBLEM: char = '\u{e927}';
/// PUA glyph for `{A}` acorn legality symbol.
pub const PUA_ACORN: char = '\u{e991}';
/// PUA fallback glyph for unknown tokens (valid PUA codepoint; SVG fallback is preferred in HTML).
pub const PUA_UNKNOWN_FALLBACK: char = '\u{e923}';

/// Mapping metadata from a [`SymbolKind`] to Andrew Gioia's `mana-font` PUA glyphs and CSS classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ManaFontGlyph {
    /// Primary Unicode Private Use Area codepoint for Desktop Bevy `TextFont`.
    pub pua_char: char,
    /// Optional secondary PUA codepoint for split hybrid, twobrid, or hybrid-Phyrexian pairs.
    pub secondary_pua_char: Option<char>,
    /// Optional tertiary PUA codepoint for hybrid-Phyrexian color overlays.
    pub tertiary_pua_char: Option<char>,
    /// Whether this glyph represents a two-half split symbol.
    pub is_split: bool,
    /// Exact Browser CSS class string matching `mana-font` conventions.
    pub css_classes: &'static str,
}

impl ManaFontGlyph {
    /// Constructs a single-glyph mapping without split halves.
    #[must_use]
    pub const fn single(pua_char: char, css_classes: &'static str) -> Self {
        Self {
            pua_char,
            secondary_pua_char: None,
            tertiary_pua_char: None,
            is_split: false,
            css_classes,
        }
    }

    /// Constructs a two-half split glyph mapping (hybrid or twobrid).
    #[must_use]
    pub const fn split(primary: char, secondary: char, css_classes: &'static str) -> Self {
        Self {
            pua_char: primary,
            secondary_pua_char: Some(secondary),
            tertiary_pua_char: None,
            is_split: true,
            css_classes,
        }
    }

    /// Constructs a three-part split Phyrexian glyph mapping.
    #[must_use]
    pub const fn hybrid_phyrexian(
        primary: char,
        secondary: char,
        css_classes: &'static str,
    ) -> Self {
        Self {
            pua_char: PUA_PHYREXIAN,
            secondary_pua_char: Some(primary),
            tertiary_pua_char: Some(secondary),
            is_split: true,
            css_classes,
        }
    }

    /// Returns the Unicode PUA string ready to push into a Bevy `TextSpan` using `mana.ttf`.
    #[must_use]
    pub fn pua_string(&self) -> String {
        let mut out = String::with_capacity(9);
        out.push(self.pua_char);
        if let Some(sec) = self.secondary_pua_char {
            out.push(sec);
        }
        if let Some(tert) = self.tertiary_pua_char {
            out.push(tert);
        }
        out
    }

    /// Returns `true` when every assigned codepoint lies in the Unicode Private Use Area (`U+E000..=U+F8FF`).
    #[must_use]
    pub const fn all_codepoints_in_pua(&self) -> bool {
        if !is_pua_char(self.pua_char) {
            return false;
        }
        if let Some(sec) = self.secondary_pua_char
            && !is_pua_char(sec)
        {
            return false;
        }
        if let Some(tert) = self.tertiary_pua_char
            && !is_pua_char(tert)
        {
            return false;
        }
        true
    }
}

/// Loyalty activation badge mapping for `mana-font`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaFontLoyaltyGlyph {
    /// PUA frame glyph (`\u{e623}` up, `\u{e624}` zero, `\u{e625}` down).
    pub pua_char: char,
    /// Exact `.ms` CSS class string (e.g. `"ms ms-loyalty-up ms-loyalty-3"`).
    pub css_classes: String,
    /// Display text inside the loyalty shield (e.g. `"+3"`, `"0"`, `"-X"`).
    pub label: String,
}

impl ManaFontLoyaltyGlyph {
    /// Returns the single PUA character as a `String` for Bevy `TextSpan`.
    #[must_use]
    pub fn pua_string(&self) -> String {
        self.pua_char.to_string()
    }
}

/// Saga chapter badge mapping for `mana-font`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaFontSagaGlyph {
    /// PUA hexagonal Saga frame glyph (`\u{e927}`).
    pub pua_char: char,
    /// Exact `.ms` CSS class string (e.g. `"ms ms-saga ms-saga-1"`).
    pub css_classes: String,
}

impl ManaFontSagaGlyph {
    /// Returns the single PUA character as a `String` for Bevy `TextSpan`.
    #[must_use]
    pub fn pua_string(&self) -> String {
        self.pua_char.to_string()
    }
}

/// Distribution licensing profile controlling third-party font usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FontDistributionProfile {
    /// Commercial distribution: **always** fails closed to built-in inline SVG pips.
    Commercial,
    /// Non-commercial Fan Content distribution: allows `mana-font` only when hydrated locally.
    #[default]
    NonCommercial,
}

/// Rendering mode for inline mana/action symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SymbolRenderMode {
    /// Built-in geometric/WCAG-AAA colorblind inline `<svg>` pips (always safe & offline).
    #[default]
    InlineSvg,
    /// Browser CSS `<i class="ms ...">` tags referencing local `mana.woff2`.
    ManaFontCss {
        /// `true` only after local offline hydration of `mana.woff2` / `mana.min.css`.
        font_hydrated: bool,
    },
    /// Desktop Bevy `TextFont` Unicode PUA glyphs referencing local `mana.ttf`.
    ManaFontPua {
        /// `true` only after local offline hydration of `mana.ttf`.
        font_hydrated: bool,
    },
}

/// Returns `true` when `ch` is inside the Basic Multilingual Plane Private Use Area (`U+E000..=U+F8FF`).
#[must_use]
pub const fn is_pua_char(ch: char) -> bool {
    let code = ch as u32;
    code >= 0xe000 && code <= 0xf8ff
}

/// Returns the primary PUA codepoint for a [`ManaColor`].
#[must_use]
pub const fn mana_color_pua_char(color: ManaColor) -> char {
    match color {
        ManaColor::White => PUA_WHITE,
        ManaColor::Blue => PUA_BLUE,
        ManaColor::Black => PUA_BLACK,
        ManaColor::Red => PUA_RED,
        ManaColor::Green => PUA_GREEN,
        ManaColor::Colorless => PUA_COLORLESS,
    }
}

/// Resolves the exact [`ManaFontGlyph`] for any [`SymbolKind`].
#[must_use]
pub const fn mana_font_glyph(kind: &SymbolKind) -> ManaFontGlyph {
    match kind {
        SymbolKind::Mana(color) => match color {
            ManaColor::White => ManaFontGlyph::single(PUA_WHITE, "ms ms-w ms-cost ms-shadow"),
            ManaColor::Blue => ManaFontGlyph::single(PUA_BLUE, "ms ms-u ms-cost ms-shadow"),
            ManaColor::Black => ManaFontGlyph::single(PUA_BLACK, "ms ms-b ms-cost ms-shadow"),
            ManaColor::Red => ManaFontGlyph::single(PUA_RED, "ms ms-r ms-cost ms-shadow"),
            ManaColor::Green => ManaFontGlyph::single(PUA_GREEN, "ms ms-g ms-cost ms-shadow"),
            ManaColor::Colorless => {
                ManaFontGlyph::single(PUA_COLORLESS, "ms ms-c ms-cost ms-shadow")
            }
        },
        SymbolKind::Generic(n) => generic_mana_glyph(*n),
        SymbolKind::Variable(ch) => match ch.to_ascii_uppercase() {
            'X' => ManaFontGlyph::single(PUA_VARIABLE_X, "ms ms-x ms-cost ms-shadow"),
            'Y' => ManaFontGlyph::single(PUA_VARIABLE_Y, "ms ms-y ms-cost ms-shadow"),
            'Z' => ManaFontGlyph::single(PUA_VARIABLE_Z, "ms ms-z ms-cost ms-shadow"),
            _ => ManaFontGlyph::single(PUA_UNKNOWN_FALLBACK, "ms ms-cost ms-shadow"),
        },
        SymbolKind::Hybrid(a, b) => ManaFontGlyph::split(
            mana_color_pua_char(*a),
            mana_color_pua_char(*b),
            hybrid_css_classes(*a, *b),
        ),
        SymbolKind::Twobrid(color) => ManaFontGlyph::split(
            PUA_GENERIC_2,
            mana_color_pua_char(*color),
            twobrid_css_classes(*color),
        ),
        SymbolKind::Phyrexian(color) => {
            ManaFontGlyph::single(PUA_PHYREXIAN, phyrexian_css_classes(*color))
        }
        SymbolKind::HybridPhyrexian(a, b) => ManaFontGlyph::hybrid_phyrexian(
            mana_color_pua_char(*a),
            mana_color_pua_char(*b),
            hybrid_phyrexian_css_classes(*a, *b),
        ),
        SymbolKind::Tap => ManaFontGlyph::single(PUA_TAP, "ms ms-tap ms-cost"),
        SymbolKind::Untap => ManaFontGlyph::single(PUA_UNTAP, "ms ms-untap ms-cost"),
        SymbolKind::Energy => ManaFontGlyph::single(PUA_ENERGY, "ms ms-e ms-cost"),
        SymbolKind::Snow => ManaFontGlyph::single(PUA_SNOW, "ms ms-s ms-cost ms-shadow"),
        SymbolKind::Chaos => ManaFontGlyph::single(PUA_CHAOS, "ms ms-chaos"),
        SymbolKind::Planeswalk => ManaFontGlyph::single(PUA_PLANESWALK, "ms ms-planeswalker"),
        SymbolKind::Acorn => ManaFontGlyph::single(PUA_ACORN, "ms ms-acorn"),
        SymbolKind::Unknown(_) => {
            ManaFontGlyph::single(PUA_UNKNOWN_FALLBACK, "ms ms-cost ms-shadow")
        }
    }
}

/// Resolves the `mana-font` glyph and CSS class string for a planeswalker loyalty badge.
#[must_use]
pub fn mana_font_glyph_for_loyalty(value: i16) -> ManaFontLoyaltyGlyph {
    if value == LOYALTY_PLUS_X {
        ManaFontLoyaltyGlyph {
            pua_char: PUA_LOYALTY_UP,
            css_classes: "ms ms-loyalty-up ms-loyalty-x".to_string(),
            label: "+X".to_string(),
        }
    } else if value == LOYALTY_MINUS_X {
        ManaFontLoyaltyGlyph {
            pua_char: PUA_LOYALTY_DOWN,
            css_classes: "ms ms-loyalty-down ms-loyalty-x".to_string(),
            label: "-X".to_string(),
        }
    } else if value > 0 {
        ManaFontLoyaltyGlyph {
            pua_char: PUA_LOYALTY_UP,
            css_classes: format!("ms ms-loyalty-up ms-loyalty-{value}"),
            label: format!("+{value}"),
        }
    } else if value == 0 {
        ManaFontLoyaltyGlyph {
            pua_char: PUA_LOYALTY_ZERO,
            css_classes: "ms ms-loyalty-zero ms-loyalty-0".to_string(),
            label: "0".to_string(),
        }
    } else {
        let abs = value.unsigned_abs();
        ManaFontLoyaltyGlyph {
            pua_char: PUA_LOYALTY_DOWN,
            css_classes: format!("ms ms-loyalty-down ms-loyalty-{abs}"),
            label: format!("{value}"),
        }
    }
}

/// Resolves the `mana-font` glyph and CSS class string for a Saga chapter emblem.
#[must_use]
pub fn mana_font_glyph_for_saga_chapter(chapter: u8) -> ManaFontSagaGlyph {
    let clamped = chapter.clamp(1, 5);
    ManaFontSagaGlyph {
        pua_char: PUA_SAGA_EMBLEM,
        css_classes: format!("ms ms-saga ms-saga-{clamped}"),
    }
}

/// Enforces the licensing and offline hydration gate, returning the effective render mode.
///
/// [`FontDistributionProfile::Commercial`] **always** resolves to [`SymbolRenderMode::InlineSvg`].
#[must_use]
pub const fn resolve_effective_symbol_mode(
    requested: SymbolRenderMode,
    profile: FontDistributionProfile,
) -> SymbolRenderMode {
    match (profile, requested) {
        (FontDistributionProfile::Commercial, _) => SymbolRenderMode::InlineSvg,
        (
            FontDistributionProfile::NonCommercial,
            SymbolRenderMode::ManaFontCss {
                font_hydrated: true,
            },
        ) => SymbolRenderMode::ManaFontCss {
            font_hydrated: true,
        },
        (
            FontDistributionProfile::NonCommercial,
            SymbolRenderMode::ManaFontPua {
                font_hydrated: true,
            },
        ) => SymbolRenderMode::ManaFontPua {
            font_hydrated: true,
        },
        (FontDistributionProfile::NonCommercial, _) => SymbolRenderMode::InlineSvg,
    }
}

/// Returns `true` when `mana-font` glyphs are permitted under `requested` and `profile`.
#[must_use]
pub const fn is_mana_font_allowed(
    requested: SymbolRenderMode,
    profile: FontDistributionProfile,
) -> bool {
    !matches!(
        resolve_effective_symbol_mode(requested, profile),
        SymbolRenderMode::InlineSvg
    )
}

/// Renders a single [`InlineSymbol`] using the licensing-gated `mode` and `profile`.
///
/// Unknown tokens always fall back to inline SVG so no broken or misleading glyph renders.
#[must_use]
pub fn render_symbol_with_mode(
    symbol: &InlineSymbol,
    size_px: u32,
    mode: SymbolRenderMode,
    profile: FontDistributionProfile,
) -> String {
    let effective = resolve_effective_symbol_mode(mode, profile);
    if matches!(symbol.kind, SymbolKind::Unknown(_)) {
        return render_symbol_svg(symbol, size_px);
    }

    match effective {
        SymbolRenderMode::InlineSvg => render_symbol_svg(symbol, size_px),
        SymbolRenderMode::ManaFontCss { .. } => {
            let glyph = mana_font_glyph(&symbol.kind);
            let label = escape_xml(&symbol_accessible_label(&symbol.kind));
            let token = escape_xml(&symbol.raw_token);
            format!(
                r#"<i class="{}" role="img" aria-label="{label}" title="{label}" data-symbol="{token}"></i>"#,
                glyph.css_classes,
            )
        }
        SymbolRenderMode::ManaFontPua { .. } => {
            let glyph = mana_font_glyph(&symbol.kind);
            let label = escape_xml(&symbol_accessible_label(&symbol.kind));
            let token = escape_xml(&symbol.raw_token);
            let pua = glyph.pua_string();
            format!(
                r#"<span class="ef-mana-pua" role="img" aria-label="{label}" data-symbol="{token}" style="font-family:'{MANA_FONT_FAMILY}',sans-serif">{pua}</span>"#,
            )
        }
    }
}

/// Renders tokenized rich-text spans using the requested [`SymbolRenderMode`] and
/// [`FontDistributionProfile`].
///
/// Emits `<i class="ms ..." aria-label="..."></i>` when `ManaFontCss` + `NonCommercial` +
/// `font_hydrated: true`, PUA spans when `ManaFontPua` + `NonCommercial` + `font_hydrated: true`,
/// and fails closed to crisp built-in inline SVG pips otherwise.
#[must_use]
pub fn render_rich_text_with_mode(
    spans: &[RichTextSpan],
    mode: SymbolRenderMode,
    profile: FontDistributionProfile,
) -> String {
    render_rich_text_with_mode_and_palette(spans, None, mode, profile, ColorblindPalette::Normal)
}

/// Renders tokenized rich-text spans (and optional flavor text) with explicit mode, licensing
/// profile, and colorblind fallback palette.
#[must_use]
pub fn render_rich_text_with_mode_and_palette(
    spans: &[RichTextSpan],
    flavor_text: Option<&str>,
    mode: SymbolRenderMode,
    profile: FontDistributionProfile,
    palette: ColorblindPalette,
) -> String {
    let effective = resolve_effective_symbol_mode(mode, profile);
    let mode_label = match effective {
        SymbolRenderMode::InlineSvg => "inline-svg",
        SymbolRenderMode::ManaFontCss { .. } => "mana-font-css",
        SymbolRenderMode::ManaFontPua { .. } => "mana-font-pua",
    };

    let mut out = String::new();
    let _ = write!(
        out,
        r#"<div class="ef-oracle-text" data-symbol-mode="{mode_label}" data-palette="{}">"#,
        escape_xml(palette.as_str()),
    );
    out.push_str("<p>");
    for span in spans {
        render_span_with_mode(span, 14, effective, profile, palette, &mut out);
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

/// Generates a self-contained, zero-CDN `@font-face` stylesheet for locally hosted `mana-font`.
///
/// Any external scheme or protocol-relative URL (e.g. `http://`, `https://`, `//`) is rejected
/// and normalized to `"/fonts"` so generated CSS can never reference a remote CDN.
#[must_use]
pub fn generate_local_mana_font_css(font_base_url: &str) -> String {
    let base = sanitize_local_font_base_url(font_base_url);
    let mut css = String::with_capacity(4_096);
    let _ = write!(
        css,
        "/* Local offline {MANA_FONT_FAMILY} font stylesheet ({MANA_FONT_LICENSE}). Zero CDN dependencies. */\n\
@font-face {{\n\
  font-family: '{MANA_FONT_FAMILY}';\n\
  src: url('{base}/mana.woff2') format('woff2'),\n\
       url('{base}/mana.ttf') format('truetype');\n\
  font-weight: normal;\n\
  font-style: normal;\n\
  font-display: block;\n\
}}\n\
\n\
.ms {{\n\
  display: inline-block;\n\
  font: normal normal normal 14px/1 '{MANA_FONT_FAMILY}';\n\
  font-size: inherit;\n\
  text-rendering: auto;\n\
  transform: translate(0, 0);\n\
  speak: none;\n\
  text-transform: none;\n\
  vertical-align: middle;\n\
  -webkit-font-smoothing: antialiased;\n\
  -moz-osx-font-smoothing: grayscale;\n\
}}\n\
\n\
.ms-cost {{\n\
  background-color: #cbc4bf;\n\
  border-radius: 1em;\n\
  color: #111111;\n\
  font-size: 0.95em;\n\
  width: 1.3em;\n\
  height: 1.3em;\n\
  line-height: 1.35em;\n\
  text-align: center;\n\
}}\n\
\n\
.ms-shadow {{\n\
  box-shadow: -0.06em 0.07em 0 #111111, 0 0.06em 0 #111111;\n\
}}\n\
\n\
.ms-split {{\n\
  position: relative;\n\
  overflow: hidden;\n\
}}\n\
\n\
.ms-w {{ color: #111111; }} .ms-w.ms-cost {{ background-color: #f8f6d8; }}\n\
.ms-u {{ color: #111111; }} .ms-u.ms-cost {{ background-color: #c1d7e9; }}\n\
.ms-b {{ color: #111111; }} .ms-b.ms-cost {{ background-color: #bab1ab; }}\n\
.ms-r {{ color: #111111; }} .ms-r.ms-cost {{ background-color: #e49977; }}\n\
.ms-g {{ color: #111111; }} .ms-g.ms-cost {{ background-color: #a3c095; }}\n\
.ms-c {{ color: #111111; }} .ms-c.ms-cost {{ background-color: #cbc4bf; }}\n\
.ms-s.ms-cost {{ background-color: #e5eff5; }}\n\
.ms-wu.ms-cost {{ background: linear-gradient(135deg, #f8f6d8 50%, #c1d7e9 50%); }}\n\
.ms-wb.ms-cost {{ background: linear-gradient(135deg, #f8f6d8 50%, #bab1ab 50%); }}\n\
.ms-ub.ms-cost {{ background: linear-gradient(135deg, #c1d7e9 50%, #bab1ab 50%); }}\n\
.ms-ur.ms-cost {{ background: linear-gradient(135deg, #c1d7e9 50%, #e49977 50%); }}\n\
.ms-br.ms-cost {{ background: linear-gradient(135deg, #bab1ab 50%, #e49977 50%); }}\n\
.ms-bg.ms-cost {{ background: linear-gradient(135deg, #bab1ab 50%, #a3c095 50%); }}\n\
.ms-rg.ms-cost {{ background: linear-gradient(135deg, #e49977 50%, #a3c095 50%); }}\n\
.ms-rw.ms-cost {{ background: linear-gradient(135deg, #e49977 50%, #f8f6d8 50%); }}\n\
.ms-gw.ms-cost {{ background: linear-gradient(135deg, #a3c095 50%, #f8f6d8 50%); }}\n\
.ms-gu.ms-cost {{ background: linear-gradient(135deg, #a3c095 50%, #c1d7e9 50%); }}\n\
.ms-2w.ms-cost {{ background: linear-gradient(135deg, #cbc4bf 50%, #f8f6d8 50%); }}\n\
.ms-2u.ms-cost {{ background: linear-gradient(135deg, #cbc4bf 50%, #c1d7e9 50%); }}\n\
.ms-2b.ms-cost {{ background: linear-gradient(135deg, #cbc4bf 50%, #bab1ab 50%); }}\n\
.ms-2r.ms-cost {{ background: linear-gradient(135deg, #cbc4bf 50%, #e49977 50%); }}\n\
.ms-2g.ms-cost {{ background: linear-gradient(135deg, #cbc4bf 50%, #a3c095 50%); }}\n\
.ms-wp.ms-cost {{ background-color: #f8f6d8; }}\n\
.ms-up.ms-cost {{ background-color: #c1d7e9; }}\n\
.ms-bp.ms-cost {{ background-color: #bab1ab; }}\n\
.ms-rp.ms-cost {{ background-color: #e49977; }}\n\
.ms-gp.ms-cost {{ background-color: #a3c095; }}\n\
.ms-w::before {{ content: '\\e600'; }}\n\
.ms-u::before {{ content: '\\e601'; }}\n\
.ms-b::before {{ content: '\\e602'; }}\n\
.ms-r::before {{ content: '\\e603'; }}\n\
.ms-g::before {{ content: '\\e604'; }}\n\
.ms-c::before {{ content: '\\e904'; }}\n\
.ms-x::before {{ content: '\\e615'; }}\n\
.ms-y::before {{ content: '\\e616'; }}\n\
.ms-z::before {{ content: '\\e617'; }}\n\
.ms-p::before, .ms-wp::before, .ms-up::before, .ms-bp::before, .ms-rp::before, .ms-gp::before {{ content: '\\e618'; }}\n\
.ms-s::before {{ content: '\\e619'; }}\n\
.ms-tap::before {{ content: '\\e61a'; }}\n\
.ms-untap::before {{ content: '\\e61b'; }}\n\
.ms-planeswalker::before {{ content: '\\e61c'; }}\n\
.ms-chaos::before {{ content: '\\e61d'; }}\n\
.ms-e::before {{ content: '\\e907'; }}\n\
.ms-saga::before {{ content: '\\e927'; }}\n\
.ms-acorn::before {{ content: '\\e991'; }}\n\
.ms-loyalty-up::before {{ content: '\\e623'; }}\n\
.ms-loyalty-zero::before {{ content: '\\e624'; }}\n\
.ms-loyalty-down::before {{ content: '\\e625'; }}\n"
    );

    for n in 0_u8..=20 {
        let glyph = generic_mana_glyph(n);
        let code = glyph.pua_char as u32;
        let _ = writeln!(css, ".ms-{n}::before {{ content: '\\{code:x}'; }}");
    }

    css
}

fn render_span_with_mode(
    span: &RichTextSpan,
    pip_px: u32,
    effective: SymbolRenderMode,
    profile: FontDistributionProfile,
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
            render_text_with_inline_symbols_mode(text, pip_px, effective, profile, palette, out);
            out.push_str("</em>");
        }
        RichTextSpan::ItalicFlavor(text) => {
            let _ = write!(out, r#"<em class="ef-flavor">{}</em>"#, escape_xml(text));
        }
        RichTextSpan::InlineSymbol(sym) => {
            out.push_str(&render_symbol_with_mode(sym, pip_px, effective, profile));
        }
        RichTextSpan::LoyaltyBadge(value) => match effective {
            SymbolRenderMode::ManaFontCss { .. } => {
                let glyph = mana_font_glyph_for_loyalty(*value);
                let label = escape_xml(&format_loyalty_badge(*value));
                let _ = write!(
                    out,
                    r#"<i class="{}" role="img" aria-label="Loyalty {label}" data-loyalty="{value}"></i>"#,
                    escape_xml(&glyph.css_classes),
                );
            }
            SymbolRenderMode::ManaFontPua { .. } => {
                let glyph = mana_font_glyph_for_loyalty(*value);
                let label = escape_xml(&format_loyalty_badge(*value));
                let _ = write!(
                    out,
                    r#"<span class="ef-mana-pua ef-loyalty" role="img" aria-label="Loyalty {label}" data-loyalty="{value}" style="font-family:'{MANA_FONT_FAMILY}',sans-serif">{}</span>"#,
                    glyph.pua_string(),
                );
            }
            SymbolRenderMode::InlineSvg => {
                let badge = escape_xml(&format_loyalty_badge(*value));
                let _ = write!(
                    out,
                    r#"<span class="ef-loyalty" data-loyalty="{value}">{badge}</span>"#
                );
            }
        },
        RichTextSpan::SagaChapterBadge(chapters) => {
            let label = escape_xml(&format_saga_chapters(chapters));
            match effective {
                SymbolRenderMode::ManaFontCss { .. } => {
                    for ch in chapters {
                        let glyph = mana_font_glyph_for_saga_chapter(*ch);
                        let _ = write!(
                            out,
                            r#"<i class="{}" role="img" aria-label="Saga chapter {ch}"></i>"#,
                            escape_xml(&glyph.css_classes),
                        );
                    }
                    let _ = write!(out, r#"<span class="ef-saga-sep">{label}</span>"#);
                }
                SymbolRenderMode::ManaFontPua { .. } => {
                    let glyph =
                        mana_font_glyph_for_saga_chapter(chapters.first().copied().unwrap_or(1));
                    let _ = write!(
                        out,
                        r#"<span class="ef-mana-pua ef-saga" role="img" aria-label="Saga {label}" style="font-family:'{MANA_FONT_FAMILY}',sans-serif">{}</span>"#,
                        glyph.pua_string(),
                    );
                }
                SymbolRenderMode::InlineSvg => {
                    let _ = write!(out, r#"<span class="ef-saga">{label}</span>"#);
                }
            }
        }
        RichTextSpan::ModalBullet => {
            out.push_str(r#"<span class="ef-bullet" aria-hidden="true">&#8226; </span>"#);
        }
        RichTextSpan::LineBreak => out.push_str("<br/>"),
        RichTextSpan::ParagraphBreak => out.push_str("</p><p>"),
    }
}

fn render_text_with_inline_symbols_mode(
    text: &str,
    pip_px: u32,
    effective: SymbolRenderMode,
    profile: FontDistributionProfile,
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
            out.push_str(&render_symbol_with_mode(&sym, pip_px, effective, profile));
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

fn sanitize_local_font_base_url(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return "/fonts".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("://")
        || lower.starts_with("//")
        || lower.starts_with("data:")
        || lower.contains("cdn.")
        || lower.split('/').any(|seg| seg == "..")
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.'))
    {
        return "/fonts".to_string();
    }
    trimmed.to_string()
}

const fn generic_mana_glyph(n: u8) -> ManaFontGlyph {
    match n {
        0 => ManaFontGlyph::single('\u{e605}', "ms ms-0 ms-cost ms-shadow"),
        1 => ManaFontGlyph::single('\u{e606}', "ms ms-1 ms-cost ms-shadow"),
        2 => ManaFontGlyph::single('\u{e607}', "ms ms-2 ms-cost ms-shadow"),
        3 => ManaFontGlyph::single('\u{e608}', "ms ms-3 ms-cost ms-shadow"),
        4 => ManaFontGlyph::single('\u{e609}', "ms ms-4 ms-cost ms-shadow"),
        5 => ManaFontGlyph::single('\u{e60a}', "ms ms-5 ms-cost ms-shadow"),
        6 => ManaFontGlyph::single('\u{e60b}', "ms ms-6 ms-cost ms-shadow"),
        7 => ManaFontGlyph::single('\u{e60c}', "ms ms-7 ms-cost ms-shadow"),
        8 => ManaFontGlyph::single('\u{e60d}', "ms ms-8 ms-cost ms-shadow"),
        9 => ManaFontGlyph::single('\u{e60e}', "ms ms-9 ms-cost ms-shadow"),
        10 => ManaFontGlyph::single('\u{e60f}', "ms ms-10 ms-cost ms-shadow"),
        11 => ManaFontGlyph::single('\u{e610}', "ms ms-11 ms-cost ms-shadow"),
        12 => ManaFontGlyph::single('\u{e611}', "ms ms-12 ms-cost ms-shadow"),
        13 => ManaFontGlyph::single('\u{e612}', "ms ms-13 ms-cost ms-shadow"),
        14 => ManaFontGlyph::single('\u{e613}', "ms ms-14 ms-cost ms-shadow"),
        15 => ManaFontGlyph::single('\u{e614}', "ms ms-15 ms-cost ms-shadow"),
        16 => ManaFontGlyph::single('\u{e62a}', "ms ms-16 ms-cost ms-shadow"),
        17 => ManaFontGlyph::single('\u{e62b}', "ms ms-17 ms-cost ms-shadow"),
        18 => ManaFontGlyph::single('\u{e62c}', "ms ms-18 ms-cost ms-shadow"),
        19 => ManaFontGlyph::single('\u{e62d}', "ms ms-19 ms-cost ms-shadow"),
        20 => ManaFontGlyph::single('\u{e62e}', "ms ms-20 ms-cost ms-shadow"),
        _ => ManaFontGlyph::single(PUA_UNKNOWN_FALLBACK, "ms ms-cost ms-shadow"),
    }
}

const fn hybrid_css_classes(a: ManaColor, b: ManaColor) -> &'static str {
    match (a, b) {
        (ManaColor::White, ManaColor::Blue) | (ManaColor::Blue, ManaColor::White) => {
            "ms ms-wu ms-cost ms-split ms-shadow"
        }
        (ManaColor::White, ManaColor::Black) | (ManaColor::Black, ManaColor::White) => {
            "ms ms-wb ms-cost ms-split ms-shadow"
        }
        (ManaColor::Blue, ManaColor::Black) | (ManaColor::Black, ManaColor::Blue) => {
            "ms ms-ub ms-cost ms-split ms-shadow"
        }
        (ManaColor::Blue, ManaColor::Red) | (ManaColor::Red, ManaColor::Blue) => {
            "ms ms-ur ms-cost ms-split ms-shadow"
        }
        (ManaColor::Black, ManaColor::Red) | (ManaColor::Red, ManaColor::Black) => {
            "ms ms-br ms-cost ms-split ms-shadow"
        }
        (ManaColor::Black, ManaColor::Green) | (ManaColor::Green, ManaColor::Black) => {
            "ms ms-bg ms-cost ms-split ms-shadow"
        }
        (ManaColor::Red, ManaColor::Green) | (ManaColor::Green, ManaColor::Red) => {
            "ms ms-rg ms-cost ms-split ms-shadow"
        }
        (ManaColor::Red, ManaColor::White) | (ManaColor::White, ManaColor::Red) => {
            "ms ms-rw ms-cost ms-split ms-shadow"
        }
        (ManaColor::Green, ManaColor::White) | (ManaColor::White, ManaColor::Green) => {
            "ms ms-gw ms-cost ms-split ms-shadow"
        }
        (ManaColor::Green, ManaColor::Blue) | (ManaColor::Blue, ManaColor::Green) => {
            "ms ms-gu ms-cost ms-split ms-shadow"
        }
        _ => "ms ms-c ms-cost ms-split ms-shadow",
    }
}

const fn twobrid_css_classes(color: ManaColor) -> &'static str {
    match color {
        ManaColor::White => "ms ms-2w ms-cost ms-split ms-shadow",
        ManaColor::Blue => "ms ms-2u ms-cost ms-split ms-shadow",
        ManaColor::Black => "ms ms-2b ms-cost ms-split ms-shadow",
        ManaColor::Red => "ms ms-2r ms-cost ms-split ms-shadow",
        ManaColor::Green => "ms ms-2g ms-cost ms-split ms-shadow",
        ManaColor::Colorless => "ms ms-2 ms-cost ms-split ms-shadow",
    }
}

const fn phyrexian_css_classes(color: ManaColor) -> &'static str {
    match color {
        ManaColor::White => "ms ms-wp ms-cost ms-shadow",
        ManaColor::Blue => "ms ms-up ms-cost ms-shadow",
        ManaColor::Black => "ms ms-bp ms-cost ms-shadow",
        ManaColor::Red => "ms ms-rp ms-cost ms-shadow",
        ManaColor::Green => "ms ms-gp ms-cost ms-shadow",
        ManaColor::Colorless => "ms ms-p ms-cost ms-shadow",
    }
}

const fn hybrid_phyrexian_css_classes(a: ManaColor, b: ManaColor) -> &'static str {
    match (a, b) {
        (ManaColor::White, ManaColor::Blue) | (ManaColor::Blue, ManaColor::White) => {
            "ms ms-wup ms-cost ms-split ms-shadow"
        }
        (ManaColor::White, ManaColor::Black) | (ManaColor::Black, ManaColor::White) => {
            "ms ms-wbp ms-cost ms-split ms-shadow"
        }
        (ManaColor::Blue, ManaColor::Black) | (ManaColor::Black, ManaColor::Blue) => {
            "ms ms-ubp ms-cost ms-split ms-shadow"
        }
        (ManaColor::Blue, ManaColor::Red) | (ManaColor::Red, ManaColor::Blue) => {
            "ms ms-urp ms-cost ms-split ms-shadow"
        }
        (ManaColor::Black, ManaColor::Red) | (ManaColor::Red, ManaColor::Black) => {
            "ms ms-brp ms-cost ms-split ms-shadow"
        }
        (ManaColor::Black, ManaColor::Green) | (ManaColor::Green, ManaColor::Black) => {
            "ms ms-bgp ms-cost ms-split ms-shadow"
        }
        (ManaColor::Red, ManaColor::Green) | (ManaColor::Green, ManaColor::Red) => {
            "ms ms-rgp ms-cost ms-split ms-shadow"
        }
        (ManaColor::Red, ManaColor::White) | (ManaColor::White, ManaColor::Red) => {
            "ms ms-rwp ms-cost ms-split ms-shadow"
        }
        (ManaColor::Green, ManaColor::White) | (ManaColor::White, ManaColor::Green) => {
            "ms ms-gwp ms-cost ms-split ms-shadow"
        }
        (ManaColor::Green, ManaColor::Blue) | (ManaColor::Blue, ManaColor::Green) => {
            "ms ms-gup ms-cost ms-split ms-shadow"
        }
        _ => "ms ms-p ms-cost ms-split ms-shadow",
    }
}

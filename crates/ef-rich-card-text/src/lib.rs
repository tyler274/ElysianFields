#![forbid(unsafe_code)]
//! Reusable MTG/HSR oracle text & inline mana-symbol rich-text typesetter.
//!
//! Provides:
//! - Complete inline symbol parsing (`{W}`, `{U}`, `{B}`, `{R}`, `{G}`, `{C}`, `{0}`-`{20}`,
//!   `{X}`, `{Y}`, `{Z}`, hybrid, twobrid, Phyrexian, hybrid Phyrexian, `{T}`, `{Q}`, `{E}`,
//!   `{S}`, `{CHAOS}`, `{P}`, `{A}`, and unknown-token fallback) styled with WCAG AAA
//!   colorblind pip metadata from `ef-crossplatform-perf-hud`.
//! - Rich span tokenization (`BoldKeyword`, `ItalicReminder`, `ItalicFlavor`, `LoyaltyBadge`,
//!   `SagaChapterBadge`, `ModalBullet`, `LineBreak`, `ParagraphBreak`).
//! - Pure-integer dynamic box-fit line wrapping (`14pt -> 8pt` in `0.5pt` steps) guaranteeing
//!   consistent layout digests across Desktop and Browser WASM.
//! - Ordered, deduplicated hover mechanic ID extraction for glossary tooltip hand-off.
//! - XML-escaped HTML + inline SVG rendering.

pub mod ascii_fallback;
pub mod colorblind_and_keyword_spans;
pub mod layout;
pub mod mana_font;
pub mod mana_symbol_and_reminder_wrap_bounds;
pub mod render;
pub mod symbols;
pub mod tokenizer;

use ef_crossplatform_perf_hud::ColorblindPalette;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use ascii_fallback::{
    ASCII_FLAVOR_DIVIDER, ASCII_MODAL_BULLET, ASCII_SAGA_DASH, format_loyalty_badge_ascii,
    format_modal_bullet_ascii, format_saga_chapters_ascii, format_symbol_ascii, is_pure_ascii,
    render_laid_out_box_ascii, render_rich_text_ascii, render_span_ascii, render_spans_ascii,
    replace_inline_symbols_ascii, sanitize_to_ascii,
};
pub use colorblind_and_keyword_spans::{
    ColorblindBadgeRow, GlyphCoverageEntry, KeywordLinkSpan, MAX_KEYWORD_SPAN_DEPTH,
    MAX_KEYWORD_SPANS, ManaFontCoverageReport, ManaTokenCategory, NestedKeywordSpanSet,
    audit_mana_font_coverage, build_colorblind_parity_table, clamp_and_order_pair,
    clamp_span_depth_cap, extract_nested_keyword_spans, validate_span_ranges_ordered,
};
pub use layout::{
    DEFAULT_FLAVOR_DIVIDER_MILLI_PX, DEFAULT_FONT_STEP_MILLI_PT, DEFAULT_LINE_HEIGHT_BPS,
    DEFAULT_MAX_FONT_MILLI_PT, DEFAULT_MIN_FONT_MILLI_PT, DEFAULT_PARAGRAPH_GAP_BPS,
    LaidOutTextBox, LayoutLine, PositionedToken, TextBoxConstraints, compute_layout_digest,
    fit_oracle_text_to_box, measure_span_width_milli_px, milli_pt_to_milli_px,
};
pub use mana_font::{
    FontDistributionProfile, MANA_FONT_ASSET_DIR, MANA_FONT_CSS_PATH, MANA_FONT_FAMILY,
    MANA_FONT_LICENSE, MANA_FONT_TTF_PATH, MANA_FONT_WEB_MIRROR_DIR, MANA_FONT_WOFF2_PATH,
    ManaFontGlyph, ManaFontLoyaltyGlyph, ManaFontSagaGlyph, PUA_ACORN, PUA_BLACK, PUA_BLUE,
    PUA_CHAOS, PUA_COLORLESS, PUA_ENERGY, PUA_GENERIC_0, PUA_GENERIC_2, PUA_GREEN,
    PUA_LOYALTY_DOWN, PUA_LOYALTY_UP, PUA_LOYALTY_ZERO, PUA_PHYREXIAN, PUA_PLANESWALK, PUA_RED,
    PUA_SAGA_EMBLEM, PUA_SNOW, PUA_TAP, PUA_UNKNOWN_FALLBACK, PUA_UNTAP, PUA_VARIABLE_X,
    PUA_VARIABLE_Y, PUA_VARIABLE_Z, PUA_WHITE, SymbolRenderMode, generate_local_mana_font_css,
    is_mana_font_allowed, is_pua_char, mana_color_pua_char, mana_font_glyph,
    mana_font_glyph_for_loyalty, mana_font_glyph_for_saga_chapter, render_rich_text_with_mode,
    render_rich_text_with_mode_and_palette, render_symbol_with_mode, resolve_effective_symbol_mode,
};
pub use mana_symbol_and_reminder_wrap_bounds::{
    BoundedWrapLine, FoldedReminderResult, MAX_INLINE_SYMBOL_RUN, MAX_REMINDER_BYTES,
    MAX_WRAP_LINE_WIDTH_MILLI_PX, MAX_WRAP_LINES_CAP, MIN_WRAP_LINE_WIDTH_MILLI_PX,
    RICH_TEXT_WRAP_KANI_HARNESS_COUNT, WrapBoundsError, WrapToken, WrappedOracleResult,
    can_fit_token_on_line, fold_reminder_text_bounded, symbol_run_width_milli_px,
    wrap_oracle_text_bounded, wrap_tokens_bounded,
};
pub use render::{
    escape_xml, render_laid_out_box_html_svg, render_rich_text_html_svg, render_symbol_svg,
};
pub use symbols::{
    InlineSymbol, SymbolKind, format_inline_symbol, format_symbol_token, parse_inline_symbol,
    parse_inline_symbol_kind, symbol_accessible_label,
};
pub use tokenizer::{
    KNOWN_KEYWORDS, KeywordDefinition, LOYALTY_MINUS_X, LOYALTY_PLUS_X, RichTextSpan,
    extract_hover_mechanics, extract_hover_mechanics_from_spans, format_loyalty_badge,
    format_saga_chapters, lookup_mechanic_id, tokenize_oracle_and_flavor, tokenize_oracle_text,
};

/// Typed errors emitted by [`RichCardTypesetter`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RichCardTextError {
    /// Serialization error when exporting layout snapshots as JSON.
    #[error("rich card text serialization error: {0}")]
    Serialization(String),
}

/// Reusable facade configuring colorblind palette and box constraints for rich card typesetting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichCardTypesetter {
    /// Active colorblind palette applied to inline mana symbols.
    pub palette: ColorblindPalette,
    /// Target oracle box geometry and shrink-to-fit font bounds.
    pub constraints: TextBoxConstraints,
}

impl RichCardTypesetter {
    /// Creates a new typesetter with the given palette and box constraints.
    #[must_use]
    pub const fn new(palette: ColorblindPalette, constraints: TextBoxConstraints) -> Self {
        Self {
            palette,
            constraints,
        }
    }

    /// Creates a typesetter using the standard full-inspect oracle box and palette.
    #[must_use]
    pub const fn with_palette(palette: ColorblindPalette) -> Self {
        Self::new(palette, TextBoxConstraints::standard_card_oracle_box())
    }

    /// Tokenizes oracle text and optional flavor text using the active palette.
    #[must_use]
    pub fn tokenize(&self, oracle_text: &str, flavor_text: Option<&str>) -> Vec<RichTextSpan> {
        tokenize_oracle_and_flavor(oracle_text, flavor_text, self.palette)
    }

    /// Wraps and shrinks oracle text (plus optional flavor text) to fit `self.constraints`.
    #[must_use]
    pub fn fit(&self, oracle_text: &str, flavor_text: Option<&str>) -> LaidOutTextBox {
        fit_oracle_text_to_box(oracle_text, flavor_text, &self.constraints, self.palette)
    }

    /// Extracts ordered, deduplicated mechanic IDs for hover tooltip hand-off.
    #[must_use]
    pub fn hover_mechanics(&self, oracle_text: &str, keywords: &[String]) -> Vec<String> {
        extract_hover_mechanics(oracle_text, keywords)
    }

    /// Renders oracle text and optional flavor text directly as XML-escaped HTML + inline SVG pips.
    #[must_use]
    pub fn render_html_svg(&self, oracle_text: &str, flavor_text: Option<&str>) -> String {
        let oracle_spans = tokenize_oracle_text(oracle_text, self.palette);
        render_rich_text_html_svg(&oracle_spans, flavor_text, self.palette)
    }

    /// Renders oracle text and optional flavor text as pure ASCII for Bevy's embedded
    /// ASCII `default_font` (zero non-ASCII tofu boxes).
    #[must_use]
    pub fn render_ascii(&self, oracle_text: &str, flavor_text: Option<&str>) -> String {
        render_rich_text_ascii(oracle_text, flavor_text)
    }

    /// Serializes a laid-out text box snapshot as compact JSON.
    pub fn layout_json(&self, layout: &LaidOutTextBox) -> Result<String, RichCardTextError> {
        serde_json::to_string(layout)
            .map_err(|err| RichCardTextError::Serialization(err.to_string()))
    }
}

impl Default for RichCardTypesetter {
    fn default() -> Self {
        Self::with_palette(ColorblindPalette::Normal)
    }
}

/// Summary report emitted by [`showcase_rich_card_text`] for MCP/CLI tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichCardTextShowcaseSummary {
    /// Selected font size in milli-points for a short iconic spell (Sol Ring / Bolt).
    pub short_card_font_milli_pt: u32,
    /// Selected font size in milli-points for a verbose Commander creature oracle wall.
    pub verbose_card_font_milli_pt: u32,
    /// Whether the verbose Commander oracle wall fit cleanly without clipping.
    pub verbose_card_fits: bool,
    /// Whether the Saga card layout fit cleanly without clipping.
    pub saga_card_fits: bool,
    /// Deduplicated mechanic IDs extracted from the verbose showcase card.
    pub verbose_hover_mechanics: Vec<String>,
    /// Minimum WCAG contrast ratio across representative inline symbols (scaled by 100).
    pub min_symbol_contrast_x100: u32,
    /// Sample XML-escaped HTML/SVG snippet length in bytes.
    pub sample_html_svg_bytes: usize,
    /// Deterministic layout digest of the verbose showcase card.
    pub verbose_digest_hex: String,
}

/// Runs a deterministic typesetting showcase spanning short spells, verbose Commander text walls,
/// Saga chapters, loyalty badges, hybrid/Phyrexian symbols, and WCAG AAA palettes.
#[must_use]
pub fn showcase_rich_card_text() -> RichCardTextShowcaseSummary {
    let typesetter = RichCardTypesetter::default();

    let short_layout = typesetter.fit(
        "Lightning Bolt deals 3 damage to any target.",
        Some("The sparkmage shrieked, calling on the rage of the storms."),
    );

    let verbose_oracle = "Vigilance, deathtouch, haste\n\n\
        Questing Beast can't be blocked by creatures with power 2 or less.\n\n\
        Combat damage that would be dealt by creatures you control can't be prevented.\n\n\
        Whenever Questing Beast deals combat damage to an opponent, it deals that much damage to target planeswalker that player controls.\n\n\
        Landfall \u{2014} Whenever a land enters the battlefield under your control, pay {G/W/P} or {2/G} and {T} to gain {E}{E}. (Reminders stay italicized.)";
    let verbose_layout = typesetter.fit(verbose_oracle, None);

    let saga_oracle = "I, II \u{2014} Creatures you control gain \"Landfall \u{2014} Add {G}.\"\n\n\
        III \u{2014} Create a 1/1 Construct token with vigilance. (Count artifacts you control.)";
    let saga_layout = typesetter.fit(saga_oracle, None);

    let sample_tokens = [
        "{W}", "{U}", "{B}", "{R}", "{G}", "{C}", "{W/U}", "{2/R}", "{B/P}", "{G/W/P}", "{T}",
        "{Q}", "{E}", "{S}", "{CHAOS}", "{P}", "{A}",
    ];
    let mut min_contrast = u32::MAX;
    for palette in ColorblindPalette::ALL {
        for token in sample_tokens {
            let sym = parse_inline_symbol(token, palette);
            min_contrast = min_contrast.min(sym.contrast_ratio_x100);
        }
    }

    let sample_html = render_laid_out_box_html_svg(&verbose_layout);

    RichCardTextShowcaseSummary {
        short_card_font_milli_pt: short_layout.font_milli_pt,
        verbose_card_font_milli_pt: verbose_layout.font_milli_pt,
        verbose_card_fits: verbose_layout.fits,
        saga_card_fits: saga_layout.fits,
        verbose_hover_mechanics: verbose_layout.hover_mechanics,
        min_symbol_contrast_x100: min_contrast,
        sample_html_svg_bytes: sample_html.len(),
        verbose_digest_hex: verbose_layout.digest_hex,
    }
}

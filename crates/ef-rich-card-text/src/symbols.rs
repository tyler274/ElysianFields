#![forbid(unsafe_code)]
//! Complete inline MTG/HSR symbol parser and WCAG AAA colorblind pip badge styling.

use ef_crossplatform_perf_hud::{
    ColorblindPalette, ManaColor, ManaPipGlyph, WCAG_AAA_MIN_CONTRAST_X100, build_mana_pip_glyph,
    compute_wcag_contrast_ratio_x100,
};
use serde::{Deserialize, Serialize};

/// Canonical taxonomy of inline MTG and tabletop mana/action symbols.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SymbolKind {
    /// Colored or colorless mana pip (`{W}`, `{U}`, `{B}`, `{R}`, `{G}`, `{C}`).
    Mana(ManaColor),
    /// Generic numeric mana (`{0}`..=`{20}`).
    Generic(u8),
    /// Variable mana (`{X}`, `{Y}`, `{Z}`).
    Variable(char),
    /// Two-color hybrid mana (`{W/U}`, `{W/B}`, `{U/B}`, `{U/R}`, `{B/R}`, `{B/G}`, `{R/G}`, `{R/W}`, `{G/W}`, `{G/U}`).
    Hybrid(ManaColor, ManaColor),
    /// Two-generic-or-colored hybrid mana (`{2/W}`..=`{2/G}`).
    Twobrid(ManaColor),
    /// Phyrexian mana (`{W/P}`..=`{G/P}`).
    Phyrexian(ManaColor),
    /// Hybrid Phyrexian mana (e.g. `{G/W/P}`, `{B/G/P}`).
    HybridPhyrexian(ManaColor, ManaColor),
    /// Tap symbol (`{T}`).
    Tap,
    /// Untap symbol (`{Q}`).
    Untap,
    /// Energy counter symbol (`{E}`).
    Energy,
    /// Snow mana symbol (`{S}`).
    Snow,
    /// Planechase chaos symbol (`{CHAOS}`).
    Chaos,
    /// Planechase planeswalk symbol (`{P}`).
    Planeswalk,
    /// Acorn legality symbol (`{A}`).
    Acorn,
    /// Graceful fallback for any unrecognized `{TOKEN}` sequence.
    Unknown(String),
}

/// Parsed inline symbol carrying its WCAG AAA colorblind pip letter, shape, and contrast metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineSymbol {
    /// Parsed canonical symbol kind.
    pub kind: SymbolKind,
    /// Original inner token text without enclosing braces (e.g. `"G/W/P"`, `"T"`).
    pub raw_token: String,
    /// Active colorblind palette used to style this pip.
    pub palette: ColorblindPalette,
    /// Primary pip glyph sourced from `ef-crossplatform-perf-hud`.
    pub primary_glyph: ManaPipGlyph,
    /// Secondary pip glyph present for split hybrid and hybrid-Phyrexian symbols.
    pub secondary_glyph: Option<ManaPipGlyph>,
    /// Concise badge text displayed inside the pip (e.g. `"W"`, `"2"`, `"W/U"`, `"T"`).
    pub badge_text: String,
    /// Non-color-dependent geometric shape identifier for accessibility.
    pub shape_name: String,
    /// Foreground hex color tuned for WCAG AAA contrast against `background_hex`.
    pub foreground_hex: String,
    /// Secondary foreground hex for split hybrid pips.
    pub secondary_foreground_hex: Option<String>,
    /// Pip surface background hex color.
    pub background_hex: String,
    /// Computed WCAG 2.1 contrast ratio scaled by 100 (700 == 7.00:1 AAA).
    pub contrast_ratio_x100: u32,
    /// Human-readable description suitable for screen readers and `<title>` tags.
    pub accessible_label: String,
}

impl InlineSymbol {
    /// Constructs a styled [`InlineSymbol`] from a [`SymbolKind`] and [`ColorblindPalette`].
    #[must_use]
    pub fn from_kind(kind: SymbolKind, palette: ColorblindPalette) -> Self {
        let raw_token = format_symbol_token(&kind);
        let (primary_color, secondary_color) = symbol_palette_colors(&kind);
        let primary_glyph = build_mana_pip_glyph(palette, primary_color);
        let secondary_glyph = secondary_color.map(|c| build_mana_pip_glyph(palette, c));
        let badge_text = symbol_badge_text(&kind);
        let shape_name = symbol_shape_name(&kind, &primary_glyph);
        let foreground_hex = primary_glyph.foreground_hex.clone();
        let secondary_foreground_hex = secondary_glyph.as_ref().map(|g| g.foreground_hex.clone());
        let background_hex = primary_glyph.background_hex.clone();
        let contrast_ratio_x100 =
            compute_wcag_contrast_ratio_x100(&foreground_hex, &background_hex)
                .unwrap_or(primary_glyph.contrast_ratio_x100);
        let accessible_label = symbol_accessible_label(&kind);

        Self {
            kind,
            raw_token,
            palette,
            primary_glyph,
            secondary_glyph,
            badge_text,
            shape_name,
            foreground_hex,
            secondary_foreground_hex,
            background_hex,
            contrast_ratio_x100,
            accessible_label,
        }
    }

    /// Parses a braced or unbraced inline token (e.g. `"{W/U}"` or `"W/U"`) using the given palette.
    #[must_use]
    pub fn parse(token: &str, palette: ColorblindPalette) -> Self {
        let kind = parse_inline_symbol_kind(token);
        let mut symbol = Self::from_kind(kind, palette);
        let trimmed = strip_braces(token);
        if matches!(symbol.kind, SymbolKind::Unknown(_)) {
            symbol.raw_token = trimmed.to_string();
        }
        symbol
    }

    /// Returns `true` when this symbol meets or exceeds WCAG AAA (7.00:1) contrast.
    #[must_use]
    pub const fn meets_wcag_aaa(&self) -> bool {
        self.contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100
    }

    /// Returns the braced representation of this symbol (e.g. `"{2/G}"`, `"{T}"`).
    #[must_use]
    pub fn braced(&self) -> String {
        format!("{{{}}}", self.raw_token)
    }

    /// Returns the horizontal advance width of this symbol in milli-em (`1000` == `1em`).
    #[must_use]
    pub fn width_milli_em(&self) -> u32 {
        match &self.kind {
            SymbolKind::HybridPhyrexian(_, _) => 1_360,
            SymbolKind::Hybrid(_, _) | SymbolKind::Twobrid(_) | SymbolKind::Phyrexian(_) => 1_160,
            SymbolKind::Chaos => 1_320,
            SymbolKind::Generic(n) if *n >= 10 => 1_140,
            SymbolKind::Unknown(raw) => {
                let extra = (raw.chars().count().min(8) as u32).saturating_mul(220);
                900_u32.saturating_add(extra)
            }
            _ => 1_080,
        }
    }
}

/// Parses an inline symbol string (with or without outer `{}`) into a [`SymbolKind`].
#[must_use]
pub fn parse_inline_symbol_kind(input: &str) -> SymbolKind {
    let raw = strip_braces(input).trim();
    if raw.is_empty() {
        return SymbolKind::Unknown(String::new());
    }

    let upper = raw.to_ascii_uppercase();
    match upper.as_str() {
        "W" => return SymbolKind::Mana(ManaColor::White),
        "U" => return SymbolKind::Mana(ManaColor::Blue),
        "B" => return SymbolKind::Mana(ManaColor::Black),
        "R" => return SymbolKind::Mana(ManaColor::Red),
        "G" => return SymbolKind::Mana(ManaColor::Green),
        "C" => return SymbolKind::Mana(ManaColor::Colorless),
        "X" => return SymbolKind::Variable('X'),
        "Y" => return SymbolKind::Variable('Y'),
        "Z" => return SymbolKind::Variable('Z'),
        "T" => return SymbolKind::Tap,
        "Q" => return SymbolKind::Untap,
        "E" => return SymbolKind::Energy,
        "S" => return SymbolKind::Snow,
        "CHAOS" => return SymbolKind::Chaos,
        "P" => return SymbolKind::Planeswalk,
        "A" => return SymbolKind::Acorn,
        _ => {}
    }

    if upper.chars().all(|ch| ch.is_ascii_digit())
        && let Ok(value) = upper.parse::<u8>()
        && value <= 20
        && (value == 0 || !upper.starts_with('0'))
        && upper.len() <= 2
    {
        return SymbolKind::Generic(value);
    }

    let parts: Vec<&str> = upper.split('/').collect();
    match parts.as_slice() {
        ["2", color_str] => {
            if let Some(color) = parse_wubrg(color_str) {
                return SymbolKind::Twobrid(color);
            }
        }
        [color_str, "P"] => {
            if let Some(color) = parse_wubrg(color_str) {
                return SymbolKind::Phyrexian(color);
            }
        }
        [a_str, b_str] => {
            if let (Some(a), Some(b)) = (parse_wubrg(a_str), parse_wubrg(b_str))
                && a != b
            {
                return SymbolKind::Hybrid(a, b);
            }
        }
        [a_str, b_str, "P"] => {
            if let (Some(a), Some(b)) = (parse_wubrg(a_str), parse_wubrg(b_str))
                && a != b
            {
                return SymbolKind::HybridPhyrexian(a, b);
            }
        }
        _ => {}
    }

    SymbolKind::Unknown(raw.to_string())
}

/// Convenience wrapper returning a styled [`InlineSymbol`] for the given token and palette.
#[must_use]
pub fn parse_inline_symbol(token: &str, palette: ColorblindPalette) -> InlineSymbol {
    InlineSymbol::parse(token, palette)
}

/// Formats a [`SymbolKind`] as its canonical inner token (without braces).
#[must_use]
pub fn format_symbol_token(kind: &SymbolKind) -> String {
    match kind {
        SymbolKind::Mana(c) => c.letter().to_string(),
        SymbolKind::Generic(n) => n.to_string(),
        SymbolKind::Variable(ch) => ch.to_string(),
        SymbolKind::Hybrid(a, b) => format!("{}/{}", a.letter(), b.letter()),
        SymbolKind::Twobrid(c) => format!("2/{}", c.letter()),
        SymbolKind::Phyrexian(c) => format!("{}/P", c.letter()),
        SymbolKind::HybridPhyrexian(a, b) => format!("{}/{}/P", a.letter(), b.letter()),
        SymbolKind::Tap => "T".to_string(),
        SymbolKind::Untap => "Q".to_string(),
        SymbolKind::Energy => "E".to_string(),
        SymbolKind::Snow => "S".to_string(),
        SymbolKind::Chaos => "CHAOS".to_string(),
        SymbolKind::Planeswalk => "P".to_string(),
        SymbolKind::Acorn => "A".to_string(),
        SymbolKind::Unknown(raw) => raw.clone(),
    }
}

/// Formats a [`SymbolKind`] as a braced token string (e.g. `"{W/U}"`).
#[must_use]
pub fn format_inline_symbol(kind: &SymbolKind) -> String {
    format!("{{{}}}", format_symbol_token(kind))
}

/// Returns a concise accessible description for screen readers and SVG `<title>` nodes.
#[must_use]
pub fn symbol_accessible_label(kind: &SymbolKind) -> String {
    match kind {
        SymbolKind::Mana(c) => format!("{} mana", color_name(*c)),
        SymbolKind::Generic(n) => format!("{n} generic mana"),
        SymbolKind::Variable(ch) => format!("{ch} variable mana"),
        SymbolKind::Hybrid(a, b) => format!("{} or {} hybrid mana", color_name(*a), color_name(*b)),
        SymbolKind::Twobrid(c) => {
            format!("2 generic or {} hybrid mana", color_name(*c))
        }
        SymbolKind::Phyrexian(c) => format!("Phyrexian {} mana", color_name(*c)),
        SymbolKind::HybridPhyrexian(a, b) => format!(
            "Phyrexian {} or {} hybrid mana",
            color_name(*a),
            color_name(*b)
        ),
        SymbolKind::Tap => "Tap".to_string(),
        SymbolKind::Untap => "Untap".to_string(),
        SymbolKind::Energy => "Energy counter".to_string(),
        SymbolKind::Snow => "Snow mana".to_string(),
        SymbolKind::Chaos => "Chaos".to_string(),
        SymbolKind::Planeswalk => "Planeswalk".to_string(),
        SymbolKind::Acorn => "Acorn".to_string(),
        SymbolKind::Unknown(raw) => format!("Symbol {raw}"),
    }
}

fn strip_braces(input: &str) -> &str {
    input
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(input)
}

fn parse_wubrg(token: &str) -> Option<ManaColor> {
    match token {
        "W" => Some(ManaColor::White),
        "U" => Some(ManaColor::Blue),
        "B" => Some(ManaColor::Black),
        "R" => Some(ManaColor::Red),
        "G" => Some(ManaColor::Green),
        _ => None,
    }
}

const fn color_name(color: ManaColor) -> &'static str {
    match color {
        ManaColor::White => "White",
        ManaColor::Blue => "Blue",
        ManaColor::Black => "Black",
        ManaColor::Red => "Red",
        ManaColor::Green => "Green",
        ManaColor::Colorless => "Colorless",
    }
}

const fn symbol_palette_colors(kind: &SymbolKind) -> (ManaColor, Option<ManaColor>) {
    match kind {
        SymbolKind::Mana(c) | SymbolKind::Twobrid(c) | SymbolKind::Phyrexian(c) => (*c, None),
        SymbolKind::Hybrid(a, b) | SymbolKind::HybridPhyrexian(a, b) => (*a, Some(*b)),
        SymbolKind::Generic(_)
        | SymbolKind::Variable(_)
        | SymbolKind::Tap
        | SymbolKind::Untap
        | SymbolKind::Energy
        | SymbolKind::Snow
        | SymbolKind::Chaos
        | SymbolKind::Planeswalk
        | SymbolKind::Acorn
        | SymbolKind::Unknown(_) => (ManaColor::Colorless, None),
    }
}

fn symbol_badge_text(kind: &SymbolKind) -> String {
    match kind {
        SymbolKind::Mana(c) => c.letter().to_string(),
        SymbolKind::Generic(n) => n.to_string(),
        SymbolKind::Variable(ch) => ch.to_string(),
        SymbolKind::Hybrid(a, b) => format!("{}/{}", a.letter(), b.letter()),
        SymbolKind::Twobrid(c) => format!("2/{}", c.letter()),
        SymbolKind::Phyrexian(c) => format!("{}/P", c.letter()),
        SymbolKind::HybridPhyrexian(a, b) => format!("{}/{}/P", a.letter(), b.letter()),
        SymbolKind::Tap => "T".to_string(),
        SymbolKind::Untap => "Q".to_string(),
        SymbolKind::Energy => "E".to_string(),
        SymbolKind::Snow => "S".to_string(),
        SymbolKind::Chaos => "CHAOS".to_string(),
        SymbolKind::Planeswalk => "P".to_string(),
        SymbolKind::Acorn => "A".to_string(),
        SymbolKind::Unknown(raw) => raw.clone(),
    }
}

fn symbol_shape_name(kind: &SymbolKind, primary_glyph: &ManaPipGlyph) -> String {
    match kind {
        SymbolKind::Mana(_) => primary_glyph.shape_name.clone(),
        SymbolKind::Generic(_) | SymbolKind::Variable(_) => "circle".to_string(),
        SymbolKind::Hybrid(_, _) | SymbolKind::Twobrid(_) => "split-circle".to_string(),
        SymbolKind::Phyrexian(_) | SymbolKind::HybridPhyrexian(_, _) => "phi-circle".to_string(),
        SymbolKind::Tap => "arrow-cw".to_string(),
        SymbolKind::Untap => "arrow-ccw".to_string(),
        SymbolKind::Energy => "bolt".to_string(),
        SymbolKind::Snow => "snowflake".to_string(),
        SymbolKind::Chaos => "vortex".to_string(),
        SymbolKind::Planeswalk => "planescape".to_string(),
        SymbolKind::Acorn => "acorn".to_string(),
        SymbolKind::Unknown(_) => "square".to_string(),
    }
}

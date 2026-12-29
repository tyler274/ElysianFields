//! Reusable card anatomy spec, mana-font symbol tokenizer, dynamic oracle text-fit solver,
//! and recursive nested keyword/mechanics explainer stack.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly ASCII.

use std::collections::BTreeSet;

use ef_mtg_rules::{CardDef, Color, KeywordAbility, ManaCost, ManaSymbol};
use serde::{Deserialize, Serialize};

/// Canonical logical card width in integer layout units (matching 63 mm x 88 mm at 4x = 252 px).
pub const CARD_LOGICAL_WIDTH_PX: u32 = 252;

/// Canonical logical card height in integer layout units (matching 63 mm x 88 mm at 4x = 352 px).
pub const CARD_LOGICAL_HEIGHT_PX: u32 = 352;

/// Default maximum nesting depth for the recursive mechanics explainer stack (0 = root, 2 = grandchild).
pub const MAX_EXPLAINER_DEPTH: u8 = 3;

/// Default hard cap on the total number of explainer reminder cards emitted for one card.
pub const MAX_EXPLAINER_CARDS: usize = 16;

/// Default basis-point scale denominator (`10_000` = `1.0x`).
pub const BPS_SCALE: u32 = 10_000;

/// Exact Andrew Gioia `mana-font` Unicode Private Use Area codepoints.
pub const PUA_WHITE: char = '\u{e600}';
/// PUA glyph for `{U}`.
pub const PUA_BLUE: char = '\u{e601}';
/// PUA glyph for `{B}`.
pub const PUA_BLACK: char = '\u{e602}';
/// PUA glyph for `{R}`.
pub const PUA_RED: char = '\u{e603}';
/// PUA glyph for `{G}`.
pub const PUA_GREEN: char = '\u{e604}';
/// PUA glyph for `{0}`.
pub const PUA_GENERIC_0: char = '\u{e605}';
/// PUA glyph for `{2}` (also primary half of 2-brid symbols).
pub const PUA_GENERIC_2: char = '\u{e607}';
/// PUA glyph for `{X}`.
pub const PUA_VARIABLE_X: char = '\u{e615}';
/// PUA glyph for `{P}` / Phyrexian mana mark.
pub const PUA_PHYREXIAN: char = '\u{e618}';
/// PUA glyph for `{S}` snow mana.
pub const PUA_SNOW: char = '\u{e619}';
/// PUA glyph for `{T}` tap symbol.
pub const PUA_TAP: char = '\u{e61a}';
/// PUA glyph for `{Q}` untap symbol.
pub const PUA_UNTAP: char = '\u{e61b}';
/// PUA glyph for `{C}` colorless mana.
pub const PUA_COLORLESS: char = '\u{e904}';
/// PUA glyph for `{E}` energy counter symbol.
pub const PUA_ENERGY: char = '\u{e907}';

/// Card mana color enum aligned with display and symbol tokenization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaPipColor {
    /// White (`{W}`).
    White,
    /// Blue (`{U}`).
    Blue,
    /// Black (`{B}`).
    Black,
    /// Red (`{R}`).
    Red,
    /// Green (`{G}`).
    Green,
    /// Colorless (`{C}`).
    Colorless,
}

impl ManaPipColor {
    /// Converts from [`ef_mtg_rules::Color`].
    #[must_use]
    pub const fn from_rule_color(color: Color) -> Self {
        match color {
            Color::White => Self::White,
            Color::Blue => Self::Blue,
            Color::Black => Self::Black,
            Color::Red => Self::Red,
            Color::Green => Self::Green,
        }
    }

    /// Lowercase single-letter code used in CSS classes and vector glyph IDs.
    #[must_use]
    pub const fn code_lower(self) -> &'static str {
        match self {
            Self::White => "w",
            Self::Blue => "u",
            Self::Black => "b",
            Self::Red => "r",
            Self::Green => "g",
            Self::Colorless => "c",
        }
    }

    /// Human-readable color name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::White => "White",
            Self::Blue => "Blue",
            Self::Black => "Black",
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Colorless => "Colorless",
        }
    }

    /// Unicode PUA codepoint for this mana color in `mana-font`.
    #[must_use]
    pub const fn pua_char(self) -> char {
        match self {
            Self::White => PUA_WHITE,
            Self::Blue => PUA_BLUE,
            Self::Black => PUA_BLACK,
            Self::Red => PUA_RED,
            Self::Green => PUA_GREEN,
            Self::Colorless => PUA_COLORLESS,
        }
    }
}

/// Structured classification of a recognized inline mana or action symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaTokenKind {
    /// Single colored or colorless mana (`{W}`, `{U}`, `{B}`, `{R}`, `{G}`, `{C}`).
    Mana(ManaPipColor),
    /// Generic integer mana (`{0}` through `{20}`).
    Generic(u8),
    /// Variable mana (`{X}`).
    VariableX,
    /// Tap symbol (`{T}`).
    Tap,
    /// Untap symbol (`{Q}`).
    Untap,
    /// Two-color hybrid mana (`{W/U}`, etc.).
    Hybrid(ManaPipColor, ManaPipColor),
    /// Generic-or-colored 2-brid mana (`{2/W}`, etc.).
    Twobrid(ManaPipColor),
    /// Phyrexian mana (`{W/P}`, `{U/P}`, `{B/P}`, `{R/P}`, `{G/P}`, `{C/P}`).
    Phyrexian(ManaPipColor),
    /// Snow mana (`{S}`).
    Snow,
    /// Energy counter symbol (`{E}`).
    Energy,
}

/// Resolved glyph metadata mapping a symbol token to `mana-font` CSS, Unicode PUA,
/// and a clean-room vector fallback glyph ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaGlyphSpec {
    /// Exact original brace token (for example `"{W/U}"`).
    pub raw_token: String,
    /// Typed symbol classification.
    pub kind: ManaTokenKind,
    /// `mana-font` CSS class list (for example `"ms ms-wu ms-cost ms-split ms-shadow"`).
    pub css_class: String,
    /// Primary Unicode Private Use Area codepoint.
    pub pua_primary: char,
    /// Optional secondary PUA codepoint for split hybrid or 2-brid glyphs.
    pub pua_secondary: Option<char>,
    /// Clean-room vector fallback glyph identifier.
    pub vector_glyph_id: String,
    /// Concise accessible description for screen readers and hover tooltips.
    pub accessible_label: String,
}

impl ManaGlyphSpec {
    /// Returns the combined Unicode PUA string (`primary` + optional `secondary`).
    #[must_use]
    pub fn pua_string(&self) -> String {
        let mut out = String::with_capacity(8);
        out.push(self.pua_primary);
        if let Some(sec) = self.pua_secondary {
            out.push(sec);
        }
        out
    }
}

/// One element emitted by [`tokenize_inline_text`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InlineTextToken {
    /// Plain literal text run (including unrecognized brace expressions).
    Text(String),
    /// Recognized inline mana, tap, untap, snow, or energy symbol.
    Symbol(ManaGlyphSpec),
}

/// Resolves a single brace token (with or without outer `{` and `}`) into [`ManaGlyphSpec`].
#[must_use]
pub fn mana_glyph_for_symbol(token: &str) -> Option<ManaGlyphSpec> {
    let inner = token
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(token);
    if inner.is_empty() || inner.len() > 5 {
        return None;
    }

    let raw_token = format!("{{{inner}}}");
    let kind = parse_mana_token_kind(inner)?;
    Some(build_glyph_spec(raw_token, kind))
}

/// Converts a rules-layer [`ManaSymbol`] into its [`ManaGlyphSpec`].
#[must_use]
pub fn mana_glyph_from_rule_symbol(symbol: &ManaSymbol) -> ManaGlyphSpec {
    match *symbol {
        ManaSymbol::Colored(color) => {
            let pip = ManaPipColor::from_rule_color(color);
            build_glyph_spec(
                format!("{{{}}}", pip.code_lower().to_ascii_uppercase()),
                ManaTokenKind::Mana(pip),
            )
        }
        ManaSymbol::Generic(amount) => {
            let clamped = u8::try_from(amount.min(20)).unwrap_or(20);
            build_glyph_spec(format!("{{{amount}}}"), ManaTokenKind::Generic(clamped))
        }
        ManaSymbol::Colorless => build_glyph_spec(
            "{C}".to_owned(),
            ManaTokenKind::Mana(ManaPipColor::Colorless),
        ),
        ManaSymbol::VariableX => build_glyph_spec("{X}".to_owned(), ManaTokenKind::VariableX),
        ManaSymbol::Hybrid(a, b) => {
            let pip_a = ManaPipColor::from_rule_color(a);
            let pip_b = ManaPipColor::from_rule_color(b);
            build_glyph_spec(
                format!(
                    "{{{}/{}}}",
                    pip_a.code_lower().to_ascii_uppercase(),
                    pip_b.code_lower().to_ascii_uppercase()
                ),
                ManaTokenKind::Hybrid(pip_a, pip_b),
            )
        }
        ManaSymbol::Phyrexian(color) => {
            let pip = ManaPipColor::from_rule_color(color);
            build_glyph_spec(
                format!("{{{}/P}}", pip.code_lower().to_ascii_uppercase()),
                ManaTokenKind::Phyrexian(pip),
            )
        }
    }
}

/// Converts a rules-layer [`ManaCost`] into an ordered mana cost glyph strip.
#[must_use]
pub fn mana_cost_strip_from_rule_cost(cost: &ManaCost) -> Vec<ManaGlyphSpec> {
    cost.symbols
        .iter()
        .map(mana_glyph_from_rule_symbol)
        .collect()
}

/// Tokenizes a mana cost string such as `"{2}{W}{U/B}{T}"` into recognized glyphs.
#[must_use]
pub fn tokenize_mana_cost(cost: &str) -> Vec<ManaGlyphSpec> {
    tokenize_inline_text(cost)
        .into_iter()
        .filter_map(|tok| match tok {
            InlineTextToken::Symbol(glyph) => Some(glyph),
            InlineTextToken::Text(_) => None,
        })
        .collect()
}

/// Single-pass `O(n)` tokenizer that splits oracle text into literal text runs and
/// recognized inline mana/symbol glyphs.
///
/// Unclosed `{`, nested `{`, empty `{}`, and unknown brace tags remain literal text
/// so callers never panic or loop indefinitely.
#[must_use]
pub fn tokenize_inline_text(input: &str) -> Vec<InlineTextToken> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut text_start = 0usize;
    let mut idx = 0usize;

    while idx < len {
        if bytes[idx] == b'{' {
            // Bound brace lookahead to avoid scanning the entire tail on unclosed '{'.
            let max_close = (idx + 7).min(len);
            let mut close_idx = None;
            let mut scan = idx + 1;
            while scan < max_close {
                if bytes[scan] == b'}' {
                    close_idx = Some(scan);
                    break;
                }
                if bytes[scan] == b'{' {
                    break;
                }
                scan += 1;
            }

            if let Some(end) = close_idx {
                let candidate = &input[idx..=end];
                if let Some(glyph) = mana_glyph_for_symbol(candidate) {
                    if idx > text_start {
                        tokens.push(InlineTextToken::Text(input[text_start..idx].to_owned()));
                    }
                    tokens.push(InlineTextToken::Symbol(glyph));
                    idx = end + 1;
                    text_start = idx;
                    continue;
                }
            }
        }
        idx += 1;
    }

    if text_start < len {
        tokens.push(InlineTextToken::Text(input[text_start..len].to_owned()));
    }

    tokens
}

/// Counts tokens and total scanned bytes for bounded tokenizer termination verification.
///
/// Always scans strictly one byte per loop iteration on non-symbol paths and advances
/// strictly past `}` on symbol matches, guaranteeing linear `O(n)` termination.
#[must_use]
pub fn tokenize_ascii_stats(input: &[u8]) -> (usize, usize) {
    let len = input.len();
    let mut idx = 0usize;
    let mut steps = 0usize;
    let mut token_count = 0usize;
    let mut in_text = false;

    while idx < len {
        steps += 1;
        if input[idx] == b'{' {
            let max_close = (idx + 7).min(len);
            let mut close_idx = None;
            let mut scan = idx + 1;
            while scan < max_close {
                if input[scan] == b'}' {
                    close_idx = Some(scan);
                    break;
                }
                if input[scan] == b'{' {
                    break;
                }
                scan += 1;
            }

            if let Some(end) = close_idx {
                let inner = &input[(idx + 1)..end];
                if let Ok(inner_str) = core::str::from_utf8(inner)
                    && parse_mana_token_kind(inner_str).is_some()
                {
                    token_count += 1;
                    in_text = false;
                    idx = end + 1;
                    continue;
                }
            }
        }

        if !in_text {
            token_count += 1;
            in_text = true;
        }
        idx += 1;
    }

    (steps, token_count)
}

fn parse_mana_token_kind(inner: &str) -> Option<ManaTokenKind> {
    let upper = inner.to_ascii_uppercase();
    match upper.as_str() {
        "W" => Some(ManaTokenKind::Mana(ManaPipColor::White)),
        "U" => Some(ManaTokenKind::Mana(ManaPipColor::Blue)),
        "B" => Some(ManaTokenKind::Mana(ManaPipColor::Black)),
        "R" => Some(ManaTokenKind::Mana(ManaPipColor::Red)),
        "G" => Some(ManaTokenKind::Mana(ManaPipColor::Green)),
        "C" => Some(ManaTokenKind::Mana(ManaPipColor::Colorless)),
        "X" => Some(ManaTokenKind::VariableX),
        "T" => Some(ManaTokenKind::Tap),
        "Q" => Some(ManaTokenKind::Untap),
        "S" => Some(ManaTokenKind::Snow),
        "E" => Some(ManaTokenKind::Energy),
        _ => {
            if let Some((lhs, rhs)) = upper.split_once('/') {
                if lhs == "2" {
                    let color = parse_single_colored_pip(rhs)?;
                    return Some(ManaTokenKind::Twobrid(color));
                }
                if rhs == "P" {
                    let color = parse_single_pip_including_colorless(lhs)?;
                    return Some(ManaTokenKind::Phyrexian(color));
                }
                let first = parse_single_colored_pip(lhs)?;
                let second = parse_single_colored_pip(rhs)?;
                if first == second {
                    return None;
                }
                return Some(ManaTokenKind::Hybrid(first, second));
            }

            if upper.bytes().all(|b| b.is_ascii_digit()) {
                let value: u8 = upper.parse().ok()?;
                if value <= 20 {
                    return Some(ManaTokenKind::Generic(value));
                }
            }
            None
        }
    }
}

fn parse_single_colored_pip(code: &str) -> Option<ManaPipColor> {
    match code {
        "W" => Some(ManaPipColor::White),
        "U" => Some(ManaPipColor::Blue),
        "B" => Some(ManaPipColor::Black),
        "R" => Some(ManaPipColor::Red),
        "G" => Some(ManaPipColor::Green),
        _ => None,
    }
}

fn parse_single_pip_including_colorless(code: &str) -> Option<ManaPipColor> {
    match code {
        "C" => Some(ManaPipColor::Colorless),
        other => parse_single_colored_pip(other),
    }
}

const fn generic_pua_char(n: u8) -> char {
    match n {
        0 => '\u{e605}',
        1 => '\u{e606}',
        2 => '\u{e607}',
        3 => '\u{e608}',
        4 => '\u{e609}',
        5 => '\u{e60a}',
        6 => '\u{e60b}',
        7 => '\u{e60c}',
        8 => '\u{e60d}',
        9 => '\u{e60e}',
        10 => '\u{e60f}',
        11 => '\u{e610}',
        12 => '\u{e611}',
        13 => '\u{e612}',
        14 => '\u{e613}',
        15 => '\u{e614}',
        16 => '\u{e62a}',
        17 => '\u{e62b}',
        18 => '\u{e62c}',
        19 => '\u{e62d}',
        20 => '\u{e62e}',
        _ => PUA_GENERIC_0,
    }
}

const fn hybrid_code_pair(a: ManaPipColor, b: ManaPipColor) -> &'static str {
    match (a, b) {
        (ManaPipColor::White, ManaPipColor::Blue) | (ManaPipColor::Blue, ManaPipColor::White) => {
            "wu"
        }
        (ManaPipColor::White, ManaPipColor::Black) | (ManaPipColor::Black, ManaPipColor::White) => {
            "wb"
        }
        (ManaPipColor::Blue, ManaPipColor::Black) | (ManaPipColor::Black, ManaPipColor::Blue) => {
            "ub"
        }
        (ManaPipColor::Blue, ManaPipColor::Red) | (ManaPipColor::Red, ManaPipColor::Blue) => "ur",
        (ManaPipColor::Black, ManaPipColor::Red) | (ManaPipColor::Red, ManaPipColor::Black) => "br",
        (ManaPipColor::Black, ManaPipColor::Green) | (ManaPipColor::Green, ManaPipColor::Black) => {
            "bg"
        }
        (ManaPipColor::Red, ManaPipColor::Green) | (ManaPipColor::Green, ManaPipColor::Red) => "rg",
        (ManaPipColor::Red, ManaPipColor::White) | (ManaPipColor::White, ManaPipColor::Red) => "rw",
        (ManaPipColor::Green, ManaPipColor::White) | (ManaPipColor::White, ManaPipColor::Green) => {
            "gw"
        }
        (ManaPipColor::Green, ManaPipColor::Blue) | (ManaPipColor::Blue, ManaPipColor::Green) => {
            "gu"
        }
        _ => "wu",
    }
}

fn build_glyph_spec(raw_token: String, kind: ManaTokenKind) -> ManaGlyphSpec {
    match kind {
        ManaTokenKind::Mana(color) => {
            let code = color.code_lower();
            ManaGlyphSpec {
                raw_token,
                kind,
                css_class: format!("ms ms-{code} ms-cost ms-shadow"),
                pua_primary: color.pua_char(),
                pua_secondary: None,
                vector_glyph_id: format!("ef_glyph_mana_{code}"),
                accessible_label: format!("{} mana", color.label()),
            }
        }
        ManaTokenKind::Generic(n) => ManaGlyphSpec {
            raw_token,
            kind,
            css_class: format!("ms ms-{n} ms-cost ms-shadow"),
            pua_primary: generic_pua_char(n),
            pua_secondary: None,
            vector_glyph_id: format!("ef_glyph_generic_{n}"),
            accessible_label: format!("{n} generic mana"),
        },
        ManaTokenKind::VariableX => ManaGlyphSpec {
            raw_token,
            kind,
            css_class: "ms ms-x ms-cost ms-shadow".to_owned(),
            pua_primary: PUA_VARIABLE_X,
            pua_secondary: None,
            vector_glyph_id: "ef_glyph_variable_x".to_owned(),
            accessible_label: "Variable X mana".to_owned(),
        },
        ManaTokenKind::Tap => ManaGlyphSpec {
            raw_token,
            kind,
            css_class: "ms ms-tap ms-cost".to_owned(),
            pua_primary: PUA_TAP,
            pua_secondary: None,
            vector_glyph_id: "ef_glyph_tap".to_owned(),
            accessible_label: "Tap".to_owned(),
        },
        ManaTokenKind::Untap => ManaGlyphSpec {
            raw_token,
            kind,
            css_class: "ms ms-untap ms-cost".to_owned(),
            pua_primary: PUA_UNTAP,
            pua_secondary: None,
            vector_glyph_id: "ef_glyph_untap".to_owned(),
            accessible_label: "Untap".to_owned(),
        },
        ManaTokenKind::Hybrid(a, b) => {
            let pair = hybrid_code_pair(a, b);
            ManaGlyphSpec {
                raw_token,
                kind,
                css_class: format!("ms ms-{pair} ms-cost ms-split ms-shadow"),
                pua_primary: a.pua_char(),
                pua_secondary: Some(b.pua_char()),
                vector_glyph_id: format!("ef_glyph_hybrid_{pair}"),
                accessible_label: format!("{} or {} mana", a.label(), b.label()),
            }
        }
        ManaTokenKind::Twobrid(color) => {
            let code = color.code_lower();
            ManaGlyphSpec {
                raw_token,
                kind,
                css_class: format!("ms ms-2{code} ms-cost ms-split ms-shadow"),
                pua_primary: PUA_GENERIC_2,
                pua_secondary: Some(color.pua_char()),
                vector_glyph_id: format!("ef_glyph_twobrid_2{code}"),
                accessible_label: format!("2 generic or {} mana", color.label()),
            }
        }
        ManaTokenKind::Phyrexian(color) => {
            let code = color.code_lower();
            ManaGlyphSpec {
                raw_token,
                kind,
                css_class: format!("ms ms-{code}p ms-cost ms-shadow"),
                pua_primary: PUA_PHYREXIAN,
                pua_secondary: Some(color.pua_char()),
                vector_glyph_id: format!("ef_glyph_phyrexian_{code}"),
                accessible_label: format!("{} or 2 life (Phyrexian)", color.label()),
            }
        }
        ManaTokenKind::Snow => ManaGlyphSpec {
            raw_token,
            kind,
            css_class: "ms ms-s ms-cost ms-shadow".to_owned(),
            pua_primary: PUA_SNOW,
            pua_secondary: None,
            vector_glyph_id: "ef_glyph_snow".to_owned(),
            accessible_label: "Snow mana".to_owned(),
        },
        ManaTokenKind::Energy => ManaGlyphSpec {
            raw_token,
            kind,
            css_class: "ms ms-e ms-cost".to_owned(),
            pua_primary: PUA_ENERGY,
            pua_secondary: None,
            vector_glyph_id: "ef_glyph_energy".to_owned(),
            accessible_label: "Energy counter".to_owned(),
        },
    }
}

/// Rarity band for a card's set emblem and frame accents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CardRarity {
    /// Common (charcoal emblem).
    #[default]
    Common,
    /// Uncommon (silver emblem).
    Uncommon,
    /// Rare (gold emblem).
    Rare,
    /// Mythic rare (amber-copper emblem).
    Mythic,
    /// Special / promo / bonus sheet.
    Special,
}

/// Intaglio gemstone carving tier shown inside the rarity / holofoil gem badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioGemTier {
    /// Standard uncarved card badge.
    #[default]
    None,
    /// Front-table intaglio signet.
    FrontTable,
    /// Reverse-pavilion character intaglio.
    ReversePavilion,
    /// Convex dome Essex crystal masterwork.
    EssexCrystal,
}

/// Metallic or iridescent foil finish for surface shaders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FoilFinish {
    /// Non-foil matte card stock.
    #[default]
    None,
    /// Traditional rainbow gloss foil.
    TraditionalFoil,
    /// Fine etched metallic foil.
    EtchedFoil,
    /// Reverse halo spectral foil.
    ReverseHalo,
}

/// Title bar metadata at the top of the card frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardTitleBar {
    /// Printed card name.
    pub name: String,
    /// Optional subtitle or alternate alias.
    pub subtitle: Option<String>,
    /// Ordered mana cost glyph strip rendered right-aligned in the title bar.
    pub mana_cost_strip: Vec<ManaGlyphSpec>,
}

/// Art window metadata and focal-point crop controls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtFrameSlot {
    /// Offline asset catalog key (empty when using procedural frame placeholder).
    pub asset_key: String,
    /// Width-to-height aspect ratio in basis points (for example `13750` = `1.375`).
    pub aspect_ratio_bps: u16,
    /// Horizontal focal point in basis points (`0..=10_000`, `5_000` = centered).
    pub focal_x_bps: u16,
    /// Vertical focal point in basis points (`0..=10_000`, `3_800` = upper third).
    pub focal_y_bps: u16,
    /// Artist credit line shown in the lower frame border.
    pub artist_credit: String,
}

impl Default for ArtFrameSlot {
    fn default() -> Self {
        Self {
            asset_key: String::new(),
            aspect_ratio_bps: 13_750,
            focal_x_bps: 5_000,
            focal_y_bps: 3_800,
            artist_credit: "Clean-Room Studio".to_owned(),
        }
    }
}

/// Type line specification separating supertypes, core types, and subtypes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeBarSpec {
    /// Supertypes such as `Legendary`, `Basic`, or `Snow`.
    pub supertypes: Vec<String>,
    /// Core card types such as `Creature`, `Artifact`, or `Instant`.
    pub card_types: Vec<String>,
    /// Subtypes such as `Human`, `Wizard`, or `Equipment`.
    pub subtypes: Vec<String>,
    /// Optional color indicator pips shown on typelines for zero-cost cards.
    pub color_indicator: Vec<ManaPipColor>,
    /// Pre-formatted ASCII type line (using `" - "` separator).
    pub formatted_line: String,
}

impl TypeBarSpec {
    /// Constructs a [`TypeBarSpec`] and computes its canonical ASCII `formatted_line`.
    #[must_use]
    pub fn from_parts(
        supertypes: Vec<String>,
        card_types: Vec<String>,
        subtypes: Vec<String>,
        color_indicator: Vec<ManaPipColor>,
    ) -> Self {
        let mut left_parts = Vec::with_capacity(supertypes.len() + card_types.len());
        left_parts.extend(supertypes.iter().map(String::as_str));
        left_parts.extend(card_types.iter().map(String::as_str));
        let left = left_parts.join(" ");
        let formatted_line = if subtypes.is_empty() {
            left
        } else {
            format!("{left} - {}", subtypes.join(" "))
        };
        Self {
            supertypes,
            card_types,
            subtypes,
            color_indicator,
            formatted_line,
        }
    }
}

/// Rarity emblem and optional intaglio gem bonus badge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RarityBadgeSpec {
    /// Standard rarity band.
    pub rarity: CardRarity,
    /// Short set code (for example `"EFX"`).
    pub set_code: String,
    /// Collector number string (for example `"001"`).
    pub collector_number: String,
    /// Intaglio carving tier displayed in the holofoil gem stamp.
    pub intaglio_tier: IntaglioGemTier,
    /// Optional concise summary of any active intaglio gem bonus.
    pub intaglio_bonus_summary: Option<String>,
}

/// Flavor text divider beneath oracle rules text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlavorDividerSpec {
    /// Flavor text string (pure ASCII recommended).
    pub text: String,
    /// Whether to draw the thin horizontal separator line above flavor text.
    pub show_rule: bool,
}

/// Lower-right stat badge for creatures, planeswalkers, or battles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatBoxSpec {
    /// Creature power and toughness badge (`P/T`).
    PowerToughness {
        /// Printed or effective power.
        power: i32,
        /// Printed or effective toughness.
        toughness: i32,
    },
    /// Planeswalker starting or current loyalty badge.
    Loyalty {
        /// Loyalty counter value.
        value: i32,
    },
    /// Battle defense counter badge.
    Defense {
        /// Defense counter value.
        value: i32,
    },
}

/// Shader and visual surface flags consumed by desktop GPU and browser renderers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CardSurfaceFlags {
    /// Foil finish shader mode.
    pub foil_finish: FoilFinish,
    /// Surface wetness intensity in basis points (`0` = dry, `10_000` = drenched).
    pub wetness_bps: u16,
    /// Whether animated rain droplets overlay the card face.
    pub rain_droplets: bool,
    /// Whether the showcase border treatment is active.
    pub showcase_border: bool,
    /// Whether the card should be oriented sideways as tapped.
    pub tapped: bool,
}

/// Tuning parameters for the deterministic oracle text-fit solver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleTextBoxParams {
    /// Inner box width in logical pixels.
    pub box_width_px: u32,
    /// Inner box height in logical pixels.
    pub box_height_px: u32,
    /// Preferred maximum font size in logical pixels.
    pub base_font_px: u32,
    /// Minimum readable font size in logical pixels before truncation kicks in.
    pub min_font_px: u32,
    /// Line height multiplier in basis points (`12_500` = `1.25x`).
    pub line_height_bps: u32,
    /// Average character glyph width ratio in basis points (`5_600` = `0.56x` font size).
    pub char_advance_bps: u32,
    /// Inline symbol glyph advance ratio in basis points (`10_500` = `1.05x` font size).
    pub symbol_advance_bps: u32,
    /// Vertical gap added between explicit newline paragraphs in logical pixels.
    pub paragraph_gap_px: u32,
}

impl Default for OracleTextBoxParams {
    fn default() -> Self {
        Self {
            box_width_px: 212,
            box_height_px: 96,
            base_font_px: 12,
            min_font_px: 6,
            line_height_bps: 12_500,
            char_advance_bps: 5_600,
            symbol_advance_bps: 10_500,
            paragraph_gap_px: 3,
        }
    }
}

/// Result produced by [`fit_oracle_text`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleTextFit {
    /// Chosen font size in logical pixels (`min_font_px..=base_font_px`).
    pub font_size_px: u32,
    /// Ratio of `font_size_px` to `base_font_px` in basis points (`0..=10_000`).
    pub font_scale_bps: u16,
    /// Line height in logical pixels for the chosen font size.
    pub line_height_px: u32,
    /// Deterministically wrapped lines guaranteed to fit vertically inside `box_height_px`.
    pub wrapped_lines: Vec<String>,
    /// Exact vertical height occupied by `wrapped_lines`, guaranteed `<= box_height_px`.
    pub total_height_px: u32,
    /// `true` if even at `min_font_px` some lines had to be truncated to prevent overflow.
    pub overflows: bool,
    /// Number of trailing lines dropped when `overflows` is `true`.
    pub truncated_lines: usize,
    /// Number of font-size steps evaluated by the solver.
    pub used_steps: usize,
}

impl OracleTextFit {
    /// Convenience conversion of `font_scale_bps` to `f32` (`0.0..=1.0`).
    #[must_use]
    pub fn font_scale_f32(&self) -> f32 {
        f32::from(self.font_scale_bps) / (BPS_SCALE as f32)
    }
}

/// Clamps total vertical text-box height to `box_height_px` without integer overflow.
///
/// Returns `(clamped_height_px, overflowed)`.
#[must_use]
pub const fn compute_layout_height_clamped(
    box_height_px: u32,
    line_count: u32,
    line_height_px: u32,
    paragraph_gaps: u32,
    paragraph_gap_px: u32,
) -> (u32, bool) {
    let lines_h = line_count.saturating_mul(line_height_px);
    let gaps_h = paragraph_gaps.saturating_mul(paragraph_gap_px);
    let raw_total = lines_h.saturating_add(gaps_h);
    if raw_total > box_height_px {
        (box_height_px, true)
    } else {
        (raw_total, false)
    }
}

/// Wrapped oracle text box specification combining tokenized text and solved layout fit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleTextBoxSpec {
    /// Original raw oracle text.
    pub raw_text: String,
    /// Rich inline tokens (plain text runs and resolved mana/action glyphs).
    pub tokens: Vec<InlineTextToken>,
    /// Layout parameters used to fit the text.
    pub params: OracleTextBoxParams,
    /// Solved deterministic line wrapping and font scaling.
    pub fit: OracleTextFit,
}

const MAX_ORACLE_FONT_PX: u32 = 1_024;

/// Solves deterministic font scaling and line wrapping so oracle text never overflows its box.
#[must_use]
pub fn fit_oracle_text(tokens: &[InlineTextToken], params: OracleTextBoxParams) -> OracleTextFit {
    let base_font = params.base_font_px.clamp(1, MAX_ORACLE_FONT_PX);
    let min_font = params.min_font_px.clamp(1, base_font);
    let box_width = params.box_width_px.max(1);
    let box_height = params.box_height_px;

    let mut chosen_font;
    let mut chosen_line_height;
    let mut chosen_lines;
    let mut chosen_gaps;
    let mut chosen_overflow;
    let mut used_steps = 0usize;

    let mut font = base_font;
    loop {
        used_steps += 1;
        let line_height = line_height_for_font(font, params.line_height_bps);
        let char_adv = advance_for_font(font, params.char_advance_bps);
        let sym_adv = advance_for_font(font, params.symbol_advance_bps);
        let (lines, gaps) = wrap_tokens(tokens, box_width, char_adv, sym_adv);
        let line_count = u32::try_from(lines.len()).unwrap_or(u32::MAX);
        let (_, overflowed) = compute_layout_height_clamped(
            box_height,
            line_count,
            line_height,
            gaps,
            params.paragraph_gap_px,
        );

        chosen_font = font;
        chosen_line_height = line_height;
        chosen_lines = lines;
        chosen_gaps = gaps;
        chosen_overflow = overflowed;

        if !overflowed || font == min_font {
            break;
        }
        font = font.saturating_sub(1).max(min_font);
    }

    let mut truncated_lines = 0usize;
    if chosen_overflow {
        let kept = max_fitting_line_count(&chosen_lines, chosen_line_height, box_height);
        if kept < chosen_lines.len() {
            truncated_lines = chosen_lines.len() - kept;
            chosen_lines.truncate(kept);
            if let Some(last) = chosen_lines.last_mut()
                && !last.ends_with("...")
            {
                if last.len() > 3 {
                    let mut keep = last.len() - 3;
                    while keep > 0 && !last.is_char_boundary(keep) {
                        keep -= 1;
                    }
                    last.truncate(keep);
                    let trimmed = last.trim_end().to_owned();
                    *last = format!("{trimmed}...");
                } else {
                    *last = "...".to_owned();
                }
            }
        }
    }

    let kept_count = u32::try_from(chosen_lines.len()).unwrap_or(u32::MAX);
    let capped_gaps = if chosen_overflow {
        0
    } else {
        chosen_gaps.min(kept_count.saturating_sub(1))
    };
    let (total_height_px, _) = compute_layout_height_clamped(
        box_height,
        kept_count,
        chosen_line_height,
        capped_gaps,
        params.paragraph_gap_px,
    );

    let scale_num = chosen_font.saturating_mul(BPS_SCALE);
    let font_scale_bps = u16::try_from((scale_num / base_font).min(BPS_SCALE)).unwrap_or(10_000);

    OracleTextFit {
        font_size_px: chosen_font,
        font_scale_bps,
        line_height_px: chosen_line_height,
        wrapped_lines: chosen_lines,
        total_height_px,
        overflows: chosen_overflow,
        truncated_lines,
        used_steps,
    }
}

fn line_height_for_font(font_px: u32, line_height_bps: u32) -> u32 {
    let scaled = font_px.saturating_mul(line_height_bps.max(10_000));
    scaled.div_ceil(BPS_SCALE).max(1)
}

fn advance_for_font(font_px: u32, advance_bps: u32) -> u32 {
    let scaled = font_px.saturating_mul(advance_bps.max(1_000));
    scaled.div_ceil(BPS_SCALE).max(1)
}

fn max_fitting_line_count(lines: &[String], line_height_px: u32, box_height_px: u32) -> usize {
    if line_height_px == 0 || box_height_px == 0 {
        return 0;
    }
    let fit = usize::try_from(box_height_px / line_height_px).unwrap_or(lines.len());
    fit.min(lines.len())
}

#[derive(Clone)]
struct WrapAtom {
    text: String,
    width_px: u32,
    is_newline: bool,
    is_space: bool,
}

fn build_wrap_atoms(tokens: &[InlineTextToken], char_adv: u32, sym_adv: u32) -> Vec<WrapAtom> {
    let mut atoms = Vec::new();
    for token in tokens {
        match token {
            InlineTextToken::Symbol(glyph) => {
                atoms.push(WrapAtom {
                    text: glyph.raw_token.clone(),
                    width_px: sym_adv,
                    is_newline: false,
                    is_space: false,
                });
            }
            InlineTextToken::Text(text) => {
                let mut current = String::new();
                for ch in text.chars() {
                    if ch == '\n' {
                        if !current.is_empty() {
                            let w = u32::try_from(current.chars().count())
                                .unwrap_or(u32::MAX)
                                .saturating_mul(char_adv);
                            atoms.push(WrapAtom {
                                text: core::mem::take(&mut current),
                                width_px: w,
                                is_newline: false,
                                is_space: false,
                            });
                        }
                        atoms.push(WrapAtom {
                            text: String::new(),
                            width_px: 0,
                            is_newline: true,
                            is_space: false,
                        });
                    } else if ch.is_ascii_whitespace() {
                        if !current.is_empty() {
                            let w = u32::try_from(current.chars().count())
                                .unwrap_or(u32::MAX)
                                .saturating_mul(char_adv);
                            atoms.push(WrapAtom {
                                text: core::mem::take(&mut current),
                                width_px: w,
                                is_newline: false,
                                is_space: false,
                            });
                        }
                        atoms.push(WrapAtom {
                            text: " ".to_owned(),
                            width_px: char_adv,
                            is_newline: false,
                            is_space: true,
                        });
                    } else {
                        current.push(ch);
                    }
                }
                if !current.is_empty() {
                    let w = u32::try_from(current.chars().count())
                        .unwrap_or(u32::MAX)
                        .saturating_mul(char_adv);
                    atoms.push(WrapAtom {
                        text: current,
                        width_px: w,
                        is_newline: false,
                        is_space: false,
                    });
                }
            }
        }
    }
    atoms
}

fn wrap_tokens(
    tokens: &[InlineTextToken],
    box_width: u32,
    char_adv: u32,
    sym_adv: u32,
) -> (Vec<String>, u32) {
    let atoms = build_wrap_atoms(tokens, char_adv, sym_adv);
    if atoms.is_empty() {
        return (Vec::new(), 0);
    }

    let mut lines = Vec::new();
    let mut current_line = String::new();
    let mut current_width = 0u32;
    let mut pending_space = false;
    let mut paragraph_gaps = 0u32;

    for atom in atoms {
        if atom.is_newline {
            lines.push(core::mem::take(&mut current_line));
            current_width = 0;
            pending_space = false;
            paragraph_gaps = paragraph_gaps.saturating_add(1);
            continue;
        }
        if atom.is_space {
            if !current_line.is_empty() {
                pending_space = true;
            }
            continue;
        }

        let space_w = if pending_space { char_adv } else { 0 };
        if !current_line.is_empty()
            && current_width
                .saturating_add(space_w)
                .saturating_add(atom.width_px)
                > box_width
        {
            lines.push(core::mem::take(&mut current_line));
            current_width = 0;
            pending_space = false;
        }

        if pending_space && !current_line.is_empty() {
            current_line.push(' ');
            current_width = current_width.saturating_add(char_adv);
        }
        pending_space = false;

        // Hard-break a single word wider than box_width so horizontal bounds stay respected.
        if atom.width_px > box_width && current_line.is_empty() {
            let max_chars = usize::try_from((box_width / char_adv).max(1)).unwrap_or(1);
            let chars: Vec<char> = atom.text.chars().collect();
            let mut offset = 0usize;
            while offset < chars.len() {
                let end = (offset + max_chars).min(chars.len());
                let slice: String = chars[offset..end].iter().collect();
                let slice_w = u32::try_from(end - offset)
                    .unwrap_or(u32::MAX)
                    .saturating_mul(char_adv);
                if end < chars.len() {
                    lines.push(slice);
                } else {
                    current_line = slice;
                    current_width = slice_w;
                }
                offset = end;
            }
        } else {
            current_line.push_str(&atom.text);
            current_width = current_width.saturating_add(atom.width_px);
        }
    }

    if !current_line.is_empty() {
        lines.push(current_line);
    }

    let capped_gaps = paragraph_gaps.min(u32::try_from(lines.len().saturating_sub(1)).unwrap_or(0));
    (lines, capped_gaps)
}

/// Complete set of keywords and core mechanics supported by the recursive explainer stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicKind {
    /// Flying (CR 702.9).
    Flying,
    /// Trample (CR 702.19).
    Trample,
    /// Deathtouch (CR 702.2).
    Deathtouch,
    /// Lifelink (CR 702.15).
    Lifelink,
    /// Hexproof (CR 702.11).
    Hexproof,
    /// Ward (CR 702.21).
    Ward,
    /// Vigilance (CR 702.20).
    Vigilance,
    /// Haste (CR 702.10).
    Haste,
    /// First Strike (CR 702.7).
    FirstStrike,
    /// Double Strike (CR 702.4).
    DoubleStrike,
    /// Menace (CR 702.111).
    Menace,
    /// Reach (CR 702.17).
    Reach,
    /// Flash (CR 702.8).
    Flash,
    /// Indestructible (CR 702.12).
    Indestructible,
    /// Goad (CR 701.38).
    Goad,
    /// Monarch (CR 724).
    Monarch,
    /// Initiative (CR 725).
    Initiative,
    /// Commander Tax (CR 903.8).
    CommanderTax,
    /// Partner (CR 702.124).
    Partner,
    /// Intaglio Gem Bonus (House Rule EF-LAP-01).
    IntaglioGemBonus,
    /// Ante (CR 407).
    Ante,
    /// Replacement Effect (CR 614).
    ReplacementEffect,
}

/// Ordered slice of all 22 supported [`MechanicKind`] variants.
pub const ALL_MECHANICS: [MechanicKind; 22] = [
    MechanicKind::Flying,
    MechanicKind::Trample,
    MechanicKind::Deathtouch,
    MechanicKind::Lifelink,
    MechanicKind::Hexproof,
    MechanicKind::Ward,
    MechanicKind::Vigilance,
    MechanicKind::Haste,
    MechanicKind::FirstStrike,
    MechanicKind::DoubleStrike,
    MechanicKind::Menace,
    MechanicKind::Reach,
    MechanicKind::Flash,
    MechanicKind::Indestructible,
    MechanicKind::Goad,
    MechanicKind::Monarch,
    MechanicKind::Initiative,
    MechanicKind::CommanderTax,
    MechanicKind::Partner,
    MechanicKind::IntaglioGemBonus,
    MechanicKind::Ante,
    MechanicKind::ReplacementEffect,
];

impl MechanicKind {
    /// Converts a rules-layer [`KeywordAbility`] when a matching mechanic exists.
    #[must_use]
    pub const fn from_keyword_ability(keyword: KeywordAbility) -> Option<Self> {
        match keyword {
            KeywordAbility::Flying => Some(Self::Flying),
            KeywordAbility::Reach => Some(Self::Reach),
            KeywordAbility::FirstStrike => Some(Self::FirstStrike),
            KeywordAbility::Trample => Some(Self::Trample),
            KeywordAbility::Deathtouch => Some(Self::Deathtouch),
            KeywordAbility::Lifelink => Some(Self::Lifelink),
            KeywordAbility::Vigilance => Some(Self::Vigilance),
            KeywordAbility::Haste => Some(Self::Haste),
            KeywordAbility::Menace => Some(Self::Menace),
            KeywordAbility::Defender => None,
        }
    }

    /// Total mapping from `u8` to a [`MechanicKind`] (used by tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        let idx = (value as usize) % ALL_MECHANICS.len();
        ALL_MECHANICS[idx]
    }

    /// Display title for this mechanic's reminder card.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Flying => "Flying",
            Self::Trample => "Trample",
            Self::Deathtouch => "Deathtouch",
            Self::Lifelink => "Lifelink",
            Self::Hexproof => "Hexproof",
            Self::Ward => "Ward",
            Self::Vigilance => "Vigilance",
            Self::Haste => "Haste",
            Self::FirstStrike => "First Strike",
            Self::DoubleStrike => "Double Strike",
            Self::Menace => "Menace",
            Self::Reach => "Reach",
            Self::Flash => "Flash",
            Self::Indestructible => "Indestructible",
            Self::Goad => "Goad",
            Self::Monarch => "Monarch",
            Self::Initiative => "Initiative",
            Self::CommanderTax => "Commander Tax",
            Self::Partner => "Partner",
            Self::IntaglioGemBonus => "Intaglio Gem Bonus",
            Self::Ante => "Ante",
            Self::ReplacementEffect => "Replacement Effect",
        }
    }

    /// Plain-English concise reminder explanation.
    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::Flying => "Can only be blocked by creatures with flying or reach.",
            Self::Trample => {
                "Excess combat damage beyond lethal to blockers carries over to the defending player or planeswalker."
            }
            Self::Deathtouch => {
                "Any nonzero amount of damage this source deals to a creature is lethal."
            }
            Self::Lifelink => {
                "Damage dealt by this source also causes its controller to gain that much life."
            }
            Self::Hexproof => "Cannot be the target of spells or abilities your opponents control.",
            Self::Ward => {
                "Whenever this permanent becomes the target of an opponent's spell or ability, counter it unless that player pays the ward cost."
            }
            Self::Vigilance => "Attacking does not cause this creature to tap.",
            Self::Haste => {
                "Can attack and activate tap abilities the turn it enters under your control."
            }
            Self::FirstStrike => {
                "Deals combat damage in the first-strike sub-step before creatures without first strike."
            }
            Self::DoubleStrike => {
                "Deals combat damage in both the first-strike sub-step and the regular combat damage sub-step."
            }
            Self::Menace => "Cannot be blocked except by two or more creatures.",
            Self::Reach => "Can block creatures with flying.",
            Self::Flash => "You may cast this spell any time you could cast an instant.",
            Self::Indestructible => {
                "Damage and effects that say destroy do not destroy this permanent. Zero toughness or sacrifice still removes it."
            }
            Self::Goad => {
                "A goaded creature must attack each combat if able and must attack a player other than you if able."
            }
            Self::Monarch => {
                "The monarch draws a card at the start of their end step. Dealing combat damage to the monarch steals the crown."
            }
            Self::Initiative => {
                "Ventures into the undercity when gained and during your upkeep. Combat damage to the holder steals the initiative."
            }
            Self::CommanderTax => {
                "Costs an extra {2} generic mana for each previous time you cast that commander from the command zone."
            }
            Self::Partner => {
                "You may have two commanders if both have Partner. Each tracks its own commander tax and 21-point damage limit."
            }
            Self::IntaglioGemBonus => {
                "Carved gemstone badge grants its lapidary tabletop bonus (Front Table, Reverse Pavilion, or Essex Crystal tier) when active."
            }
            Self::Ante => {
                "Opt-in wager zone requiring mutual consent before the match. Cards wagered are governed by explicit table policy."
            }
            Self::ReplacementEffect => {
                "Modifies an event as it happens (often written with 'instead') without using the stack. Each applies at most once per event."
            }
        }
    }

    /// Comprehensive Rules section reference (or house-rule tag for lapidary gems).
    #[must_use]
    pub const fn cr_ref(self) -> &'static str {
        match self {
            Self::Flying => "CR 702.9",
            Self::Trample => "CR 702.19",
            Self::Deathtouch => "CR 702.2",
            Self::Lifelink => "CR 702.15",
            Self::Hexproof => "CR 702.11",
            Self::Ward => "CR 702.21",
            Self::Vigilance => "CR 702.20",
            Self::Haste => "CR 702.10",
            Self::FirstStrike => "CR 702.7",
            Self::DoubleStrike => "CR 702.4",
            Self::Menace => "CR 702.111",
            Self::Reach => "CR 702.17",
            Self::Flash => "CR 702.8",
            Self::Indestructible => "CR 702.12",
            Self::Goad => "CR 701.38",
            Self::Monarch => "CR 724",
            Self::Initiative => "CR 725",
            Self::CommanderTax => "CR 903.8",
            Self::Partner => "CR 702.124",
            Self::IntaglioGemBonus => "House Rule EF-LAP-01",
            Self::Ante => "CR 407",
            Self::ReplacementEffect => "CR 614",
        }
    }

    /// Nested mechanics referenced recursively when explaining this mechanic.
    ///
    /// Cycles (for example `Flying` <-> `Reach`) are intentionally safe because
    /// [`build_explainer_stack_bounded`] enforces both a visited set and hard depth/count caps.
    #[must_use]
    pub const fn nested_refs(self) -> &'static [Self] {
        match self {
            Self::DoubleStrike => &[Self::FirstStrike],
            Self::Flying => &[Self::Reach],
            Self::Reach => &[Self::Flying],
            Self::Trample => &[Self::Deathtouch],
            Self::Ward => &[Self::Hexproof],
            Self::Initiative => &[Self::Monarch],
            Self::Partner => &[Self::CommanderTax],
            Self::Ante => &[Self::ReplacementEffect],
            Self::IntaglioGemBonus => &[Self::Ante],
            _ => &[],
        }
    }
}

/// One reminder card inside the bounded nested mechanics explainer stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MechanicExplainerCard {
    /// Mechanic explained by this card.
    pub mechanic: MechanicKind,
    /// Short display heading.
    pub title: String,
    /// Plain-English concise explanation.
    pub summary: String,
    /// Comprehensive Rules section reference (or house-rule tag).
    pub cr_ref: String,
    /// Nesting depth (`0` = directly present on card, `1` = child ref, `2` = grandchild ref).
    pub depth: u8,
    /// Parent mechanic that pulled this nested card into the stack, if `depth > 0`.
    pub parent: Option<MechanicKind>,
}

/// Extracts all recognized mechanics from explicit mechanic tags, rule keywords, and oracle text.
#[must_use]
pub fn extract_mechanics_from_text(
    explicit_mechanics: &[MechanicKind],
    rule_keywords: &[KeywordAbility],
    oracle_text: &str,
    type_line: &str,
) -> Vec<MechanicKind> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();

    let mut push_unique = |m: MechanicKind| {
        if seen.insert(m) {
            found.push(m);
        }
    };

    for &m in explicit_mechanics {
        push_unique(m);
    }
    for &kw in rule_keywords {
        if let Some(m) = MechanicKind::from_keyword_ability(kw) {
            push_unique(m);
        }
    }

    let combined = format!("{type_line}\n{oracle_text}").to_ascii_lowercase();
    for mechanic in ALL_MECHANICS {
        if matches_mechanic_text(&combined, mechanic) {
            push_unique(mechanic);
        }
    }

    found
}

fn matches_mechanic_text(lower_text: &str, mechanic: MechanicKind) -> bool {
    match mechanic {
        MechanicKind::Flying => contains_phrase(lower_text, "flying"),
        MechanicKind::Trample => contains_phrase(lower_text, "trample"),
        MechanicKind::Deathtouch => contains_phrase(lower_text, "deathtouch"),
        MechanicKind::Lifelink => contains_phrase(lower_text, "lifelink"),
        MechanicKind::Hexproof => contains_phrase(lower_text, "hexproof"),
        MechanicKind::Ward => contains_phrase(lower_text, "ward"),
        MechanicKind::Vigilance => contains_phrase(lower_text, "vigilance"),
        MechanicKind::Haste => contains_phrase(lower_text, "haste"),
        MechanicKind::FirstStrike => contains_phrase(lower_text, "first strike"),
        MechanicKind::DoubleStrike => contains_phrase(lower_text, "double strike"),
        MechanicKind::Menace => contains_phrase(lower_text, "menace"),
        MechanicKind::Reach => contains_phrase(lower_text, "reach"),
        MechanicKind::Flash => contains_phrase(lower_text, "flash"),
        MechanicKind::Indestructible => contains_phrase(lower_text, "indestructible"),
        MechanicKind::Goad => {
            contains_phrase(lower_text, "goad") || contains_phrase(lower_text, "goaded")
        }
        MechanicKind::Monarch => contains_phrase(lower_text, "monarch"),
        MechanicKind::Initiative => contains_phrase(lower_text, "initiative"),
        MechanicKind::CommanderTax => contains_phrase(lower_text, "commander tax"),
        MechanicKind::Partner => contains_phrase(lower_text, "partner"),
        MechanicKind::IntaglioGemBonus => {
            contains_phrase(lower_text, "intaglio") || contains_phrase(lower_text, "essex crystal")
        }
        MechanicKind::Ante => contains_phrase(lower_text, "ante"),
        MechanicKind::ReplacementEffect => {
            contains_phrase(lower_text, "replacement effect")
                || contains_phrase(lower_text, "instead")
        }
    }
}

fn contains_phrase(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return false;
    }

    let limit = h.len() - n.len();
    let mut start = 0usize;
    while start <= limit {
        if &h[start..(start + n.len())] == n {
            let left_ok = start == 0 || !is_word_byte(h[start - 1]);
            let right_idx = start + n.len();
            let right_ok = right_idx == h.len() || !is_word_byte(h[right_idx]);
            if left_ok && right_ok {
                return true;
            }
        }
        start += 1;
    }
    false
}

const fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Builds a bounded, duplicate-free, depth-ordered recursive explainer stack using default limits.
#[must_use]
pub fn build_explainer_stack(roots: &[MechanicKind]) -> Vec<MechanicExplainerCard> {
    build_explainer_stack_bounded(roots, MAX_EXPLAINER_DEPTH, MAX_EXPLAINER_CARDS)
}

/// Builds a bounded, duplicate-free, depth-ordered recursive explainer stack using iterative BFS.
///
/// Guarantees:
/// - Total returned cards `<= max_cards`.
/// - Every returned card has `depth < max_depth` (empty when `max_depth == 0` or `max_cards == 0`).
/// - No duplicate [`MechanicKind`] entries even when reference edges form cycles.
#[must_use]
pub fn build_explainer_stack_bounded(
    roots: &[MechanicKind],
    max_depth: u8,
    max_cards: usize,
) -> Vec<MechanicExplainerCard> {
    if max_depth == 0 || max_cards == 0 || roots.is_empty() {
        return Vec::new();
    }

    let mut stack = Vec::new();
    let mut visited = BTreeSet::new();
    let mut queue = Vec::new();

    for &root in roots {
        if visited.insert(root) {
            queue.push((root, 0u8, None));
        }
    }

    let mut head = 0usize;
    while head < queue.len() && stack.len() < max_cards {
        let (mechanic, depth, parent) = queue[head];
        head += 1;

        if depth >= max_depth {
            continue;
        }

        stack.push(MechanicExplainerCard {
            mechanic,
            title: mechanic.display_name().to_owned(),
            summary: mechanic.explanation().to_owned(),
            cr_ref: mechanic.cr_ref().to_owned(),
            depth,
            parent,
        });

        let next_depth = depth.saturating_add(1);
        if next_depth < max_depth {
            for &child in mechanic.nested_refs() {
                if visited.insert(child) {
                    queue.push((child, next_depth, Some(mechanic)));
                }
            }
        }
    }

    stack
}

/// Outer logical frame bounding box for a reusable card render spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFrameBounds {
    /// Total card width in logical pixels.
    pub width_px: u32,
    /// Total card height in logical pixels.
    pub height_px: u32,
    /// Title bar height in logical pixels.
    pub title_bar_height_px: u32,
    /// Art frame height in logical pixels.
    pub art_frame_height_px: u32,
    /// Type bar height in logical pixels.
    pub type_bar_height_px: u32,
    /// Oracle text box height in logical pixels.
    pub oracle_box_height_px: u32,
    /// Bottom border / stat-box band height in logical pixels.
    pub footer_height_px: u32,
}

impl Default for CardFrameBounds {
    fn default() -> Self {
        Self {
            width_px: CARD_LOGICAL_WIDTH_PX,
            height_px: CARD_LOGICAL_HEIGHT_PX,
            title_bar_height_px: 28,
            art_frame_height_px: 152,
            type_bar_height_px: 24,
            oracle_box_height_px: 112,
            footer_height_px: 36,
        }
    }
}

/// Input payload consumed by [`build_card_render_spec`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardAnatomyInput {
    /// Card display name.
    pub name: String,
    /// Optional subtitle or alias.
    pub subtitle: Option<String>,
    /// Mana cost string (for example `"{2}{W}{U}"`).
    pub mana_cost_text: String,
    /// Art window configuration and offline asset key.
    pub art_slot: ArtFrameSlot,
    /// Supertypes (`Legendary`, `Basic`, etc.).
    pub supertypes: Vec<String>,
    /// Core card types (`Creature`, `Artifact`, etc.).
    pub card_types: Vec<String>,
    /// Subtypes (`Wizard`, `Equipment`, etc.).
    pub subtypes: Vec<String>,
    /// Optional color indicator pips.
    pub color_indicator: Vec<ManaPipColor>,
    /// Rarity band and collector badge info.
    pub rarity_badge: RarityBadgeSpec,
    /// Raw oracle rules text (may include `{W}`, `{T}`, etc. and `\n` breaks).
    pub oracle_text: String,
    /// Optional flavor text displayed below a divider rule.
    pub flavor_text: Option<String>,
    /// Optional P/T, loyalty, or defense stat box.
    pub stat_box: Option<StatBoxSpec>,
    /// Foil, wetness, rain, showcase, and tap flags.
    pub surface_flags: CardSurfaceFlags,
    /// Explicit mechanics guaranteed to appear in the explainer stack.
    pub explicit_mechanics: Vec<MechanicKind>,
    /// Active engine keyword abilities.
    pub rule_keywords: Vec<KeywordAbility>,
    /// Optional custom oracle box layout params.
    pub oracle_params: OracleTextBoxParams,
}

impl Default for CardAnatomyInput {
    fn default() -> Self {
        Self {
            name: String::new(),
            subtitle: None,
            mana_cost_text: String::new(),
            art_slot: ArtFrameSlot::default(),
            supertypes: Vec::new(),
            card_types: Vec::new(),
            subtypes: Vec::new(),
            color_indicator: Vec::new(),
            rarity_badge: RarityBadgeSpec {
                rarity: CardRarity::Common,
                set_code: "EFX".to_owned(),
                collector_number: "001".to_owned(),
                intaglio_tier: IntaglioGemTier::None,
                intaglio_bonus_summary: None,
            },
            oracle_text: String::new(),
            flavor_text: None,
            stat_box: None,
            surface_flags: CardSurfaceFlags::default(),
            explicit_mechanics: Vec::new(),
            rule_keywords: Vec::new(),
            oracle_params: OracleTextBoxParams::default(),
        }
    }
}

/// Complete reusable headless card render specification consumed by desktop Bevy and browser WASM shells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardRenderSpec {
    /// Frame dimensions in deterministic logical pixels.
    pub frame_bounds: CardFrameBounds,
    /// Title bar containing name, optional subtitle, and mana cost strip.
    pub title_bar: CardTitleBar,
    /// Art window slot with offline asset key and focal crop.
    pub art_slot: ArtFrameSlot,
    /// Formatted type/subtype bar with optional color indicator.
    pub type_bar: TypeBarSpec,
    /// Rarity emblem and intaglio gemstone badge.
    pub rarity_badge: RarityBadgeSpec,
    /// Tokenized and dynamically fitted oracle text box.
    pub oracle_box: OracleTextBoxSpec,
    /// Optional flavor text divider beneath the oracle box.
    pub flavor_divider: Option<FlavorDividerSpec>,
    /// Optional P/T, loyalty, or defense badge.
    pub stat_box: Option<StatBoxSpec>,
    /// Foil/wetness/rain shader flags.
    pub surface_flags: CardSurfaceFlags,
    /// Bounded recursive mechanics explainer stack.
    pub explainer_stack: Vec<MechanicExplainerCard>,
}

/// Builds a complete [`CardRenderSpec`] from [`CardAnatomyInput`].
#[must_use]
pub fn build_card_render_spec(input: &CardAnatomyInput) -> CardRenderSpec {
    let mana_cost_strip = tokenize_mana_cost(&input.mana_cost_text);
    let type_bar = TypeBarSpec::from_parts(
        input.supertypes.clone(),
        input.card_types.clone(),
        input.subtypes.clone(),
        input.color_indicator.clone(),
    );

    let oracle_tokens = tokenize_inline_text(&input.oracle_text);
    let oracle_fit = fit_oracle_text(&oracle_tokens, input.oracle_params);
    let oracle_box = OracleTextBoxSpec {
        raw_text: input.oracle_text.clone(),
        tokens: oracle_tokens,
        params: input.oracle_params,
        fit: oracle_fit,
    };

    let flavor_divider = input
        .flavor_text
        .as_ref()
        .filter(|text| !text.trim().is_empty())
        .map(|text| FlavorDividerSpec {
            text: text.clone(),
            show_rule: true,
        });

    let mut explicit = input.explicit_mechanics.clone();
    if input.rarity_badge.intaglio_tier != IntaglioGemTier::None
        && !explicit.contains(&MechanicKind::IntaglioGemBonus)
    {
        explicit.push(MechanicKind::IntaglioGemBonus);
    }

    let extracted = extract_mechanics_from_text(
        &explicit,
        &input.rule_keywords,
        &input.oracle_text,
        &type_bar.formatted_line,
    );
    let explainer_stack = build_explainer_stack(&extracted);

    CardRenderSpec {
        frame_bounds: CardFrameBounds::default(),
        title_bar: CardTitleBar {
            name: input.name.clone(),
            subtitle: input.subtitle.clone(),
            mana_cost_strip,
        },
        art_slot: input.art_slot.clone(),
        type_bar,
        rarity_badge: input.rarity_badge.clone(),
        oracle_box,
        flavor_divider,
        stat_box: input.stat_box.clone(),
        surface_flags: input.surface_flags,
        explainer_stack,
    }
}

/// Convenience builder converting a minimal [`ef_mtg_rules::CardDef`] into a [`CardRenderSpec`].
#[must_use]
pub fn card_render_spec_from_def(
    def: &CardDef,
    mana_cost_text: &str,
    oracle_text: &str,
    rarity: CardRarity,
) -> CardRenderSpec {
    let mut supertypes = Vec::new();
    if def.is_legendary {
        supertypes.push("Legendary".to_owned());
    }
    if def.is_basic_land {
        supertypes.push("Basic".to_owned());
    }

    let card_types = if def.is_basic_land {
        vec!["Land".to_owned()]
    } else if def.power_toughness.is_some() {
        vec!["Creature".to_owned()]
    } else {
        vec!["Permanent".to_owned()]
    };

    let stat_box = def
        .power_toughness
        .map(|(power, toughness)| StatBoxSpec::PowerToughness { power, toughness });

    let mut explicit_mechanics = Vec::new();
    if def.can_be_commander
        && matches!(
            def.commander_legality,
            ef_mtg_rules::CommanderLegality::Partner
        )
    {
        explicit_mechanics.push(MechanicKind::Partner);
    }

    let input = CardAnatomyInput {
        name: def.name.clone(),
        mana_cost_text: mana_cost_text.to_owned(),
        supertypes,
        card_types,
        rarity_badge: RarityBadgeSpec {
            rarity,
            set_code: "EFX".to_owned(),
            collector_number: def.id.0.clone(),
            intaglio_tier: IntaglioGemTier::None,
            intaglio_bonus_summary: None,
        },
        oracle_text: oracle_text.to_owned(),
        stat_box,
        explicit_mechanics,
        ..CardAnatomyInput::default()
    };

    build_card_render_spec(&input)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    fn safe_token_byte(raw: u8) -> u8 {
        match raw % 12 {
            0 => b'{',
            1 => b'}',
            2 => b'/',
            3 => b'W',
            4 => b'U',
            5 => b'2',
            6 => b'P',
            7 => b'T',
            8 => b' ',
            9 => b'a',
            10 => b'X',
            _ => b'0',
        }
    }

    #[kani::proof]
    fn verify_tokenizer_linear_termination() {
        let mut buf = [0u8; 8];
        let mut i = 0usize;
        while i < buf.len() {
            buf[i] = safe_token_byte(kani::any::<u8>());
            i += 1;
        }
        let len = usize::from(kani::any::<u8>() % 9);
        let slice = &buf[..len];
        let (steps, token_count) = tokenize_ascii_stats(slice);
        assert!(steps <= len);
        assert!(token_count <= len);
    }

    #[kani::proof]
    fn verify_oracle_layout_height_bounded() {
        let box_height = u32::from(kani::any::<u16>());
        let line_count = u32::from(kani::any::<u16>());
        let line_height = u32::from(kani::any::<u8>());
        let gaps = u32::from(kani::any::<u8>());
        let gap_px = u32::from(kani::any::<u8>());

        let (clamped, overflowed) =
            compute_layout_height_clamped(box_height, line_count, line_height, gaps, gap_px);
        let expected_raw = line_count
            .saturating_mul(line_height)
            .saturating_add(gaps.saturating_mul(gap_px));

        assert!(clamped <= box_height);
        assert_eq!(overflowed, expected_raw > box_height);
    }

    #[kani::proof]
    fn verify_explainer_stack_depth_bounded() {
        let r0 = MechanicKind::from_u8_mod(kani::any::<u8>());
        let r1 = MechanicKind::from_u8_mod(kani::any::<u8>());
        let r2 = MechanicKind::from_u8_mod(kani::any::<u8>());
        let max_depth = (kani::any::<u8>() % 4) + 1;
        let max_cards = usize::from(kani::any::<u8>() % 17);

        let stack = build_explainer_stack_bounded(&[r0, r1, r2], max_depth, max_cards);
        assert!(stack.len() <= max_cards);

        let mut i = 0usize;
        while i < stack.len() {
            assert!(stack[i].depth < max_depth);
            let mut j = i + 1;
            while j < stack.len() {
                assert_ne!(stack[i].mechanic, stack[j].mechanic);
                j += 1;
            }
            i += 1;
        }
    }
}

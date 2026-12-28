//! Canonical card render model, frame styles, color palettes, mana cost parsing,
//! and overlay state descriptors shared across desktop and WASM targets.

use serde::{Deserialize, Serialize};

/// Non-overlapping RGBA8 color used across layout scenes, GPU shaders, and SVG output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    /// Creates an opaque RGBA8 color.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Creates an RGBA8 color with explicit alpha.
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Returns a lowercase `#rrggbb` hex string (ignoring alpha).
    #[must_use]
    pub fn to_hex_rgb(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Returns a lowercase `#rrggbbaa` hex string.
    #[must_use]
    pub fn to_hex_rgba(self) -> String {
        format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
    }

    /// Returns alpha normalized to `0.00..=1.00` formatted for SVG opacity attributes.
    #[must_use]
    pub fn opacity_css(self) -> String {
        let pct = (u32::from(self.a) * 100 + 127) / 255;
        let whole = pct / 100;
        let frac = pct % 100;
        format!("{whole}.{frac:02}")
    }

    /// Linearly blends `self` toward `other` using integer basis points (`0..=10000`).
    #[must_use]
    pub const fn lerp_bps(self, other: Self, t_bps: u16) -> Self {
        const fn lerp_ch(a: u8, b: u8, inv: u32, t: u32) -> u8 {
            ((a as u32 * inv + b as u32 * t + 5_000) / 10_000) as u8
        }
        let t = if t_bps > 10_000 { 10_000 } else { t_bps } as u32;
        let inv = 10_000 - t;
        Self {
            r: lerp_ch(self.r, other.r, inv, t),
            g: lerp_ch(self.g, other.g, inv, t),
            b: lerp_ch(self.b, other.b, inv, t),
            a: lerp_ch(self.a, other.a, inv, t),
        }
    }

    /// Returns a copy with overridden alpha.
    #[must_use]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
}

/// Core mana colors used for frames, pips, and color identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaColor {
    /// Returns the single-letter mana code (`W`, `U`, `B`, `R`, `G`, `C`).
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::White => "W",
            Self::Blue => "U",
            Self::Black => "B",
            Self::Red => "R",
            Self::Green => "G",
            Self::Colorless => "C",
        }
    }

    /// Returns the primary display fill color for a mana pip of this color.
    #[must_use]
    pub const fn pip_fill(self) -> Rgba8 {
        match self {
            Self::White => Rgba8::rgb(248, 243, 214),
            Self::Blue => Rgba8::rgb(168, 210, 240),
            Self::Black => Rgba8::rgb(168, 155, 172),
            Self::Red => Rgba8::rgb(241, 169, 139),
            Self::Green => Rgba8::rgb(156, 211, 169),
            Self::Colorless => Rgba8::rgb(203, 200, 198),
        }
    }

    /// Returns the crisp foreground glyph color for contrast inside a mana pip.
    #[must_use]
    pub const fn pip_fg(self) -> Rgba8 {
        Rgba8::rgb(24, 22, 26)
    }
}

/// Parsed mana cost symbol rendered as a circular pip badge.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaPip {
    Generic(u16),
    Variable(String),
    Colored(ManaColor),
    Hybrid(ManaColor, ManaColor),
    Phyrexian(ManaColor),
    Snow,
    Raw(String),
}

impl ManaPip {
    /// Compact symbol label rendered inside the pip circle.
    #[must_use]
    pub fn symbol(&self) -> String {
        match self {
            Self::Generic(n) => n.to_string(),
            Self::Variable(s) => s.clone(),
            Self::Colored(c) => c.code().to_string(),
            Self::Hybrid(a, b) => format!("{}/{}", a.code(), b.code()),
            Self::Phyrexian(c) => format!("{}/P", c.code()),
            Self::Snow => "S".to_string(),
            Self::Raw(s) => s.clone(),
        }
    }

    /// Primary pip background color.
    #[must_use]
    pub const fn primary_fill(&self) -> Rgba8 {
        match self {
            Self::Generic(_) | Self::Variable(_) | Self::Raw(_) => Rgba8::rgb(209, 205, 198),
            Self::Snow => Rgba8::rgb(218, 236, 248),
            Self::Colored(c) | Self::Phyrexian(c) => c.pip_fill(),
            Self::Hybrid(a, _) => a.pip_fill(),
        }
    }

    /// Secondary pip background color for split hybrid pips.
    #[must_use]
    pub const fn secondary_fill(&self) -> Option<Rgba8> {
        match self {
            Self::Hybrid(_, b) => Some(b.pip_fill()),
            _ => None,
        }
    }
}

/// Parses a brace-delimited mana cost string like `"{2}{W}{U}"` or `"{R/G}{X}"`.
/// Unbraced compact tokens such as `"2WU"` are split cleanly as well.
#[must_use]
pub fn parse_mana_cost(cost: &str) -> Vec<ManaPip> {
    let trimmed = cost.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut pips = Vec::new();
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        if ch == '{' {
            let mut token = String::new();
            for inner in chars.by_ref() {
                if inner == '}' {
                    break;
                }
                token.push(inner);
            }
            if !token.is_empty() {
                pips.push(parse_single_pip(&token));
            }
        } else if ch.is_ascii_digit() {
            let mut num = String::from(ch);
            while let Some(&next) = chars.peek() {
                if next.is_ascii_digit() {
                    num.push(next);
                    let _ = chars.next();
                } else {
                    break;
                }
            }
            pips.push(parse_single_pip(&num));
        } else {
            let mut single = String::new();
            single.push(ch);
            pips.push(parse_single_pip(&single));
        }
    }
    pips
}

fn parse_single_pip(raw: &str) -> ManaPip {
    let upper = raw.trim().to_ascii_uppercase();
    if let Ok(n) = upper.parse::<u16>() {
        return ManaPip::Generic(n);
    }
    if upper == "X" || upper == "Y" || upper == "Z" {
        return ManaPip::Variable(upper);
    }
    if upper == "S" {
        return ManaPip::Snow;
    }
    if let Some(c) = parse_mana_color(&upper) {
        return ManaPip::Colored(c);
    }
    if let Some((lhs, rhs)) = upper.split_once('/') {
        if rhs == "P"
            && let Some(c) = parse_mana_color(lhs)
        {
            return ManaPip::Phyrexian(c);
        }
        if let (Some(a), Some(b)) = (parse_mana_color(lhs), parse_mana_color(rhs)) {
            return ManaPip::Hybrid(a, b);
        }
    }
    ManaPip::Raw(upper)
}

fn parse_mana_color(token: &str) -> Option<ManaColor> {
    match token {
        "W" => Some(ManaColor::White),
        "U" => Some(ManaColor::Blue),
        "B" => Some(ManaColor::Black),
        "R" => Some(ManaColor::Red),
        "G" => Some(ManaColor::Green),
        "C" => Some(ManaColor::Colorless),
        _ => None,
    }
}

/// Optional Path accent crest overlaid on cards belonging to cosmic Path factions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HsrPathAccent {
    Destruction,
    Hunt,
    Erudition,
    Harmony,
    Nihility,
    Preservation,
    Abundance,
    Remembrance,
}

impl HsrPathAccent {
    /// Complete ordered list of all 8 canonical HSR Path accents.
    pub const ALL: [Self; 8] = [
        Self::Preservation,
        Self::Hunt,
        Self::Erudition,
        Self::Harmony,
        Self::Nihility,
        Self::Abundance,
        Self::Destruction,
        Self::Remembrance,
    ];

    /// Human-readable Path label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Destruction => "Destruction",
            Self::Hunt => "Hunt",
            Self::Erudition => "Erudition",
            Self::Harmony => "Harmony",
            Self::Nihility => "Nihility",
            Self::Preservation => "Preservation",
            Self::Abundance => "Abundance",
            Self::Remembrance => "Remembrance",
        }
    }

    /// Short sigil glyph string rendered on the Path crest badge.
    #[must_use]
    pub const fn sigil(self) -> &'static str {
        match self {
            Self::Destruction => "D",
            Self::Hunt => "H",
            Self::Erudition => "E",
            Self::Harmony => "M",
            Self::Nihility => "N",
            Self::Preservation => "P",
            Self::Abundance => "A",
            Self::Remembrance => "R",
        }
    }

    /// Distinct accent color for the Path crest and subtle frame highlight.
    #[must_use]
    pub const fn accent_color(self) -> Rgba8 {
        match self {
            Self::Destruction => Rgba8::rgb(232, 92, 68),
            Self::Hunt => Rgba8::rgb(64, 210, 224),
            Self::Erudition => Rgba8::rgb(96, 168, 252),
            Self::Harmony => Rgba8::rgb(244, 198, 86),
            Self::Nihility => Rgba8::rgb(172, 108, 240),
            Self::Preservation => Rgba8::rgb(228, 178, 92),
            Self::Abundance => Rgba8::rgb(88, 214, 146),
            Self::Remembrance => Rgba8::rgb(164, 224, 255),
        }
    }
}

/// Complete frame template selection covering classic MTG frames and special layouts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardFrameStyle {
    MonoW,
    MonoU,
    MonoB,
    MonoR,
    MonoG,
    MulticolorGold,
    HybridSplit(ManaColor, ManaColor),
    ArtifactSilver,
    LandPinline,
    ColorlessTranslucent,
    PlaneswalkerTall,
    SagaVertical,
    DoubleFaced { front_face: String, is_back: bool },
}

impl CardFrameStyle {
    /// Pure-ASCII DFC transform badge tag (`"[F]"` or `"[B]"`), or `None` for single-faced cards.
    #[must_use]
    pub const fn badge_tag(&self) -> Option<&'static str> {
        match self {
            Self::DoubleFaced { is_back: false, .. } => Some("[F]"),
            Self::DoubleFaced { is_back: true, .. } => Some("[B]"),
            _ => None,
        }
    }

    /// Stable identifier used in layout digests, scene labels, and diagnostics.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::MonoW => "mono_w".to_string(),
            Self::MonoU => "mono_u".to_string(),
            Self::MonoB => "mono_b".to_string(),
            Self::MonoR => "mono_r".to_string(),
            Self::MonoG => "mono_g".to_string(),
            Self::MulticolorGold => "multicolor_gold".to_string(),
            Self::HybridSplit(a, b) => format!("hybrid_{}_{}", a.code(), b.code()),
            Self::ArtifactSilver => "artifact_silver".to_string(),
            Self::LandPinline => "land_pinline".to_string(),
            Self::ColorlessTranslucent => "colorless_translucent".to_string(),
            Self::PlaneswalkerTall => "planeswalker_tall".to_string(),
            Self::SagaVertical => "saga_vertical".to_string(),
            Self::DoubleFaced { is_back, .. } => {
                if *is_back {
                    "double_faced_back".to_string()
                } else {
                    "double_faced_front".to_string()
                }
            }
        }
    }
}

/// Card rarity driving set icon tint and metallic foil framing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardRarity {
    Common,
    Uncommon,
    Rare,
    Mythic,
    Special,
}

impl CardRarity {
    /// Single-letter rarity badge code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Common => "C",
            Self::Uncommon => "U",
            Self::Rare => "R",
            Self::Mythic => "M",
            Self::Special => "S",
        }
    }

    /// Fill color for the rarity set emblem.
    #[must_use]
    pub const fn color(self) -> Rgba8 {
        match self {
            Self::Common => Rgba8::rgb(42, 42, 46),
            Self::Uncommon => Rgba8::rgb(168, 186, 200),
            Self::Rare => Rgba8::rgb(218, 178, 72),
            Self::Mythic => Rgba8::rgb(228, 98, 42),
            Self::Special => Rgba8::rgb(168, 118, 232),
        }
    }
}

/// Visual status classification for power or toughness values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StatTint {
    Base,
    Buffed,
    Debuffed,
    Damaged,
    Lethal,
}

impl StatTint {
    /// Foreground RGBA8 color used to render a power/toughness number.
    #[must_use]
    pub const fn color(self) -> Rgba8 {
        match self {
            Self::Base => Rgba8::rgb(245, 240, 228),
            Self::Buffed => Rgba8::rgb(96, 232, 134),
            Self::Debuffed => Rgba8::rgb(244, 152, 82),
            Self::Damaged => Rgba8::rgb(244, 92, 92),
            Self::Lethal => Rgba8::rgb(255, 58, 74),
        }
    }
}

/// Base and modified creature power/toughness with marked damage tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PowerToughnessState {
    pub base_power: i32,
    pub base_toughness: i32,
    pub current_power: i32,
    pub current_toughness: i32,
    pub damage_marked: u32,
}

impl PowerToughnessState {
    /// Constructs an unmodified creature stat line with no marked damage.
    #[must_use]
    pub const fn base(power: i32, toughness: i32) -> Self {
        Self {
            base_power: power,
            base_toughness: toughness,
            current_power: power,
            current_toughness: toughness,
            damage_marked: 0,
        }
    }

    /// Remaining toughness after marked damage.
    #[must_use]
    pub const fn effective_toughness(self) -> i32 {
        let eff = (self.current_toughness as i64) - (self.damage_marked as i64);
        if eff < i32::MIN as i64 {
            i32::MIN
        } else if eff > i32::MAX as i64 {
            i32::MAX
        } else {
            eff as i32
        }
    }

    /// Visual color classification for power.
    #[must_use]
    pub const fn power_tint(self) -> StatTint {
        if self.current_power > self.base_power {
            StatTint::Buffed
        } else if self.current_power < self.base_power {
            StatTint::Debuffed
        } else {
            StatTint::Base
        }
    }

    /// Visual color classification for toughness, prioritizing lethal and marked damage.
    #[must_use]
    pub const fn toughness_tint(self) -> StatTint {
        if self.effective_toughness() <= 0 {
            StatTint::Lethal
        } else if self.damage_marked > 0 {
            StatTint::Damaged
        } else if self.current_toughness > self.base_toughness {
            StatTint::Buffed
        } else if self.current_toughness < self.base_toughness {
            StatTint::Debuffed
        } else {
            StatTint::Base
        }
    }

    /// Formats the compact `P/T` readout reflecting damage when present.
    #[must_use]
    pub fn label(self) -> String {
        if self.damage_marked > 0 {
            format!("{}/{}", self.current_power, self.effective_toughness())
        } else {
            format!("{}/{}", self.current_power, self.current_toughness)
        }
    }
}

/// One loyalty ability row rendered inside a tall planeswalker frame.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LoyaltyAbilityRow {
    pub cost: i32,
    pub text: String,
}

impl LoyaltyAbilityRow {
    /// Formatted loyalty badge label such as `"+2"`, `"0"`, or `"-7"`.
    #[must_use]
    pub fn cost_label(&self) -> String {
        if self.cost > 0 {
            format!("+{}", self.cost)
        } else {
            self.cost.to_string()
        }
    }
}

/// Planeswalker loyalty shield and ordered ability rows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlaneswalkerState {
    pub loyalty: u32,
    pub abilities: Vec<LoyaltyAbilityRow>,
}

/// One chapter row rendered inside a vertical saga frame.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SagaChapterRow {
    pub numeral: String,
    pub text: String,
    pub active: bool,
}

/// Counter categories displayed as pill badges on cards and battlefield tiles.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CounterKind {
    PlusOnePlusOne,
    Loyalty,
    Shield,
    Stun,
    Poison,
    Custom(String),
}

impl CounterKind {
    /// Short badge label for compact card displays.
    #[must_use]
    pub fn short_label(&self) -> &str {
        match self {
            Self::PlusOnePlusOne => "+1/+1",
            Self::Loyalty => "LOY",
            Self::Shield => "SHD",
            Self::Stun => "STN",
            Self::Poison => "PSN",
            Self::Custom(name) => name.as_str(),
        }
    }

    /// Background color for this counter pill.
    #[must_use]
    pub const fn badge_color(&self) -> Rgba8 {
        match self {
            Self::PlusOnePlusOne => Rgba8::rgb(46, 168, 92),
            Self::Loyalty => Rgba8::rgb(122, 92, 206),
            Self::Shield => Rgba8::rgb(78, 174, 218),
            Self::Stun => Rgba8::rgb(218, 148, 52),
            Self::Poison => Rgba8::rgb(154, 198, 62),
            Self::Custom(_) => Rgba8::rgb(112, 118, 134),
        }
    }
}

/// Counter pill overlay with type and stack quantity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CounterBadge {
    pub kind: CounterKind,
    pub count: u32,
}

impl CounterBadge {
    /// Compact display text such as `"+1/+1 x3"` or `"SHD"`.
    #[must_use]
    pub fn display_text(&self) -> String {
        if self.count > 1 {
            format!("{} x{}", self.kind.short_label(), self.count)
        } else {
            self.kind.short_label().to_string()
        }
    }
}

/// Playable glow border state signaling legal player actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PlayableAura {
    #[default]
    None,
    PlayLand,
    CastSorcery,
    CastInstant,
    ActivateAbility,
    CommandZone,
}

impl PlayableAura {
    /// Glow border color, or `None` when the card is not currently actionable.
    #[must_use]
    pub const fn glow_color(self) -> Option<Rgba8> {
        match self {
            Self::None => None,
            Self::PlayLand => Some(Rgba8::rgb(118, 224, 146)),
            Self::CastSorcery => Some(Rgba8::rgb(96, 196, 255)),
            Self::CastInstant => Some(Rgba8::rgb(74, 238, 230)),
            Self::ActivateAbility => Some(Rgba8::rgb(252, 198, 72)),
            Self::CommandZone => Some(Rgba8::rgb(228, 142, 255)),
        }
    }

    /// Stable label for diagnostics and SVG data attributes.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::PlayLand => "play_land",
            Self::CastSorcery => "cast_sorcery",
            Self::CastInstant => "cast_instant",
            Self::ActivateAbility => "activate_ability",
            Self::CommandZone => "command_zone",
        }
    }
}

/// Format legality indicator rendered in `DecklistStrip` LOD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DecklistLegality {
    #[default]
    Legal,
    Restricted,
    Banned,
    NotLegal,
}

impl DecklistLegality {
    /// Dot color for compact decklist strip rows.
    #[must_use]
    pub const fn dot_color(self) -> Rgba8 {
        match self {
            Self::Legal => Rgba8::rgb(76, 214, 128),
            Self::Restricted => Rgba8::rgb(242, 196, 74),
            Self::Banned => Rgba8::rgb(232, 74, 84),
            Self::NotLegal => Rgba8::rgb(138, 142, 156),
        }
    }

    /// Accessible text label for the legality dot.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Legal => "legal",
            Self::Restricted => "restricted",
            Self::Banned => "banned",
            Self::NotLegal => "not_legal",
        }
    }
}

/// Resolved RGBA8 color palette consumed identically by layout scenes and SVG rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPalette {
    pub outer_border: Rgba8,
    pub frame_start: Rgba8,
    pub frame_end: Rgba8,
    pub pinline: Rgba8,
    pub banner_bg: Rgba8,
    pub oracle_bg: Rgba8,
    pub art_start: Rgba8,
    pub art_end: Rgba8,
    pub text_primary: Rgba8,
    pub text_muted: Rgba8,
    pub path_accent: Option<Rgba8>,
    pub aura_glow: Option<Rgba8>,
}

/// Resolves the deterministic color palette for a card model.
#[must_use]
pub fn resolve_palette(model: &CardRenderModel) -> CardPalette {
    let (
        frame_start,
        frame_end,
        pinline,
        banner_bg,
        oracle_bg,
        art_start,
        art_end,
        text_primary,
        text_muted,
    ) = match &model.frame_style {
        CardFrameStyle::MonoW => (
            Rgba8::rgb(232, 224, 198),
            Rgba8::rgb(206, 196, 168),
            Rgba8::rgb(248, 244, 226),
            Rgba8::rgb(244, 239, 222),
            Rgba8::rgb(248, 245, 234),
            Rgba8::rgb(218, 200, 148),
            Rgba8::rgb(52, 46, 36),
            Rgba8::rgb(28, 24, 20),
            Rgba8::rgb(96, 86, 72),
        ),
        CardFrameStyle::MonoU => (
            Rgba8::rgb(42, 108, 166),
            Rgba8::rgb(24, 66, 118),
            Rgba8::rgb(122, 190, 238),
            Rgba8::rgb(214, 230, 244),
            Rgba8::rgb(228, 238, 248),
            Rgba8::rgb(64, 148, 218),
            Rgba8::rgb(16, 32, 62),
            Rgba8::rgb(18, 26, 38),
            Rgba8::rgb(64, 84, 108),
        ),
        CardFrameStyle::MonoB => (
            Rgba8::rgb(64, 58, 68),
            Rgba8::rgb(32, 28, 38),
            Rgba8::rgb(142, 128, 152),
            Rgba8::rgb(204, 198, 208),
            Rgba8::rgb(222, 218, 226),
            Rgba8::rgb(104, 72, 124),
            Rgba8::rgb(16, 12, 22),
            Rgba8::rgb(22, 18, 26),
            Rgba8::rgb(78, 70, 88),
        ),
        CardFrameStyle::MonoR => (
            Rgba8::rgb(192, 72, 52),
            Rgba8::rgb(138, 42, 32),
            Rgba8::rgb(242, 152, 112),
            Rgba8::rgb(244, 218, 206),
            Rgba8::rgb(248, 230, 222),
            Rgba8::rgb(232, 102, 58),
            Rgba8::rgb(52, 18, 14),
            Rgba8::rgb(32, 18, 16),
            Rgba8::rgb(104, 62, 54),
        ),
        CardFrameStyle::MonoG => (
            Rgba8::rgb(46, 124, 74),
            Rgba8::rgb(26, 82, 48),
            Rgba8::rgb(126, 204, 142),
            Rgba8::rgb(218, 238, 222),
            Rgba8::rgb(232, 244, 234),
            Rgba8::rgb(76, 168, 96),
            Rgba8::rgb(16, 38, 24),
            Rgba8::rgb(18, 30, 22),
            Rgba8::rgb(58, 92, 68),
        ),
        CardFrameStyle::MulticolorGold => (
            Rgba8::rgb(206, 168, 72),
            Rgba8::rgb(144, 108, 38),
            Rgba8::rgb(246, 220, 134),
            Rgba8::rgb(244, 232, 194),
            Rgba8::rgb(248, 240, 214),
            Rgba8::rgb(228, 186, 82),
            Rgba8::rgb(42, 32, 18),
            Rgba8::rgb(30, 24, 14),
            Rgba8::rgb(96, 82, 52),
        ),
        CardFrameStyle::HybridSplit(a, b) => (
            a.pip_fill().lerp_bps(Rgba8::rgb(52, 52, 62), 3_000),
            b.pip_fill().lerp_bps(Rgba8::rgb(42, 42, 52), 3_500),
            a.pip_fill().lerp_bps(b.pip_fill(), 5_000),
            Rgba8::rgb(236, 234, 238),
            Rgba8::rgb(244, 242, 246),
            a.pip_fill(),
            b.pip_fill().lerp_bps(Rgba8::rgb(18, 20, 32), 6_000),
            Rgba8::rgb(24, 24, 30),
            Rgba8::rgb(82, 82, 96),
        ),
        CardFrameStyle::ArtifactSilver => (
            Rgba8::rgb(156, 168, 178),
            Rgba8::rgb(106, 118, 130),
            Rgba8::rgb(218, 228, 236),
            Rgba8::rgb(226, 232, 238),
            Rgba8::rgb(236, 240, 244),
            Rgba8::rgb(152, 176, 196),
            Rgba8::rgb(30, 36, 46),
            Rgba8::rgb(22, 26, 32),
            Rgba8::rgb(78, 86, 98),
        ),
        CardFrameStyle::LandPinline => (
            Rgba8::rgb(138, 120, 96),
            Rgba8::rgb(94, 80, 62),
            Rgba8::rgb(198, 178, 142),
            Rgba8::rgb(228, 220, 206),
            Rgba8::rgb(238, 232, 222),
            Rgba8::rgb(168, 146, 108),
            Rgba8::rgb(34, 30, 24),
            Rgba8::rgb(28, 24, 20),
            Rgba8::rgb(88, 78, 66),
        ),
        CardFrameStyle::ColorlessTranslucent => (
            Rgba8::rgba(176, 184, 198, 220),
            Rgba8::rgba(116, 124, 142, 205),
            Rgba8::rgba(226, 234, 248, 235),
            Rgba8::rgba(232, 236, 244, 215),
            Rgba8::rgba(240, 244, 250, 198),
            Rgba8::rgb(168, 196, 228),
            Rgba8::rgb(24, 28, 42),
            Rgba8::rgb(22, 26, 36),
            Rgba8::rgb(78, 86, 104),
        ),
        CardFrameStyle::PlaneswalkerTall => (
            Rgba8::rgb(74, 58, 118),
            Rgba8::rgb(42, 32, 72),
            Rgba8::rgb(212, 188, 124),
            Rgba8::rgba(242, 236, 224, 235),
            Rgba8::rgba(244, 240, 232, 232),
            Rgba8::rgb(142, 98, 216),
            Rgba8::rgb(20, 14, 36),
            Rgba8::rgb(24, 20, 32),
            Rgba8::rgb(82, 72, 98),
        ),
        CardFrameStyle::SagaVertical => (
            Rgba8::rgb(162, 134, 94),
            Rgba8::rgb(108, 84, 54),
            Rgba8::rgb(232, 208, 152),
            Rgba8::rgb(240, 232, 210),
            Rgba8::rgb(246, 238, 220),
            Rgba8::rgb(198, 154, 92),
            Rgba8::rgb(36, 26, 18),
            Rgba8::rgb(28, 22, 16),
            Rgba8::rgb(96, 78, 54),
        ),
        CardFrameStyle::DoubleFaced { is_back, .. } => {
            if *is_back {
                (
                    Rgba8::rgb(48, 54, 72),
                    Rgba8::rgb(24, 28, 42),
                    Rgba8::rgb(164, 182, 220),
                    Rgba8::rgb(204, 212, 228),
                    Rgba8::rgb(220, 226, 238),
                    Rgba8::rgb(92, 118, 178),
                    Rgba8::rgb(14, 16, 26),
                    Rgba8::rgb(18, 22, 32),
                    Rgba8::rgb(72, 82, 102),
                )
            } else {
                (
                    Rgba8::rgb(182, 148, 86),
                    Rgba8::rgb(118, 92, 48),
                    Rgba8::rgb(238, 216, 152),
                    Rgba8::rgb(242, 234, 210),
                    Rgba8::rgb(248, 242, 226),
                    Rgba8::rgb(222, 178, 96),
                    Rgba8::rgb(34, 28, 18),
                    Rgba8::rgb(28, 24, 18),
                    Rgba8::rgb(92, 80, 56),
                )
            }
        }
    };

    let outer_border = match &model.frame_style {
        CardFrameStyle::DoubleFaced { is_back: true, .. } => Rgba8::rgb(12, 14, 20),
        _ => Rgba8::rgb(18, 18, 22),
    };

    let path_accent = model.hsr_path_accent.map(HsrPathAccent::accent_color);
    let art_start = match path_accent {
        Some(accent) => art_start.lerp_bps(accent, 3_200),
        None => art_start,
    };

    CardPalette {
        outer_border,
        frame_start,
        frame_end,
        pinline,
        banner_bg,
        oracle_bg,
        art_start,
        art_end,
        text_primary,
        text_muted,
        path_accent,
        aura_glow: model.playable_aura.glow_color(),
    }
}

/// Canonical card render input shared identically by Bevy UI, 3D quads, and Browser WASM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardRenderModel {
    pub title: String,
    pub mana_cost: String,
    pub color_identity: Vec<ManaColor>,
    pub frame_style: CardFrameStyle,
    #[serde(default)]
    pub hsr_path_accent: Option<HsrPathAccent>,
    pub typeline: String,
    pub rarity: CardRarity,
    pub set_code: String,
    pub collector_number: String,
    pub oracle_text: String,
    #[serde(default)]
    pub flavor_text: Option<String>,
    #[serde(default)]
    pub power_toughness: Option<PowerToughnessState>,
    #[serde(default)]
    pub planeswalker: Option<PlaneswalkerState>,
    #[serde(default)]
    pub saga_chapters: Vec<SagaChapterRow>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub counters: Vec<CounterBadge>,
    #[serde(default)]
    pub tapped: bool,
    #[serde(default)]
    pub summoning_sick: bool,
    #[serde(default)]
    pub playable_aura: PlayableAura,
    #[serde(default)]
    pub foil_sheen: bool,
    #[serde(default = "default_one")]
    pub token_cluster_count: u32,
    #[serde(default)]
    pub attachment_stack_count: u32,
    #[serde(default)]
    pub art_seed: u64,
    #[serde(default)]
    pub target_tag: Option<String>,
    #[serde(default)]
    pub seat_color: Option<Rgba8>,
    #[serde(default = "default_one")]
    pub copy_count: u32,
    #[serde(default)]
    pub legality: DecklistLegality,
}

const fn default_one() -> u32 {
    1
}

impl CardRenderModel {
    /// Returns the parsed mana pips derived from `self.mana_cost`.
    #[must_use]
    pub fn mana_pips(&self) -> Vec<ManaPip> {
        parse_mana_cost(&self.mana_cost)
    }

    /// Returns a compact `color_identity` code string such as `"WU"` or `"C"`.
    #[must_use]
    pub fn color_identity_code(&self) -> String {
        if self.color_identity.is_empty() {
            return "C".to_string();
        }
        let mut out = String::with_capacity(self.color_identity.len());
        for color in &self.color_identity {
            out.push_str(color.code());
        }
        out
    }

    /// Returns true if the card is a creature or vehicle displaying a P/T badge.
    #[must_use]
    pub const fn has_pt(&self) -> bool {
        self.power_toughness.is_some()
    }

    /// Builds a deterministic pure-ASCII [`crate::TooltipCardSnapshot`] ready for
    /// Bevy default-font mounting.
    #[must_use]
    pub fn tooltip_snapshot(&self) -> crate::TooltipCardSnapshot {
        crate::build_tooltip_card_snapshot(self)
    }
}

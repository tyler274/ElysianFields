#![forbid(unsafe_code)]
//! WCAG AAA accessibility, colorblind mana-pip badges, AccessKit-ready narration,
//! keyboard focus-ring navigation, and reduced-motion 0 ms summon skip.

use serde::{Deserialize, Serialize};

use crate::negotiator::MOBILE_MIN_TOUCH_TARGET_DP;

/// Minimum WCAG AAA contrast ratio scaled by 100 (7.00:1).
pub const WCAG_AAA_MIN_CONTRAST_X100: u32 = 700;

/// High-contrast focus ring foreground hex (WCAG AAA against dark HUD surfaces).
pub const DEFAULT_FOCUS_RING_HEX: &str = "#FFFFFF";

/// Supported color-vision deficiency palettes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColorblindPalette {
    Normal,
    Protanopia,
    Deuteranopia,
    Tritanopia,
    HighContrast,
}

impl ColorblindPalette {
    /// All five supported palettes.
    pub const ALL: [Self; 5] = [
        Self::Normal,
        Self::Protanopia,
        Self::Deuteranopia,
        Self::Tritanopia,
        Self::HighContrast,
    ];

    /// Stable machine-readable slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Protanopia => "protanopia",
            Self::Deuteranopia => "deuteranopia",
            Self::Tritanopia => "tritanopia",
            Self::HighContrast => "high-contrast",
        }
    }

    /// Background surface hex used behind mana-pip badges in this palette.
    #[must_use]
    pub const fn badge_background_hex(self) -> &'static str {
        match self {
            Self::HighContrast => "#000000",
            Self::Normal | Self::Protanopia | Self::Deuteranopia | Self::Tritanopia => "#0B0F17",
        }
    }
}

/// Six canonical mana colors including colorless.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaColor {
    /// All six mana pip variants in canonical WUBRGC order.
    pub const ALL: [Self; 6] = [
        Self::White,
        Self::Blue,
        Self::Black,
        Self::Red,
        Self::Green,
        Self::Colorless,
    ];

    /// Single-letter badge code (`W`, `U`, `B`, `R`, `G`, `C`).
    #[must_use]
    pub const fn letter(self) -> &'static str {
        match self {
            Self::White => "W",
            Self::Blue => "U",
            Self::Black => "B",
            Self::Red => "R",
            Self::Green => "G",
            Self::Colorless => "C",
        }
    }

    /// Non-color-dependent geometric shape name unique to this mana color.
    #[must_use]
    pub const fn shape_name(self) -> &'static str {
        match self {
            Self::White => "sunburst",
            Self::Blue => "droplet",
            Self::Black => "crescent",
            Self::Red => "triangle",
            Self::Green => "hexagon",
            Self::Colorless => "diamond",
        }
    }

    /// Non-color-dependent ASCII emblem unique to this mana color.
    #[must_use]
    pub const fn ascii_symbol(self) -> &'static str {
        match self {
            Self::White => "*",
            Self::Blue => "~",
            Self::Black => "(",
            Self::Red => "^",
            Self::Green => "#",
            Self::Colorless => "<>",
        }
    }
}

/// Rendered mana-pip descriptor combining color, shape, letter badge, and WCAG contrast ratio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaPipGlyph {
    pub color: ManaColor,
    pub palette: ColorblindPalette,
    pub letter_badge: String,
    pub shape_name: String,
    pub ascii_symbol: String,
    pub foreground_hex: String,
    pub background_hex: String,
    pub contrast_ratio_x100: u32,
}

/// Returns the foreground hex color chosen for a mana pip in a given palette.
///
/// Every `(palette, color)` pair is tuned for >= 7.00:1 WCAG AAA contrast against its
/// palette badge background while remaining distinct under the corresponding color-vision model.
#[must_use]
pub const fn mana_foreground_hex(palette: ColorblindPalette, color: ManaColor) -> &'static str {
    match (palette, color) {
        // Normal palette on #0B0F17 (all >= 7.0:1).
        (ColorblindPalette::Normal, ManaColor::White) => "#FFF8E1",
        (ColorblindPalette::Normal, ManaColor::Blue) => "#80D8FF",
        (ColorblindPalette::Normal, ManaColor::Black) => "#CFD8DC",
        (ColorblindPalette::Normal, ManaColor::Red) => "#FFAB91",
        (ColorblindPalette::Normal, ManaColor::Green) => "#A5D6A7",
        (ColorblindPalette::Normal, ManaColor::Colorless) => "#E0E0E0",

        // Protanopia-safe (blue/gold/cyan separation, avoiding red/green confusion).
        (ColorblindPalette::Protanopia, ManaColor::White) => "#FFFDE7",
        (ColorblindPalette::Protanopia, ManaColor::Blue) => "#73C2FB",
        (ColorblindPalette::Protanopia, ManaColor::Black) => "#C8D1DC",
        (ColorblindPalette::Protanopia, ManaColor::Red) => "#FFD166",
        (ColorblindPalette::Protanopia, ManaColor::Green) => "#A3E4D7",
        (ColorblindPalette::Protanopia, ManaColor::Colorless) => "#EAECEE",

        // Deuteranopia-safe (Okabe-Ito inspired bright tones against dark slate).
        (ColorblindPalette::Deuteranopia, ManaColor::White) => "#FFF9DB",
        (ColorblindPalette::Deuteranopia, ManaColor::Blue) => "#7DCBFF",
        (ColorblindPalette::Deuteranopia, ManaColor::Black) => "#D5DCE6",
        (ColorblindPalette::Deuteranopia, ManaColor::Red) => "#FFC078",
        (ColorblindPalette::Deuteranopia, ManaColor::Green) => "#96F2D7",
        (ColorblindPalette::Deuteranopia, ManaColor::Colorless) => "#E9ECEF",

        // Tritanopia-safe (high-contrast rose/cyan/neutral separation).
        (ColorblindPalette::Tritanopia, ManaColor::White) => "#FFFFFF",
        (ColorblindPalette::Tritanopia, ManaColor::Blue) => "#8CE9F2",
        (ColorblindPalette::Tritanopia, ManaColor::Black) => "#D0D7DE",
        (ColorblindPalette::Tritanopia, ManaColor::Red) => "#FFA8B8",
        (ColorblindPalette::Tritanopia, ManaColor::Green) => "#B2F2BB",
        (ColorblindPalette::Tritanopia, ManaColor::Colorless) => "#E5E7EB",

        // High-contrast monochrome/electric accents on #000000.
        (ColorblindPalette::HighContrast, ManaColor::White) => "#FFFFFF",
        (ColorblindPalette::HighContrast, ManaColor::Blue) => "#66E3FF",
        (ColorblindPalette::HighContrast, ManaColor::Black) => "#D9D9D9",
        (ColorblindPalette::HighContrast, ManaColor::Red) => "#FFE066",
        (ColorblindPalette::HighContrast, ManaColor::Green) => "#8CE99A",
        (ColorblindPalette::HighContrast, ManaColor::Colorless) => "#F2F2F2",
    }
}

/// Builds the [`ManaPipGlyph`] for one mana color and colorblind palette.
#[must_use]
pub fn build_mana_pip_glyph(palette: ColorblindPalette, color: ManaColor) -> ManaPipGlyph {
    let fg = mana_foreground_hex(palette, color);
    let bg = palette.badge_background_hex();
    let contrast_ratio_x100 = compute_wcag_contrast_ratio_x100(fg, bg).unwrap_or(0);
    ManaPipGlyph {
        color,
        palette,
        letter_badge: color.letter().to_string(),
        shape_name: color.shape_name().to_string(),
        ascii_symbol: color.ascii_symbol().to_string(),
        foreground_hex: fg.to_string(),
        background_hex: bg.to_string(),
        contrast_ratio_x100,
    }
}

/// Builds the complete 6-pip W/U/B/R/G/C palette for the selected colorblind mode.
#[must_use]
pub fn build_mana_palette(palette: ColorblindPalette) -> Vec<ManaPipGlyph> {
    ManaColor::ALL
        .into_iter()
        .map(|color| build_mana_pip_glyph(palette, color))
        .collect()
}

/// Parses a `#RRGGBB` hex string into `(r, g, b)` bytes.
#[must_use]
pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let raw = hex.strip_prefix('#').unwrap_or(hex);
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some((r, g, b))
}

/// Computes WCAG 2.1 relative luminance (`0.0..=1.0`) for an sRGB triplet.
#[must_use]
pub fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    fn channel_linear(v: u8) -> f64 {
        let s = f64::from(v) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel_linear(r) + 0.7152 * channel_linear(g) + 0.0722 * channel_linear(b)
}

/// Computes the WCAG contrast ratio between two `#RRGGBB` colors, scaled by 100.
#[must_use]
pub fn compute_wcag_contrast_ratio_x100(fg_hex: &str, bg_hex: &str) -> Option<u32> {
    let (fr, fg, fb) = parse_hex_rgb(fg_hex)?;
    let (br, bg, bb) = parse_hex_rgb(bg_hex)?;
    let l1 = relative_luminance(fr, fg, fb);
    let l2 = relative_luminance(br, bg, bb);
    let (bright, dark) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    let ratio = (bright + 0.05) / (dark + 0.05);
    let scaled = (ratio * 100.0).floor();
    if scaled >= 0.0 {
        Some(scaled as u32)
    } else {
        None
    }
}

/// User-facing accessibility configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessibilitySettings {
    pub palette: ColorblindPalette,
    pub reduced_motion: bool,
    pub screen_reader_enabled: bool,
    pub keyboard_only_navigation: bool,
    pub touch_target_dp: u16,
    pub text_scale_pct: u16,
}

impl Default for AccessibilitySettings {
    fn default() -> Self {
        Self {
            palette: ColorblindPalette::Normal,
            reduced_motion: false,
            screen_reader_enabled: true,
            keyboard_only_navigation: false,
            touch_target_dp: MOBILE_MIN_TOUCH_TARGET_DP,
            text_scale_pct: 100,
        }
    }
}

impl AccessibilitySettings {
    /// Applies the reduced-motion 0 ms summon skip when enabled.
    #[must_use]
    pub const fn effective_summon_duration_ms(&self, base_duration_ms: u32) -> u32 {
        if self.reduced_motion {
            0
        } else {
            base_duration_ms
        }
    }
}

/// AccessKit-aligned semantic role for generated screen-reader announcements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreenReaderRole {
    LiveRegion,
    Alert,
    Status,
    Button,
    Card,
}

/// AccessKit-aligned live-region politeness setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LivePoliteness {
    Polite,
    Assertive,
}

/// Serializable AccessKit-ready narration announcement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessKitAnnouncement {
    pub role: ScreenReaderRole,
    pub politeness: LivePoliteness,
    pub priority: u8,
    pub label: String,
    pub description: String,
}

/// Gameplay events that generate screen-reader announcements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NarrationTrigger {
    CardCast {
        caster: String,
        card_name: String,
        mana_cost: String,
        targets: Vec<String>,
    },
    CombatDamage {
        source: String,
        target: String,
        amount: u32,
        is_commander_damage: bool,
    },
    LifeUpdate {
        player: String,
        old_life: i32,
        new_life: i32,
    },
    CommanderDamageUpdate {
        victim: String,
        commander_owner: String,
        commander_name: String,
        total_damage: u32,
    },
    PriorityPrompt {
        player: String,
        phase: String,
        stack_depth: usize,
        action_hint: String,
    },
}

/// Formats a compact mana cost string with non-color shape labels for screen readers.
#[must_use]
pub fn format_mana_cost_accessible(mana_cost: &str) -> String {
    let mut parts = Vec::new();
    for ch in mana_cost.chars() {
        let token = match ch {
            'W' => "W (sunburst)".to_string(),
            'U' => "U (droplet)".to_string(),
            'B' => "B (crescent)".to_string(),
            'R' => "R (triangle)".to_string(),
            'G' => "G (hexagon)".to_string(),
            'C' => "C (diamond)".to_string(),
            other if other.is_ascii_digit() => other.to_string(),
            _ => continue,
        };
        parts.push(token);
    }
    if parts.is_empty() {
        "zero mana".to_string()
    } else {
        parts.join(", ")
    }
}

/// Generates an AccessKit-ready screen-reader announcement for a gameplay event.
#[must_use]
pub fn narrate_event(
    event: &NarrationTrigger,
    settings: &AccessibilitySettings,
) -> AccessKitAnnouncement {
    match event {
        NarrationTrigger::CardCast {
            caster,
            card_name,
            mana_cost,
            targets,
        } => {
            let cost_spoken = format_mana_cost_accessible(mana_cost);
            let target_clause = if targets.is_empty() {
                String::new()
            } else {
                format!(", targeting {}", targets.join(" and "))
            };
            let motion_note = if settings.reduced_motion {
                " Summon animation skipped."
            } else {
                ""
            };
            AccessKitAnnouncement {
                role: ScreenReaderRole::LiveRegion,
                politeness: LivePoliteness::Polite,
                priority: 2,
                label: format!("{caster} casts {card_name}"),
                description: format!(
                    "{caster} casts {card_name} for {cost_spoken}{target_clause}.{motion_note}"
                ),
            }
        }
        NarrationTrigger::CombatDamage {
            source,
            target,
            amount,
            is_commander_damage,
        } => {
            let kind = if *is_commander_damage {
                "commander combat damage"
            } else {
                "combat damage"
            };
            AccessKitAnnouncement {
                role: ScreenReaderRole::Alert,
                politeness: LivePoliteness::Assertive,
                priority: 4,
                label: format!("{source} deals {amount} {kind}"),
                description: format!("{source} deals {amount} {kind} to {target}."),
            }
        }
        NarrationTrigger::LifeUpdate {
            player,
            old_life,
            new_life,
        } => {
            let delta = new_life.saturating_sub(*old_life);
            let direction = if delta >= 0 { "gains" } else { "loses" };
            let magnitude = delta.unsigned_abs();
            let lethal = *new_life <= 0;
            AccessKitAnnouncement {
                role: if lethal {
                    ScreenReaderRole::Alert
                } else {
                    ScreenReaderRole::Status
                },
                politeness: if lethal {
                    LivePoliteness::Assertive
                } else {
                    LivePoliteness::Polite
                },
                priority: if lethal { 5 } else { 2 },
                label: format!("{player} life {new_life}"),
                description: format!(
                    "{player} {direction} {magnitude} life, from {old_life} to {new_life}."
                ),
            }
        }
        NarrationTrigger::CommanderDamageUpdate {
            victim,
            commander_owner,
            commander_name,
            total_damage,
        } => {
            let lethal = *total_damage >= 21;
            let suffix = if lethal {
                " Lethal commander damage."
            } else {
                ""
            };
            AccessKitAnnouncement {
                role: if lethal {
                    ScreenReaderRole::Alert
                } else {
                    ScreenReaderRole::Status
                },
                politeness: if lethal {
                    LivePoliteness::Assertive
                } else {
                    LivePoliteness::Polite
                },
                priority: if lethal { 5 } else { 3 },
                label: format!("{victim} commander damage {total_damage}/21"),
                description: format!(
                    "{victim} has taken {total_damage} of 21 commander damage from {commander_owner}'s {commander_name}.{suffix}"
                ),
            }
        }
        NarrationTrigger::PriorityPrompt {
            player,
            phase,
            stack_depth,
            action_hint,
        } => AccessKitAnnouncement {
            role: ScreenReaderRole::Alert,
            politeness: LivePoliteness::Assertive,
            priority: 4,
            label: format!("Priority: {player} ({phase})"),
            description: format!(
                "{player} has priority in {phase}. Stack depth {stack_depth}. {action_hint}"
            ),
        },
    }
}

/// Keyboard-only navigation focus ring state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusRingState {
    pub ordered_nodes: Vec<String>,
    pub active_index: usize,
    pub ring_visible: bool,
    pub ring_color_hex: String,
    pub ring_thickness_px: u8,
}

impl Default for FocusRingState {
    fn default() -> Self {
        Self::new(vec![
            "hand".to_string(),
            "battlefield".to_string(),
            "stack".to_string(),
            "pass-priority".to_string(),
            "perf-hud-toggle".to_string(),
        ])
    }
}

impl FocusRingState {
    /// Creates a focus ring over the given ordered node IDs.
    #[must_use]
    pub fn new(ordered_nodes: Vec<String>) -> Self {
        Self {
            ordered_nodes,
            active_index: 0,
            ring_visible: false,
            ring_color_hex: DEFAULT_FOCUS_RING_HEX.to_string(),
            ring_thickness_px: 3,
        }
    }

    /// Returns the currently focused node ID, if any nodes exist.
    #[must_use]
    pub fn current_node(&self) -> Option<&str> {
        self.ordered_nodes
            .get(self.active_index)
            .map(String::as_str)
    }

    /// Moves focus forward with wrap-around and makes the ring visible.
    pub fn focus_next(&mut self) -> Option<&str> {
        let len = self.ordered_nodes.len();
        if len == 0 {
            return None;
        }
        let cur = self.active_index % len;
        self.active_index = if cur + 1 >= len { 0 } else { cur + 1 };
        self.ring_visible = true;
        self.current_node()
    }

    /// Moves focus backward with wrap-around and makes the ring visible.
    pub fn focus_prev(&mut self) -> Option<&str> {
        let len = self.ordered_nodes.len();
        if len == 0 {
            return None;
        }
        let cur = self.active_index % len;
        self.active_index = if cur == 0 { len - 1 } else { cur - 1 };
        self.ring_visible = true;
        self.current_node()
    }

    /// Focuses a specific node by ID, returning `true` if found.
    pub fn focus_by_id(&mut self, node_id: &str) -> bool {
        if let Some(pos) = self.ordered_nodes.iter().position(|id| id == node_id) {
            self.active_index = pos;
            self.ring_visible = true;
            true
        } else {
            false
        }
    }
}

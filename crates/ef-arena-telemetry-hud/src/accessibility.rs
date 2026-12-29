//! AccessKit screen-reader narration streams and colorblind/high-contrast mana tokens.

use std::collections::BTreeSet;
use std::fmt;

use ef_arena_table_ux::{PermanentCluster, StackOverlayLayout, TacticalClarityMode};
use ef_live_client_loop::ClientScreen;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default dark obsidian HUD background used for standard and color-vision-adapted palettes.
pub const DEFAULT_HUD_BACKGROUND_HEX: &str = "#101318";

/// Pure black background used for [`ColorVisionProfile::HighContrast`].
pub const HIGH_CONTRAST_BACKGROUND_HEX: &str = "#000000";

/// Minimum WCAG 2.1 AA contrast ratio scaled by 100 (`4.50:1` => `450`).
pub const WCAG_AA_MIN_CONTRAST_X100: u32 = 450;

/// Minimum WCAG 2.1 AAA contrast ratio scaled by 100 (`7.00:1` => `700`).
pub const WCAG_AAA_MIN_CONTRAST_X100: u32 = 700;

/// Narration urgency level for AccessKit alert/status live regions (`0` = lowest, `4` = urgent).
pub const NARRATION_PRIORITY_AMBIENT: u8 = 0;
/// Narration urgency for turn phase transitions and screen changes.
pub const NARRATION_PRIORITY_PHASE: u8 = 1;
/// Narration urgency for LIFO stack resolution items.
pub const NARRATION_PRIORITY_STACK: u8 = 2;
/// Narration urgency for trigger clusters and large token swarms.
pub const NARRATION_PRIORITY_CLUSTER: u8 = 3;
/// Narration urgency for combo loop alerts and urgent hesitation hints.
pub const NARRATION_PRIORITY_ALERT: u8 = 4;

/// Accessibility color-vision profile adjusting HUD mana palettes for legibility.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum ColorVisionProfile {
    /// Default high-legibility dark-mode palette.
    #[default]
    Standard,
    /// Adapted palette avoiding red-green confusion for protanopia.
    Protanopia,
    /// Adapted palette avoiding red-green confusion for deuteranopia.
    Deuteranopia,
    /// Adapted palette avoiding blue-yellow confusion for tritanopia.
    Tritanopia,
    /// Maximum-contrast palette targeting WCAG AAA (`>= 7.0:1`) on pure black.
    HighContrast,
}

impl ColorVisionProfile {
    /// All supported color-vision profiles in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::Standard,
        Self::Protanopia,
        Self::Deuteranopia,
        Self::Tritanopia,
        Self::HighContrast,
    ];

    /// Stable snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Protanopia => "protanopia",
            Self::Deuteranopia => "deuteranopia",
            Self::Tritanopia => "tritanopia",
            Self::HighContrast => "high_contrast",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Protanopia => "Protanopia-Safe",
            Self::Deuteranopia => "Deuteranopia-Safe",
            Self::Tritanopia => "Tritanopia-Safe",
            Self::HighContrast => "High Contrast",
        }
    }

    /// Reference HUD background color hex for WCAG contrast verification.
    #[must_use]
    pub const fn background_hex(self) -> &'static str {
        match self {
            Self::HighContrast => HIGH_CONTRAST_BACKGROUND_HEX,
            Self::Standard | Self::Protanopia | Self::Deuteranopia | Self::Tritanopia => {
                DEFAULT_HUD_BACKGROUND_HEX
            }
        }
    }
}

impl fmt::Display for ColorVisionProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Errors emitted while validating accessibility palettes or color inputs.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AccessibilityError {
    /// A hex color string did not match `#RRGGBB`.
    #[error("invalid hex RGB color `{hex}` (expected #RRGGBB)")]
    InvalidHexColor {
        /// Offending hex string.
        hex: String,
    },
    /// A palette entry fell below the required WCAG AA `4.5:1` contrast floor.
    #[error(
        "color `{hex_rgb}` for mana symbol `{symbol}` in profile `{profile}` has contrast {contrast_ratio_x100}/100 (< {min_required}/100)"
    )]
    ContrastBelowWcag {
        /// Profile being validated.
        profile: ColorVisionProfile,
        /// Mana symbol affected.
        symbol: char,
        /// Foreground hex color evaluated.
        hex_rgb: String,
        /// Computed contrast ratio multiplied by 100.
        contrast_ratio_x100: u32,
        /// Minimum required contrast ratio multiplied by 100.
        min_required: u32,
    },
}

/// Color-vision-safe mana token pairing redundant shape glyph redundancy with verified WCAG contrast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessibleManaToken {
    /// Canonical single-character mana symbol (`'W'`, `'U'`, `'B'`, `'R'`, `'G'`, `'C'`).
    pub symbol: char,
    /// Descriptive color name announced to screen readers.
    pub color_name: String,
    /// Unique non-color pure-ASCII shape code providing shape redundancy.
    pub shape_glyph: String,
    /// Foreground hex RGB color (`#RRGGBB`) tuned for the active [`ColorVisionProfile`].
    pub hex_rgb: String,
    /// Computed WCAG 2.1 contrast ratio multiplied by 100 (`450` == `4.50:1`).
    pub contrast_ratio_x100: u32,
}

/// Structured AccessKit-ready screen-reader narration entry for HUD live regions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarrationEvent {
    /// Monotonic deterministic sequence number.
    pub seq: u64,
    /// Priority tier (`0` = ambient, `4` = urgent alert).
    pub priority: u8,
    /// Semantic AccessKit role label (e.g., `"alert"`, `"status"`, `"log"`, `"region"`).
    pub role_label: String,
    /// Full natural-language utterance announced by screen readers.
    pub spoken_text: String,
    /// Compact visual badge mirroring the narration event inside the HUD.
    pub compact_badge: String,
}

/// Parses a `#RRGGBB` string into linear-input 8-bit RGB channels.
pub fn parse_hex_rgb(hex: &str) -> Result<(u8, u8, u8), AccessibilityError> {
    let bytes = hex.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' || !bytes[1..].iter().all(u8::is_ascii_hexdigit) {
        return Err(AccessibilityError::InvalidHexColor {
            hex: hex.to_owned(),
        });
    }
    let parse_pair = |slice: &str| {
        u8::from_str_radix(slice, 16).map_err(|_err| AccessibilityError::InvalidHexColor {
            hex: hex.to_owned(),
        })
    };
    Ok((
        parse_pair(&hex[1..3])?,
        parse_pair(&hex[3..5])?,
        parse_pair(&hex[5..7])?,
    ))
}

/// Converts a single 8-bit sRGB channel into relative linear luminance.
fn srgb_channel_to_linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Computes the WCAG 2.1 relative luminance (`0.0..=1.0`) for a `#RRGGBB` color.
pub fn relative_luminance(hex: &str) -> Result<f64, AccessibilityError> {
    let (r, g, b) = parse_hex_rgb(hex)?;
    Ok(0.2126 * srgb_channel_to_linear(r)
        + 0.7152 * srgb_channel_to_linear(g)
        + 0.0722 * srgb_channel_to_linear(b))
}

/// Computes the exact WCAG 2.1 contrast ratio scaled by 100 (truncated conservatively).
pub fn compute_wcag_contrast_ratio_x100(
    fg_hex: &str,
    bg_hex: &str,
) -> Result<u32, AccessibilityError> {
    let l1 = relative_luminance(fg_hex)?;
    let l2 = relative_luminance(bg_hex)?;
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    let ratio = (lighter + 0.05) / (darker + 0.05);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Ok((ratio * 100.0).floor().clamp(0.0, f64::from(u32::MAX)) as u32)
}

/// Builds the six canonical accessible mana tokens (`W`, `U`, `B`, `R`, `G`, `C`) for `profile`.
///
/// Every token guarantees a distinct non-color `shape_glyph` and a verified WCAG 2.1 contrast
/// ratio of at least `4.5:1` (`contrast_ratio_x100 >= 450`) against `profile.background_hex()`.
pub fn build_accessible_mana_palette(
    profile: ColorVisionProfile,
) -> Result<Vec<AccessibleManaToken>, AccessibilityError> {
    let bg_hex = profile.background_hex();
    let specs: [(char, &str, &str, &str); 6] = match profile {
        ColorVisionProfile::Standard => [
            ('W', "White", "[SUN]", "#F4F1DE"),
            ('U', "Blue", "[DIA]", "#56B4E9"),
            ('B', "Black", "[TRI]", "#B8A2D4"),
            ('R', "Red", "[STR]", "#FF7B6B"),
            ('G', "Green", "[SQR]", "#5CD68D"),
            ('C', "Colorless", "[HEX]", "#C4CBD6"),
        ],
        ColorVisionProfile::Protanopia => [
            ('W', "White", "[SUN]", "#FFF8DC"),
            ('U', "Blue", "[DIA]", "#56B4E9"),
            ('B', "Black", "[TRI]", "#C9B8E8"),
            ('R', "Red", "[STR]", "#F0E442"),
            ('G', "Green", "[SQR]", "#00C49A"),
            ('C', "Colorless", "[HEX]", "#D0D7E2"),
        ],
        ColorVisionProfile::Deuteranopia => [
            ('W', "White", "[SUN]", "#F8F4E6"),
            ('U', "Blue", "[DIA]", "#4FB0FF"),
            ('B', "Black", "[TRI]", "#BFA6D8"),
            ('R', "Red", "[STR]", "#FF9F45"),
            ('G', "Green", "[SQR]", "#45D9C8"),
            ('C', "Colorless", "[HEX]", "#CBD3DF"),
        ],
        ColorVisionProfile::Tritanopia => [
            ('W', "White", "[SUN]", "#FAF7F0"),
            ('U', "Blue", "[DIA]", "#4FD4D4"),
            ('B', "Black", "[TRI]", "#D4A5C8"),
            ('R', "Red", "[STR]", "#FF758F"),
            ('G', "Green", "[SQR]", "#8DE3A6"),
            ('C', "Colorless", "[HEX]", "#D5DCE6"),
        ],
        ColorVisionProfile::HighContrast => [
            ('W', "White", "[SUN]", "#FFFFFF"),
            ('U', "Blue", "[DIA]", "#66D9FF"),
            ('B', "Black", "[TRI]", "#E2C2FF"),
            ('R', "Red", "[STR]", "#FF9470"),
            ('G', "Green", "[SQR]", "#73FF9E"),
            ('C', "Colorless", "[HEX]", "#E6EBF2"),
        ],
    };

    let min_required = if profile == ColorVisionProfile::HighContrast {
        WCAG_AAA_MIN_CONTRAST_X100
    } else {
        WCAG_AA_MIN_CONTRAST_X100
    };

    let mut tokens = Vec::with_capacity(specs.len());
    for (symbol, color_name, shape_glyph, hex_rgb) in specs {
        let contrast_ratio_x100 = compute_wcag_contrast_ratio_x100(hex_rgb, bg_hex)?;
        if contrast_ratio_x100 < min_required {
            return Err(AccessibilityError::ContrastBelowWcag {
                profile,
                symbol,
                hex_rgb: hex_rgb.to_owned(),
                contrast_ratio_x100,
                min_required,
            });
        }
        tokens.push(AccessibleManaToken {
            symbol,
            color_name: color_name.to_owned(),
            shape_glyph: shape_glyph.to_owned(),
            hex_rgb: hex_rgb.to_owned(),
            contrast_ratio_x100,
        });
    }

    Ok(tokens)
}

/// Looks up a single accessible mana token by symbol (`W`, `U`, `B`, `R`, `G`, `C`).
pub fn accessible_mana_token(
    profile: ColorVisionProfile,
    symbol: char,
) -> Result<Option<AccessibleManaToken>, AccessibilityError> {
    let target = symbol.to_ascii_uppercase();
    let palette = build_accessible_mana_palette(profile)?;
    Ok(palette.into_iter().find(|token| token.symbol == target))
}

/// Returns `true` when every token in `tokens` has a distinct non-empty `shape_glyph`.
#[must_use]
pub fn all_shape_glyphs_unique(tokens: &[AccessibleManaToken]) -> bool {
    let mut seen = BTreeSet::new();
    for token in tokens {
        if token.shape_glyph.is_empty() || !seen.insert(token.shape_glyph.as_str()) {
            return false;
        }
    }
    true
}

/// Sorts narration events with highest `priority` first, breaking ties by ascending `seq`.
pub fn sort_narration_by_priority(events: &mut [NarrationEvent]) {
    events.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.seq.cmp(&b.seq)));
}

/// Generates a deterministic AccessKit narration stream covering phase transition, active clarity
/// mode, clustered battlefield swarms, LIFO stack resolution, combo loop banners, and hesitation
/// status alerts.
#[must_use]
pub fn build_match_narration_stream(
    profile: ColorVisionProfile,
    active_screen: ClientScreen,
    clarity_mode: TacticalClarityMode,
    clusters: &[PermanentCluster],
    stack_overlay: &StackOverlayLayout,
    hesitation_secs: u32,
) -> Vec<NarrationEvent> {
    let mut events = Vec::new();
    let mut next_seq = 1u64;

    let mut push_event = |priority: u8, role_label: &str, spoken_text: String, badge: String| {
        events.push(NarrationEvent {
            seq: next_seq,
            priority,
            role_label: role_label.to_owned(),
            spoken_text,
            compact_badge: badge,
        });
        next_seq = next_seq.saturating_add(1);
    };

    // 1. Phase transition & HUD screen announcement.
    push_event(
        NARRATION_PRIORITY_PHASE,
        "region",
        format!(
            "HUD active on {} screen in {} clarity mode with {} palette.",
            active_screen.as_str(),
            clarity_mode_label(clarity_mode),
            profile.label()
        ),
        format!("PHASE:{}", active_screen.as_str().to_ascii_uppercase()),
    );

    // 2. Stack resolution announcements in LIFO top-down order.
    for stack_cluster in &stack_overlay.clusters {
        let spoken = format!(
            "Stack rank {}: {} ({} entries, {}).",
            stack_cluster.resolves_rank,
            stack_cluster.representative_entry.label,
            stack_cluster.count,
            stack_cluster.cumulative_summary
        );
        let badge = format!(
            "STACK #{} x{}",
            stack_cluster.resolves_rank, stack_cluster.count
        );
        push_event(NARRATION_PRIORITY_STACK, "log", spoken, badge);
    }

    // 3. Combo loop alerts emitted when consecutive triggers exceed threshold.
    for banner in &stack_overlay.loop_banners {
        let spoken = format!(
            "Combo loop alert: {} repeated {} times. {}. Shortcut actions available.",
            banner.trigger_label, banner.repetition_count, banner.cumulative_summary
        );
        let badge = format!("LOOP x{}", banner.repetition_count);
        push_event(NARRATION_PRIORITY_ALERT, "alert", spoken, badge);
    }

    // 4. Trigger / swarm cluster announcements for multi-permanent clusters.
    for cluster in clusters.iter().filter(|c| c.count > 1) {
        let spoken = format!(
            "Trigger cluster: {} represented as one {} champion ({}).",
            cluster.display_name,
            lod_tier_label(cluster.champion_3d_model.lod_tier),
            cluster.badge_label
        );
        let badge = format!("SWARM {}", cluster.badge_label);
        push_event(NARRATION_PRIORITY_CLUSTER, "status", spoken, badge);
    }

    // 5. Hesitation coaching alert when player pauses past the default 12-second threshold.
    if hesitation_secs >= ef_mtg_tutorial::DEFAULT_HESITATION_THRESHOLD_SECS {
        push_event(
            NARRATION_PRIORITY_ALERT,
            "alert",
            format!(
                "Guidance alert: {hesitation_secs} seconds elapsed without input. Contextual hint and safe rewind ready."
            ),
            format!("HINT {hesitation_secs}s"),
        );
    } else {
        push_event(
            NARRATION_PRIORITY_AMBIENT,
            "status",
            format!(
                "Guidance standing by ({hesitation_secs} seconds elapsed; no hesitation assist needed yet)."
            ),
            format!("IDLE {hesitation_secs}s"),
        );
    }

    sort_narration_by_priority(&mut events);
    events
}

const fn clarity_mode_label(mode: TacticalClarityMode) -> &'static str {
    match mode {
        TacticalClarityMode::Cinematic3d => "Cinematic 3D",
        TacticalClarityMode::CombatFocus3d => "Combat Focus 3D",
        TacticalClarityMode::TacticalFlatOverlay => "Tactical Flat Overlay",
    }
}

const fn lod_tier_label(tier: ef_arena_table_ux::ModelLodTier) -> &'static str {
    match tier {
        ef_arena_table_ux::ModelLodTier::Hero3dFull => "full 3D hero",
        ef_arena_table_ux::ModelLodTier::HologramBust3d => "3D hologram bust",
        ef_arena_table_ux::ModelLodTier::TacticalCardSlab => "2.5D card slab",
        ef_arena_table_ux::ModelLodTier::GhostSilhouette => "flat ghost silhouette",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessible_mana_tokens_are_pure_ascii_and_mutually_distinct_across_all_profiles() {
        let expected_shapes =
            BTreeSet::from(["[SUN]", "[DIA]", "[TRI]", "[STR]", "[SQR]", "[HEX]"]);

        for profile in ColorVisionProfile::ALL {
            let palette = build_accessible_mana_palette(profile).expect("valid palette");
            let palette_repeat = build_accessible_mana_palette(profile).expect("valid palette");
            assert_eq!(palette, palette_repeat, "palette must be deterministic");
            assert_eq!(palette.len(), 6);
            assert!(all_shape_glyphs_unique(&palette));

            let min_required = if profile == ColorVisionProfile::HighContrast {
                WCAG_AAA_MIN_CONTRAST_X100
            } else {
                WCAG_AA_MIN_CONTRAST_X100
            };

            let mut seen_shapes = BTreeSet::new();
            for token in &palette {
                assert!(
                    token.symbol.is_ascii(),
                    "profile {profile} symbol {:?} must be ASCII",
                    token.symbol
                );
                assert!(
                    !token.color_name.is_empty() && token.color_name.is_ascii(),
                    "profile {profile} color_name {:?} must be non-empty ASCII",
                    token.color_name
                );
                assert!(
                    !token.shape_glyph.is_empty() && token.shape_glyph.is_ascii(),
                    "profile {profile} shape_glyph {:?} must be non-empty ASCII",
                    token.shape_glyph
                );
                assert!(
                    !token.hex_rgb.is_empty() && token.hex_rgb.is_ascii(),
                    "profile {profile} hex_rgb {:?} must be non-empty ASCII",
                    token.hex_rgb
                );
                assert!(
                    token.contrast_ratio_x100 >= min_required,
                    "profile {profile} symbol {} contrast {} < {min_required}",
                    token.symbol,
                    token.contrast_ratio_x100
                );
                assert!(
                    seen_shapes.insert(token.shape_glyph.as_str()),
                    "duplicate shape_glyph {:?} in profile {profile}",
                    token.shape_glyph
                );
            }

            assert_eq!(seen_shapes.len(), 6);
            assert_eq!(seen_shapes, expected_shapes);
        }
    }
}

//! WCAG 2.1 AA/AAA contrast halo synthesis and verification across all 5 color-vision profiles.

use ef_arena_telemetry_hud::{
    ColorVisionProfile, WCAG_AA_MIN_CONTRAST_X100, WCAG_AAA_MIN_CONTRAST_X100,
    all_shape_glyphs_unique, build_accessible_mana_palette, compute_wcag_contrast_ratio_x100,
};
use serde::{Deserialize, Serialize};

use crate::error::BoardClarityError;
use crate::hash_digest;

/// Deep obsidian outer halo stroke used behind bright foreground tokens on bright VFX backdrops.
pub const DARK_HALO_HEX: &str = "#0A0D12";

/// Crisp alabaster outer halo stroke used behind dark foreground elements if ever needed.
pub const LIGHT_HALO_HEX: &str = "#F8FAFC";

/// Bright holographic summon flash backdrop used to stress-test dark halo contrast guarantees.
pub const BRIGHT_SUMMON_BACKDROP_HEX: &str = "#DDE8FF";

/// Standard outer halo stroke width in logical pixels.
pub const DEFAULT_HALO_STROKE_PX: f32 = 2.0;

/// Reinforced outer halo stroke width for [`ColorVisionProfile::HighContrast`].
pub const HIGH_CONTRAST_HALO_STROKE_PX: f32 = 3.0;

/// UI element role receiving a contrast-verified readability halo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HaloTargetRole {
    /// Floating card title plate over animated summon geometry.
    CardTitle,
    /// Swarm token count badge (`x1k`).
    TokenCountBadge,
    /// Creature power/toughness combat box.
    PowerToughness,
    /// LIFO stack resolution rank badge.
    StackCounter,
    /// Target/attack arrow floating label pill.
    TargetArrowLabel,
    /// Holographic summon silhouette rim outline.
    SummonSilhouetteOutline,
}

impl HaloTargetRole {
    /// Canonical list of all halo target roles.
    pub const ALL: [Self; 6] = [
        Self::CardTitle,
        Self::TokenCountBadge,
        Self::PowerToughness,
        Self::StackCounter,
        Self::TargetArrowLabel,
        Self::SummonSilhouetteOutline,
    ];
}

/// Verified contrast halo configuration for one foreground element over a backdrop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContrastHaloSpec {
    /// UI role protected by this halo.
    pub role: HaloTargetRole,
    /// Mana/color symbol paired with the foreground token.
    pub symbol: char,
    /// Redundant non-color geometric glyph preserving distinguishability without hue.
    pub shape_glyph: String,
    /// Foreground text/glyph color hex (`#RRGGBB`).
    pub foreground_hex: String,
    /// Evaluated backdrop color hex (`#RRGGBB`).
    pub backdrop_hex: String,
    /// Selected outer halo stroke color hex (`#RRGGBB`).
    pub halo_hex: String,
    /// Halo stroke thickness in logical pixels.
    pub halo_stroke_px: f32,
    /// Direct foreground-vs-backdrop WCAG contrast ratio (`x100`).
    pub fg_vs_bg_contrast_x100: u32,
    /// Foreground-vs-halo WCAG contrast ratio (`x100`).
    pub fg_vs_halo_contrast_x100: u32,
    /// Halo-vs-backdrop WCAG contrast ratio (`x100`).
    pub halo_vs_bg_contrast_x100: u32,
    /// Required minimum contrast ratio (`450` AA or `700` AAA).
    pub min_required_x100: u32,
    /// `true` iff effective foreground readability (direct or via protective halo) meets target.
    pub meets_target: bool,
}

/// Complete contrast halo verification audit for one [`ColorVisionProfile`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileHaloAudit {
    /// Evaluated color-vision profile.
    pub profile: ColorVisionProfile,
    /// Standard HUD dark background hex from `ef-arena-telemetry-hud`.
    pub background_hex: String,
    /// Bright summon VFX backdrop hex stress-tested with protective halos.
    pub bright_backdrop_hex: String,
    /// Minimum required WCAG contrast (`450` for AA profiles, `700` for `HighContrast`).
    pub min_required_x100: u32,
    /// Minimum effective contrast ratio (`x100`) observed across every halo in this profile.
    pub min_observed_contrast_x100: u32,
    /// `true` iff every mana token retains a distinct non-color shape glyph.
    pub all_shape_glyphs_unique: bool,
    /// `true` iff every halo meets its target contrast requirement on both backdrops.
    pub all_halos_compliant: bool,
    /// Individual verified halo specifications (6 roles x 2 backdrops = 12 entries per profile).
    pub halos: Vec<ContrastHaloSpec>,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

/// Consolidated verification report covering all 5 [`ColorVisionProfile`]s.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultiProfileContrastReport {
    /// Per-profile audits in canonical [`ColorVisionProfile::ALL`] order.
    pub profiles: Vec<ProfileHaloAudit>,
    /// Total number of verified halo specs across all profiles.
    pub total_halos_verified: usize,
    /// Lowest effective contrast ratio (`x100`) observed anywhere in the matrix.
    pub worst_contrast_x100: u32,
    /// `true` iff all 5 profiles pass AA (and `HighContrast` passes AAA) with unique glyphs.
    pub all_profiles_passed: bool,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

/// Picks the highest-contrast protective halo ([`DARK_HALO_HEX`] or [`LIGHT_HALO_HEX`])
/// for `foreground_hex` over `backdrop_hex` and evaluates exact WCAG 2.1 contrast ratios.
pub fn select_contrast_halo_for_backdrop(
    role: HaloTargetRole,
    symbol: char,
    shape_glyph: &str,
    foreground_hex: &str,
    backdrop_hex: &str,
    min_required_x100: u32,
    halo_stroke_px: f32,
) -> Result<ContrastHaloSpec, BoardClarityError> {
    let fg_vs_bg = compute_wcag_contrast_ratio_x100(foreground_hex, backdrop_hex)?;

    let dark_fg = compute_wcag_contrast_ratio_x100(foreground_hex, DARK_HALO_HEX)?;
    let dark_bg = compute_wcag_contrast_ratio_x100(DARK_HALO_HEX, backdrop_hex)?;
    let dark_score = dark_fg.min(dark_bg);

    let light_fg = compute_wcag_contrast_ratio_x100(foreground_hex, LIGHT_HALO_HEX)?;
    let light_bg = compute_wcag_contrast_ratio_x100(LIGHT_HALO_HEX, backdrop_hex)?;
    let light_score = light_fg.min(light_bg);

    let (halo_hex, fg_vs_halo, halo_vs_bg) =
        if light_score > dark_score || (light_score == dark_score && light_fg > dark_fg) {
            (LIGHT_HALO_HEX, light_fg, light_bg)
        } else {
            (DARK_HALO_HEX, dark_fg, dark_bg)
        };

    // Either direct foreground/background contrast passes OR the opaque protective halo satisfies
    // the contrast target against the foreground glyph while separating from the backdrop.
    let meets_target =
        fg_vs_bg >= min_required_x100 || (fg_vs_halo >= min_required_x100 && halo_vs_bg >= 150);

    let safe_halo_stroke_px = if halo_stroke_px.is_finite() {
        halo_stroke_px.max(0.0)
    } else {
        0.0
    };

    Ok(ContrastHaloSpec {
        role,
        symbol,
        shape_glyph: shape_glyph.to_owned(),
        foreground_hex: foreground_hex.to_owned(),
        backdrop_hex: backdrop_hex.to_owned(),
        halo_hex: halo_hex.to_owned(),
        halo_stroke_px: safe_halo_stroke_px,
        fg_vs_bg_contrast_x100: fg_vs_bg,
        fg_vs_halo_contrast_x100: fg_vs_halo,
        halo_vs_bg_contrast_x100: halo_vs_bg,
        min_required_x100,
        meets_target,
    })
}

/// Audits WCAG AA (or AAA for [`ColorVisionProfile::HighContrast`]) halos across both
/// the profile's standard dark HUD background and a bright holographic summon backdrop.
pub fn audit_profile_contrast_halos(
    profile: ColorVisionProfile,
    bright_backdrop_hex: &str,
) -> Result<ProfileHaloAudit, BoardClarityError> {
    let palette = build_accessible_mana_palette(profile)?;
    let glyphs_unique = all_shape_glyphs_unique(&palette);
    let min_required_x100 = if profile == ColorVisionProfile::HighContrast {
        WCAG_AAA_MIN_CONTRAST_X100
    } else {
        WCAG_AA_MIN_CONTRAST_X100
    };
    let halo_stroke_px = if profile == ColorVisionProfile::HighContrast {
        HIGH_CONTRAST_HALO_STROKE_PX
    } else {
        DEFAULT_HALO_STROKE_PX
    };

    let bg_hex = profile.background_hex();
    let mut halos = Vec::with_capacity(HaloTargetRole::ALL.len() * 2);

    for (idx, role) in HaloTargetRole::ALL.into_iter().enumerate() {
        let token = &palette[idx % palette.len()];
        halos.push(select_contrast_halo_for_backdrop(
            role,
            token.symbol,
            &token.shape_glyph,
            &token.hex_rgb,
            bg_hex,
            min_required_x100,
            halo_stroke_px,
        )?);
        halos.push(select_contrast_halo_for_backdrop(
            role,
            token.symbol,
            &token.shape_glyph,
            &token.hex_rgb,
            bright_backdrop_hex,
            min_required_x100,
            halo_stroke_px,
        )?);
    }

    let min_observed_contrast_x100 = halos
        .iter()
        .map(|h| h.fg_vs_bg_contrast_x100.max(h.fg_vs_halo_contrast_x100))
        .min()
        .unwrap_or(0);
    let all_halos_compliant = glyphs_unique && halos.iter().all(|h| h.meets_target);

    let mut digest_parts = vec![
        format!("profile={profile}"),
        format!("bg={bg_hex}"),
        format!("bright={bright_backdrop_hex}"),
        format!("req={min_required_x100}"),
        format!("min={min_observed_contrast_x100}"),
        format!("glyphs={}", u8::from(glyphs_unique)),
        format!("ok={}", u8::from(all_halos_compliant)),
    ];
    for halo in &halos {
        digest_parts.push(format!(
            "HL:{}:{}:{}:{}",
            halo.symbol, halo.halo_hex, halo.fg_vs_bg_contrast_x100, halo.fg_vs_halo_contrast_x100
        ));
    }

    Ok(ProfileHaloAudit {
        profile,
        background_hex: bg_hex.to_owned(),
        bright_backdrop_hex: bright_backdrop_hex.to_owned(),
        min_required_x100,
        min_observed_contrast_x100,
        all_shape_glyphs_unique: glyphs_unique,
        all_halos_compliant,
        halos,
        digest: hash_digest(&digest_parts),
    })
}

/// Audits all 5 canonical color-vision profiles against dark HUD and bright summon backdrops.
pub fn audit_all_color_vision_profiles() -> Result<MultiProfileContrastReport, BoardClarityError> {
    let mut profiles = Vec::with_capacity(ColorVisionProfile::ALL.len());
    for profile in ColorVisionProfile::ALL {
        profiles.push(audit_profile_contrast_halos(
            profile,
            BRIGHT_SUMMON_BACKDROP_HEX,
        )?);
    }
    let total_halos_verified = profiles.iter().map(|p| p.halos.len()).sum();
    let worst_contrast_x100 = profiles
        .iter()
        .map(|p| p.min_observed_contrast_x100)
        .min()
        .unwrap_or(0);
    let all_profiles_passed = profiles.iter().all(|p| p.all_halos_compliant);
    let mut digest_parts = vec![
        format!("profiles={}", profiles.len()),
        format!("halos={total_halos_verified}"),
        format!("worst={worst_contrast_x100}"),
        format!("ok={}", u8::from(all_profiles_passed)),
    ];
    for p in &profiles {
        digest_parts.push(format!("P:{}:{:016x}", p.profile, p.digest));
    }
    Ok(MultiProfileContrastReport {
        profiles,
        total_halos_verified,
        worst_contrast_x100,
        all_profiles_passed,
        digest: hash_digest(&digest_parts),
    })
}
